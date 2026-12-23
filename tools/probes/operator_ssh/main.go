// Linux-only peer for the disposable Session trial. Both Ed25519 seeds
// are public test data. Never install these keys or use them for login.
package main

import (
	"bytes"
	"crypto/ed25519"
	"errors"
	"fmt"
	"net"
	"os"
	"strconv"
	"time"

	"golang.org/x/crypto/ssh"
	"sophia.local/operator-ssh/internal/relay"
)

const overall = 20 * time.Second

var desktop = os.Getenv("REMOTE_DESKTOP") == "1"

func fixtureKey(seed byte) (ssh.Signer, ed25519.PrivateKey) {
	private := ed25519.NewKeyFromSeed(bytes.Repeat([]byte{seed}, 32))
	signer, err := ssh.NewSignerFromKey(private)
	if err != nil {
		panic(err)
	}
	return signer, private
}

func envConn(name string) (*net.UnixConn, error) {
	fd, err := strconv.Atoi(os.Getenv(name))
	if err != nil || fd < 3 {
		return nil, fmt.Errorf("missing descriptor %s", name)
	}
	return relay.Conn(fd)
}

func validPurposes(p string) bool {
	return p == "enroll,admit" || (!desktop && p == "admit")
}

func main() {
	time.AfterFunc(overall, func() { fmt.Fprintln(os.Stderr, "SSH trial timeout"); os.Exit(2) })
	var err error
	switch {
	case len(os.Args) == 3 && os.Args[1] == "relay" && validPurposes(os.Args[2]):
		err = runRelay(os.Args[2])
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
