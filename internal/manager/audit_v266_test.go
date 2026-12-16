package manager

import (
	"context"
	"sync/atomic"
	"testing"
	"time"

	"hteam/modx-autoskh/internal/model"
	"hteam/modx-autoskh/internal/protocol"
	"hteam/modx-autoskh/internal/store"
)

func TestCharmAndSkillPersistNoResurrectionAndSkipInvalidMaster(t *testing.T) {
	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatal(err)
	}
	if err := st.SaveAccounts([]model.Account{
		{ID: "a_keep", Username: "u_keep", ServerID: "sv1", ProfileID: "prof_moc1_karin", Done: true, DoneReason: "Đạt Mốc 1"},
	}); err != nil {
		t.Fatal(err)
	}
	m := New(st, nil)
	defer m.Stop()

	// 1. Deleted account MUST NOT be resurrected by stale charm/skill telemetry
	m.persistCharmExpiriesIfChanged("a_deleted", map[string]int64{"219": model.NowUnixMs() + 3600_000})
	m.persistSkillLearnIfChanged("a_deleted", model.NowUnixMs()+600_000, "Kame Lv2", 5, 13)
	if _, ok := st.GetAccountByID("a_deleted"); ok {
		t.Fatal("deleted account must NOT be resurrected by charm/skill persistence")
	}

	// 2. Existing Done account keeps Done=true and rejects invalid (0,0) master pair
	readyAt := model.NowUnixMs() + 600_000
	m.persistCharmExpiriesIfChanged("a_keep", map[string]int64{"219": model.NowUnixMs() + 3600_000})
	m.persistSkillLearnIfChanged("a_keep", readyAt, "Kame Lv2", 0, 0)
	got, ok := st.GetAccountByID("a_keep")
	if !ok {
		t.Fatal("expected a_keep to exist")
	}
	if !got.Done || got.DoneReason != "Đạt Mốc 1" {
		t.Fatalf("atomic mutate clobbered Done flag: %+v", got)
	}
	if got.SkillLearnMasterMap == 0 && got.SkillLearnMasterNpc == 0 {
		t.Fatalf("invalid (0,0) master pair must NOT be persisted, got (%d,%d)", got.SkillLearnMasterMap, got.SkillLearnMasterNpc)
	}

	// 3. Valid master pair (5, 13) MUST be persisted
	m.persistSkillLearnIfChanged("a_keep", readyAt+5000, "Kame Lv3", 5, 13)
	got2, _ := st.GetAccountByID("a_keep")
	if got2.SkillLearnMasterMap != 5 || got2.SkillLearnMasterNpc != 13 {
		t.Fatalf("expected valid master pair (5,13), got (%d,%d)", got2.SkillLearnMasterMap, got2.SkillLearnMasterNpc)
	}
}

func TestSquadClanRelayBlockedWhenPipelineEnabled(t *testing.T) {
	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatal(err)
	}
	prof := model.FarmProfile{
		ID:              "prof_sq_block",
		Name:            "SquadBlock",
		MilestoneMode:   "moc_3_map12k",
		TargetTaskID:    17,
		ProfileClanMode: "auto_create_daily",
	}
	_ = st.SaveProfile(prof)
	_ = st.SaveAccounts([]model.Account{
		{ID: "c1", Username: "u1", ServerID: "sv7", ProfileID: prof.ID},
	})
	_ = st.SaveClanConfig(model.ClanPipelineConfig{Enabled: true, AutoCreateMode: "off"})

	m := New(st, nil)
	defer m.Stop()
	m.mu.Lock()
	m.runtimes["c1"] = &model.AccountRuntime{
		AccountID: "c1", Running: true, Connected: true, CharName: "char1", TaskID: 12, Gold: 5000,
	}
	m.mu.Unlock()

	m.tickSquadClanRelay()
	m.mu.RLock()
	founder := m.squadActiveFounder["sv7"]
	m.mu.RUnlock()
	if founder != "" {
		t.Fatalf("tickSquadClanRelay must NOT elect founder when ClanPipeline.Enabled=true (even AutoCreateMode=off), got %q", founder)
	}
}

