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

func TestAnswerChecksPromptBeforeContactingVerifier(t *testing.T) {
	binding := [32]byte{1}
	prompt := append([]byte{'P'}, binding[:]...)
	reply := append(binding[:], 1, 0, 7)
	for _, test := range []struct {
		name                string
		challenge, response []byte
		asked, sent         bool
	}{
		{"match", prompt, reply, true, true},
		{"wrong proof", make([]byte, 33), reply, false, false},
		{"other prompt", append([]byte{'P'}, make([]byte, 32)...), reply, false, false},
		{"wrong answer", prompt, append(make([]byte, 32), 1, 0, 7), true, false},
	} {
		t.Run(test.name, func(t *testing.T) {
			var sent, asked bytes.Buffer
			err := Answer(exchange{bytes.NewReader(test.challenge), &sent}, exchange{bytes.NewReader(test.response), &asked}, binding)
			if (err == nil) != test.sent || (asked.Len() > 0) != test.asked || (sent.Len() > 0) != test.sent {
				t.Fatal("misrouted request or reply")
			}
		})
	}
}
