package manager

import (
	"testing"

	"hteam/modx-autoskh/internal/model"
	"hteam/modx-autoskh/internal/store"
)

func TestDashboardSummaryCountsPersistedMoc2DoneAccounts(t *testing.T) {
	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatalf("store.New: %v", err)
	}
	accs := []model.Account{
		{
			ID:           "acc_m2_legacy",
			Username:     "u_m2_legacy",
			ServerID:     "sv6",
			ProfileID:    "prof_moc2_clan",
			Done:         true,
			DoneReason:   "Đạt mốc moc_2_clan — SM=305064 | NV#12.0: Vào 1 bang hội",
			ReachedPower: 275064,
			ReachedTask:  11, // persisted from prior telemetry frame before fix
		},
		{
			ID:           "acc_m2_fresh",
			Username:     "u_m2_fresh",
			ServerID:     "sv6",
			ProfileID:    "prof_moc2_clan",
			Done:         true,
			DoneReason:   "Đạt mốc moc_2_clan — SM=310000 | NV#12.0: Vào 1 bang hội",
			ReachedPower: 310000,
			ReachedTask:  12,
		},
		{
			ID:           "acc_m1",
			Username:     "u_m1",
			ServerID:     "sv6",
			ProfileID:    "prof_moc1_karin",
			Done:         true,
			DoneReason:   "Đạt mốc moc_1_karin — SM=205000 | NV#10.0",
			ReachedPower: 205000,
			ReachedTask:  10,
		},
	}
	if err := st.SaveAccounts(accs); err != nil {
		t.Fatalf("SaveAccounts: %v", err)
	}
	mgr := New(st, nil)
	_, sum, _ := mgr.GetSnapshotParts()
	if sum.Moc2Count != 2 {
		t.Fatalf("expected Moc2Count=2, got %d (Moc1Count=%d, Done=%d)", sum.Moc2Count, sum.Moc1Count, sum.DoneAccounts)
	}
	if sum.Moc1Count != 1 {
		t.Fatalf("expected Moc1Count=1, got %d", sum.Moc1Count)
	}
	if isStuckLoginCandidate("LOGIN", "Server maintenance in progress") || isStuckLoginCandidate("LOGIN", "Server perbaikan tunggu 30 detik") {
		t.Fatalf("EN/ID maintenance/wait status must not be treated as stuck login")
	}
	if clanCoopQuestMapForMember(groupFarmMember{TaskID: 15, TaskIndex: 0, TaskTitle: "Kill 20 Fat devil"}) != 38 ||
		clanCoopQuestMapForMember(groupFarmMember{TaskID: 15, TaskIndex: 0, TaskTitle: "Habisi 20 Iblis Gendut"}) != 38 {
		t.Fatalf("EN/ID Fat devil / Iblis Gendut must map to 38")
	}
}
