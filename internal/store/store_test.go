package store

import (
	"os"
	"path/filepath"
	"strings"
	"testing"

	"hteam/modx-autoskh/internal/model"
)

func TestStoreEncryptsPasswordAndSeedsDefaults(t *testing.T) {
	dir := t.TempDir()
	st, err := New(dir)
	if err != nil {
		t.Fatalf("New store failed: %v", err)
	}
	if len(st.GetServers()) < 14 {
		t.Fatalf("expected >=14 official servers, got %d", len(st.GetServers()))
	}
	if len(st.GetProfiles()) < 4 {
		t.Fatalf("expected >=4 default farm profiles, got %d", len(st.GetProfiles()))
	}

	secret := "MySuperSecretPass!99"
	err = st.UpdateAccount(model.Account{
		ID:       "acc_1",
		Username: "player01",
		Password: secret,
		ServerID: "sv1",
	})
	if err != nil {
		t.Fatalf("UpdateAccount failed: %v", err)
	}

	rawBytes, err := os.ReadFile(filepath.Join(dir, "accounts.json"))
	if err != nil {
		t.Fatalf("read accounts.json failed: %v", err)
	}
	if strings.Contains(string(rawBytes), secret) {
		t.Fatalf("plaintext password leaked into accounts.json!")
	}

	// Reload from disk and verify decryption works
	st2, err := New(dir)
	if err != nil {
		t.Fatalf("reload store failed: %v", err)
	}
	acc, ok := st2.GetAccountByID("acc_1")
	if !ok || acc.Password != secret {
		t.Fatalf("expected decrypted password %q, got ok=%v pw=%q", secret, ok, acc.Password)
	}
}

func TestDeleteAccountsCleansRuntimeAndLootHistory(t *testing.T) {
	dir := t.TempDir()
	st, err := New(dir)
	if err != nil {
		t.Fatalf("New store failed: %v", err)
	}

	if err := st.UpdateAccount(model.Account{ID: "acc_old", Username: "old_user", Password: "p1", ServerID: "sv7", ProfileID: "prof_tdlt"}); err != nil {
		t.Fatal(err)
	}
	if err := st.UpdateAccount(model.Account{ID: "acc_keep", Username: "keep_user", Password: "p2", ServerID: "sv7", ProfileID: "prof_tdlt"}); err != nil {
		t.Fatal(err)
	}

	oldRuntime := filepath.Join(st.RuntimeDir(), "profile_acc_old.json")
	keepRuntime := filepath.Join(st.RuntimeDir(), "profile_acc_keep.json")
	orphanRuntime := filepath.Join(st.RuntimeDir(), "profile_acc_ghost.json")
	_ = os.WriteFile(oldRuntime, []byte(`{}`), 0o600)
	_ = os.WriteFile(keepRuntime, []byte(`{}`), 0o600)
	_ = os.WriteFile(orphanRuntime, []byte(`{}`), 0o600)

	_ = st.AppendLootHistory(model.LootHistoryEntry{ID: "l1", AccountID: "acc_old", Username: "old_user"})
	_ = st.AppendLootHistory(model.LootHistoryEntry{ID: "l2", AccountID: "acc_keep", Username: "keep_user"})
	_ = st.AppendLootHistory(model.LootHistoryEntry{ID: "l3", AccountID: "acc_ghost", Username: "ghost_user"})

	if err := st.DeleteAccounts([]string{"acc_old"}); err != nil {
		t.Fatalf("DeleteAccounts failed: %v", err)
	}
	if _, err := os.Stat(oldRuntime); !os.IsNotExist(err) {
		t.Fatalf("expected deleted account runtime profile to be removed")
	}
	if _, err := os.Stat(keepRuntime); err != nil {
		t.Fatalf("expected kept account runtime profile to remain: %v", err)
	}
	for _, h := range st.GetLootHistory() {
		if h.AccountID == "acc_old" {
			t.Fatalf("deleted account loot history leaked after DeleteAccounts")
		}
	}

	// Reload should also prune orphan runtime file & orphan loot history entry
	stReload, err := New(dir)
	if err != nil {
		t.Fatalf("reload failed: %v", err)
	}
	if _, err := os.Stat(orphanRuntime); !os.IsNotExist(err) {
		t.Fatalf("expected orphan runtime file to be pruned on load")
	}
	if got := len(stReload.GetLootHistory()); got != 1 || stReload.GetLootHistory()[0].AccountID != "acc_keep" {
		t.Fatalf("expected only acc_keep in loot history after reload, got %+v", stReload.GetLootHistory())
	}
}