func TestChallengeDummyProxyInheritsHunterAndAvoidsRealIPLeak(t *testing.T) {
	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatal(err)
	}
	cfg := st.GetSettings()
	cfg.MaxAccPerProxy = 0 // disable auto-pool
	_ = st.SaveSettings(cfg)

	_ = st.SaveAccounts([]model.Account{
		{ID: "h_custom", Username: "h1", ServerID: "sv1", ProxyID: "custom", CustomProxy: "http://1.2.3.4:8080"},
		{ID: "h_home", Username: "h2", ServerID: "sv2", ProxyID: "home"},
		{ID: "h_auto", Username: "h3", ServerID: "sv3", ProxyID: "auto"},
	})
	m := New(st, nil)
	defer m.Stop()

	m.mu.Lock()
	m.ensureChallengeMapsLocked()
	m.challengeSessions["sv1"] = &challengeSession{ServerID: "sv1", Hunters: map[string]*challengeHunterInfo{"h_custom": {AccountID: "h_custom"}}}
	m.challengeSessions["sv2"] = &challengeSession{ServerID: "sv2", Hunters: map[string]*challengeHunterInfo{"h_home": {AccountID: "h_home"}}}
	m.challengeSessions["sv3"] = &challengeSession{ServerID: "sv3", Hunters: map[string]*challengeHunterInfo{"h_auto": {AccountID: "h_auto"}}}
	m.mu.Unlock()

	pid1, cp1 := m.resolveChallengeDummyProxy("sv1")
	if pid1 != "custom" || cp1 != "http://1.2.3.4:8080" {
		t.Fatalf("expected dummy to inherit hunter custom proxy, got (%q, %q)", pid1, cp1)
	}
	pid2, _ := m.resolveChallengeDummyProxy("sv2")
	if pid2 != "home" {
		t.Fatalf("expected explicit home hunter to allow home dummy, got %q", pid2)
	}
	pid3, _ := m.resolveChallengeDummyProxy("sv3")
	if pid3 == "home" {
		t.Fatalf("must NOT leak real home IP when hunter is auto and MaxAccPerProxy=0, got %q", pid3)
	}
}

func TestCaptchaInFlightSameImageDedupesWithoutDoubleSolve(t *testing.T) {
	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatal(err)
	}
	cfg := st.GetSettings()
	cfg.CaptchaAutoSolve = true
	cfg.CaptchaAPIKey = "test-key"
	_ = st.SaveSettings(cfg)
	_ = st.SaveAccounts([]model.Account{{ID: "acc_cap_dedup", Username: "u_cap", ServerID: "sv1"}})

	m := New(st, nil)
	defer m.Stop()
	clearCaptchaGateAccount("acc_cap_dedup")
	defer clearCaptchaGateAccount("acc_cap_dedup")

	started := make(chan struct{}, 4)
	release := make(chan struct{})
	var calls int32

	origFn := solveCaptchaFn
	solveCaptchaFn = func(ctx context.Context, apiURL, apiKey, imgB64 string) (string, int64, error) {
		atomic.AddInt32(&calls, 1)
		started <- struct{}{}
		<-release
		return "1234", 50, nil
	}
	defer func() { solveCaptchaFn = origFn }()

	// Request #1 starts solving image A
	m.handleCaptcha("acc_cap_dedup", protocol.CaptchaPayload{RequestID: "req_1", ImageB64: "SAME_IMG_BASE64"})
	select {
	case <-started:
	case <-time.After(2 * time.Second):
		t.Fatal("first captcha solve did not start")
	}

	// Request #2 retries SAME image with a new request_id while #1 is in flight -> MUST NOT queue a 2nd solve!
	m.handleCaptcha("acc_cap_dedup", protocol.CaptchaPayload{RequestID: "req_2", ImageB64: "SAME_IMG_BASE64"})

	globalCaptchaGate.mu.Lock()
	_, hasPending := globalCaptchaGate.pending["acc_cap_dedup"]
	latestReq := globalCaptchaGate.lastReqID["acc_cap_dedup"]
	globalCaptchaGate.mu.Unlock()
	if hasPending {
		t.Fatal("identical in-flight captcha image must NOT queue duplicate pending solve")
	}
	if latestReq != "req_2" {
		t.Fatalf("expected latest request_id updated to req_2, got %q", latestReq)
	}

	close(release)
	time.Sleep(120 * time.Millisecond)
	if got := atomic.LoadInt32(&calls); got != 1 {
		t.Fatalf("expected exactly 1 solver call for identical in-flight image, got %d", got)
	}
}
