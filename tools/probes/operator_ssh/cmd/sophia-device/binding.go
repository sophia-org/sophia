// The device chooses the host, key, policy and operation independently.
// Only the changing Session facts come from the login.
package main

import (
	"bytes"
	"crypto/ed25519"
	"crypto/sha256"
	"encoding/binary"
	"encoding/hex"
	"fmt"
	"strconv"
	"time"

	"sophia.local/operator-ssh/internal/relay"
)

type selection struct {
	enroll                 bool
	device, expires, lease uint64
	host                   [32]byte
	agent                  *agent // nil unless this admission is delegated
}

// The one enrolled local agent this device lets Session admit. Its credential
// and frames-only scope are fixed. Only its launch generation is a live fact.
type agent struct {
	id, app, namespace, audience uint64
	key                          [32]byte
}

// AGENT AGENT_KEY APP NAMESPACE AUDIENCE
func parseAgent(args []string) (*agent, error) {
	var a agent
	if len(args) != 5 || len(args[1]) != 64 {
		return nil, refused
	}
	if _, err := hex.Decode(a.key[:], []byte(args[1])); err != nil || a.key == [32]byte{} {
		return nil, refused
	}
	for i, field := range map[int]*uint64{0: &a.id, 2: &a.app, 3: &a.namespace, 4: &a.audience} {
		var err error
		if *field, err = strconv.ParseUint(args[i], 10, 64); err != nil || *field == 0 {
			return nil, refused
		}
	}
	return &a, nil
}

type challenge struct {
	version                          [8]byte
	mode                             byte
	seat                             [32]byte
	session, catalog, attempt, epoch uint64
	nonce                            [32]byte
	launch                           uint64 // delegated only, sent last
}

func decode(p [relay.RegisteredPreamble]byte) challenge {
	var c challenge
	copy(c.version[:], p[:8])
	c.mode = p[8]
	copy(c.seat[:], p[9:41])
	le := binary.LittleEndian.Uint64
	c.session, c.catalog, c.attempt, c.epoch = le(p[41:]), le(p[49:]), le(p[57:]), le(p[65:])
	copy(c.nonce[:], p[73:])
	return c
}

type principal struct {
	access, kind   byte
	id, credential uint64
	key, channel   []byte
}

func numbers(values ...uint64) (out []byte) {
	for _, v := range values {
		out = binary.LittleEndian.AppendUint64(out, v)
	}
	return
}

// Match Statement::binding. No command, inspection, standing consent or app
// launch can be selected by the peer.
func (s selection) statement(c challenge, purpose byte, p principal) []byte {
	h := sha256.New()
	h.Write(append([]byte("sophia-operator-desktop-v1\x00"), p.access, purpose))
	h.Write(c.seat[:])
	h.Write(numbers(c.session, c.attempt, p.credential, c.epoch))
	h.Write([]byte{3, p.kind}) // RemoteOnly
	h.Write(numbers(p.id))
	h.Write(p.key)
	h.Write(numbers(s.expires))
	h.Write([]byte{3, 0}) // Operator, ask each time
	h.Write(numbers(s.lease, 0))
	h.Write(p.channel)
	fmt.Fprintf(h, "v1 catalog %d 0\n", c.catalog)
	return h.Sum(nil)
}

func (s selection) binding(c challenge, key ed25519.PublicKey, id []byte) ([32]byte, error) {
	var empty [32]byte
	version := "SOPHRC02"
	if s.agent != nil {
		version = "SOPHRC03"
	}
	if string(c.version[:]) != version || c.seat == empty || c.nonce == empty ||
		c.session == 0 || c.catalog == 0 || s.device == 0 || s.host == empty ||
		s.expires <= uint64(time.Now().Unix()) || len(key) != 32 ||
		(len(id) != 32 && len(id) != 48 && len(id) != 64) {
		return empty, refused
	}
	purpose := byte(2)
	if s.enroll {
		if c.mode != 'E' || c.attempt != 1 || c.epoch != 0 || s.lease != 0 || s.agent != nil {
			return empty, refused
		}
		purpose = 1
	} else if c.mode != 'A' || c.attempt <= 1 || c.epoch == 0 || s.lease == 0 || s.lease > 300000 {
		return empty, refused
	}
	ssh := append([]byte{2}, s.host[:]...)
	ssh = append(append(ssh, byte(len(id))), id...)
	// Input and frames, HumanDevice, the first credential
	human := s.statement(c, purpose, principal{3, 1, s.device, 1, key, ssh})
	if s.enroll {
		return [32]byte(human), nil
	}
	a := s.agent
	if a == nil {
		return sha256.Sum256(append([]byte("sophia-operator-remote-v1\x00"), human...)), nil
	}
	// The first two attempts enrolled the human and the agent.
	if c.attempt <= 2 || c.launch == 0 || a.id == 0 || a.app == 0 || a.namespace == 0 ||
		a.audience == 0 || a.key == empty || bytes.Equal(a.key[:], key) {
		return empty, refused
	}
	launch := append([]byte{1}, numbers(a.app, a.namespace, c.launch, a.audience)...)
	// Frames only, ConfinedAgent, the second credential
	dependent := s.statement(c, purpose, principal{2, 2, a.id, 2, a.key[:], launch})
	pair := append([]byte("sophia-operator-enable-v1\x00"), human...)
	return sha256.Sum256(append(pair, dependent...)), nil
}
