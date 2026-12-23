// The device chooses the host, key, policy and operation independently.
// Only the changing Session facts come from the login.
package main

import (
	"crypto/ed25519"
	"crypto/sha256"
	"encoding/binary"
	"fmt"
	"time"

	"sophia.local/operator-ssh/internal/relay"
)

type selection struct {
	enroll                 bool
	device, expires, lease uint64
	host                   [32]byte
}

type challenge struct {
	version                          [8]byte
	mode                             byte
	seat                             [32]byte
	session, catalog, attempt, epoch uint64
	nonce                            [32]byte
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

// Match Statement::binding for the first registered device. No command,
// inspection, standing consent or app launch can be selected by the peer.
func (s selection) binding(c challenge, key ed25519.PublicKey, id []byte) ([32]byte, error) {
	var empty [32]byte
	if string(c.version[:]) != "SOPHRC02" || c.seat == empty || c.nonce == empty ||
		c.session == 0 || c.catalog == 0 || s.device == 0 || s.host == empty ||
		s.expires <= uint64(time.Now().Unix()) || len(key) != 32 ||
		(len(id) != 32 && len(id) != 48 && len(id) != 64) {
		return empty, refused
	}
	purpose := byte(2)
	if s.enroll {
		if c.mode != 'E' || c.attempt != 1 || c.epoch != 0 || s.lease != 0 {
			return empty, refused
		}
		purpose = 1
	} else if c.mode != 'A' || c.attempt <= 1 || c.epoch == 0 || s.lease == 0 || s.lease > 300000 {
		return empty, refused
	}
	h := sha256.New()
	number := func(v uint64) { h.Write(binary.LittleEndian.AppendUint64(nil, v)) }
	h.Write([]byte("sophia-operator-desktop-v1\x00\x03"))
	h.Write([]byte{purpose})
	h.Write(c.seat[:])
	number(c.session)
	number(c.attempt)
	number(1)
	number(c.epoch)
	h.Write([]byte{3, 1}) // RemoteOnly, HumanDevice
	number(s.device)
	h.Write(key)
	number(s.expires)
	h.Write([]byte{3, 0}) // Operator, ask each time
	number(s.lease)
	number(0)
	h.Write([]byte{2}) // SSH
	h.Write(s.host[:])
	h.Write([]byte{byte(len(id))})
	h.Write(id)
	fmt.Fprintf(h, "v1 catalog %d 0\n", c.catalog)
	if s.enroll {
		return [32]byte(h.Sum(nil)), nil
	}
	return sha256.Sum256(append([]byte("sophia-operator-remote-v1\x00"), h.Sum(nil)...)), nil
}
