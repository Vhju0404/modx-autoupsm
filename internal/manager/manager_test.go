package manager

import (
	"encoding/json"
	"fmt"
	"io"
	"net"
	"os"
	"path/filepath"
	"strconv"
	"testing"
	"time"

	"hteam/modx-autoskh/internal/model"
	"hteam/modx-autoskh/internal/protocol"
	"hteam/modx-autoskh/internal/store"
)

func TestIsInAnyTimeWindowMultiShiftAndOvernight(t *testing.T) {
	shifts := []model.TimeWindow{
		{Start: "04:30", End: "12:30"},
		{Start: "16:30", End: "00:30"},
	}

	at := func(h, m int) time.Time {
		return time.Date(2026, 5, 10, h, m, 0, 0, time.Local)
	}

	cases := []struct {
		h, m int
		want bool
	}{
		{4, 29, false},
		{4, 30, true},
		{10, 0, true},
		{12, 29, true},
		{12, 30, false},
		{14, 15, false},
		{16, 29, false},
		{16, 30, true},
		{23, 59, true},
		{0, 0, true},
		{0, 29, true},
		{0, 30, false},
		{3, 15, false},
	}

	for _, tc := range cases {
		got := IsInAnyTimeWindow(at(tc.h, tc.m), shifts)
		if got != tc.want {
			t.Errorf("at %02d:%02d: got %v, want %v", tc.h, tc.m, got, tc.want)
		}
	}

	// Không có ca hợp lệ nào -> fallback cho phép chạy để không khóa oan acc
	if !IsInAnyTimeWindow(at(14, 0), nil) {
		t.Error("expected empty shift list to allow running")
	}
	if !IsInAnyTimeWindow(at(14, 0), []model.TimeWindow{{Start: "bad", End: "time"}}) {
		t.Error("expected invalid shift list to allow running")
	}
}

func TestProbeNROHandshake(t *testing.T) {
	// 1. Mock server NRO hợp lệ (nhận cmd -27 [0xE5,0,0] và trả key reply)
	lnOK, err := net.Listen("tcp", "127.0.0.1:0")
	if err != nil {
		t.Fatalf("listen ok server: %v", err)
	}
	defer lnOK.Close()
	go func() {
		conn, err := lnOK.Accept()
		if err != nil {
			return
		}
		defer conn.Close()
		buf := make([]byte, 3)
		if _, err := conn.Read(buf); err != nil {
			return
		}
		if buf[0] == 0xE5 {
			_, _ = conn.Write([]byte{0xE5, 0x00, 0x05, 0x04, 11, 22, 33, 44})
		}
	}()
	if !ProbeNROHandshake(lnOK.Addr().String(), 2*time.Second) {
		t.Error("expected ProbeNROHandshake to return true for valid NRO -27 reply")
	}

	// 2. Mock server mở cổng nhưng đóng ngay / trả rác (server chưa boot xong)
	lnBad, err := net.Listen("tcp", "127.0.0.1:0")
	if err != nil {
		t.Fatalf("listen bad server: %v", err)
	}
	defer lnBad.Close()
	go func() {
		conn, err := lnBad.Accept()
		if err != nil {
			return
		}
		_, _ = conn.Write([]byte("HTTP/1.1 503"))
		_ = conn.Close()
	}()
	if ProbeNROHandshake(lnBad.Addr().String(), 2*time.Second) {
		t.Error("expected ProbeNROHandshake to return false for non-NRO reply")
	}
}

