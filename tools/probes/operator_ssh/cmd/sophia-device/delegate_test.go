package main

import (
	"bytes"
	"crypto/ed25519"
	"crypto/sha256"
	"encoding/binary"
	"encoding/hex"
	"encoding/pem"
	"io"
	"net"
	"os"
	"path/filepath"
	"syscall"
	"testing"
	"time"

	"golang.org/x/crypto/ssh"
	"sophia.local/operator-ssh/internal/relay"
)

func fill(b byte) (out [32]byte) {
	copy(out[:], bytes.Repeat([]byte{b}, 32))
	return
}

func delegated() (selection, challenge) {
	s := selection{device: 71, expires: 4102444800, lease: 20000, host: fill(0x33),
		agent: &agent{id: 19, app: 77, namespace: 2, audience: 9, key: fill(0x32)}}
	c := challenge{mode: 'A', seat: fill(0x11), session: 3, catalog: 5, attempt: 4, epoch: 6, nonce: fill(0x22), launch: 7}
	copy(c.version[:], "SOPHRC03")
	return s, c
}

// Public fixed bytes. Rust must derive the same digest from its Statements.
func TestDelegatedVector(t *testing.T) {
	s, c := delegated()
	key, id := fill(0x31), fill(0x44)
	got, err := s.binding(c, key[:], id[:])
	if want := "af75d85dc7869736ec5e884c254ca878b930c6e708ad52a01007ad2e02f8291e"; err != nil || hex.EncodeToString(got[:]) != want {
		t.Fatalf("%x %v", got, err)
	}
}

func TestDelegatedScope(t *testing.T) {
	key, id := fill(0x31), fill(0x44)
	s, c := delegated()
	base, err := s.binding(c, key[:], id[:])
	if err != nil {
		t.Fatal(err)
	}
	for name, change := range map[string]func(*selection, *challenge){
		"device":    func(s *selection, _ *challenge) { s.device++ },
		"host":      func(s *selection, _ *challenge) { s.host[0]++ },
		"expiry":    func(s *selection, _ *challenge) { s.expires++ },
		"lease":     func(s *selection, _ *challenge) { s.lease++ },
		"agent":     func(s *selection, _ *challenge) { s.agent.id++ },
		"agent key": func(s *selection, _ *challenge) { s.agent.key[0]++ },
		"app":       func(s *selection, _ *challenge) { s.agent.app++ },
		"namespace": func(s *selection, _ *challenge) { s.agent.namespace++ },
		"audience":  func(s *selection, _ *challenge) { s.agent.audience++ },
		"seat":      func(_ *selection, c *challenge) { c.seat[0]++ },
		"session":   func(_ *selection, c *challenge) { c.session++ },
		"catalog":   func(_ *selection, c *challenge) { c.catalog++ },
		"attempt":   func(_ *selection, c *challenge) { c.attempt++ },
		"epoch":     func(_ *selection, c *challenge) { c.epoch++ },
		"launch":    func(_ *selection, c *challenge) { c.launch++ },
	} {
		s, c := delegated()
		change(&s, &c)
		if d, err := s.binding(c, key[:], id[:]); err != nil || d == base {
			t.Error("unbound", name, err)
		}
	}
	for name, change := range map[string]func(*selection, *challenge){
		"human challenge": func(_ *selection, c *challenge) { copy(c.version[:], "SOPHRC02") },
		"human device":    func(s *selection, _ *challenge) { s.agent = nil },
		"enrollment":      func(_ *selection, c *challenge) { c.mode = 'E' },
		"enroll intent":   func(s *selection, c *challenge) { s.enroll, s.lease, c.mode, c.attempt, c.epoch = true, 0, 'E', 1, 0 },
		"early attempt":   func(_ *selection, c *challenge) { c.attempt = 2 },
		"no launch":       func(_ *selection, c *challenge) { c.launch = 0 },
		"no agent":        func(s *selection, _ *challenge) { s.agent.id = 0 },
		"no app":          func(s *selection, _ *challenge) { s.agent.app = 0 },
		"no namespace":    func(s *selection, _ *challenge) { s.agent.namespace = 0 },
		"no audience":     func(s *selection, _ *challenge) { s.agent.audience = 0 },
		"no agent key":    func(s *selection, _ *challenge) { s.agent.key = [32]byte{} },
		"shared key":      func(s *selection, _ *challenge) { s.agent.key = key },
	} {
		s, c := delegated()
		change(&s, &c)
		if _, err := s.binding(c, key[:], id[:]); err == nil {
			t.Error("accepted", name)
		}
	}
}

func TestAgentArguments(t *testing.T) {
	key := hex.EncodeToString(bytes.Repeat([]byte{0x32}, 32))
	good := []string{"19", key, "77", "2", "9"}
	if a, err := parseAgent(good); err != nil || *a != (agent{19, 77, 2, 9, fill(0x32)}) {
		t.Fatal("refused a valid agent", err)
	}
	for i := range good {
		for _, bad := range []string{"", "0", "-1", "+1", "0x1", "18446744073709551616", key[2:], hex.EncodeToString(make([]byte, 32))} {
			args := append([]string{}, good...)
			args[i] = bad
			if _, err := parseAgent(args); err == nil {
				t.Errorf("accepted %q at %d", bad, i)
			}
		}
	}
	if _, err := parseAgent(good[:4]); err == nil {
		t.Error("accepted a missing field")
	}
}

