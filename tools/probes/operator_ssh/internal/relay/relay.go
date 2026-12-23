// Package relay carries one pinned SSH transport and only the streams
// Session hands over after admission. It never opens a listener.
package relay

import (
	"bytes"
	"crypto/ed25519"
	"crypto/sha256"
	"encoding/binary"
	"errors"
	"fmt"
	"io"
	"net"
	"os"
	"sync"
	"syscall"

	"golang.org/x/crypto/ssh"
)

const (
	Admission          = "operator-admission@sophia.test"
	Preamble           = 32 + 8 + 8 + 8 + 32    // seat, Session, catalog, inspection, nonce
	RegisteredPreamble = 9 + 32 + 4*8 + 32      // tag, seat, Session, catalog, attempt, lock, nonce
	DelegatedPreamble  = RegisteredPreamble + 8 // the live launch generation
	MaxArmor           = 512
)

func Streams(desktop bool) ([2]string, [2]byte) {
	if desktop {
		return [2]string{"operator-frames@sophia.test", "operator-input@sophia.test"}, [2]byte{'F', 'I'}
	}
	return [2]string{"operator-commands@sophia.test", "operator-inspection@sophia.test"}, [2]byte{'C', 'V'}
}

func Conn(fd int) (*net.UnixConn, error) {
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

// Closure of either direction ends the entire grant.
func Pump(local net.Conn, remote ssh.Channel, stop func()) {
	go func() { io.Copy(remote, local); stop() }()
	go func() { io.Copy(local, remote); stop() }()
}

func Reject(channels <-chan ssh.NewChannel) {
	for extra := range channels {
		extra.Reject(ssh.Prohibited, "refused")
	}
}

// One tagged SCM_RIGHTS descriptor per private control message.
// A malformed message terminates this process.
func ReceiveFD(control *net.UnixConn, tag byte) (int, error) {
	var data [1]byte
	oob := make([]byte, syscall.CmsgSpace(4))
	n, size, flags, _, err := control.ReadMsgUnix(data[:], oob)
	if err != nil || n != 1 || data[0] != tag || flags&(syscall.MSG_CTRUNC|syscall.MSG_TRUNC) != 0 {
		return -1, fmt.Errorf("control: expected %q", tag)
	}
	messages, err := syscall.ParseSocketControlMessage(oob[:size])
	if err != nil || len(messages) != 1 {
		return -1, errors.New("expected one rights message")
	}
	fds, err := syscall.ParseUnixRights(&messages[0])
	if err != nil || len(fds) != 1 {
		return -1, errors.New("expected one descriptor")
	}
	return fds[0], nil
}

func receive(control *net.UnixConn, tag byte) (*net.UnixConn, error) {
	fd, err := ReceiveFD(control, tag)
	if err != nil {
		return nil, err
	}
	return Conn(fd)
}

// Session pins the creator of the watch, so the relay must create the pair.
func handoff(fd int, server *ssh.ServerConn, host ssh.PublicKey, admit bool) (*os.File, error) {
	id := server.SessionID()
	if n := len(id); n != 32 && n != 48 && n != 64 {
		return nil, errors.New("invalid SSH session identifier")
	}
	packet := []byte("SOPHRL01E")
	if admit {
		packet[8] = 'A'
	}
	digest := sha256.Sum256(host.Marshal())
	packet = append(packet, server.Permissions.Extensions["key"]...)
	packet = append(packet, digest[:]...)
	packet = append(packet, id...)
	pair, err := syscall.Socketpair(syscall.AF_UNIX, syscall.SOCK_STREAM|syscall.SOCK_CLOEXEC, 0)
	if err != nil {
		return nil, err
	}
	defer syscall.Close(pair[1])
	watch := os.NewFile(uintptr(pair[0]), "transport watch")
	n, err := syscall.SendmsgN(fd, packet, syscall.UnixRights(pair[1]), nil, syscall.MSG_NOSIGNAL|syscall.MSG_DONTWAIT)
	if err != nil || n != len(packet) {
		watch.Close()
		return nil, errors.New("SSH handoff failed")
	}
	return watch, nil
}

func accept(channels <-chan ssh.NewChannel, want string) (ssh.Channel, error) {
	for incoming := range channels {
		if incoming.ChannelType() != want || len(incoming.ExtraData()) != 0 {
			incoming.Reject(ssh.Prohibited, "refused")
			continue
		}
		ch, requests, err := incoming.Accept()
		if err != nil {
			return nil, err
		}
		go ssh.DiscardRequests(requests)
		return ch, nil
	}
	return nil, errors.New("transport closed before " + want)
}

func proof(ch ssh.Channel, prompt bool, lengthBytes int64) error {
	if _, err := io.CopyN(ch, os.Stdin, lengthBytes); err != nil {
		return err
	}
	var length uint32
	if err := binary.Read(ch, binary.LittleEndian, &length); err != nil || length == 0 || length > MaxArmor {
		return errors.New("invalid proof length")
	}
	if err := binary.Write(os.Stdout, binary.LittleEndian, length); err != nil {
		return err
	}
	if _, err := io.CopyN(os.Stdout, ch, int64(length)); err != nil {
		return err
	}
	if prompt {
		return verify(os.Stdin, os.Stdout, ch)
	}
	return nil
}

// Only Session can request a response, after checking the admission proof.
func verify(owner io.Reader, result io.Writer, ch io.ReadWriter) error {
	var prompt [33]byte
	if _, err := io.ReadFull(owner, prompt[:]); err != nil || prompt[0] != 'P' {
		return errors.New("missing verification prompt")
	}
	if n, err := ch.Write(prompt[:]); err != nil || n != len(prompt) {
		return errors.New("verification channel lost")
	}
	var reply [32 + 2 + 512]byte
	defer clear(reply[:])
	if _, err := io.ReadFull(ch, reply[:34]); err != nil || !bytes.Equal(prompt[1:], reply[:32]) {
		return errors.New("unbound verification response")
	}
	n := int(binary.LittleEndian.Uint16(reply[32:34]))
	if n == 0 || n > len(reply)-34 {
		return errors.New("invalid verification response")
	}
	secret := reply[34 : 34+n]
	if _, err := io.ReadFull(ch, secret); err != nil || bytes.IndexByte(secret, 0) >= 0 {
		return errors.New("invalid verification response")
	}
	if count, err := result.Write(reply[:34+n]); err != nil || count != 34+n {
		return errors.New("verification owner lost")
	}
	return nil
}

// Answer forwards only a prompt for the exact request the device signed.
// The local verifier must return the same binding with its response.
func Answer(ch, verifier io.ReadWriter, binding [32]byte) error {
	var request [33]byte
	if _, err := io.ReadFull(ch, request[:]); err != nil || request[0] != 'P' || !bytes.Equal(request[1:], binding[:]) {
		return errors.New("unexpected verification prompt")
	}
	return verify(bytes.NewReader(request[:]), ch, verifier)
}

func ack(want byte) error {
	var b [1]byte
	if _, err := io.ReadFull(os.Stdin, b[:]); err != nil || b[0] != want {
		return errors.New("missing settlement")
	}
	return nil
}

func Serve(control *net.UnixConn, host ssh.Signer, device ed25519.PublicKey, admit, desktop, registered, delegated bool) error {
	kinds, tags := Streams(desktop)
	pin, err := ssh.NewPublicKey(device)
	if err != nil {
		return err
	}
	expected := pin.Marshal()
	transport, err := receive(control, 'T')
	if err != nil {
		return err
	}
	defer transport.Close()
	report, err := ReceiveFD(control, 'H')
	if err != nil {
		return err
	}
	defer syscall.Close(report)
	config := ssh.ServerConfig{MaxAuthTries: 1, PublicKeyCallback: func(meta ssh.ConnMetadata, key ssh.PublicKey) (*ssh.Permissions, error) {
		if meta.User() != "operator" || !bytes.Equal(key.Marshal(), expected) {
			return nil, errors.New("unexpected device")
		}
		return &ssh.Permissions{Extensions: map[string]string{"key": string(device)}}, nil
	}}
	config.AddHostKey(host)
	server, channels, requests, err := ssh.NewServerConn(transport, &config)
	if err != nil {
		return err
	}
	watch, err := handoff(report, server, host.PublicKey(), admit)
	if err != nil {
		return err
	}
	// Signal Session even when blocked waiting for an owner decision.
	stop := sync.OnceFunc(func() {
		watch.Close()
		// Session keeps a duplicate for the disconnect check.
		transport.CloseWrite()
		transport.Close()
	})
	defer stop()
	go func() { server.Wait(); stop() }()
	go ssh.DiscardRequests(requests)
	ch, err := accept(channels, Admission)
	if err != nil {
		return err
	}
	size := int64(Preamble)
	if registered {
		size = RegisteredPreamble
	}
	if delegated {
		size = DelegatedPreamble
	}
	if err := proof(ch, desktop && admit, size); err != nil {
		return err
	}
	if registered && !admit {
		go Reject(channels)
		if err := ack(1); err != nil {
			return err
		}
		if _, err := ch.Write([]byte{'E'}); err != nil {
			return err
		}
		var receipt [1]byte
		if _, err := io.ReadFull(ch, receipt[:]); err != nil || receipt[0] != 'E' {
			return errors.New("missing device receipt")
		}
		_, err := os.Stdout.Write(receipt[:])
		return err
	}
	// Once the proof exchange ends the admission channel must stay open
	// and quiet, including while Session waits for confirmation.
	go func() {
		var b [1]byte
		ch.Read(b[:])
		stop()
	}()
	if !admit {
		go Reject(channels)
		return ack(1)
	}
	if delegated {
		// Session hands the streams to the local agent. This connection only
		// proves that the human is still present.
		go Reject(channels)
		if err := ack(1); err != nil {
			return err
		}
		return server.Wait()
	}
	var local [2]*net.UnixConn
	for i, tag := range tags {
		local[i], err = receive(control, tag)
		if err != nil {
			return err
		}
		defer local[i].Close()
	}
	if err := ack(1); err != nil {
		return err
	}
	for i, kind := range kinds {
		remote, err := accept(channels, kind)
		if err != nil {
			return err
		}
		Pump(local[i], remote, stop)
	}
	Reject(channels)
	return nil
}