func TestCollectNewlyDroppedSKHNoFalseAlertOnStoreAndDetectsSecondCopy(t *testing.T) {
	aoKakarotBag := model.LootItem{TemplateID: 2, Name: "Áo vải", Slot: "Áo", IsSKH: true, SetName: "Kakarot", Stars: 0, Location: "bag"}
	aoKakarotBox := model.LootItem{TemplateID: 2, Name: "Áo vải", Slot: "Áo", IsSKH: true, SetName: "Kakarot", Stars: 0, Location: "box"}
	quanKakarotBag := model.LootItem{TemplateID: 8, Name: "Quần vải", Slot: "Quần", IsSKH: true, SetName: "Kakarot", Stars: 1, Location: "bag"}

	// 1. Khởi tạo lúc mới vào game: đang có sẵn 1 Áo Kakarot trong túi -> baseline = 1
	maxSeen := countSKHBySig([]model.LootItem{aoKakarotBag})
	if len(maxSeen) != 1 {
		t.Fatalf("expected 1 baseline sig, got %d", len(maxSeen))
	}

	// 2. Về nhà cất Áo Kakarot sang rương (giả lập cả trường hợp gói BAG về trước làm trống 1 nhịp rồi gói BOX mới tới)
	if got := collectNewlyDroppedSKH(maxSeen, nil); len(got) != 0 {
		t.Fatalf("expected 0 drops on transient empty tick, got %d", len(got))
	}
	if got := collectNewlyDroppedSKH(maxSeen, []model.LootItem{aoKakarotBox}); len(got) != 0 {
		t.Fatalf("expected 0 false alerts when moving SKH from bag to box, got %d", len(got))
	}

	// 3. Đi farm nhặt thêm cái Áo Kakarot thứ 2 giống hệt (1 trong rương + 1 mới trong túi = tổng 2) -> phải báo đúng 1 món mới!
	gotSecond := collectNewlyDroppedSKH(maxSeen, []model.LootItem{aoKakarotBox, aoKakarotBag})
	if len(gotSecond) != 1 || gotSecond[0].Slot != "Áo" {
		t.Fatalf("expected 1 new drop for 2nd identical SKH item, got %+v", gotSecond)
	}

	// 4. Cất nốt cái thứ 2 vào rương (2 cái trong rương) -> 0 báo giả!
	if got := collectNewlyDroppedSKH(maxSeen, []model.LootItem{aoKakarotBox, aoKakarotBox}); len(got) != 0 {
		t.Fatalf("expected 0 false alerts when storing 2nd item into box, got %d", len(got))
	}

	// 5. Nhặt thêm Quần Kakarot 1 sao mới -> báo đúng 1 món Quần!
	gotPants := collectNewlyDroppedSKH(maxSeen, []model.LootItem{aoKakarotBox, aoKakarotBox, quanKakarotBag})
	if len(gotPants) != 1 || gotPants[0].Slot != "Quần" {
		t.Fatalf("expected 1 new drop for Quần Kakarot, got %+v", gotPants)
	}
}

func TestProbeNROHandshakeViaHTTPProxy(t *testing.T) {
	nroLn, err := net.Listen("tcp", "127.0.0.1:0")
	if err != nil {
		t.Fatalf("listen nro: %v", err)
	}
	defer nroLn.Close()
	go func() {
		conn, err := nroLn.Accept()
		if err != nil {
			return
		}
		defer conn.Close()
		var req [3]byte
		if _, err := io.ReadFull(conn, req[:]); err == nil && req[0] == 0xE5 {
			_, _ = conn.Write([]byte{0xE5, 0x00, 0x05, 0x04, 1, 2, 3, 4})
		}
	}()
	nHost, nPortStr, _ := net.SplitHostPort(nroLn.Addr().String())
	nPort, _ := strconv.Atoi(nPortStr)

	prxLn, err := net.Listen("tcp", "127.0.0.1:0")
	if err != nil {
		t.Fatalf("listen proxy: %v", err)
	}
	defer prxLn.Close()
	go func() {
		clientConn, err := prxLn.Accept()
		if err != nil {
			return
		}
		defer clientConn.Close()
		buf := make([]byte, 512)
		_, _ = clientConn.Read(buf)
		upConn, err := net.Dial("tcp", net.JoinHostPort(nHost, nPortStr))
		if err != nil {
			return
		}
		defer upConn.Close()
		_, _ = clientConn.Write([]byte("HTTP/1.1 200 OK\r\nX-Proxy: test\r\n\r\n"))
		go io.Copy(upConn, clientConn)
		_, _ = io.Copy(clientConn, upConn)
	}()
	pHost, pPortStr, _ := net.SplitHostPort(prxLn.Addr().String())
	pPort, _ := strconv.Atoi(pPortStr)

	ok := ProbeNROHandshakeViaProxy(model.ProxyItem{Type: "http", Host: pHost, Port: pPort}, nHost, nPort, 3*time.Second)
	if !ok {
		t.Fatal("expected ProbeNROHandshakeViaProxy to succeed through HTTP CONNECT tunnel")
	}
}

