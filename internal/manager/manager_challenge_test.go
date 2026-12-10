package manager

import (
	"testing"

	"hteam/modx-autoskh/internal/model"
	"hteam/modx-autoskh/internal/protocol"
	"hteam/modx-autoskh/internal/store"
)

func TestChallengeHelperLineParsingAndModeNormalization(t *testing.T) {
	if got := NormalizeChallengeMode(""); got != "auto_guest_user" {
		t.Fatalf("empty mode = %q, want auto_guest_user", got)
	}
	if got := NormalizeChallengeMode("CUSTOM_HELPER"); got != "custom_helper" {
		t.Fatalf("custom_helper mode = %q", got)
	}
	if got := NormalizeChallengeMode("self_spar"); got != "self_spar" {
		t.Fatalf("self_spar mode = %q", got)
	}
	if got := NormalizeChallengeMode("off"); got != "off" {
		t.Fatalf("off mode = %q", got)
	}

	u, p, ig, ok := ParseChallengeHelperLine("accbia01@gmail.com|pass123")
	if !ok || u != "accbia01@gmail.com" || p != "pass123" || ig {
		t.Fatalf("unexpected parse user|pass: %q %q guest=%v ok=%v", u, p, ig, ok)
	}
	u2, p2, ig2, ok2 := ParseChallengeHelperLine("User12345678")
	if !ok2 || u2 != "User12345678" || p2 != "" || !ig2 {
		t.Fatalf("unexpected parse guest user: %q %q guest=%v ok=%v", u2, p2, ig2, ok2)
	}
	if _, _, _, ok3 := ParseChallengeHelperLine("   # comment"); ok3 {
		t.Fatalf("comment line must be skipped")
	}
}

func TestEphemeralChallengeDummyAcceptedWithoutPollutingStore(t *testing.T) {
	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatalf("store.New: %v", err)
	}
	_ = st.UpdateAccount(model.Account{ID: "acc_h1", Username: "hunter1", ServerID: "super3", ProfileID: "prof_moc1_karin"})
	m := New(st, nil)
	defer m.cancel()

	ephemID := "ephem_pvp_super3_999"
	m.mu.Lock()
	m.ensureChallengeMapsLocked()
	m.challengeDummies[ephemID] = &ephemChallengeDummy{
		ID:       ephemID,
		ServerID: "super3",
		Mode:     "auto_guest_user",
		Gender:   2,
	}
	m.challengeSessions["super3"] = &challengeSession{
		ServerID:      "super3",
		Mode:          "auto_guest_user",
		TargetID:      ephemID,
		TargetIsEphem: true,
		Hunters: map[string]*challengeHunterInfo{
			"acc_h1": {AccountID: "acc_h1", CharName: "hero01", Gender: 2, LastNeedAt: model.NowUnixMs()},
		},
	}
	m.mu.Unlock()

	if !m.validateHello(ephemID, "User98765432", 4242, store.ComputeSessionSig(ephemID)) {
		t.Fatalf("expected validateHello to accept registered ephemeral dummy with valid sig")
	}
	if m.validateHello("ephem_pvp_unregistered", "User1", 4242, store.ComputeSessionSig("ephem_pvp_unregistered")) {
		t.Fatalf("expected validateHello to reject unregistered ephem_pvp_ id")
	}

	// Simulate user_registered & challenge_dummy_ready from ephemeral dummy
	m.handleEvent(ephemID, protocol.EventPayload{Kind: "user_registered", Message: "User98765432"})
	m.handleEvent(ephemID, protocol.EventPayload{Kind: "challenge_dummy_ready", Message: "14|12|biatest1"})

	// Store must STILL contain only the 1 real account (zero pollution in accounts.json!)
	if got := len(st.GetAccounts()); got != 1 {
		t.Fatalf("accounts.json polluted: got %d accounts, want 1", got)
	}
	m.mu.RLock()
	sess := m.challengeSessions["super3"]
	if sess == nil || !sess.Ready || sess.MapID != 14 || sess.ZoneID != 12 || sess.TargetChar != "biatest1" {
		m.mu.RUnlock()
		t.Fatalf("unexpected challenge session after dummy ready: %+v", sess)
	}
	if _, leaked := m.runtimes[ephemID]; leaked {
		m.mu.RUnlock()
		t.Fatalf("ephemeral dummy must not leak into m.runtimes")
	}
	m.mu.RUnlock()

	// Hunter finishes -> ephemeral dummy & session cleaned up completely!
	m.onChallengeDone(model.Account{ID: "acc_h1", Username: "hunter1", ServerID: "super3"}, "completed")
	m.mu.RLock()
	defer m.mu.RUnlock()
	if _, exists := m.challengeSessions["super3"]; exists {
		t.Fatalf("expected session to be cleaned up after last hunter finishes")
	}
	if _, exists := m.challengeDummies[ephemID]; exists {
		t.Fatalf("expected ephemeral dummy to be removed after last hunter finishes")
	}
}

