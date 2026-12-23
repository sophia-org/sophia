// The confined operator computes the statement using its own transport,
// launch arguments and expected permissions. Session supplies freshness.
package main

import (
	"bytes"
	"crypto/ed25519"
	"crypto/sha256"
	"encoding/binary"
	"encoding/pem"
	"errors"
	"fmt"
	"io"
	"os"
	"os/exec"
	"path/filepath"
	"slices"
	"strconv"
	"strings"
	"sync"

	"golang.org/x/crypto/ssh"
	"sophia.local/operator-ssh/internal/relay"
)

type round struct {
	purpose   byte
	namespace string
	attempt   uint64
	leaseMs   uint64
}

func catalog(generation uint64, actions []string) []byte {
	names := slices.Clone(actions)
	slices.Sort(names)
	unique := slices.Compact(names)
	out := fmt.Sprintf("v1 catalog %d %d\n", generation, len(unique))
	for _, name := range unique {
		out += fmt.Sprintf("v1 command policy %d:%s\n", len(name), name)
	}
	return []byte(out)
}

// Keep in sync with operator/admission/binding.rs.
func binding(r round, c []byte, expires uint64, key, hostHash, sessionID []byte, actions []string) ([]byte, error) {
	seat := c[0:32]
	session := binary.LittleEndian.Uint64(c[32:40])
	catalogGeneration := binary.LittleEndian.Uint64(c[40:48])
	inspection := binary.LittleEndian.Uint64(c[48:56])
	if session == 0 || catalogGeneration == 0 || (inspection == 0) != desktop {
		return nil, errors.New("unexpected Session or grant generations")
	}
	le := func(v uint64) []byte { return binary.LittleEndian.AppendUint64(nil, v) }
	h := sha256.New()
	var epoch uint64
	principal, profile := byte(2), byte(1) // confined agent, Isolated
	if desktop {
		h.Write([]byte("sophia-operator-desktop-v1\x00\x03"))
		epoch = r.attempt - 1
		principal, profile = 1, 3 // human device, Operator
	} else {
		h.Write([]byte("sophia-operator-v1\x00"))
	}
	h.Write([]byte{r.purpose})
	h.Write(seat)
	h.Write(le(session))
	h.Write(le(r.attempt))
	h.Write(le(1)) // credential generation
	h.Write(le(epoch))
	scope := byte(1) // disposable desktop
	if desktop && os.Getenv("SOPHIA_TEST_REGISTERED") == "1" {
		scope = 3 // separate protected registration in the private launcher test
	}
	h.Write([]byte{scope, principal})
	h.Write(le(42)) // principal id
	h.Write(key)
	h.Write(le(expires))
	h.Write([]byte{profile})
	h.Write([]byte{0}) // consent: ask every time
	h.Write(le(r.leaseMs))
	h.Write(le(inspection))
	h.Write([]byte{2}) // channel: ssh
	h.Write(hostHash)
	h.Write([]byte{byte(len(sessionID))})
	h.Write(sessionID)
	h.Write(catalog(catalogGeneration, actions))
	if desktop && r.purpose == 2 {
		digest := sha256.Sum256(append([]byte("sophia-operator-remote-v1\x00"), h.Sum(nil)...))
		return digest[:], nil
	}
	return h.Sum(nil), nil
}

// sign asks OpenSSH for the SSHSIG. ssh-keygen needs a passwd entry for the
// current uid, so the agent sandbox must bind one.
func sign(keyFile, namespace string, message []byte) ([]byte, error) {
	command := exec.Command("/usr/bin/ssh-keygen", "-q", "-Y", "sign", "-f", keyFile, "-n", namespace)
	command.Env = []string{"PATH=/usr/bin:/bin", "HOME=" + filepath.Dir(keyFile)}
	command.Dir = filepath.Dir(keyFile)
	command.Stdin = bytes.NewReader(message)
	var stderr bytes.Buffer
	command.Stderr = &stderr
	armor, err := command.Output()
	if err != nil {
		return nil, fmt.Errorf("ssh-keygen: %w: %s", err, bytes.TrimSpace(stderr.Bytes()))
	}
	return armor, nil
}

// Require an explicit refusal before sending the enrollment proof.
func restricted(client ssh.Conn) error {
	kinds, _ := relay.Streams(desktop)
	for _, kind := range []string{"session", "direct-tcpip", kinds[0]} {
		_, _, err := client.OpenChannel(kind, nil)
		var refusal *ssh.OpenChannelError
		if !errors.As(err, &refusal) || refusal.Reason != ssh.Prohibited {
			return fmt.Errorf("expected refusal for %s", kind)
		}
	}
	if ok, _, err := client.SendRequest("tcpip-forward", true, nil); err != nil || ok {
		return errors.New("relay accepted a forward")
	}
	return nil
}