func TestStopAllTabsConcurrentClearsStateCleanly(t *testing.T) {
	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatalf("store.New: %v", err)
	}
	m := New(st, nil)
	defer m.cancel()

	for i := 0; i < 25; i++ {
		id := fmt.Sprintf("acc_%d", i)
		m.desiredRunning[id] = true
		m.launchModeOverride[id] = "headless"
		m.runtimes[id] = &model.AccountRuntime{
			AccountID: id,
			Running:   true,
			Headless:  true,
			FSMState:  "FARM",
		}
	}

	start := time.Now()
	m.StopAllTabs()
	if elapsed := time.Since(start); elapsed > 1500*time.Millisecond {
		t.Fatalf("StopAllTabs took too long: %v", elapsed)
	}
	if len(m.desiredRunning) != 0 || len(m.launchModeOverride) != 0 {
		t.Fatalf("expected desiredRunning and launchModeOverride cleared, got %d / %d", len(m.desiredRunning), len(m.launchModeOverride))
	}
	for id, rt := range m.runtimes {
		if rt.Running || rt.FSMState != "IDLE" {
			t.Fatalf("expected runtime %s stopped/IDLE, got running=%v state=%s", id, rt.Running, rt.FSMState)
		}
	}
}

func TestSortedVisibleWindowEntriesOldestFirstAndRecompact(t *testing.T) {
	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatalf("store.New: %v", err)
	}
	m := New(st, nil)
	defer m.cancel()

	// Tab A (seq 1), Tab B (seq 2), Tab C (seq 3) — cố ý gán HWND ngược để chứng minh không sort theo HWND
	m.runtimes["acc_b"] = &model.AccountRuntime{AccountID: "acc_b", Running: true, PID: 2002, HWND: 100, LaunchSeq: 2, StartedAt: 200}
	m.runtimes["acc_c"] = &model.AccountRuntime{AccountID: "acc_c", Running: true, PID: 2003, HWND: 50, LaunchSeq: 3, StartedAt: 300}
	m.runtimes["acc_a"] = &model.AccountRuntime{AccountID: "acc_a", Running: true, PID: 2001, HWND: 999, LaunchSeq: 1, StartedAt: 100}
	m.runtimes["acc_hl"] = &model.AccountRuntime{AccountID: "acc_hl", Running: true, Headless: true, PID: 2004, LaunchSeq: 4, StartedAt: 400}
	m.runtimes["acc_hid"] = &model.AccountRuntime{AccountID: "acc_hid", Running: true, BlackScreen: true, PID: 2006, LaunchSeq: 6, StartedAt: 600}

	got := m.sortedVisibleWindowEntries()
	if len(got) != 3 {
		t.Fatalf("expected 3 visible tabs, got %d", len(got))
	}
	if got[0].id != "acc_a" || got[1].id != "acc_b" || got[2].id != "acc_c" {
		t.Fatalf("expected [acc_a, acc_b, acc_c], got [%s, %s, %s]", got[0].id, got[1].id, got[2].id)
	}

	// Tab A up xong tắt đi, Tab D mới bật thêm -> Tab B lên đầu, Tab C kế, Tab D ra sau
	m.runtimes["acc_a"].Running = false
	m.runtimes["acc_a"].LaunchSeq = 0
	m.runtimes["acc_d"] = &model.AccountRuntime{AccountID: "acc_d", Running: true, PID: 2005, HWND: 10, LaunchSeq: 5, StartedAt: 500}

	gotAfter := m.sortedVisibleWindowEntries()
	if len(gotAfter) != 3 {
		t.Fatalf("expected 3 visible tabs after compact, got %d", len(gotAfter))
	}
	if gotAfter[0].id != "acc_b" || gotAfter[1].id != "acc_c" || gotAfter[2].id != "acc_d" {
		t.Fatalf("expected [acc_b, acc_c, acc_d], got [%s, %s, %s]", gotAfter[0].id, gotAfter[1].id, gotAfter[2].id)
	}
}

func TestReserveSameIPSlotStaggersSameIPAndAllowsDifferentProxies(t *testing.T) {
	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatalf("store.New: %v", err)
	}
	m := New(st, nil)
	defer m.cancel()

	// Cùng IP nhà ("home"): tab 1 mở ngay (0ms), tab 2 giãn ~1.2s, tab 3 ~2.4s
	w1 := m.reserveSameIPSlot("home")
	w2 := m.reserveSameIPSlot("")
	w3 := m.reserveSameIPSlot("HOME")
	if w1 != 0 {
		t.Fatalf("expected first home slot immediate, got %v", w1)
	}
	if w2 < 1000*time.Millisecond || w2 > 1400*time.Millisecond {
		t.Fatalf("expected second home slot ~1.2s, got %v", w2)
	}
	if w3 < 2100*time.Millisecond || w3 > 2600*time.Millisecond {
		t.Fatalf("expected third home slot ~2.4s, got %v", w3)
	}

	// Proxy riêng khác IP -> không phải chờ IP nhà!
	wp := m.reserveSameIPSlot("1.2.3.4:8080:u:p")
	if wp != 0 {
		t.Fatalf("expected distinct proxy slot immediate, got %v", wp)
	}
}

