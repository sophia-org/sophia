package main

import (
	"crypto/ed25519"
	"crypto/rand"
	"encoding/hex"
	"io"
	"os"
	"testing"
	"time"

	"golang.org/x/crypto/ssh"
	"sophia.local/operator-ssh/internal/relay"
)

// Independent device process for operator_relay_service.rs. A new key for
// every run. The trusted test parent takes only its public half.
func TestRelayDevice(t *testing.T) {
	mode := os.Getenv("SOPHIA_RELAY_TEST")
	if mode == "" {
		t.Skip("needs the supervised Session test")
	}
	host, err := hex.DecodeString(os.Getenv("SOPHIA_RELAY_HOST"))
	if err != nil || len(host) != ed25519.PublicKeySize {
		t.Fatal("missing host pin")
	}
	pinned, err := ssh.NewPublicKey(ed25519.PublicKey(host))
	if err != nil {
		t.Fatal(err)
	}
	key, private, err := ed25519.GenerateKey(rand.Reader)
	if err != nil {
		t.Fatal(err)
	}
	signer, err := ssh.NewSignerFromKey(private)
	if err != nil {
		t.Fatal(err)
	}
	conn, err := relay.Conn(0)
	if err != nil {
		t.Fatal(err)
	}
	defer conn.Close()
	if err := conn.SetDeadline(time.Now().Add(5 * time.Second)); err != nil {
		t.Fatal(err)
	}
	if _, err := conn.Write(key); err != nil {
		t.Fatal(err)
	}
	if mode == "account" || mode == "program" {
		return
	}
	config := ssh.ClientConfig{User: "operator", Auth: []ssh.AuthMethod{ssh.PublicKeys(signer)}, HostKeyCallback: ssh.FixedHostKey(pinned)}
	client, channels, requests, err := ssh.NewClientConn(conn, "fixture", &config)
	if mode == "host" || mode == "device" {
		if err == nil {
			t.Fatal("unexpected SSH acceptance")
		}
		return
	}
	if err != nil {
		t.Fatal(err)
	}
	defer client.Close()
	if mode == "purpose" || mode == "desktop" {
		// Keep a valid handshake live until Session has refused its handoff.
		if _, err := os.Stdout.Write([]byte{'S'}); err != nil {
			t.Fatal(err)
		}
		client.Wait()
		return
	}
	go relay.Reject(channels)
	go ssh.DiscardRequests(requests)
	if err := restricted(client); err != nil {
		t.Fatal(err)
	}
	ch, reqs, err := client.OpenChannel(relay.Admission, nil)
	if err != nil {
		t.Fatal(err)
	}
	go ssh.DiscardRequests(reqs)
	var challenge [relay.Preamble]byte
	if _, err := io.ReadFull(ch, challenge[:]); err != nil {
		t.Fatal(err)
	}
	// Echo an opaque test proof. Session tests verify actual signatures.
	if _, err := ch.Write([]byte{1, 0, 0, 0, challenge[0]}); err != nil {
		t.Fatal(err)
	}
	if mode != "enroll" {
		var prompt [33]byte
		if _, err := io.ReadFull(ch, prompt[:]); err != nil || prompt[0] != 'P' {
			t.Fatal("missing prompt")
		}
		if _, err := ch.Write(append(prompt[1:], 1, 0, 19)); err != nil {
			t.Fatal(err)
		}
	}
	if _, err := ch.Read(challenge[:]); err == nil {
		t.Fatal("unexpected channel data")
	}
}
