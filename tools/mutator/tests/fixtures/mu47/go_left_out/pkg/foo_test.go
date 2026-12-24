package pkg

import "testing"

type ltSuite struct{}

func (s *ltSuite) TestLt(t *testing.T) {
	if !Lt(1, 2) {
		t.Fatal("lt")
	}
}
