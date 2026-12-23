// Only the relay gets the control socket, the watch and the granted streams.
package main

import (
	"crypto/ed25519"
	"crypto/sha256"
	"encoding/binary"
	"errors"
	"fmt"
	"io"
	"net"
	"os"
	"strings"
	"sync"
	"syscall"

	"golang.org/x/crypto/ssh"
)

// One tagged SCM_RIGHTS descriptor per private control message.
// A malformed message terminates this process.
func receiveFD(control *net.UnixConn, tag byte) (int, error) {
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
	fd, err := receiveFD(control, tag)
	if err != nil {
		return nil, err
	}
	return conn(fd)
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

func proof(ch ssh.Channel, prompt bool) error {
	if _, err := io.CopyN(ch, os.Stdin, preamble); err != nil {
		return err
	}
	var length uint32
	if err := binary.Read(ch, binary.LittleEndian, &length); err != nil || length == 0 || length > maxArmor {
		return errors.New("invalid proof length")
	}
	if err := binary.Write(os.Stdout, binary.LittleEndian, length); err != nil {
		return err
	}
	if _, err := io.CopyN(os.Stdout, ch, int64(length)); err != nil {
		return err
	}
	if prompt {
		if _, err := io.CopyN(ch, os.Stdin, 33); err != nil {
			return err
		}
		if _, err := io.CopyN(os.Stdout, ch, 33); err != nil {
			return err
		}
	}
	return nil
}

func ack(want byte) error {
	var b [1]byte
	if _, err := io.ReadFull(os.Stdin, b[:]); err != nil || b[0] != want {
		return errors.New("missing settlement")
	}
	return nil
}

func serve(control *net.UnixConn, admit bool) error {
	transport, err := receive(control, 'T')
	if err != nil {
		return err
	}
	defer transport.Close()
	report, err := receiveFD(control, 'H')
	if err != nil {
		return err
	}
	defer syscall.Close(report)
	host, _ := fixtureKey(3)
	config := ssh.ServerConfig{MaxAuthTries: 1, PublicKeyCallback: func(meta ssh.ConnMetadata, key ssh.PublicKey) (*ssh.Permissions, error) {
		if meta.User() != "operator" || key.Type() != ssh.KeyAlgoED25519 ||
			ssh.FingerprintSHA256(key) != "SHA256:1Lt0B6m58n9i5yp9hABit7qhCJ/7aR7kRxt8QRziO8k" {
			return nil, errors.New("unexpected test identity")
		}
		raw := key.(ssh.CryptoPublicKey).CryptoPublicKey().(ed25519.PublicKey)
		return &ssh.Permissions{Extensions: map[string]string{"key": string(raw)}}, nil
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
	ch, err := accept(channels, admission)
	if err != nil {
		return err
	}
	if err := proof(ch, desktop && admit); err != nil {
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
		go reject(channels)
		return ack(1)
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
		pump(local[i], remote, stop)
	}
	reject(channels)
	return nil
}

func relay(purposes string) error {
	control, err := envConn("CONTROL")
	if err != nil {
		return err
	}
	defer control.Close()
	for _, purpose := range strings.Split(purposes, ",") {
		if err := serve(control, purpose == "admit"); err != nil {
			return fmt.Errorf("%s: %w", purpose, err)
		}
	}
	if os.Getenv("HOLD_AFTER_LOSS") == "1" {
		// Stay alive until Session has checked both retained copies.
		if _, err := os.Stdout.Write([]byte("X")); err != nil {
			return err
		}
		return ack('X')
	}
	return nil
}
