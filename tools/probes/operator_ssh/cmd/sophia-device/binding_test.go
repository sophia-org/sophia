package main

import (
	"testing"
	"time"

	"sophia.local/operator-ssh/internal/relay"
)

func TestSignedScope(t *testing.T) {
	var p [relay.RegisteredPreamble]byte
	copy(p[:], "SOPHRC02A")
	for _, i := range []int{9, 41, 49, 57, 65, 73} {
		p[i] = 5
	}
	key, id := make([]byte, 32), make([]byte, 64)
	key[0], id[0] = 2, 3
	s := selection{device: 71, host: [32]byte{9}, expires: uint64(time.Now().Unix()) + 60, lease: 20000}
	h, err := s.binding(decode(p), key, id)
	if err != nil {
		t.Fatal(err)
	}
	for _, i := range []int{0, 8, 9, 41, 49, 57, 65, 73} {
		wrong := p
		wrong[i] = 0
		if _, err := s.binding(decode(wrong), key, id); err == nil {
			t.Errorf("accepted zero field at %d", i)
		}
	}
	for _, i := range []int{9, 41, 49, 57, 65} {
		fresh := p
		fresh[i]++
		if other, err := s.binding(decode(fresh), key, id); err != nil || other == h {
			t.Errorf("omitted field at %d", i)
		}
	}
	id[1]++
	if d, err := s.binding(decode(p), key, id); err != nil || d == h {
		t.Error("unbound connection")
	}
	p[8], p[57], p[65] = 'E', 1, 0
	if _, err = s.binding(decode(p), key, id); err == nil {
		t.Error("admission accepted enrollment")
	}
	s.enroll, s.lease = true, 0
	if _, err = s.binding(decode(p), key, id); err != nil {
		t.Fatal(err)
	}
}
