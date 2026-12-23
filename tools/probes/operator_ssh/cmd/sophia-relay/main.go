// One connection for the protected launcher. No listener or login fallback.
package main

import (
	"bytes"
	"crypto/ed25519"
	"crypto/sha256"
	"errors"
	"io"
	"os"
	"strconv"
	"time"

	"golang.org/x/crypto/ssh"
	"golang.org/x/sys/unix"
	"sophia.local/operator-ssh/internal/relay"
)

var refused = errors.New("relay refused")

func hostKey(fd int, digest, device []byte) (ssh.Signer, error) {
	file := os.NewFile(uintptr(fd), "host identity")
	defer file.Close()
	var stat unix.Stat_t
	flags, err := unix.FcntlInt(file.Fd(), unix.F_GETFL, 0)
	if err != nil || flags&unix.O_ACCMODE != unix.O_RDONLY ||
		unix.Fstat(fd, &stat) != nil || stat.Mode != unix.S_IFREG|0600 ||
		stat.Uid != 0 || stat.Nlink != 1 || stat.Size <= 0 || stat.Size > 4096 {
		return nil, refused
	}
	key := make([]byte, stat.Size)
	defer clear(key)
	if _, err := file.ReadAt(key, 0); err != nil {
		return nil, refused
	}
	signer, err := ssh.ParsePrivateKey(key)
	if err != nil || signer.PublicKey().Type() != ssh.KeyAlgoED25519 {
		return nil, refused
	}
	host := signer.PublicKey()
	hash := sha256.Sum256(host.Marshal())
	if !bytes.Equal(hash[:], digest) || bytes.Equal(device, host.(ssh.CryptoPublicKey).CryptoPublicKey().(ed25519.PublicKey)) {
		return nil, refused
	}
	return signer, nil
}

// Delegation exists only for admission.
func known(header string) bool {
	switch header {
	case "SOPHRP01E", "SOPHRP01A", "SOPHRP02E", "SOPHRP02A", "SOPHRP03A":
		return true
	}
	return false
}

func run() error {
	fd, err := strconv.Atoi(os.Getenv("CONTROL"))
	if err != nil || fd < 3 || len(os.Args) != 1 {
		return refused
	}
	restricted, err := unix.PrctlRetInt(unix.PR_GET_NO_NEW_PRIVS, 0, 0, 0, 0)
	if err != nil || restricted != 1 {
		return refused
	}
	groups, err := os.Getgroups()
	if err != nil || len(groups) != 0 || os.Geteuid() == 0 || os.Getegid() == 0 ||
		unix.Prctl(unix.PR_SET_DUMPABLE, 0, 0, 0, 0) != nil ||
		unix.Setrlimit(unix.RLIMIT_CORE, &unix.Rlimit{}) != nil {
		return refused
	}
	// The launcher armed the death signal before exec.
	parent, err := unix.GetsockoptUcred(fd, unix.SOL_SOCKET, unix.SO_PEERCRED)
	if err != nil || parent.Uid != 0 || parent.Pid <= 0 ||
		int(parent.Pid) != os.Getppid() {
		return refused
	}
	control, err := relay.Conn(fd)
	if err != nil {
		return err
	}
	defer control.Close()
	var profile [9 + 32 + 32]byte
	if _, err := io.ReadFull(os.Stdin, profile[:]); err != nil || !known(string(profile[:9])) {
		return refused
	}
	device := ed25519.PublicKey(profile[9:41])
	if bytes.Equal(device, make([]byte, ed25519.PublicKeySize)) {
		return refused
	}
	key, err := relay.ReceiveFD(control, 'K')
	if err != nil {
		return err
	}
	host, err := hostKey(key, profile[41:], device)
	if err != nil {
		return err
	}
	version := string(profile[:8])
	return relay.Serve(control, host, device, profile[8] == 'A', true, version != "SOPHRP01", version == "SOPHRP03")
}

func main() {
	// Backstop only. Session applies the approval and lease deadlines.
	time.AfterFunc(330*time.Second, func() { os.Exit(1) })
	if run() != nil {
		os.Exit(1)
	}
}
