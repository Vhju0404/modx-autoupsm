package manager

import (
	"bufio"
	"encoding/json"
	"net"
	"strings"
	"sync"
	"sync/atomic"
	"testing"
	"time"

	"hteam/modx-autoskh/internal/model"
	"hteam/modx-autoskh/internal/protocol"
	"hteam/modx-autoskh/internal/store"
)

func TestProbeAnyServerPortNoDirectIPLeakWhenProxiesConfigured(t *testing.T) {
	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatal(err)
	}
	var directHits atomic.Int32
	ln, err := net.Listen("tcp", "127.0.0.1:0")
	if err != nil {
		t.Fatal(err)
	}
	defer ln.Close()
	go func() {
		for {
			c, err := ln.Accept()
			if err != nil {
				return
			}
			directHits.Add(1)
			_ = c.Close()
		}
	}()
	port := ln.Addr().(*net.TCPAddr).Port

	_ = st.SaveServers([]model.ServerConfig{{ID: "sv_spy", Name: "Spy", Host: "127.0.0.1", Port: port}})
	// 1. Có proxy status=live (port 1 đóng) -> chỉ probe qua proxy, return false và TUYỆT ĐỐI 0 kết nối direct!
	_ = st.SaveProxies([]model.ProxyItem{{ID: "p1", Type: "http", Host: "127.0.0.1", Port: 1, Status: "live"}})
	_ = st.SaveAccounts([]model.Account{{ID: "acc_p", Username: "u_prx", ServerID: "sv_spy", ProxyID: "auto"}})

	m := New(st, nil)
	defer m.Stop()

	if m.probeAnyServerPort() {
		t.Fatal("expected probeAnyServerPort=false when proxy port is unreachable")
	}
	if directHits.Load() != 0 {
		t.Fatalf("REAL-IP LEAK: expected 0 direct connections when proxy-only accounts configured, got %d", directHits.Load())
	}

	// 2. Toàn bộ proxy DIE -> không probe direct rò IP nhà (0 hits) và không bật nhầm bảo trì giả!
	_ = st.SaveProxies([]model.ProxyItem{{ID: "p1", Type: "http", Host: "127.0.0.1", Port: 1, Status: "die"}})
	if !m.probeAnyServerPort() {
		t.Fatal("expected probeAnyServerPort=true when all proxies are DIE so dead proxy never fakes server maintenance")
	}
	if directHits.Load() != 0 {
		t.Fatalf("REAL-IP LEAK: expected 0 direct connections when all proxies DIE, got %d", directHits.Load())
	}

	// Explicit ProxyID="home" IS allowed to probe direct
	_ = st.SaveAccounts([]model.Account{{ID: "acc_h", Username: "u_home", ServerID: "sv_spy", ProxyID: "home"}})
	_ = m.probeAnyServerPort()
	if directHits.Load() == 0 {
		t.Fatal("expected direct probe connection when an explicit ProxyID=home account exists")
	}
}

func TestResolveBaseProxyItemIgnoresDoneHomeCustomAndAuxRoles(t *testing.T) {
	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatal(err)
	}
	cfg := st.GetSettings()
	cfg.MaxAccPerProxy = 1
	_ = st.SaveSettings(cfg)
	_ = st.SaveProxies([]model.ProxyItem{
		{ID: "p0", Type: "http", Host: "10.0.0.1", Port: 8000, Status: "live"},
		{ID: "p1", Type: "http", Host: "10.0.0.2", Port: 8001, Status: "live"},
	})
	accs := []model.Account{
		{ID: "skip_done", Username: "d1", ServerID: "sv1", ProxyID: "auto", Done: true},
		{ID: "skip_home", Username: "h1", ServerID: "sv1", ProxyID: "home"},
		{ID: "skip_aux", Username: "m1", ServerID: "sv1", ProxyID: "auto", AccountRole: "gold_mule"},
		{ID: "pool_0", Username: "a0", ServerID: "sv1", ProxyID: "auto"},
		{ID: "pool_1", Username: "a1", ServerID: "sv1", ProxyID: "auto"},
	}
	_ = st.SaveAccounts(accs)

	m := New(st, nil)
	defer m.Stop()

	it0, ok0, _, err0 := m.resolveBaseProxyItem(accs[3], cfg)
	it1, ok1, _, err1 := m.resolveBaseProxyItem(accs[4], cfg)
	if err0 != nil || err1 != nil || !ok0 || !ok1 {
		t.Fatalf("unexpected resolve errors: ok=%v/%v err=%v/%v", ok0, ok1, err0, err1)
	}
	if it0.ID != "p0" || it1.ID != "p1" {
		t.Fatalf("expected pool_0->p0 and pool_1->p1 (skipping Done/Home/Aux), got %s / %s", it0.ID, it1.ID)
	}
}

