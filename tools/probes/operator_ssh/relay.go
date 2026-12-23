// Public test identities used only by the disconnected trial.
package main

import (
	"crypto/ed25519"
	"fmt"
	"io"
	"os"
	"strings"

	"sophia.local/operator-ssh/internal/relay"
)

func runRelay(purposes string) error {
	control, err := envConn("CONTROL")
	if err != nil {
		return err
	}
	defer control.Close()
	host, _ := fixtureKey(3)
	_, device := fixtureKey(42)
	for _, purpose := range strings.Split(purposes, ",") {
		if err := relay.Serve(control, host, device.Public().(ed25519.PublicKey), purpose == "admit", desktop, false, false); err != nil {
			return fmt.Errorf("%s: %w", purpose, err)
		}
	}
	if os.Getenv("HOLD_AFTER_LOSS") == "1" {
		// Stay alive until Session has checked both retained copies.
		if _, err := os.Stdout.Write([]byte("X")); err != nil {
			return err
		}
		var b [1]byte
		if _, err := io.ReadFull(os.Stdin, b[:]); err != nil || b[0] != 'X' {
			return fmt.Errorf("missing disconnect settlement")
		}
	}
	return nil
}
