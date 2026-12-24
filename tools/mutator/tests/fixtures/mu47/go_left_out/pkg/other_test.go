package pkg

import "testing"

func TestEq(t *testing.T) {
	if Eq(1, 2) {
		t.Fatal("not equal")
	}
}
