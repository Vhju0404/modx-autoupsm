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

func TestSwarmDaemonIgnoresStaleStoppedGeneration(t *testing.T) {
	exitCalls := 0
	var lastReason string
	d := NewSwarmDaemon(func(accountID, reason string) {
		exitCalls++
		lastReason = reason
	})
	d.mu.Lock()
	d.running = true
	d.active["acc_race"] = 2
	d.mu.Unlock()

	// Stale stopped event from gen #1 must NOT delete gen #2 or invoke callback
	d.handleStoppedEvent("acc_race", 1, "StoppedByControl")
	if !d.IsAccountActive("acc_race") {
		t.Fatalf("stale stopped event (seq=1) cleared active gen #2")
	}
	if exitCalls != 0 {
		t.Fatalf("expected 0 exit callbacks on stale seq, got %d", exitCalls)
	}

	// Stale StopAccountWithSeq(seq=1) must also leave gen #2 untouched
	d.StopAccountWithSeq("acc_race", 1)
	if !d.IsAccountActive("acc_race") {
		t.Fatalf("stale StopAccountWithSeq(1) cleared active gen #2")
	}

	// Matching stopped event (seq=2) must remove active entry and invoke callback once
	d.handleStoppedEvent("acc_race", 2, "FatalAuth(bad)")
	if d.IsAccountActive("acc_race") {
		t.Fatalf("matching stopped event (seq=2) failed to clear active entry")
	}
	if exitCalls != 1 || lastReason != "FatalAuth(bad)" {
		t.Fatalf("expected 1 exit callback with FatalAuth(bad), got calls=%d reason=%q", exitCalls, lastReason)
	}
}
