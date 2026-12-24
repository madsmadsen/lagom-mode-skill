package pkg

import "testing"

func TestLt(t *testing.T) {
	if !Lt(1, 2) {
		t.Fatal("lt")
	}
	if Lt(1, 1) {
		t.Fatal("lt equal")
	}
}
