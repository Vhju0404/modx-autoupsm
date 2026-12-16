package manager

import (
	"sync"
	"testing"

	"hteam/modx-autoskh/internal/model"
	"hteam/modx-autoskh/internal/protocol"
	"hteam/modx-autoskh/internal/store"
)

func TestIPLimitExhaustSetsFatalErrorAndResetsCleanly(t *testing.T) {
	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatalf("store.New: %v", err)
	}
	acc := model.Account{
		ID:        "ip_lim_1",
		Username:  "User999001",
		ServerID:  "sv7",
		ProfileID: "prof_moc2_clan",
		ProxyID:   "home",
	}
	if err := st.SaveAccounts([]model.Account{acc}); err != nil {
		t.Fatalf("SaveAccounts: %v", err)
	}
	m := New(st, nil)
	defer m.Stop()

	m.mu.Lock()
	m.desiredRunning[acc.ID] = true
	rt := m.getOrCreateRuntimeLocked(acc.ID)
	rt.Running = true
	rt.LaunchSeq = 42
	m.mu.Unlock()

	m.handleEvent(acc.ID, protocol.EventPayload{
		Kind:    "create_char_ip_limit",
		Message: "Nhân vật này đã tồn tại (6)",
	})

	m.mu.RLock()
	fatalMsg := m.fatalErrors[acc.ID]
	wantDes := m.desiredRunning[acc.ID]
	ipCnt := m.ipLimitRetries[acc.ID]
	m.mu.RUnlock()

	if fatalMsg == "" {
		t.Fatalf("expected create_char_ip_limit exhaust to set fatalErrors so AutoRunning stops looping")
	}
	if wantDes {
		t.Fatalf("expected desiredRunning to be cleared")
	}
	if ipCnt != 1 {
		t.Fatalf("expected ipLimitRetries=1, got %d", ipCnt)
	}

	// Simulate manual restart bumping LaunchSeq -> stale stopOneIfSeq(42) must NOT kill seq=43
	m.mu.Lock()
	m.runtimes[acc.ID].Running = true
	m.runtimes[acc.ID].LaunchSeq = 43
	m.desiredRunning[acc.ID] = true
	m.mu.Unlock()

	m.stopOneIfSeq(acc.ID, 42, "stale ip limit stop")
	m.mu.RLock()
	stillRunning := m.runtimes[acc.ID].Running
	stillDesired := m.desiredRunning[acc.ID]
	m.mu.RUnlock()
	if !stillRunning || !stillDesired {
		t.Fatalf("stale stopOneIfSeq(42) killed newer session LaunchSeq=43")
	}

	// ResetCircuitBreaker must clear ipLimitRetries & fatalErrors
	m.ResetCircuitBreaker([]string{acc.ID})
	m.mu.RLock()
	if m.ipLimitRetries[acc.ID] != 0 || m.fatalErrors[acc.ID] != "" {
		m.mu.RUnlock()
		t.Fatalf("ResetCircuitBreaker must clear ipLimitRetries and fatalErrors")
	}
	m.mu.RUnlock()
}

