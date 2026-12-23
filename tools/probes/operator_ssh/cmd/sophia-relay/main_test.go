package main

import "testing"

func TestHeaders(t *testing.T) {
	for _, h := range []string{"SOPHRP01E", "SOPHRP01A", "SOPHRP02E", "SOPHRP02A", "SOPHRP03A"} {
		if !known(h) {
			t.Error("refused", h)
		}
	}
	for _, h := range []string{"SOPHRP03E", "SOPHRP04A", "SOPHRP02X", "SOPHRP02", ""} {
		if known(h) {
			t.Error("accepted", h)
		}
	}
}