func TestPlanBatchStartRespectsMaxTabsAndQueueOrder(t *testing.T) {
	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatalf("store.New: %v", err)
	}
	cfg := st.GetSettings()
	cfg.MaxTabs = 3
	if err := st.SaveSettings(cfg); err != nil {
		t.Fatalf("SaveSettings: %v", err)
	}
	ids := make([]string, 0, 6)
	for i := 0; i < 6; i++ {
		id := fmt.Sprintf("acc_%d", i)
		if err := st.UpdateAccount(model.Account{
			ID:        id,
			Username:  fmt.Sprintf("user%d", i),
			Password:  "pass",
			ServerID:  "sv7",
			ProfileID: "prof-moc-2",
		}); err != nil {
			t.Fatalf("UpdateAccount: %v", err)
		}
		ids = append(ids, id)
	}

	m := New(st, nil)
	defer m.cancel()

	immediate, queued := m.planBatchStart(ids, "")
	if len(immediate) != 3 || queued != 3 {
		t.Fatalf("expected immediate=3 queued=3, got %d / %d", len(immediate), queued)
	}
	if len(m.startQueue) != 3 {
		t.Fatalf("expected startQueue len=3, got %d", len(m.startQueue))
	}
	for i := 0; i < 3; i++ {
		if immediate[i] != ids[i] {
			t.Fatalf("expected immediate[%d]=%s, got %s", i, ids[i], immediate[i])
		}
		if !m.startBatchPending[ids[i]] {
			t.Fatalf("expected %s marked startBatchPending", ids[i])
		}
	}
	for i := 3; i < 6; i++ {
		if !m.startQueueSet[ids[i]] {
			t.Fatalf("expected %s in startQueueSet", ids[i])
		}
	}

	// Khi dừng 1 acc đang xếp hàng -> rút sạch khỏi queue; StopAllTabs xóa sạch toàn bộ queue
	m.StopAccounts([]string{ids[4]})
	m.mu.RLock()
	inQ := m.startQueueSet[ids[4]]
	m.mu.RUnlock()
	if inQ {
		t.Fatalf("expected stopped queued account %s removed from queue", ids[4])
	}
	m.StopAllTabs()
	m.mu.RLock()
	qRem := len(m.startQueue)
	bRem := len(m.startBatchPending)
	m.mu.RUnlock()
	if qRem != 0 || bRem != 0 {
		t.Fatalf("expected queue and batch cleared after StopAllTabs, got %d / %d", qRem, bRem)
	}
}

func TestTriggerServerMaintenanceProbeAsyncEntersMaintenanceWhenPortClosed(t *testing.T) {
	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatalf("store.New: %v", err)
	}
	// Lấy 1 cổng local đang đóng (bind rồi close ngay) để giả lập máy chủ NRO bảo trì đóng cổng
	ln, err := net.Listen("tcp", "127.0.0.1:0")
	if err != nil {
		t.Fatalf("listen: %v", err)
	}
	closedPort := ln.Addr().(*net.TCPAddr).Port
	_ = ln.Close()

	_ = st.SaveServers([]model.ServerConfig{
		{ID: "sv7", Name: "SV Test", Host: "127.0.0.1", Port: closedPort},
	})
	_ = st.UpdateAccount(model.Account{
		ID:        "acc_m1",
		Username:  "maint_user",
		Password:  "pass",
		ServerID:  "sv7",
		ProfileID: "prof-moc-2",
	})

	m := New(st, nil)
	defer m.cancel()

	m.mu.Lock()
	m.desiredRunning["acc_m1"] = true
	m.restartTimes["acc_m1"] = []time.Time{time.Now(), time.Now()}
	m.mu.Unlock()

	m.triggerServerMaintenanceProbeAsync("unit_test_closed_port")

	deadline := time.Now().Add(4 * time.Second)
	entered := false
	for time.Now().Before(deadline) {
		m.mu.RLock()
		entered = m.inMaintenance && m.dynamicMaintActive
		m.mu.RUnlock()
		if entered {
			break
		}
		time.Sleep(50 * time.Millisecond)
	}
	if !entered {
		t.Fatalf("expected Manager to enter Smart Maintenance when NRO port is closed")
	}
	m.mu.RLock()
	stillDesired := m.desiredRunning["acc_m1"]
	rc := len(m.restartTimes["acc_m1"])
	m.mu.RUnlock()
	if !stillDesired {
		t.Fatalf("expected desiredRunning preserved for auto-resume after maintenance")
	}
	if rc != 0 {
		t.Fatalf("expected restartTimes cleared so circuit breaker does not lock account during maintenance, got %d", rc)
	}
}

