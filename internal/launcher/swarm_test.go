//go:build windows

package launcher

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func TestResolveSwarmExe(t *testing.T) {
	exe, res := ResolveSwarmExe(`C:\app\game\NroClient250.exe`)
	if filepath.Base(exe) != "nro-swarm.exe" {
		t.Fatalf("expected nro-swarm.exe, got %s", exe)
	}
	if !strings.HasSuffix(filepath.ToSlash(res), "/assets/files/res") {
		t.Fatalf("unexpected res dir: %s", res)
	}
}

func TestSwarmDaemonInactiveStateSafe(t *testing.T) {
	d := NewSwarmDaemon(nil)
	if d.PID() != 0 {
		t.Fatalf("expected 0 pid initially")
	}
	if d.ActiveCount() != 0 {
		t.Fatalf("expected 0 active initially")
	}
	if d.IsAccountActive("acc_1") {
		t.Fatalf("expected false active initially")
	}
	// Stopping / shutting down an unstarted daemon must be a safe no-op.
	d.StopAccount("acc_1")
	d.Shutdown()
}

func TestGetProcessMemoryKBReadsLiveCounters(t *testing.T) {
	privKB, wsKB := GetProcessMemoryKB(os.Getpid())
	if privKB <= 0 || wsKB <= 0 {
		t.Fatalf("expected positive live KB counters for current PID, got privKB=%d wsKB=%d", privKB, wsKB)
	}
	t.Logf("current PID live memory: priv=%dKB ws=%dKB", privKB, wsKB)
}