func pair(t *testing.T) (*net.UnixConn, *net.UnixConn) {
	t.Helper()
	fds, err := syscall.Socketpair(syscall.AF_UNIX, syscall.SOCK_STREAM|syscall.SOCK_CLOEXEC, 0)
	if err != nil {
		t.Fatal(err)
	}
	var ends [2]*net.UnixConn
	for i, fd := range fds {
		if ends[i], err = relay.Conn(fd); err != nil {
			t.Fatal(err)
		}
		t.Cleanup(func() { ends[i].Close() })
		ends[i].SetDeadline(time.Now().Add(10 * time.Second))
	}
	return ends[0], ends[1]
}

// The device opens no desktop channel, stays until the connection ends and
// withdraws its prompt at once if that happens before an answer.
func TestDelegatedDevice(t *testing.T) {
	for _, mode := range []string{"answered", "lost prompt", "human challenge"} {
		t.Run(mode, func(t *testing.T) {
			_, private, err := ed25519.GenerateKey(nil)
			if err != nil {
				t.Fatal(err)
			}
			block, err := ssh.MarshalPrivateKey(private, "")
			if err != nil {
				t.Fatal(err)
			}
			path := filepath.Join(t.TempDir(), "identity")
			if err := os.WriteFile(path, pem.EncodeToMemory(block), 0600); err != nil {
				t.Fatal(err)
			}
			file, key, err := identity(path)
			if err != nil {
				t.Fatal(err)
			}
			defer file.Close()
			_, hostKey, err := ed25519.GenerateKey(nil)
			if err != nil {
				t.Fatal(err)
			}
			host, err := ssh.NewSignerFromKey(hostKey)
			if err != nil {
				t.Fatal(err)
			}
			s, c := delegated()
			s.host = sha256.Sum256(host.PublicKey().Marshal())
			deviceEnd, relayEnd := pair(t)
			prompt, verifier := pair(t)
			result := make(chan error, 1)
			go func() { result <- s.operate(file, key, deviceEnd, prompt) }()

			config := &ssh.ServerConfig{PublicKeyCallback: func(ssh.ConnMetadata, ssh.PublicKey) (*ssh.Permissions, error) { return nil, nil }}
			config.AddHostKey(host)
			server, channels, requests, err := ssh.NewServerConn(relayEnd, config)
			if err != nil {
				t.Fatal(err)
			}
			defer server.Close()
			go ssh.DiscardRequests(requests)
			incoming := <-channels
			if incoming == nil || incoming.ChannelType() != relay.Admission {
				t.Fatal("missing admission")
			}
			ch, req, err := incoming.Accept()
			if err != nil {
				t.Fatal(err)
			}
			go ssh.DiscardRequests(req)
			packet := append([]byte("SOPHRC03A"), c.seat[:]...)
			packet = append(append(packet, numbers(c.session, c.catalog, c.attempt, c.epoch)...), c.nonce[:]...)
			packet = append(packet, numbers(c.launch)...)
			if len(packet) != 113 || relay.DelegatedPreamble != 113 {
				t.Fatal("unexpected challenge size")
			}
			if mode == "human challenge" {
				copy(packet, "SOPHRC02A")
				packet = packet[:relay.RegisteredPreamble]
			}
			if _, err := ch.Write(packet); err != nil {
				t.Fatal(err)
			}
			ended := func() {
				t.Helper()
				select {
				case err := <-result:
					if err == nil {
						t.Fatal("reported success")
					}
				case <-time.After(5 * time.Second):
					t.Fatal("device outlived the operation")
				}
			}
			if mode == "human challenge" {
				ended()
				return
			}
			var size uint32
			if err := binary.Read(ch, binary.LittleEndian, &size); err != nil || size == 0 || size > relay.MaxArmor {
				t.Fatal("missing proof", err)
			}
			if _, err := io.CopyN(io.Discard, ch, int64(size)); err != nil {
				t.Fatal(err)
			}
			digest, err := s.binding(c, private.Public().(ed25519.PublicKey), server.SessionID())
			if err != nil {
				t.Fatal(err)
			}
			request := append([]byte{'P'}, digest[:]...)
			if _, err := ch.Write(request); err != nil {
				t.Fatal(err)
			}
			got := make([]byte, 33)
			if _, err := io.ReadFull(verifier, got); err != nil || !bytes.Equal(got, request) {
				t.Fatal("wrong prompt", err)
			}
			if mode == "answered" {
				reply := append(digest[:], 1, 0, 7)
				if _, err := verifier.Write(reply); err != nil {
					t.Fatal(err)
				}
				got := make([]byte, len(reply))
				if _, err := io.ReadFull(ch, got); err != nil || !bytes.Equal(got, reply) {
					t.Fatal("wrong response", err)
				}
				select {
				case <-channels:
					t.Fatal("device opened a desktop channel")
				case err := <-result:
					t.Fatal("device left early", err)
				case <-time.After(200 * time.Millisecond):
				}
			}
			server.Close()
			if n, err := verifier.Read(got); n != 0 || err != io.EOF {
				t.Fatal("prompt survived", n, err)
			}
			ended()
		})
	}
}