func TestSelfSparPairsTwoHuntersAndSwapsRolesOnCompletion(t *testing.T) {
	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatalf("store.New: %v", err)
	}
	prof := model.FarmProfile{ID: "prof_spar", Name: "Spar", ChallengeQuestMode: "self_spar"}
	_ = st.SaveProfile(prof)
	_ = st.UpdateAccount(model.Account{ID: "a1", Username: "acc1", ServerID: "super3", ProfileID: "prof_spar"})
	_ = st.UpdateAccount(model.Account{ID: "a2", Username: "acc2", ServerID: "super3", ProfileID: "prof_spar"})

	m := New(st, nil)
	defer m.cancel()
	m.mu.Lock()
	m.runtimes["a1"] = &model.AccountRuntime{AccountID: "a1", Running: true, Connected: true, Gender: 2, CharName: "charA", TaskID: 16, TaskIndex: 0}
	m.runtimes["a2"] = &model.AccountRuntime{AccountID: "a2", Running: true, Connected: true, Gender: 2, CharName: "charB", TaskID: 16, TaskIndex: 0}
	m.mu.Unlock()

	// Both request NV#16.0 under self_spar
	m.onChallengeNeed(model.Account{ID: "a1", Username: "acc1", ServerID: "super3", ProfileID: "prof_spar"}, "2|charA|0|self_spar")
	m.onChallengeNeed(model.Account{ID: "a2", Username: "acc2", ServerID: "super3", ProfileID: "prof_spar"}, "2|charB|0|self_spar")

	m.mu.RLock()
	sess := m.challengeSessions["super3"]
	if sess == nil || sess.TargetID == "" || len(sess.Hunters) != 1 {
		m.mu.RUnlock()
		t.Fatalf("expected 1 target + 1 hunter in self_spar, got sess=%+v", sess)
	}
	firstTarget := sess.TargetID
	var firstHunter string
	for hid := range sess.Hunters {
		firstHunter = hid
	}
	m.mu.RUnlock()

	// First hunter completes -> roles must SWAP so firstTarget becomes hunter and firstHunter becomes target!
	m.onChallengeDone(model.Account{ID: firstHunter, Username: "doneHunter", ServerID: "super3"}, "completed")
	m.mu.RLock()
	sessAfterSwap := m.challengeSessions["super3"]
	if sessAfterSwap == nil || sessAfterSwap.TargetID != firstHunter || sessAfterSwap.Hunters[firstTarget] == nil {
		m.mu.RUnlock()
		t.Fatalf("expected role swap (target=%s, hunter=%s), got %+v", firstHunter, firstTarget, sessAfterSwap)
	}
	m.mu.RUnlock()

	// Second hunter completes (mark firstHunter task 16.1 first so it doesn't swap back!)
	m.mu.Lock()
	m.runtimes[firstHunter].TaskIndex = 1
	m.mu.Unlock()
	m.onChallengeDone(model.Account{ID: firstTarget, Username: "doneSecond", ServerID: "super3"}, "completed")
	m.mu.RLock()
	defer m.mu.RUnlock()
	if _, exists := m.challengeSessions["super3"]; exists {
		t.Fatalf("expected self_spar session cleared once both finish")
	}
}

