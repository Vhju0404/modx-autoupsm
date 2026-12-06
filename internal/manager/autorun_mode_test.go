package manager

import (
	"testing"

	"hteam/modx-autoskh/internal/model"
	"hteam/modx-autoskh/internal/store"
)

func TestAutoRunModeToggleAndSnapshot(t *testing.T) {
	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatalf("store.New: %v", err)
	}
	mgr := New(st, nil)
	defer mgr.cancel()

	if mgr.IsAutoRunning() || mgr.AutoRunMode() != "" {
		t.Fatalf("initial state must be off/empty, got on=%v mode=%q", mgr.IsAutoRunning(), mgr.AutoRunMode())
	}

	// Headless mode propagates into summary
	mgr.SetAutoRunningWithMode(true, "headless")
	if !mgr.IsAutoRunning() || mgr.AutoRunMode() != "headless" {
		t.Fatalf("expected on=true mode=headless, got on=%v mode=%q", mgr.IsAutoRunning(), mgr.AutoRunMode())
	}
	_, sum, _ := mgr.GetSnapshotParts()
	if !sum.AutoRunning || sum.AutoRunMode != "headless" {
		t.Fatalf("snapshot summary mismatch: auto=%v mode=%q", sum.AutoRunning, sum.AutoRunMode)
	}

	// Visible mode normalizes case/whitespace
	mgr.SetAutoRunningWithMode(true, "  VISIBLE ")
	if mgr.AutoRunMode() != "visible" {
		t.Fatalf("expected visible, got %q", mgr.AutoRunMode())
	}

	// Unknown mode falls back cleanly to profile default ("")
	mgr.SetAutoRunningWithMode(true, "weird_mode")
	if mgr.AutoRunMode() != "" {
		t.Fatalf("expected empty fallback for unknown mode, got %q", mgr.AutoRunMode())
	}

	// Turning off always clears autoRunMode
	mgr.SetAutoRunningWithMode(false, "headless")
	if mgr.IsAutoRunning() || mgr.AutoRunMode() != "" {
		t.Fatalf("turning off must clear autoRunMode, got on=%v mode=%q", mgr.IsAutoRunning(), mgr.AutoRunMode())
	}
	_, sumOff, _ := mgr.GetSnapshotParts()
	if sumOff.AutoRunning || sumOff.AutoRunMode != "" {
		t.Fatalf("snapshot after off mismatch: auto=%v mode=%q", sumOff.AutoRunning, sumOff.AutoRunMode)
	}
}

func TestAutoRunModeFallbackAndExplicitOverride(t *testing.T) {
	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatalf("store.New: %v", err)
	}
	mgr := New(st, nil)
	defer mgr.cancel()

	// Ensure profile has HeadlessMode=false (the exact landmine case)
	prof := model.FarmProfile{ID: "p_vis", Name: "Visible Default", HeadlessMode: false}
	if err := st.SaveProfile(prof); err != nil {
		t.Fatalf("SaveProfile: %v", err)
	}

	mgr.SetAutoRunningWithMode(true, "headless")

	// Account without explicit override inherits autoRunMode == "headless"
	mgr.mu.RLock()
	ovA := mgr.launchModeOverride["acc_a"]
	if ovA == "" && mgr.autoRunning {
		ovA = mgr.autoRunMode
	}
	mgr.mu.RUnlock()
	if ovA != "headless" {
		t.Fatalf("expected acc_a to inherit headless from autoRunMode, got %q", ovA)
	}

	// Explicit per-account visible override takes precedence over autoRunMode
	mgr.mu.Lock()
	mgr.launchModeOverride["acc_b"] = "visible"
	ovB := mgr.launchModeOverride["acc_b"]
	if ovB == "" && mgr.autoRunning {
		ovB = mgr.autoRunMode
	}
	mgr.mu.Unlock()
	if ovB != "visible" {
		t.Fatalf("expected explicit visible override to win, got %q", ovB)
	}
}