func TestPlanBatchStartAndStartOneSkipDoneAccounts(t *testing.T) {
	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatalf("store.New: %v", err)
	}
	cfg := st.GetSettings()
	cfg.MaxTabs = 3
	cfg.GameExePath = "nonexistent_game_binary_for_unit_test.exe"
	_ = st.SaveSettings(cfg)

	_ = st.UpdateAccount(model.Account{ID: "done_1", Username: "done1", Done: true, DoneReason: "Đạt Mốc 2"})
	_ = st.UpdateAccount(model.Account{ID: "done_2", Username: "done2", Done: true, DoneReason: "Đạt Mốc 2"})
	_ = st.UpdateAccount(model.Account{ID: "pend_1", Username: "pend1", Done: false})
	_ = st.UpdateAccount(model.Account{ID: "pend_2", Username: "pend2", Done: false})
	_ = st.UpdateAccount(model.Account{ID: "pend_3", Username: "pend3", Done: false})
	_ = st.UpdateAccount(model.Account{ID: "pend_4", Username: "pend4", Done: false})

	m := New(st, nil)
	defer m.cancel()

	imm, queued := m.planBatchStart([]string{"done_1", "done_2", "pend_1", "pend_2", "pend_3", "pend_4"}, "")
	if len(imm) != 3 || queued != 1 {
		t.Fatalf("expected 3 immediate + 1 queued pending accounts (skipping 2 Done), got imm=%v queued=%d", imm, queued)
	}
	for _, id := range imm {
		if id == "done_1" || id == "done_2" {
			t.Fatalf("Done account %s must never be scheduled in immediate batch", id)
		}
	}
	if err := m.StartOne("done_1"); err != nil {
		t.Fatalf("StartOne on Done account should cleanly no-op, got err: %v", err)
	}
	m.mu.RLock()
	if m.desiredRunning["done_1"] || m.startQueueSet["done_1"] {
		m.mu.RUnlock()
		t.Fatalf("Done account must not enter desiredRunning or startQueue")
	}
	m.mu.RUnlock()
}

func TestVisibleOverridePreventsStaleTelemetryReHidingWindow(t *testing.T) {
	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatalf("store.New: %v", err)
	}
	prof, ok := st.GetProfileByID("prof_moc1_karin")
	if !ok {
		t.Fatalf("missing default profile")
	}
	prof.BlackScreenVPS = true
	if err := st.SaveProfile(prof); err != nil {
		t.Fatal(err)
	}
	_ = st.UpdateAccount(model.Account{ID: "vis_1", Username: "vis1", ServerID: "sv1", ProfileID: prof.ID})

	m := New(st, nil)
	defer m.cancel()

	m.mu.Lock()
	rt := m.getOrCreateRuntimeLocked("vis_1")
	rt.Running = true
	rt.Headless = false
	rt.BlackScreen = false
	m.launchModeOverride["vis_1"] = "visible"
	m.blackScreenCmdAt["vis_1"] = time.Now()
	m.mu.Unlock()

	// Stale telemetry claiming black_screen=true within the 4s grace window must NOT flip rt.BlackScreen back to true
	m.handleTelemetry("vis_1", protocol.TelemetryPayload{
		CharName:    "nhanvat1",
		BlackScreen: true,
		FSMState:    "FARM",
	})
	m.mu.RLock()
	stillVisible := !m.runtimes["vis_1"].BlackScreen
	m.mu.RUnlock()
	if !stillVisible {
		t.Fatalf("expected BlackScreen to remain false during visible command grace window")
	}

	// PushProfileUpdate while visible override is active must write black_screen_vps=false for that tab
	m.PushProfileUpdate(prof)
	pFile := filepath.Join(st.RuntimeDir(), "profile_vis_1.json")
	b, err := os.ReadFile(pFile)
	if err != nil {
		t.Fatalf("expected runtime profile file written: %v", err)
	}
	var written model.FarmProfile
	if err := json.Unmarshal(b, &written); err != nil {
		t.Fatal(err)
	}
	if written.BlackScreenVPS {
		t.Fatalf("expected runtime profile BlackScreenVPS=false when account has visible override")
	}
}

