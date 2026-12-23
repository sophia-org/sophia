// One operation on a preconnected stream. No listener, terminal, agent
// forwarding, general SSH session or system credential service.
package main

import (
	"bytes"
	"context"
	"crypto/ed25519"
	"crypto/sha256"
	"encoding/binary"
	"encoding/hex"
	"errors"
	"io"
	"net"
	"os"
	"os/exec"
	"strconv"
	"sync"
	"time"

	"golang.org/x/crypto/ssh"
	"golang.org/x/sys/unix"
	"sophia.local/operator-ssh/internal/relay"
)

var refused = errors.New("device operation refused")

func identity(path string) (*os.File, ssh.Signer, error) {
	fd, err := unix.Open(path, unix.O_RDONLY|unix.O_NOFOLLOW|unix.O_NONBLOCK|unix.O_CLOEXEC, 0)
	if err != nil {
		return nil, nil, refused
	}
	f := os.NewFile(uintptr(fd), "device")
	var stat unix.Stat_t
	if unix.Fstat(fd, &stat) != nil || stat.Mode != unix.S_IFREG|0600 ||
		stat.Uid != uint32(os.Geteuid()) || stat.Nlink != 1 || stat.Size <= 0 || stat.Size > 4096 {
		f.Close()
		return nil, nil, refused
	}
	data := make([]byte, stat.Size)
	defer clear(data)
	if _, err = f.ReadAt(data, 0); err != nil {
		f.Close()
		return nil, nil, refused
	}
	key, err := ssh.ParsePrivateKey(data)
	if err != nil || key.PublicKey().Type() != ssh.KeyAlgoED25519 {
		f.Close()
		return nil, nil, refused
	}
	return f, key, nil
}

func sign(file *os.File, enroll bool, digest, nonce [32]byte) ([]byte, error) {
	namespace := "sophia-operator-admit-v1"
	if enroll {
		namespace = "sophia-operator-enroll-v1"
	}
	ctx, cancel := context.WithTimeout(context.Background(), 5*time.Second)
	defer cancel()
	cmd := exec.CommandContext(ctx, "/usr/bin/ssh-keygen", "-q", "-Y", "sign", "-f", "/proc/self/fd/3", "-n", namespace)
	cmd.ExtraFiles = []*os.File{file}
	cmd.Env = []string{"PATH=/usr/bin:/bin"}
	cmd.Dir = "/"
	cmd.Stdin = bytes.NewReader(append(digest[:], nonce[:]...))
	output, err := cmd.Output()
	if err != nil || len(output) == 0 || len(output) > relay.MaxArmor {
		return nil, refused
	}
	return append(binary.LittleEndian.AppendUint32(nil, uint32(len(output))), output...), nil
}

