// Linux-only peer for the disposable Session trial. Both Ed25519 seeds
// are public test data. Never install these keys or use them for login.
package main

import (
	"bytes"
	"crypto/ed25519"
	"errors"
	"fmt"
	"io"
	"net"
	"os"
	"strconv"
	"time"

	"golang.org/x/crypto/ssh"
)

const (
	overall   = 20 * time.Second
	admission = "operator-admission@sophia.test"
	preamble  = 32 + 8 + 8 + 8 + 32 // seat, Session, catalog, inspection, nonce
	maxArmor  = 512
)

// The trusted launcher selects both endpoints before the handshake.
var (
	desktop = os.Getenv("REMOTE_DESKTOP") == "1"
	kinds   = [2]string{"operator-commands@sophia.test", "operator-inspection@sophia.test"}
	tags    = [2]byte{'C', 'V'}
)

func fixtureKey(seed byte) (ssh.Signer, ed25519.PrivateKey) {
	private := ed25519.NewKeyFromSeed(bytes.Repeat([]byte{seed}, 32))
	signer, err := ssh.NewSignerFromKey(private)
	if err != nil {
		panic(err)
	}
	return signer, private
}

func conn(fd int) (*net.UnixConn, error) {
	file := os.NewFile(uintptr(fd), "socket")
	defer file.Close()
	c, err := net.FileConn(file)
	if err != nil {
		return nil, err
	}
	socket, ok := c.(*net.UnixConn)
	if !ok || socket.LocalAddr().Network() != "unix" || socket.RemoteAddr() == nil {
		c.Close()
		return nil, errors.New("expected connected Unix stream")
	}
	return socket, nil
}

func envConn(name string) (*net.UnixConn, error) {
	fd, err := strconv.Atoi(os.Getenv(name))
	if err != nil || fd < 3 {
		return nil, fmt.Errorf("missing descriptor %s", name)
	}
	return conn(fd)
}

// Closure of either direction ends the entire grant.
func pump(local net.Conn, remote ssh.Channel, stop func()) {
	go func() { io.Copy(remote, local); stop() }()
	go func() { io.Copy(local, remote); stop() }()
}

func reject(channels <-chan ssh.NewChannel) {
	for extra := range channels {
		extra.Reject(ssh.Prohibited, "refused")
	}
}

func validPurposes(p string) bool {
	return p == "enroll,admit" || (!desktop && p == "admit")
}

func main() {
	time.AfterFunc(overall, func() { fmt.Fprintln(os.Stderr, "SSH trial timeout"); os.Exit(2) })
	if desktop {
		kinds = [2]string{"operator-frames@sophia.test", "operator-input@sophia.test"}
		tags = [2]byte{'F', 'I'}
	}
	var err error
	switch {
	case len(os.Args) == 3 && os.Args[1] == "relay" && validPurposes(os.Args[2]):
		err = relay(os.Args[2])
	case len(os.Args) >= 5 && os.Args[1] == "operator" && validPurposes(os.Args[3]):
		err = operator(os.Args[2:])
	default:
		err = errors.New("expected relay or operator trial arguments")
	}
	if err != nil {
		fmt.Fprintln(os.Stderr, "SSH trial:", err)
		os.Exit(1)
	}
}
