package manager

import (
	"encoding/json"
	"os"
	"path/filepath"
	"sync"
	"testing"

	"hteam/modx-autoskh/internal/model"
	"hteam/modx-autoskh/internal/protocol"
	"hteam/modx-autoskh/internal/store"
)

func TestAuditProxyFailClosedNeverFallsBackToHome(t *testing.T) {
	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatalf("store.New: %v", err)
	}
	m := New(st, nil)
	defer m.Stop()

	cfg := st.GetSettings()
	cfg.MaxAccPerProxy = 2
	cfg.AutoRotateProxy = false
	_ = st.SaveSettings(cfg)

	// 1. Malformed CustomProxy -> fail closed (never "home")
	badCustom := model.Account{ID: "a_bad", Username: "u1", ServerID: "sv7", ProfileID: "prof_moc1_karin", ProxyID: "custom", CustomProxy: "bad-proxy-no-port"}
	if pStr, _, _, err := m.resolveProxyForAccount(badCustom, cfg); err == nil || pStr == "home" {
		t.Fatalf("malformed CustomProxy must fail-closed, got pStr=%q err=%v", pStr, err)
	}

	// 2. All pool proxies DIE -> fail closed (never "home")
	_ = st.SaveProxies([]model.ProxyItem{
		{ID: "p1", Type: "http", Host: "1.2.3.4", Port: 8080, Status: "die"},
		{ID: "p2", Type: "socks5", Host: "5.6.7.8", Port: 1080, Status: "die"},
	})
	autoAcc := model.Account{ID: "a_auto", Username: "u2", ServerID: "sv7", ProfileID: "prof_moc1_karin", ProxyID: "auto"}
	if pStr, _, _, err := m.resolveProxyForAccount(autoAcc, cfg); err == nil || pStr == "home" {
		t.Fatalf("all-DIE proxy pool must fail-closed, got pStr=%q err=%v", pStr, err)
	}

	// 3. startOneInternal must abort with ERROR and clear desiredRunning on proxy fail-closed
	_ = st.SaveAccounts([]model.Account{autoAcc})
	if err := m.startOneInternal(autoAcc.ID, false); err == nil {
		t.Fatalf("startOneInternal must fail when all proxies are DIE")
	}
	m.mu.RLock()
	rt := m.runtimes[autoAcc.ID]
	wantDes := m.desiredRunning[autoAcc.ID]
	fatal := m.fatalErrors[autoAcc.ID]
	m.mu.RUnlock()
	if wantDes || rt == nil || rt.Running || rt.FSMState != "ERROR" || fatal == "" {
		t.Fatalf("expected ERROR + !Running + !desiredRunning on proxy fail-closed, got rt=%+v desired=%v fatal=%q", rt, wantDes, fatal)
	}

	// 4. Fixed proxy deleted while AutoRotateProxy=false -> fail closed
	delPrxAcc := model.Account{ID: "a_del", Username: "u3", ServerID: "sv7", ProfileID: "prof_moc1_karin", ProxyID: "prx_missing"}
	if pStr, _, _, err := m.resolveProxyForAccount(delPrxAcc, cfg); err == nil || pStr == "home" {
		t.Fatalf("deleted fixed proxy must fail-closed, got pStr=%q err=%v", pStr, err)
	}

	// 5. Explicit ProxyID="home" -> allowed!
	homeAcc := model.Account{ID: "a_home", Username: "u4", ServerID: "sv7", ProfileID: "prof_moc1_karin", ProxyID: "home"}
	if pStr, _, _, err := m.resolveProxyForAccount(homeAcc, cfg); err != nil || pStr != "home" {
		t.Fatalf("explicit ProxyID=home must succeed, got pStr=%q err=%v", pStr, err)
	}
}

func TestAuditExplicitlyStoppedBlocksLateTelemetryAndHello(t *testing.T) {
	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatalf("store.New: %v", err)
	}
	m := New(st, nil)
	defer m.Stop()

	acc := model.Account{ID: "acc_stop_1", Username: "stopped_u", ServerID: "sv7", ProfileID: "prof_moc1_karin"}
	_ = st.SaveAccounts([]model.Account{acc})

	// Simulate running then user clicks StopOne
	m.mu.Lock()
	m.desiredRunning[acc.ID] = true
	m.runtimes[acc.ID] = &model.AccountRuntime{AccountID: acc.ID, Running: true, Connected: true, FSMState: "FARM"}
	m.mu.Unlock()

	m.StopOne(acc.ID, "Người dùng dừng")

	// Late telemetry arrives after StopOne -> must NOT resurrect Running=true!
	m.handleTelemetry(acc.ID, protocol.TelemetryPayload{CharName: "zombie", MapID: 1, FSMState: "FARM"})
	m.mu.RLock()
	rt := m.runtimes[acc.ID]
	m.mu.RUnlock()
	if rt.Running || rt.Connected {
		t.Fatalf("late telemetry resurrected stopped account: Running=%v Connected=%v", rt.Running, rt.Connected)
	}

	// Late hello arrives after StopOne -> must NOT resurrect Running=true!
	m.handleHello(acc.ID, acc.Username, 0, store.ComputeSessionSig(acc.ID))
	m.mu.RLock()
	rt = m.runtimes[acc.ID]
	m.mu.RUnlock()
	if rt.Running || rt.Connected {
		t.Fatalf("late hello resurrected stopped account: Running=%v Connected=%v", rt.Running, rt.Connected)
	}
}

