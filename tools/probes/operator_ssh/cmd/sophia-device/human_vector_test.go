package main

import (
	"encoding/hex"
	"testing"
)

// Fixed before delegation existed. The human-only bytes must never change.
func TestHumanVectors(t *testing.T) {
	key, id := fill(0x31), fill(0x44)
	for _, enroll := range []bool{true, false} {
		s := selection{enroll: enroll, device: 71, expires: 4102444800, lease: 20000, host: fill(0x33)}
		c := challenge{mode: 'A', seat: fill(0x11), session: 3, catalog: 5, attempt: 4, epoch: 6, nonce: fill(0x22)}
		copy(c.version[:], "SOPHRC02")
		want := "3367b5f38fa82c519f78df0fa8db6f45c843e9d08ab212fcc638ffa70f830658"
		if enroll {
			s.lease, c.mode, c.attempt, c.epoch = 0, 'E', 1, 0
			want = "47436ad3e48462df508a61b42c0444938dd9816c395ae10e57f84deab0b6a188"
		}
		if d, err := s.binding(c, key[:], id[:]); err != nil || hex.EncodeToString(d[:]) != want {
			t.Errorf("enroll=%v %x %v", enroll, d, err)
		}
	}
}
