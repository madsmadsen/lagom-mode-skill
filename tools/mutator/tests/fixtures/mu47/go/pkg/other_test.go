package pkg

import "testing"

func TestEq(t *testing.T) {
	if !Eq(1, 1) {
		t.Fatal("eq")
	}
	if Eq(1, 2) {
		t.Fatal("eq unequal")
	}
}
