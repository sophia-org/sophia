package relay

import (
	"bytes"
	"crypto/ed25519"
	"errors"
	"io"
	"net"
	"os"
	"syscall"
	"testing"
	"time"

	"golang.org/x/crypto/ssh"
)

func pair(t *testing.T, kind int) [2]int {
	t.Helper()
	fds, err := syscall.Socketpair(syscall.AF_UNIX, kind|syscall.SOCK_CLOEXEC, 0)
	if err != nil {
		t.Fatal(err)
	}
	return fds
}

func stream(t *testing.T) (*net.UnixConn, int) {
	t.Helper()
	fds := pair(t, syscall.SOCK_STREAM)
	c, err := Conn(fds[0])
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { c.Close() })
	c.SetDeadline(time.Now().Add(10 * time.Second))
	return c, fds[1]
}

// Session gives this relay no desktop stream. The connection must stay up
// after settlement, refuse every channel and end only on loss.
func TestDelegatedAdmissionOnlyHoldsTheConnection(t *testing.T) {
	seed := func(b byte) ssh.Signer {
		s, err := ssh.NewSignerFromKey(ed25519.NewKeyFromSeed(bytes.Repeat([]byte{b}, 32)))
		if err != nil {
			t.Fatal(err)
		}
		return s
	}
	host, device := seed(3), seed(4)
	session, control := stream(t)
	relayControl, err := Conn(control)
	if err != nil {
		t.Fatal(err)
	}
	defer relayControl.Close()
	transport, remote := stream(t)
	report := pair(t, syscall.SOCK_SEQPACKET)
	defer syscall.Close(report[0])
	for _, fd := range []struct {
		tag byte
		fd  int
	}{{'T', remote}, {'H', report[1]}} {
		if _, _, err := session.WriteMsgUnix([]byte{fd.tag}, syscall.UnixRights(fd.fd), nil); err != nil {
			t.Fatal(err)
		}
		syscall.Close(fd.fd)
	}
	owner, stdio := stream(t)
	stdin, stdout := os.Stdin, os.Stdout
	os.Stdin = os.NewFile(uintptr(stdio), "exchange")
	os.Stdout = os.Stdin
	served := make(chan error, 1)
	finished := false
	defer func() {
		transport.Close()
		owner.Close()
		if !finished {
			<-served
		}
		os.Stdin.Close()
		os.Stdin, os.Stdout = stdin, stdout
	}()
	key := device.PublicKey().(ssh.CryptoPublicKey).CryptoPublicKey().(ed25519.PublicKey)
	go func() { served <- Serve(relayControl, host, key, true, true, true, true) }()

	client, channels, requests, err := ssh.NewClientConn(transport, "test", &ssh.ClientConfig{
		User: "operator", Auth: []ssh.AuthMethod{ssh.PublicKeys(device)},
		HostKeyCallback: ssh.FixedHostKey(host.PublicKey()),
	})
	if err != nil {
		t.Fatal(err)
	}
	go Reject(channels)
	go ssh.DiscardRequests(requests)
	ch, req, err := client.OpenChannel(Admission, nil)
	if err != nil {
		t.Fatal(err)
	}
	go ssh.DiscardRequests(req)
	exchange := func(from io.Writer, to io.Reader, data []byte) {
		t.Helper()
		if _, err := from.Write(data); err != nil {
			t.Fatal(err)
		}
		got := make([]byte, len(data))
		if _, err := io.ReadFull(to, got); err != nil || !bytes.Equal(got, data) {
			t.Fatal("altered exchange", err)
		}
	}
	challenge := bytes.Repeat([]byte{5}, 113)
	copy(challenge, "SOPHRC03A")
	exchange(owner, ch, challenge)
	exchange(ch, owner, []byte{1, 0, 0, 0, 6}) // proof
	binding := bytes.Repeat([]byte{7}, 32)
	exchange(owner, ch, append([]byte{'P'}, binding...))
	exchange(ch, owner, append(binding, 1, 0, 8)) // response
	refuse := func() {
		t.Helper()
		kinds, _ := Streams(true)
		for _, kind := range append(kinds[:], "session", Admission) {
			var refusal *ssh.OpenChannelError
			if _, _, err := client.OpenChannel(kind, nil); !errors.As(err, &refusal) || refusal.Reason != ssh.Prohibited {
				t.Fatal("expected refusal for", kind, err)
			}
		}
	}
	refuse() // while Session verifies the agent
	if _, err := owner.Write([]byte{1}); err != nil {
		t.Fatal(err)
	}
	time.Sleep(50 * time.Millisecond)
	refuse()
	select {
	case err := <-served:
		finished = true
		t.Fatal("relay ended with a live human", err)
	default:
	}
	client.Close()
	select {
	case <-served:
		finished = true
	case <-time.After(5 * time.Second):
		t.Fatal("relay outlived its connection")
	}
}