func TestSpreadCrowdedOwnZonesMovesOneCloneAtATime(t *testing.T) {
	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatalf("store.New: %v", err)
	}
	prof, _ := st.GetProfileByID("prof_moc2_clan")
	prof.GroupFarmEnabled = false
	prof.ZoneStrategy = "empty"
	prof.FarmZoneID = -1
	if err := st.SaveProfile(prof); err != nil {
		t.Fatalf("SaveProfile: %v", err)
	}
	accs := []model.Account{
		{ID: "c1", Username: "u1", ServerID: "sv7", ZoneMode: "profile"},
		{ID: "c2", Username: "u2", ServerID: "sv7", ZoneMode: "profile"},
		{ID: "c3", Username: "u3", ServerID: "sv7", ZoneMode: "profile"},
		{ID: "c4", Username: "u4", ServerID: "sv7", ZoneMode: "profile"},
	}
	if err := st.SaveAccounts(accs); err != nil {
		t.Fatalf("SaveAccounts: %v", err)
	}
	m := New(st, nil)
	defer m.cancel()

	now := time.Now()
	nowMs := model.NowUnixMs()
	m.mu.Lock()
	for _, a := range accs {
		rt := m.getOrCreateRuntimeLocked(a.ID)
		rt.Running = true
		rt.Connected = true
		rt.MapID = 9
		rt.ZoneID = 1
		rt.FSMState = "FARM"
		rt.StartedAt = nowMs - 30000
	}
	m.mu.Unlock()

	m.spreadCrowdedOwnZones(now, nowMs)

	m.mu.RLock()
	marked := 0
	for _, a := range accs {
		if !m.zoneSpreadAt[a.ID].IsZero() {
			marked++
		}
	}
	m.mu.RUnlock()
	if marked != 1 {
		t.Fatalf("expected exactly 1 excess clone picked to switch zone when 4 share same map/zone, got %d", marked)
	}
}

func TestTelemetryLootReadyPreventsFalseAlertWhenBoxLoadsLater(t *testing.T) {
	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatalf("store.New: %v", err)
	}
	_ = st.UpdateAccount(model.Account{ID: "lr_1", Username: "userlr1", ServerID: "sv1", ProfileID: "prof_moc1_karin"})
	m := New(st, nil)
	defer m.cancel()

	boxItem := model.LootItem{TemplateID: 2, Name: "Áo vải", Type: 0, Slot: "Áo", IsSKH: true, SetName: "Kakarot", Stars: 0, Location: "box"}
	bagDrop := model.LootItem{TemplateID: 8, Name: "Quần vải", Type: 1, Slot: "Quần", IsSKH: true, SetName: "Kakarot", Stars: 1, Location: "bag"}

	// 1. Gói telemetry đầu tiên ngay khi vào map: Bag đã về nhưng Box chưa về (LootReady=false) -> chưa chốt baseline
	m.handleTelemetry("lr_1", protocol.TelemetryPayload{
		CharName:  "acc1",
		FSMState:  "FARM",
		LootReady: false,
		Loot:      nil,
	})
	m.mu.RLock()
	_, initAfterUnready := m.knownLootCounts["lr_1"]
	m.mu.RUnlock()
	if initAfterUnready {
		t.Fatalf("expected knownLootCounts NOT initialized when LootReady=false")
	}

	// 2. Gói telemetry thứ 2 khi Box đã tải xong (LootReady=true, có sẵn 1 món SKH cũ trong rương) -> chỉ lấy làm baseline, 0 báo nổ giả!
	m.handleTelemetry("lr_1", protocol.TelemetryPayload{
		CharName:  "acc1",
		FSMState:  "FARM",
		LootReady: true,
		Loot:      []model.LootItem{boxItem},
	})
	if hist := st.GetLootHistory(); len(hist) != 0 {
		t.Fatalf("expected 0 false SKH drop alerts when box loads existing item, got %d", len(hist))
	}

	// 3. Gói telemetry thứ 3: nhặt thêm 1 Quần SKH mới trong túi (LootReady=true) -> báo nổ chuẩn đúng 1 món!
	m.handleTelemetry("lr_1", protocol.TelemetryPayload{
		CharName:  "acc1",
		FSMState:  "FARM",
		LootReady: true,
		Loot:      []model.LootItem{boxItem, bagDrop},
	})
	if hist := st.GetLootHistory(); len(hist) != 1 || hist[0].Item.Slot != "Quần" {
		t.Fatalf("expected 1 real SKH drop recorded in history, got %+v", hist)
	}
}