func (s selection) operate(key *os.File, signer ssh.Signer, conn, prompt *net.UnixConn) error {
	var streams [2]*net.UnixConn
	if !s.enroll && s.agent == nil {
		for fd := range streams {
			local, err := relay.Conn(fd)
			if err != nil {
				return err
			}
			defer local.Close()
			streams[fd] = local
		}
	}
	keyBytes := signer.PublicKey().(ssh.CryptoPublicKey).CryptoPublicKey().(ed25519.PublicKey)
	config := &ssh.ClientConfig{
		User:              "operator",
		Auth:              []ssh.AuthMethod{ssh.PublicKeys(signer)},
		HostKeyAlgorithms: []string{ssh.KeyAlgoED25519},
		HostKeyCallback: func(_ string, _ net.Addr, host ssh.PublicKey) error {
			if sha256.Sum256(host.Marshal()) != s.host || bytes.Equal(host.Marshal(), signer.PublicKey().Marshal()) {
				return refused
			}
			return nil
		},
	}
	client, channels, requests, err := ssh.NewClientConn(conn, "sophia", config)
	if err != nil {
		return err
	}
	defer client.Close()
	go relay.Reject(channels)
	go ssh.DiscardRequests(requests)
	ch, req, err := client.OpenChannel(relay.Admission, nil)
	if err != nil {
		return err
	}
	go ssh.DiscardRequests(req)
	var packet [relay.RegisteredPreamble]byte
	if _, err = io.ReadFull(ch, packet[:]); err != nil {
		return err
	}
	c := decode(packet)
	if s.agent != nil {
		var launch [relay.DelegatedPreamble - relay.RegisteredPreamble]byte
		if string(c.version[:]) != "SOPHRC03" {
			return refused
		}
		if _, err = io.ReadFull(ch, launch[:]); err != nil {
			return err
		}
		c.launch = binary.LittleEndian.Uint64(launch[:])
	}
	digest, err := s.binding(c, keyBytes, client.SessionID())
	if err != nil {
		return err
	}
	proof, err := sign(key, s.enroll, digest, c.nonce)
	if err != nil {
		return err
	}
	if n, err := ch.Write(proof); err != nil || n != len(proof) {
		return refused
	}
	if s.enroll {
		var response [1]byte
		if _, err := io.ReadFull(ch, response[:]); err != nil || response[0] != 'E' {
			return refused
		}
		_, err = ch.Write(response[:])
		return err
	}
	// Local takeover can end SSH while the verifier is waiting for the user.
	go func() {
		client.Wait()
		prompt.Close()
	}()
	if err := relay.Answer(ch, prompt, digest); err != nil {
		return err
	}
	prompt.Close()
	if s.agent != nil {
		// Only Session knows whether the agent was admitted. Stay present
		// until the connection ends and never report that as success.
		client.Wait()
		return refused
	}
	kinds, _ := relay.Streams(true)
	done := make(chan struct{})
	stop := sync.OnceFunc(func() { close(done) })
	for fd, kind := range kinds {
		remote, req, err := client.OpenChannel(kind, nil)
		if err != nil {
			return err
		}
		go ssh.DiscardRequests(req)
		relay.Pump(streams[fd], remote, stop)
	}
	<-done
	return nil
}

func run(args []string) error {
	if os.Getuid() == 0 || os.Geteuid() != os.Getuid() || unix.Prctl(unix.PR_SET_DUMPABLE, 0, 0, 0, 0) != nil ||
		unix.Setrlimit(unix.RLIMIT_CORE, &unix.Rlimit{}) != nil {
		return refused
	}
	// enroll KEY HOST_SHA256 DEVICE EXPIRY TRANSPORT_FD
	// admit  KEY HOST_SHA256 DEVICE EXPIRY TRANSPORT_FD LEASE_MS VERIFIER_FD
	// delegate KEY HOST_SHA256 DEVICE EXPIRY TRANSPORT_FD LEASE_MS VERIFIER_FD
	//          AGENT AGENT_KEY APP NAMESPACE AUDIENCE
	if !(len(args) == 6 && args[0] == "enroll" || len(args) == 8 && args[0] == "admit" ||
		len(args) == 13 && args[0] == "delegate") {
		return refused
	}
	s := selection{enroll: args[0] == "enroll"}
	if len(args[2]) != 64 {
		return refused
	}
	if _, err := hex.Decode(s.host[:], []byte(args[2])); err != nil {
		return refused
	}
	var err error
	if s.device, err = strconv.ParseUint(args[3], 10, 64); err != nil || s.device == 0 {
		return refused
	}
	if s.expires, err = strconv.ParseUint(args[4], 10, 64); err != nil || s.expires <= uint64(time.Now().Unix()) {
		return refused
	}
	fd, err := strconv.Atoi(args[5])
	if err != nil || fd < 3 {
		return refused
	}
	if args[0] == "delegate" {
		if s.agent, err = parseAgent(args[8:]); err != nil {
			return err
		}
	}
	var prompt *net.UnixConn
	if !s.enroll {
		if s.lease, err = strconv.ParseUint(args[6], 10, 64); err != nil || s.lease == 0 || s.lease > 300000 {
			return refused
		}
		other, err := strconv.Atoi(args[7])
		if err != nil || other < 3 || other == fd {
			return refused
		}
		prompt, err = relay.Conn(other)
		if err != nil {
			return err
		}
		defer prompt.Close()
	}
	transport, err := relay.Conn(fd)
	if err != nil {
		return err
	}
	defer transport.Close()
	file, key, err := identity(args[1])
	if err != nil {
		return err
	}
	defer file.Close()
	return s.operate(file, key, transport, prompt)
}

func main() {
	time.AfterFunc(420*time.Second, func() { os.Exit(1) })
	if run(os.Args[1:]) != nil {
		os.Stderr.WriteString("sophia-device refused\n")
		os.Exit(1)
	}
}