func TestAuditVisibleProfileSyncClearsHeadlessMode(t *testing.T) {
	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatalf("store.New: %v", err)
	}
	m := New(st, nil)
	defer m.Stop()

	prof, _ := st.GetProfileByID("prof_moc1_karin")
	prof.HeadlessMode = true
	prof.BlackScreenVPS = true
	_ = st.SaveProfile(prof)

	acc := model.Account{ID: "acc_vis_sync", Username: "vis_u", ServerID: "sv7", ProfileID: prof.ID}
	_ = st.SaveAccounts([]model.Account{acc})

	m.mu.Lock()
	m.launchModeOverride[acc.ID] = "visible"
	m.runtimes[acc.ID] = &model.AccountRuntime{AccountID: acc.ID, Running: true, Headless: false, BlackScreen: false}
	m.mu.Unlock()

	checkRuntimeProfile := func(label string) {
		t.Helper()
		b, err := os.ReadFile(filepath.Join(st.RuntimeDir(), "profile_"+acc.ID+".json"))
		if err != nil {
			t.Fatalf("%s: read runtime profile failed: %v", label, err)
		}
		var out model.FarmProfile
		if err := json.Unmarshal(b, &out); err != nil {
			t.Fatalf("%s: unmarshal failed: %v", label, err)
		}
		if out.HeadlessMode || out.BlackScreenVPS {
			t.Fatalf("%s: expected headless_mode=false black_screen_vps=false for visible acc, got headless=%v black=%v",
				label, out.HeadlessMode, out.BlackScreenVPS)
		}
	}

	m.PushProfileUpdate(prof)
	checkRuntimeProfile("PushProfileUpdate")

	m.SyncAccountUpdated(acc, acc)
	checkRuntimeProfile("SyncAccountUpdated")

	m.SyncAccountsBulkAssigned([]string{acc.ID})
	checkRuntimeProfile("SyncAccountsBulkAssigned")
}

func TestAuditSwarmFatalAuthExitAndBoxFullModes(t *testing.T) {
	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatalf("store.New: %v", err)
	}
	m := New(st, nil)
	defer m.Stop()

	// 1. Swarm FatalAuth exit clears desiredRunning and marks ERROR
	profKeep, _ := st.GetProfileByID("prof_moc2_clan")
	profKeep.ID = "prof_keep_box"
	profKeep.OnBoxFull = "keep_farming"
	_ = st.SaveProfile(profKeep)
	profStop := profKeep
	profStop.ID = "prof_stop_box"
	profStop.OnBoxFull = "stop_at_home"
	_ = st.SaveProfile(profStop)
	accFatal := model.Account{ID: "acc_sw_fatal", Username: "bad_u", ServerID: "sv7", ProfileID: profKeep.ID}
	accBoxKeep := model.Account{ID: "acc_box_keep", Username: "keep_u", ServerID: "sv7", ProfileID: profKeep.ID}
	accBoxStop := model.Account{ID: "acc_box_stop", Username: "stop_u", ServerID: "sv7", ProfileID: profStop.ID}
	_ = st.SaveAccounts([]model.Account{accFatal, accBoxKeep, accBoxStop})

	m.mu.Lock()
	m.desiredRunning[accFatal.ID] = true
	m.runtimes[accFatal.ID] = &model.AccountRuntime{AccountID: accFatal.ID, Running: true, Headless: true, FSMState: "LOGIN"}
	m.desiredRunning[accBoxKeep.ID] = true
	m.runtimes[accBoxKeep.ID] = &model.AccountRuntime{AccountID: accBoxKeep.ID, Running: true, FSMState: "STORE", Power: 100_000, TaskID: 8}
	m.desiredRunning[accBoxStop.ID] = true
	m.runtimes[accBoxStop.ID] = &model.AccountRuntime{AccountID: accBoxStop.ID, Running: true, FSMState: "STORE", Power: 200_000, TaskID: 9}
	m.mu.Unlock()

	m.handleSwarmAccountExit(accFatal.ID, "FatalAuth(Sai tài khoản hoặc mật khẩu)")
	m.mu.RLock()
	rtF := m.runtimes[accFatal.ID]
	desF := m.desiredRunning[accFatal.ID]
	errF := m.fatalErrors[accFatal.ID]
	m.mu.RUnlock()
	if desF || rtF.Running || rtF.FSMState != "ERROR" || errF != "Sai tài khoản hoặc mật khẩu" {
		t.Fatalf("FatalAuth swarm exit failed: desired=%v rt=%+v err=%q", desF, rtF, errF)
	}

	// 2. box_full under OnBoxFull="keep_farming" must NOT mark done or delete desiredRunning
	m.handleEvent(accBoxKeep.ID, protocol.EventPayload{Kind: "box_full", Message: "Rương nhà đầy"})
	gotKeep, _ := st.GetAccountByID(accBoxKeep.ID)
	m.mu.RLock()
	desKeep := m.desiredRunning[accBoxKeep.ID]
	stateKeep := m.runtimes[accBoxKeep.ID].FSMState
	m.mu.RUnlock()
	if gotKeep.Done || !desKeep || stateKeep == "DONE" {
		t.Fatalf("keep_farming box_full must not mark Done: done=%v desired=%v state=%s", gotKeep.Done, desKeep, stateKeep)
	}

	// 3. box_full under OnBoxFull="stop_at_home" MUST mark done & clear desiredRunning
	m.handleEvent(accBoxStop.ID, protocol.EventPayload{Kind: "box_full", Message: "Rương nhà đầy"})
	gotStop, _ := st.GetAccountByID(accBoxStop.ID)
	m.mu.RLock()
	desStop := m.desiredRunning[accBoxStop.ID]
	stateStop := m.runtimes[accBoxStop.ID].FSMState
	m.mu.RUnlock()
	if !gotStop.Done || desStop || stateStop != "DONE" {
		t.Fatalf("stop_at_home box_full must mark Done: done=%v desired=%v state=%s", gotStop.Done, desStop, stateStop)
	}
}