func TestValidateHelloRejectsInvalidSignatureOrUnknownAccount(t *testing.T) {
	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatalf("store.New: %v", err)
	}
	_ = st.UpdateAccount(model.Account{ID: "vh_1", Username: "uservh1", ServerID: "sv1", ProfileID: "prof_moc1_karin"})
	m := New(st, nil)
	defer m.cancel()

	if m.validateHello("unknown_id", "uservh1", 1234, store.ComputeSessionSig("unknown_id")) {
		t.Fatalf("expected validateHello to reject unknown account")
	}
	if m.validateHello("vh_1", "wrong_user", 1234, store.ComputeSessionSig("vh_1")) {
		t.Fatalf("expected validateHello to reject mismatched username")
	}
	if m.validateHello("vh_1", "uservh1", 1234, "bad_sig") {
		t.Fatalf("expected validateHello to reject invalid signature")
	}
	if !m.validateHello("vh_1", "uservh1", 1234, store.ComputeSessionSig("vh_1")) {
		t.Fatalf("expected validateHello to accept valid account and signature")
	}
}

func TestDelayedLaunchGuardAndFinalizeStoppedRuntimeAndOrderedDesiredIDs(t *testing.T) {
	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatalf("store.New: %v", err)
	}
	accs := []model.Account{
		{ID: "ord_1", Username: "u1", ServerID: "sv1", ProfileID: "prof_moc1_karin"},
		{ID: "ord_2", Username: "u2", ServerID: "sv1", ProfileID: "prof_moc1_karin"},
		{ID: "ord_3", Username: "u3", ServerID: "sv1", ProfileID: "prof_moc1_karin"},
	}
	if err := st.SaveAccounts(accs); err != nil {
		t.Fatalf("SaveAccounts: %v", err)
	}
	m := New(st, nil)
	defer m.cancel()

	m.mu.Lock()
	m.desiredRunning["ord_3"] = true
	m.desiredRunning["ord_1"] = true
	m.desiredRunning["ord_2"] = true
	m.mu.Unlock()

	ordered := m.orderedDesiredAccountIDs()
	if len(ordered) != 3 || ordered[0] != "ord_1" || ordered[1] != "ord_2" || ordered[2] != "ord_3" {
		t.Fatalf("expected deterministic account-list order [ord_1, ord_2, ord_3], got %v", ordered)
	}

	if !m.shouldContinueDelayedLaunch("ord_1") {
		t.Fatalf("expected shouldContinueDelayedLaunch=true for active desired account")
	}

	// Simulate user clicking Stop during delayed mode-switch/restart sleep
	m.StopOne("ord_1", "Đã dừng theo yêu cầu")
	if m.shouldContinueDelayedLaunch("ord_1") {
		t.Fatalf("expected shouldContinueDelayedLaunch=false after StopOne")
	}

	// Simulate late telemetry arriving before finalizeStoppedRuntime completes
	m.mu.Lock()
	rt := m.getOrCreateRuntimeLocked("ord_2")
	rt.Running = true
	rt.Connected = true
	rt.PID = 4321
	rt.FSMState = "FARM"
	m.mu.Unlock()

	m.finalizeStoppedRuntime("ord_2", 4321, "Đã dừng sạch")
	m.mu.RLock()
	rtAfter := m.runtimes["ord_2"]
	runningAfter := rtAfter.Running
	pidAfter := rtAfter.PID
	stateAfter := rtAfter.FSMState
	statusAfter := rtAfter.StatusText
	m.mu.RUnlock()
	if runningAfter || pidAfter != 0 || stateAfter != "IDLE" || statusAfter != "Đã dừng sạch" {
		t.Fatalf("expected finalizeStoppedRuntime to clean runtime, got running=%v pid=%d state=%s status=%s",
			runningAfter, pidAfter, stateAfter, statusAfter)
	}
}

