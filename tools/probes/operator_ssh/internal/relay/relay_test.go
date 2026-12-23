package relay

import (
	"bytes"
	"encoding/binary"
	"io"
	"testing"
)

type exchange struct {
	io.Reader
	io.Writer
}

func TestVerification(t *testing.T) {
	binding := bytes.Repeat([]byte{7}, 32)
	prompt := append([]byte{'P'}, binding...)
	for _, c := range []struct {
		name   string
		n      uint16
		answer []byte
		ok     bool
	}{
		{"valid", 1, []byte{1}, true},
		{"limit", 512, bytes.Repeat([]byte{1}, 512), true},
		{"empty", 0, nil, false},
		{"nul", 1, []byte{0}, false},
		{"truncated", 2, []byte{1}, false},
		{"marker", 0, nil, false},
		{"wrong binding", 1, []byte{1}, false},
		{"oversize", 513, bytes.Repeat([]byte{1}, 513), false},
	} {
		t.Run(c.name, func(t *testing.T) {
			reply := binary.LittleEndian.AppendUint16(bytes.Clone(binding), c.n)
			reply = append(reply, c.answer...)
			switch c.name {
			case "marker":
				reply = append(reply[:32], 1)
			case "wrong binding":
				reply[0]++
			}
			var sent, got bytes.Buffer
			err := verify(bytes.NewReader(prompt), &got, exchange{bytes.NewReader(reply), &sent})
			if !bytes.Equal(sent.Bytes(), prompt) || (err == nil) != c.ok ||
				(c.ok && !bytes.Equal(got.Bytes(), reply)) || (!c.ok && got.Len() != 0) {
				t.Fatal("unexpected verification outcome")
			}
		})
	}
}