func operate(name string, r round, expires uint64, signer ssh.Signer, raw []byte, host ssh.PublicKey, keyFile string, actions []string) error {
	transport, err := envConn(name)
	if err != nil {
		return err
	}
	defer transport.Close()
	config := &ssh.ClientConfig{
		User:              "operator",
		Auth:              []ssh.AuthMethod{ssh.PublicKeys(signer)},
		HostKeyAlgorithms: []string{ssh.KeyAlgoED25519},
		HostKeyCallback:   ssh.FixedHostKey(host),
		Timeout:           overall,
	}
	client, channels, requests, err := ssh.NewClientConn(transport, "fixture", config)
	if err != nil {
		return fmt.Errorf("operator handshake: %w", err)
	}
	defer client.Close()
	go ssh.DiscardRequests(requests)
	go relay.Reject(channels)
	if r.purpose == 1 {
		if err := restricted(client); err != nil {
			return err
		}
	}
	channel, channelRequests, err := client.OpenChannel(relay.Admission, nil)
	if err != nil {
		return err
	}
	go ssh.DiscardRequests(channelRequests)
	challenge := make([]byte, relay.Preamble)
	if _, err := io.ReadFull(channel, challenge); err != nil {
		return fmt.Errorf("operator: challenge: %w", err)
	}
	hostHash := sha256.Sum256(host.Marshal())
	digest, err := binding(r, challenge, expires, raw, hostHash[:], client.SessionID(), actions)
	if err != nil {
		return err
	}
	armor, err := sign(keyFile, r.namespace, append(digest, challenge[56:88]...))
	if err != nil {
		return err
	}
	if len(armor) > relay.MaxArmor {
		return fmt.Errorf("operator: armor is %d bytes", len(armor))
	}
	var length [4]byte
	binary.LittleEndian.PutUint32(length[:], uint32(len(armor)))
	if _, err := channel.Write(append(length[:], armor...)); err != nil {
		return err
	}
	if r.purpose == 1 {
		io.Copy(io.Discard, channel) // the relay closes after settlement
		return nil
	}
	if desktop {
		var prompt [33]byte
		if _, err := io.ReadFull(channel, prompt[:]); err != nil || prompt[0] != 'P' || !bytes.Equal(prompt[1:], digest) {
			return errors.New("wrong prompt binding")
		}
		// Only the isolated PAM fixture accepts this public test response.
		response := []byte("fixture")
		reply := binary.LittleEndian.AppendUint16(digest, uint16(len(response)))
		if _, err := channel.Write(append(reply, response...)); err != nil {
			return err
		}
	}
	done := make(chan struct{})
	stop := sync.OnceFunc(func() { close(done) })
	kinds, _ := relay.Streams(desktop)
	for fd, kind := range kinds {
		remote, remoteRequests, err := client.OpenChannel(kind, nil)
		if err != nil {
			return fmt.Errorf("operator: %s: %w", kind, err)
		}
		go ssh.DiscardRequests(remoteRequests)
		local, err := relay.Conn(fd)
		if err != nil {
			return err
		}
		defer local.Close()
		relay.Pump(local, remote, stop)
	}
	<-done
	return nil
}

func operator(args []string) error {
	attempt := uint64(1)
	if args[1] == "admit" {
		attempt = 3
	}
	if args[0] != strconv.FormatUint(attempt, 10) || (desktop && len(args) != 3) || (!desktop && (len(args) < 4 || len(args) > 11)) {
		return errors.New("unexpected attempt or scope")
	}
	expires, err := strconv.ParseUint(args[2], 10, 64)
	if err != nil {
		return err
	}
	signer, private := fixtureKey(42)
	hostSigner, _ := fixtureKey(3) // only its public half is used here
	raw := private.Public().(ed25519.PublicKey)
	temp, err := os.MkdirTemp("", "t364-ssh-desktop-")
	if err != nil {
		return err
	}
	defer os.RemoveAll(temp)
	block, err := ssh.MarshalPrivateKey(private, "")
	if err != nil {
		return err
	}
	keyFile := filepath.Join(temp, "operator")
	if err := os.WriteFile(keyFile, pem.EncodeToMemory(block), 0o600); err != nil {
		return err
	}
	lease := uint64(10000)
	if desktop && os.Getenv("EXPIRE_DRAG") == "1" {
		lease = 1500
	}
	for _, purpose := range strings.Split(args[1], ",") {
		r := round{2, "sophia-operator-admit-v1", attempt, lease}
		name := "ADMIT_TRANSPORT"
		if purpose == "enroll" {
			r, name = round{1, "sophia-operator-enroll-v1", attempt, 0}, "ENROLL_TRANSPORT"
		}
		if err := operate(name, r, expires, signer, raw, hostSigner.PublicKey(), keyFile, args[3:]); err != nil {
			return fmt.Errorf("%s: %w", purpose, err)
		}
		attempt++
	}
	return nil
}