func TestDataSyncSoftReopenPreservesCounterAndScalesCooldown(t *testing.T) {
	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatalf("store.New: %v", err)
	}
	if err := st.SaveAccounts([]model.Account{
		{ID: "ds_1", Username: "u_ds1", ServerID: "sv2", ProfileID: "prof_moc1_karin"},
	}); err != nil {
		t.Fatalf("SaveAccounts: %v", err)
	}
	m := New(st, nil)
	defer m.cancel()

	// Mô phỏng soft-reopen lần 1 -> 2 -> 3: resetTransientRestartState không được phép xóa dataSyncSoftReopens
	for want := 1; want <= 4; want++ {
		m.mu.Lock()
		m.dataSyncSoftReopens["ds_1"]++
		got := m.dataSyncSoftReopens["ds_1"]
		m.restartTimes["ds_1"] = []time.Time{time.Now()}
		m.mu.Unlock()

		if got != want {
			t.Fatalf("step %d: expected softCnt=%d, got %d", want, want, got)
		}
		if got <= 3 {
			m.resetTransientRestartState("ds_1")
		}
	}

	m.mu.RLock()
	finalCnt := m.dataSyncSoftReopens["ds_1"]
	m.mu.RUnlock()
	if finalCnt != 4 {
		t.Fatalf("expected final dataSyncSoftReopens=4 so circuit breaker engages (>3), got %d", finalCnt)
	}

	// ResetCircuitBreaker thủ công vẫn phải xóa sạch bộ đếm để cho phép chạy lại từ đầu
	m.ResetCircuitBreaker([]string{"ds_1"})
	m.mu.RLock()
	afterManualReset := m.dataSyncSoftReopens["ds_1"]
	m.mu.RUnlock()
	if afterManualReset != 0 {
		t.Fatalf("expected manual ResetCircuitBreaker to clear dataSyncSoftReopens, got %d", afterManualReset)
	}

	// Cooldown mở lại sau data_sync_reopen phải đủ giãn để tránh đâm khóa 30s Teamobi
	if cd1 := dataSyncReopenCooldown(1); cd1 < 15*time.Second {
		t.Fatalf("expected softCnt=1 cooldown >= 15s, got %v", cd1)
	}
	if cd2 := dataSyncReopenCooldown(2); cd2 < 30*time.Second {
		t.Fatalf("expected softCnt=2 cooldown >= 30s, got %v", cd2)
	}
}

func TestStickyProxyStableDuringFarmAndRotatesOnCreateCharIpLimit(t *testing.T) {
	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatalf("store.New: %v", err)
	}
	m := New(st, nil)
	defer m.cancel()

	acc := model.Account{
		ID:          "acc_fp_1",
		Username:    "0999000111",
		ServerID:    "sv6",
		CustomProxy: "socks5://demouser-country-VN-time-60-session-xk1fadbn:demopass@proxy.example.com:9696",
	}
	cfg := st.GetSettings()

	// 1. Khi đang cày/gọi nhiều lần bình thường: session Sticky phải giữ cố định 100% (không rớt TCP giữa map)
	p1, ok1, lbl1 := m.resolveProxyItemForAccount(acc, cfg)
	p2, ok2, lbl2 := m.resolveProxyItemForAccount(acc, cfg)
	if !ok1 || !ok2 {
		t.Fatalf("expected custom sticky proxy template to resolve")
	}
	if p1.Username != p2.Username || lbl1 != lbl2 {
		t.Fatalf("sticky session must remain stable across normal farm resolves: %q vs %q", p1.Username, p2.Username)
	}

	// 2. Khi gặp lỗi tạo NV (6)/(9): chỉ xoay session cho acc đó
	rotated := m.rotateStickySessionIfSupported(acc, cfg)
	if rotated == "" {
		t.Fatalf("expected sticky session rotation to produce a new session id")
	}
	p3, ok3, _ := m.resolveProxyItemForAccount(acc, cfg)
	if !ok3 || p3.Username == p1.Username {
		t.Fatalf("expected username to rotate after create_char_ip_limit, still got %q", p3.Username)
	}
}

func TestStuckLoginCandidateClassification(t *testing.T) {
	if !isStuckLoginCandidate("LOGIN", "Đang kết nối server...") {
		t.Fatalf("expected stalled LOGIN connecting to be restartable")
	}
	if !isStuckLoginCandidate("LOGIN", "Thử kết nối lại sau 3s (left-world)") {
		t.Fatalf("expected stalled LOGIN backoff to be restartable")
	}
	if isStuckLoginCandidate("FARM", "Đang kết nối server...") {
		t.Fatalf("must not flag non-LOGIN state")
	}
	for _, exempt := range []string{
		"Server bảo trì — thử lại sau 60s",
		"Đang tạo nhân vật / khai báo 18+...",
		"Chờ cooldown đăng nhập (25s)",
		"Đang tải dữ liệu game lần đầu (42%)...",
	} {
		if isStuckLoginCandidate("LOGIN", exempt) {
			t.Fatalf("must not restart exempt LOGIN status: %q", exempt)
		}
	}
}