func TestReadyChallengeDummyWatchdogClearsOnHeartbeatOrZeroProgressStall(t *testing.T) {
	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatalf("store.New: %v", err)
	}
	m := New(st, nil)
	defer m.cancel()
	nowMs := model.NowUnixMs()

	ephemID := "ephem_pvp_super3_stall"
	m.mu.Lock()
	m.ensureChallengeMapsLocked()
	m.challengeDummies[ephemID] = &ephemChallengeDummy{
		ID:            ephemID,
		ServerID:      "super3",
		Mode:          "auto_guest_user",
		StartedAt:     nowMs - 120_000,
		LastHeartbeat: nowMs - 2_000,
	}
	m.challengeSessions["super3"] = &challengeSession{
		ServerID:       "super3",
		Mode:           "auto_guest_user",
		TargetID:       ephemID,
		TargetIsEphem:  true,
		TargetChar:     "biastall",
		MapID:          14,
		ZoneID:         12,
		Ready:          true,
		DummySpawnedAt: nowMs - 120_000,
		LastProgressAt: nowMs - challengeZeroProgMaxMs - 5_000,
		Hunters: map[string]*challengeHunterInfo{
			"acc_h1": {AccountID: "acc_h1", CharName: "vbub66ph", Gender: 1, LastNeedAt: nowMs - 2_000},
		},
	}
	m.mu.Unlock()

	m.tickChallengeSessions()

	m.mu.RLock()
	sess := m.challengeSessions["super3"]
	_, dummyStillThere := m.challengeDummies[ephemID]
	m.mu.RUnlock()
	if dummyStillThere || sess == nil || sess.TargetID != "" || sess.Ready {
		t.Fatalf("expected stalled ready dummy to be cleared for respawn, dummyStill=%v sess=%+v", dummyStillThere, sess)
	}
}

func TestPass26_DailyKillNeverHijacksMainQuestAccount(t *testing.T) {
	if !isBusyMainQuestForPvp(&model.AccountRuntime{FSMState: "FARM", StatusText: "Làm NV#15.1: Tiêu diệt Bulon (24/50)", MapID: 30, TaskID: 15, TaskIndex: 1}) {
		t.Fatal("must protect active NV#15.1 Bulon quest account from Bo Mong PvP hijack")
	}
	if !isBusyMainQuestForPvp(&model.AccountRuntime{FSMState: "TRAVEL", StatusText: "Nav->30 (4/11)", MapID: 24, TaskID: 15, TaskIndex: 1}) {
		t.Fatal("must protect NV#15.1 account even while TRAVELing between planets")
	}
	if !isBusyMainQuestForPvp(&model.AccountRuntime{FSMState: "TRAVEL", StatusText: "Đi map 32", MapID: 25, TaskID: 13, TaskIndex: 1}) {
		t.Fatal("must protect NV#13 account while TRAVELing")
	}
	if !isBusyMainQuestForPvp(&model.AccountRuntime{FSMState: "QUEST", StatusText: "Đối thoại NPC", MapID: 13, TaskID: 14, TaskIndex: 1}) {
		t.Fatal("must protect QUEST state account from Bo Mong PvP hijack")
	}
	if !isBusyMainQuestForPvp(&model.AccountRuntime{FSMState: "FARM", StatusText: "NV #16", MapID: 14, TaskID: 16, TaskIndex: 0}) {
		t.Fatal("must protect NV#16 challenge account from Bo Mong PvP hijack")
	}
	if !isBusyMainQuestForPvp(&model.AccountRuntime{FSMState: "TRAVEL", StatusText: "Đánh Tàu Pảy Pảy", MapID: 47, TaskID: 10, TaskIndex: 0}) {
		t.Fatal("must protect TaskID<12 on Rung Karin(47)")
	}
	if isBusyMainQuestForPvp(&model.AccountRuntime{FSMState: "DAILY", StatusText: "Bò Mộng Đánh người: chờ QLTK...", MapID: 47, TaskID: 14, TaskIndex: 0}) {
		t.Fatal("TaskID=14.0 waiting at Bo Mong on Map 47 must remain eligible for dailyFallback pairing")
	}
	if isBusyMainQuestForPvp(&model.AccountRuntime{FSMState: "FARM", StatusText: "Đánh Heo Xayda mẹ (3000 HP)", MapID: 37, TaskID: 15, TaskIndex: 0}) {
		t.Fatal("idle SM farmer on Map 37 must remain eligible for Bo Mong PvP sparring")
	}
}