func TestAuditDailyKillNeedNv12FounderFallbackAndGoldMuleSpotRaceAndVillageSpread(t *testing.T) {
	// 1. Starter villages exempt from zone spread; farm map 9 not exempt
	if !isExemptZoneSpreadMap(0) || !isExemptZoneSpreadMap(7) || !isExemptZoneSpreadMap(14) || isExemptZoneSpreadMap(9) {
		t.Fatalf("expected villages 0/7/14 exempt and map 9 non-exempt")
	}

	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatalf("store.New: %v", err)
	}
	m := New(st, nil)
	defer m.Stop()

	founder := model.Account{ID: "f_nv12", Username: "UserF1", ServerID: "sv7", ProfileID: "prof_moc3_map12k", AccountRole: "clone"}
	sibling := model.Account{ID: "s_nv12", Username: "UserS1", ServerID: "sv7", ProfileID: "prof_moc3_map12k", AccountRole: "clone"}
	mule := model.Account{ID: "m_gold", Username: "UserM1", ServerID: "sv7", ProfileID: "prof_moc2_clan", AccountRole: "gold_mule"}
	_ = st.SaveAccounts([]model.Account{founder, sibling, mule})

	m.mu.Lock()
	m.ensureAuxMapsLocked()
	m.runtimes[founder.ID] = &model.AccountRuntime{AccountID: founder.ID, Running: true, Connected: true, CharName: "FndOne", TaskID: 12, HasClan: false, FSMState: "DAILY"}
	m.runtimes[sibling.ID] = &model.AccountRuntime{AccountID: sibling.ID, Running: true, Connected: true, CharName: "SibOne", TaskID: 12, HasClan: false, FSMState: "FARM"}
	m.runtimes[mule.ID] = &model.AccountRuntime{AccountID: mule.ID, Running: true, Connected: true, CharName: "MuleOne", TaskID: 12, HasClan: false, FSMState: "GOLD_MULE"}
	m.mu.Unlock()

	// General invariant still protects NV#12 from non-NV#12 PvP
	if !isBusyMainQuestForPvp(m.runtimes[sibling.ID]) {
		t.Fatalf("isBusyMainQuestForPvp must remain true for NV#12")
	}

	// NV#12 Founder requesting Bò Mộng PvP breaks deadlock by pairing with sibling NV#12 clone (and NEVER gold_mule)
	m.onDailyKillNeed(founder, "3|0|FndOne")
	m.mu.RLock()
	pvp := m.pvpKillSessions[founder.ID]
	m.mu.RUnlock()
	if pvp == nil || len(pvp.TargetIDs) != 1 || pvp.TargetIDs[0] != sibling.ID {
		t.Fatalf("expected NV#12 Founder to pair with sibling NV#12 clone, got %+v", pvp)
	}

	// Concurrent onGoldMuleSpot + onGoldPicked under -race must have zero data race
	m.mu.Lock()
	m.goldPumpSessions[founder.ID] = &goldPumpSession{ReceiverID: founder.ID, MuleID: mule.ID, NeedGold: 10_000}
	m.mu.Unlock()
	var wg sync.WaitGroup
	for i := 0; i < 8; i++ {
		wg.Add(2)
		go func() {
			defer wg.Done()
			m.onGoldMuleSpot(mule, founder.ID+"|1|5")
		}()
		go func() {
			defer wg.Done()
			m.mu.Lock()
			if s := m.goldPumpSessions[founder.ID]; s != nil {
				s.NeedGold += 100
			}
			m.mu.Unlock()
		}()
	}
	wg.Wait()
}