func TestMilestoneProfilesAndMarkMilestoneDone(t *testing.T) {
	dir := t.TempDir()
	st, err := New(dir)
	if err != nil {
		t.Fatalf("New store failed: %v", err)
	}
	cfg := st.GetSettings()
	if cfg.SocketPort != 20278 || cfg.UIPort != 20279 {
		t.Fatalf("expected ports 20278/20279, got %d/%d", cfg.SocketPort, cfg.UIPort)
	}
	p1, ok1 := st.GetProfileByID("prof_moc1_karin")
	p2, ok2 := st.GetProfileByID("prof_moc2_clan")
	p3, ok3 := st.GetProfileByID("prof_moc3_1m5")
	if !ok1 || !ok2 || !ok3 {
		t.Fatalf("missing default milestone profiles: ok1=%v ok2=%v ok3=%v", ok1, ok2, ok3)
	}
	if p1.TargetPower != 0 || p1.TargetTaskID != 10 || !p1.DoMainQuest ||
		p2.TargetPower != 0 || p2.TargetTaskID != 12 || !p2.DoMainQuest ||
		p3.TargetPower != 1500000 || p3.TargetTaskID != 0 || p3.DoMainQuest ||
		p1.PotentialMode != "default_400_sd" {
		t.Fatalf("unexpected milestone profile targets: p1=%+v p2=%+v p3=%+v", p1, p2, p3)
	}

	if err := st.UpdateAccount(model.Account{ID: "clone_01", Username: "clone01", Password: "pw", ServerID: "sv1", ProfileID: "prof_moc1_karin", PreferredGender: 2}); err != nil {
		t.Fatal(err)
	}
	if err := st.MarkAccountMilestoneDone("clone_01", true, "Đạt Mốc 1: 345K SM", 345600, 10); err != nil {
		t.Fatal(err)
	}

	stReload, err := New(dir)
	if err != nil {
		t.Fatal(err)
	}
	got, ok := stReload.GetAccountByID("clone_01")
	if !ok || !got.Done || got.ReachedPower != 345600 || got.ReachedTask != 10 || got.PreferredGender != 2 {
		t.Fatalf("unexpected persisted milestone account: %+v", got)
	}

	if err := stReload.UpdateAccount(model.Account{ID: "clone_02", Username: "clone02", Password: "pw", ServerID: "sv1", Done: true, DoneReason: "Đạt Mốc 2"}); err != nil {
		t.Fatal(err)
	}
	if err := stReload.ResetAccountsDoneBatch([]string{"clone_01", "clone_02"}); err != nil {
		t.Fatalf("ResetAccountsDoneBatch failed: %v", err)
	}
	recheck, err := New(dir)
	if err != nil {
		t.Fatal(err)
	}
	for _, id := range []string{"clone_01", "clone_02"} {
		a, okA := recheck.GetAccountByID(id)
		if !okA || a.Done || a.DoneReason != "" {
			t.Fatalf("expected %s to have Done reset cleanly, got %+v", id, a)
		}
	}
}

func TestSyncOfficialServersMigratesStaleAndAddsNewServers(t *testing.T) {
	dir := t.TempDir()
	oldServers := `[
		{"id":"sv1","name":"Vũ trụ 1","host":"dragon1.teamobi.com","port":14445},
		{"id":"sv14","name":"Vũ trụ 14","host":"dragon14.teamobi.com","port":14445},
		{"id":"super1","name":"Super 1","host":"super1.teamobi.com","port":14445},
		{"id":"super2","name":"Super 2","host":"super2.teamobi.com","port":14445},
		{"id":"custom1","name":"NRO Lậu Test","host":"127.0.0.1","port":14445}
	]`
	if err := os.WriteFile(filepath.Join(dir, "servers.json"), []byte(oldServers), 0o600); err != nil {
		t.Fatal(err)
	}

	st, err := New(dir)
	if err != nil {
		t.Fatalf("New store failed: %v", err)
	}
	svs := st.GetServers()
	byID := make(map[string]model.ServerConfig, len(svs))
	for _, sv := range svs {
		byID[sv.ID] = sv
	}

	if byID["super1"].Host != "dragon11.teamobi.com" || byID["super1"].Port != 14446 {
		t.Fatalf("expected super1 migrated to dragon11.teamobi.com:14446, got %+v", byID["super1"])
	}
	if byID["super2"].Host != "dragonsuper.teamobi.com" || byID["super2"].Port != 17001 {
		t.Fatalf("expected super2 migrated to dragonsuper.teamobi.com:17001, got %+v", byID["super2"])
	}
	if byID["sv14"].Port != 18001 {
		t.Fatalf("expected sv14 migrated to port 18001, got %+v", byID["sv14"])
	}
	if byID["sv15"].Host != "dragon15.teamobi.com" || byID["sv15"].Port != 14445 {
		t.Fatalf("expected missing sv15 added, got %+v", byID["sv15"])
	}
	if byID["super3"].Host != "dragonsuper3.teamobi.com" || byID["super3"].Port != 17001 {
		t.Fatalf("expected missing super3 added, got %+v", byID["super3"])
	}
	if byID["vip2"].Host != "dragon11.teamobi.com" || byID["vip2"].Port != 18001 {
		t.Fatalf("expected missing vip2 added, got %+v", byID["vip2"])
	}
	if byID["custom1"].Host != "127.0.0.1" || byID["custom1"].Port != 14445 {
		t.Fatalf("expected custom server preserved, got %+v", byID["custom1"])
	}
}
