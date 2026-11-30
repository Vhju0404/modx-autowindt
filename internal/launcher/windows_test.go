//go:build windows

package launcher

import (
	"os"
	"testing"
)

func TestCurrentProcessAliveAndMemory(t *testing.T) {
	pid := os.Getpid()
	if !IsProcessAlive(pid) {
		t.Fatalf("expected current process %d to be alive", pid)
	}
	mb := GetProcessMemoryMB(pid)
	if mb <= 0 {
		t.Fatalf("expected positive working set MB, got %d", mb)
	}
	TrimProcessWorkingSet(pid)
}