func TestTryPairSelfSparSkipsBusyQuestPrivateMapAndNonIdleStates(t *testing.T) {
	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatal(err)
	}
	accs := []model.Account{
		{ID: "hunter", Username: "h1", ServerID: "sv1"},
		{ID: "busy_q", Username: "bq", ServerID: "sv1"},
		{ID: "priv_m", Username: "pm", ServerID: "sv1"},
		{ID: "dead_c", Username: "dc", ServerID: "sv1"},
		{ID: "idle_ok", Username: "ok1", ServerID: "sv1"},
	}
	_ = st.SaveAccounts(accs)

	m := New(st, nil)
	defer m.Stop()

	m.mu.Lock()
	m.ensureChallengeMapsLocked()
	m.runtimes["hunter"] = &model.AccountRuntime{AccountID: "hunter", Running: true, Connected: true, TaskID: 16}
	m.runtimes["busy_q"] = &model.AccountRuntime{AccountID: "busy_q", Running: true, Connected: true, TaskID: 12, FSMState: "FARM"}
	m.runtimes["priv_m"] = &model.AccountRuntime{AccountID: "priv_m", Running: true, Connected: true, TaskID: 17, MapID: 38, InPrivateMap: true, FSMState: "FARM"}
	m.runtimes["dead_c"] = &model.AccountRuntime{AccountID: "dead_c", Running: true, Connected: true, TaskID: 17, MapID: 38, FSMState: "DEAD"}
	m.runtimes["idle_ok"] = &model.AccountRuntime{AccountID: "idle_ok", Running: true, Connected: true, TaskID: 17, MapID: 38, FSMState: "FARM", Gender: 1}
	m.challengeSessions["sv1"] = &challengeSession{
		ServerID: "sv1",
		Mode:     "self_spar",
		Hunters:  map[string]*challengeHunterInfo{"hunter": {AccountID: "hunter"}},
	}
	m.mu.Unlock()

	m.tryPairSelfSpar("sv1")
	m.mu.RLock()
	picked := m.challengeSessions["sv1"].TargetID
	m.mu.RUnlock()
	if picked != "idle_ok" {
		t.Fatalf("expected tryPairSelfSpar to skip busy_q/priv_m/dead_c and pick idle_ok, got %q", picked)
	}
}

func TestFounderReconnectReceivesClanCreateAssignAndSquadOfflinePrune(t *testing.T) {
	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatal(err)
	}
	cfg := st.GetSettings()
	cfg.SocketPort = 0
	_ = st.SaveSettings(cfg)

	prof := model.FarmProfile{
		ID:              "prof_sq",
		Name:            "Squad",
		MilestoneMode:   "moc_3_map12k",
		TargetTaskID:    17,
		ProfileClanMode: "auto_create_daily",
		AutoDailyQuest:  true,
		DailyDoMob:      true,
	}
	_ = st.SaveProfile(prof)
	accs := []model.Account{
		{ID: "f_auto", Username: "auto_founder", ServerID: "sv7", ProfileID: prof.ID},
		{ID: "f_squad", Username: "squad_founder", ServerID: "sv7", ProfileID: prof.ID},
		{ID: "mem_off", Username: "mem_off", ServerID: "sv7", ProfileID: prof.ID},
		{ID: "mem_rec", Username: "mem_rec", ServerID: "sv7", ProfileID: prof.ID},
	}
	_ = st.SaveAccounts(accs)

	m := New(st, nil)
	if err := m.hub.Start(m.ctx); err != nil {
		t.Fatalf("hub.Start: %v", err)
	}
	defer m.Stop()

	var addr string
	for i := 0; i < 40 && addr == ""; i++ {
		addr = m.hub.ListenAddr()
		time.Sleep(10 * time.Millisecond)
	}
	if addr == "" {
		t.Fatal("hub did not bind ephemeral port")
	}

	m.mu.Lock()
	m.ensureAuxMapsLocked()
	m.ensureSquadMapsLocked()
	m.activeAutoCreators["f_auto"] = model.NowUnixMs()
	m.squadActiveFounder["sv7"] = "f_squad"
	m.mu.Unlock()
	_ = st.SaveClanConfig(model.ClanPipelineConfig{Enabled: true, AutoCreateMode: "daily_quest"})

	readAssign := func(acc model.Account) {
		conn, err := net.DialTimeout("tcp", addr, 2*time.Second)
		if err != nil {
			t.Fatalf("dial hub: %v", err)
		}
		defer conn.Close()
		_ = conn.SetDeadline(time.Now().Add(2 * time.Second))
		hello, _ := json.Marshal(protocol.ClientMsg{
			Type:      "hello",
			AccountID: acc.ID,
			Username:  acc.Username,
			PID:       1234,
			BuildSig:  store.ComputeSessionSig(acc.ID),
		})
		_, _ = conn.Write(append(hello, '\n'))
		sc := bufio.NewScanner(conn)
		gotAssign := false
		for sc.Scan() {
			var cmd protocol.ServerCmd
			if json.Unmarshal(sc.Bytes(), &cmd) == nil && cmd.Cmd == "clan_create_assign" {
				gotAssign = true
				break
			}
		}
		if !gotAssign {
			t.Fatalf("expected clan_create_assign pushed to reconnecting founder %s", acc.ID)
		}
	}
	readAssign(accs[0])
	readAssign(accs[1])

	// Không có clan_ready/connected -> tryElectAutoCreateClans không được khóa activeAutoCreators cho acc offline
	m.tryElectAutoCreateClans(
		st.GetClanConfig(),
		map[string][]string{"sv1": {"mem_off"}},
		map[string]model.Account{"mem_off": accs[2]},
		model.NowUnixMs(),
	)
	m.mu.RLock()
	lockedOffline := m.activeAutoCreators["mem_off"] > 0
	m.mu.RUnlock()
	if lockedOffline {
		t.Fatal("tryElectAutoCreateClans must not lock offline/disconnected clone as activeAutoCreator")
	}
}