func TestChallengeDummyInheritsCustomProxyAndSelfSparWatchdog(t *testing.T) {
	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatalf("store.New: %v", err)
	}
	hunter := model.Account{
		ID:          "h1",
		Username:    "User100",
		ServerID:    "sv7",
		ProfileID:   "prof_moc2_clan",
		ProxyID:     "custom",
		CustomProxy: "socks5://u-session-aaaa:p@1.2.3.4:1080",
	}
	target := model.Account{
		ID:        "t1",
		Username:  "User200",
		ServerID:  "sv7",
		ProfileID: "prof_moc2_clan",
		ProxyID:   "home",
	}
	_ = st.SaveAccounts([]model.Account{hunter, target})
	m := New(st, nil)
	defer m.Stop()

	m.mu.Lock()
	m.ensureChallengeMapsLocked()
	m.challengeSessions["sv7"] = &challengeSession{
		ServerID: "sv7",
		Mode:     "auto_guest_user",
		Hunters:  map[string]*challengeHunterInfo{"h1": {AccountID: "h1"}},
	}
	m.mu.Unlock()

	// Global proxies.json empty -> must inherit hunter's CustomProxy (never fall back to Home IP)
	pid, cprx := m.resolveChallengeDummyProxy("sv7")
	if pid != "custom" || cprx != hunter.CustomProxy {
		t.Fatalf("expected custom proxy inheritance, got proxyID=%q custom=%q", pid, cprx)
	}

	// Self-spar stall watchdog must release disconnected/stalled target
	nowMs := model.NowUnixMs()
	m.mu.Lock()
	m.challengeSessions["sv7"] = &challengeSession{
		ServerID:       "sv7",
		Mode:           "self_spar",
		TargetID:       "t1",
		TargetIsEphem:  false,
		Ready:          false,
		DummySpawnedAt: nowMs - challengeDummyReadyMaxMs - 5_000,
		Hunters:        map[string]*challengeHunterInfo{"h1": {AccountID: "h1", LastNeedAt: nowMs}},
	}
	m.runtimes["t1"] = &model.AccountRuntime{AccountID: "t1", Running: true, Connected: true}
	m.mu.Unlock()

	m.tickChallengeSessions()
	m.mu.RLock()
	sess := m.challengeSessions["sv7"]
	targetAfter := sess.TargetID
	m.mu.RUnlock()
	if targetAfter != "" {
		t.Fatalf("expected stalled self_spar target to be cleared, still %q", targetAfter)
	}
}

func TestGoldPumpDisconnectAndExpiryCleansBothPeers(t *testing.T) {
	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatalf("store.New: %v", err)
	}
	m := New(st, nil)
	defer m.Stop()

	nowMs := model.NowUnixMs()
	m.mu.Lock()
	m.ensureAuxMapsLocked()
	m.goldPumpSessions["rec1"] = &goldPumpSession{
		ReceiverID: "rec1",
		MuleID:     "mule1",
		State:      "waiting_mule",
		UpdatedAt:  nowMs,
	}
	m.mu.Unlock()

	// Mule disconnects before drop -> session must be cleaned immediately
	m.onAuxClientDisconnect("mule1")
	m.mu.RLock()
	_, stillExists := m.goldPumpSessions["rec1"]
	m.mu.RUnlock()
	if stillExists {
		t.Fatalf("expected goldPumpSession to be removed when mule disconnects before drop")
	}

	// Expiry past 120s must remove session cleanly
	m.mu.Lock()
	m.goldPumpSessions["rec2"] = &goldPumpSession{
		ReceiverID: "rec2",
		MuleID:     "mule2",
		State:      "ready",
		UpdatedAt:  nowMs - 130_000,
	}
	m.mu.Unlock()

	m.tickAutoCreateAndHelpers()
	m.mu.RLock()
	_, stillExists2 := m.goldPumpSessions["rec2"]
	m.mu.RUnlock()
	if stillExists2 {
		t.Fatalf("expected expired goldPumpSession to be cleaned up")
	}
}

func TestMutateClansSliceAtomicNoLostUpdateRace(t *testing.T) {
	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatalf("store.New: %v", err)
	}
	if err := st.AppendClan(model.ClanTarget{ID: "c0", Mode: "manual_name", ServerID: "sv7", ClanName: "BaseClan", Quota: 10, Status: "ready"}); err != nil {
		t.Fatalf("AppendClan: %v", err)
	}

	var wg sync.WaitGroup
	wg.Add(2)
	go func() {
		defer wg.Done()
		for i := 0; i < 15; i++ {
			_, _, _ = st.MutateClan("c0", func(c *model.ClanTarget) bool {
				c.AssignedCount++
				return true
			})
		}
	}()
	go func() {
		defer wg.Done()
		for i := 0; i < 5; i++ {
			_ = st.MutateClansSlice(func(cur []model.ClanTarget) ([]model.ClanTarget, bool) {
				cur = append(cur, model.ClanTarget{ID: "cx_" + string(rune('a'+i)), Mode: "manual_name", ServerID: "sv7", ClanName: "Added"})
				return cur, true
			})
		}
	}()
	wg.Wait()

	c0, ok := st.GetClanByID("c0")
	if !ok || c0.AssignedCount != 15 {
		t.Fatalf("lost update detected on c0: ok=%v AssignedCount=%d (want 15)", ok, c0.AssignedCount)
	}
	if len(st.GetClans()) != 6 {
		t.Fatalf("expected 6 clans total, got %d", len(st.GetClans()))
	}
}
