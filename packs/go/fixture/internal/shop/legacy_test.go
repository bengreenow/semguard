package shop

import (
	"testing"
	"time"
)

func TestFirst(t *testing.T) {
	time.Sleep(10 * time.Millisecond)
	if First([]int{1}) != 1 {
		panic("first")
	}
}