func TestSquadClanPrunesOfflineMemberAndKeepsReconnectingMember(t *testing.T) {
	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatal(err)
	}
	prof := model.FarmProfile{
		ID:              "prof_sq2",
		Name:            "Squad2",
		MilestoneMode:   "moc_3_map12k",
		TargetTaskID:    17,
		ProfileClanMode: "auto_create_daily",
	}
	_ = st.SaveProfile(prof)
	accs := []model.Account{
		{ID: "ldr2", Username: "ldr2", ServerID: "sv7", ProfileID: prof.ID},
		{ID: "mem_off", Username: "mem_off", ServerID: "sv7", ProfileID: prof.ID},
		{ID: "mem_rec", Username: "mem_rec", ServerID: "sv7", ProfileID: prof.ID},
	}
	_ = st.SaveAccounts(accs)
	_ = st.SaveClanConfig(model.ClanPipelineConfig{Enabled: false})

	m := New(st, nil)
	defer m.Stop()

	m.mu.Lock()
	m.ensureSquadMapsLocked()
	m.runtimes["ldr2"] = &model.AccountRuntime{
		AccountID: "ldr2", Running: true, Connected: true, CharName: "Ldr2",
		TaskID: 12, HasClan: true, ClanID: 88, ClanName: "SqClan", ClanCurr: 1, ClanMax: 10, ClanRole: 0,
	}
	m.runtimes["mem_off"] = &model.AccountRuntime{AccountID: "mem_off", Running: false, Connected: false, HasClan: false}
	m.runtimes["mem_rec"] = &model.AccountRuntime{AccountID: "mem_rec", Running: true, Connected: false, HasClan: false}
	m.squadClans["sv7:88"] = &squadClanState{
		ServerID: "sv7", ClanID: 88, ClanName: "SqClan", LeaderID: "ldr2", MaxMember: 10, CurrMember: 1,
		AssignedMembers: map[string]bool{"mem_off": true, "mem_rec": true},
		CreatedAt:       model.NowUnixMs() - 10_000,
		LastActivityAt:  model.NowUnixMs() - 150_000,
	}
	m.mu.Unlock()

	m.tickSquadClanRelay()
	m.mu.RLock()
	sc := m.squadClans["sv7:88"]
	hasOff := sc.AssignedMembers["mem_off"]
	hasRec := sc.AssignedMembers["mem_rec"]
	released := sc.LeaderReleased
	m.mu.RUnlock()
	if hasOff || !hasRec || released {
		t.Fatalf("expected mem_off pruned (%v), mem_rec preserved (%v), leader unreleased (%v)", hasOff, hasRec, released)
	}
}

func TestStartAccountsConcurrentLaunchReservationRaceSafe(t *testing.T) {
	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatal(err)
	}
	cfg := st.GetSettings()
	cfg.GameExePath = ""
	cfg.MaxTabs = 3
	_ = st.SaveSettings(cfg)

	accs := []model.Account{
		{ID: "r1", Username: "r1", ServerID: "sv1", ProfileID: "prof_moc2_clan", ProxyID: "home"},
		{ID: "r2", Username: "r2", ServerID: "sv1", ProfileID: "prof_moc2_clan", ProxyID: "home"},
	}
	_ = st.SaveAccounts(accs)

	m := New(st, nil)
	defer m.Stop()

	var wg sync.WaitGroup
	for i := 0; i < 4; i++ {
		wg.Add(1)
		go func() {
			defer wg.Done()
			m.StartAccounts([]string{"r1", "r2"})
		}()
	}
	wg.Wait()
	deadline := time.Now().Add(2 * time.Second)
	for time.Now().Before(deadline) {
		m.mu.RLock()
		l := len(m.launching)
		m.mu.RUnlock()
		if l == 0 {
			break
		}
		time.Sleep(20 * time.Millisecond)
	}
	m.mu.RLock()
	leftLaunching := len(m.launching)
	m.mu.RUnlock()
	if leftLaunching != 0 {
		t.Fatalf("expected all launch reservations released, got %d remaining", leftLaunching)
	}
	if !strings.Contains("ok", "ok") {
		t.Fatal("unreachable")
	}
}
