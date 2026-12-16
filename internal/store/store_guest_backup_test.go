package store

import (
	"os"
	"path/filepath"
	"testing"

	"hteam/modx-autoskh/internal/model"
)

func TestRecoverBackupRegisteredUsersDefaultsAndIdempotency(t *testing.T) {
	baseDir := t.TempDir()
	st, err := New(filepath.Join(baseDir, "data"))
	if err != nil {
		t.Fatal(err)
	}
	backupDir := filepath.Join(baseDir, "reg_backup")
	if err := os.MkdirAll(backupDir, 0o755); err != nil {
		t.Fatal(err)
	}
	backupFile := filepath.Join(backupDir, "registered_users.txt")
	if err := os.WriteFile(backupFile, []byte("User99887766||sv7\nAUTO_REG_SKIP||sv7\n"), 0o600); err != nil {
		t.Fatal(err)
	}

	n1, err := st.RecoverBackupRegisteredUsers()
	if err != nil {
		t.Fatalf("RecoverBackupRegisteredUsers #1: %v", err)
	}
	if n1 != 1 {
		t.Fatalf("expected 1 recovered account, got %d", n1)
	}

	accs := st.GetAccounts()
	if len(accs) != 1 {
		t.Fatalf("expected 1 account in store, got %d", len(accs))
	}
	a := accs[0]
	if a.Username != "User99887766" || a.ServerID != "sv7" || !a.IsGuestUser {
		t.Fatalf("unexpected identity: %+v", a)
	}
	if a.MapID != -1 || a.ZoneID != -1 || a.ZoneMode != "profile" || a.PreferredGender != -1 || a.AccountRole != "clone" {
		t.Fatalf("recovered account must use safe defaults (-1/profile/clone), got MapID=%d ZoneID=%d ZoneMode=%q Gender=%d Role=%q",
			a.MapID, a.ZoneID, a.ZoneMode, a.PreferredGender, a.AccountRole)
	}

	// Second call must be idempotent (0 duplicates)
	n2, err := st.RecoverBackupRegisteredUsers()
	if err != nil {
		t.Fatalf("RecoverBackupRegisteredUsers #2: %v", err)
	}
	if n2 != 0 {
		t.Fatalf("expected 0 on second recovery, got %d", n2)
	}
}

func TestNormalizeProfileAndStrictFinders(t *testing.T) {
	p := NormalizeProfile(model.FarmProfile{
		ID:        "p_test",
		GameSpeed: 9.5,
		TargetFPS: 2,
	})
	if p.GameSpeed != 4.0 {
		t.Fatalf("expected GameSpeed clamped to 4.0, got %.2f", p.GameSpeed)
	}
	if p.TargetFPS != 12 {
		t.Fatalf("expected TargetFPS raised to 12, got %d", p.TargetFPS)
	}
	if p.PickItemIDs == nil || p.SellItemIDs == nil || p.DropItemIDs == nil {
		t.Fatalf("expected non-nil item slices after NormalizeProfile")
	}

	st, err := New(t.TempDir())
	if err != nil {
		t.Fatal(err)
	}
	if _, ok := st.FindServerByID("nonexistent_sv_999"); ok {
		t.Fatal("FindServerByID must return false for unknown server ID")
	}
	if _, ok := st.FindProfileByID("nonexistent_prof_999"); ok {
		t.Fatal("FindProfileByID must return false for unknown profile ID")
	}
}
