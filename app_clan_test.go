package main

import (
	"bufio"
	"encoding/json"
	"fmt"
	"net"
	"strings"
	"sync"
	"testing"
	"time"

	"hteam/modx-autoskh/internal/model"
	"hteam/modx-autoskh/internal/store"
)

func dialFakeClient(t *testing.T, port int, acc model.Account) (net.Conn, *bufio.Reader) {
	t.Helper()
	conn, err := net.DialTimeout("tcp", fmt.Sprintf("127.0.0.1:%d", port), 3*time.Second)
	if err != nil {
		t.Fatalf("dial fake client %s failed: %v", acc.ID, err)
	}
	t.Cleanup(func() { _ = conn.Close() })
	hello := fmt.Sprintf(`{"type":"hello","account_id":%q,"username":%q,"pid":%d,"sig":%q}`+"\n",
		acc.ID, acc.Username, 20000+len(acc.ID), store.ComputeSessionSig(acc.ID))
	if _, err := conn.Write([]byte(hello)); err != nil {
		t.Fatalf("write hello failed: %v", err)
	}
	return conn, bufio.NewReader(conn)
}

func sendFakeEvent(t *testing.T, conn net.Conn, acc model.Account, kind, msg string) {
	t.Helper()
	payload := map[string]interface{}{
		"type":       "event",
		"account_id": acc.ID,
		"username":   acc.Username,
		"payload": map[string]string{
			"kind":    kind,
			"message": msg,
		},
	}
	b, _ := json.Marshal(payload)
	b = append(b, '\n')
	if _, err := conn.Write(b); err != nil {
		t.Fatalf("sendFakeEvent %s failed: %v", kind, err)
	}
}

func waitForCmd(t *testing.T, conn net.Conn, rd *bufio.Reader, wantCmd string, timeout time.Duration) string {
	t.Helper()
	_ = conn.SetReadDeadline(time.Now().Add(timeout))
	for {
		line, err := rd.ReadString('\n')
		if err != nil {
			t.Fatalf("timed out waiting for cmd=%s: %v", wantCmd, err)
		}
		if strings.Contains(line, fmt.Sprintf(`"cmd":"%s"`, wantCmd)) {
			return line
		}
	}
}

func TestClanPipelineLeaderModeAndIsolationAndReplenish(t *testing.T) {
	app, _, port := newTestAppIsolated(t)

	// 1. Import 1 Clan Leader on sv7 with quota=2
	impLdr, err := app.ImportClanLeaders(ImportClanLeadersRequest{
		RawText:   "leader_acc_01|secret123|sv7|2",
		ServerID:  "sv7",
		Quota:     2,
		AutoProbe: false,
	})
	if err != nil || impLdr.Added != 1 {
		t.Fatalf("ImportClanLeaders failed: err=%v res=%+v", err, impLdr)
	}

	// Leader MUST be excluded from DashboardSummary.TotalAccounts and ExportGuestUsers!
	_, sum, _ := app.mgr.GetSnapshotParts()
	if sum.TotalAccounts != 0 {
		t.Fatalf("clan_leader leaked into DashboardSummary.TotalAccounts=%d", sum.TotalAccounts)
	}
	exp0, _ := app.ExportGuestUsers(ExportGuestUsersRequest{Format: "std_pipe", OnlyGuest: false})
	if exp0.Count != 0 {
		t.Fatalf("clan_leader leaked into ExportGuestUsers count=%d", exp0.Count)
	}

	// 2. Enable pipeline & test 1-click AutoReplenishClanClones -> spawns exact 2 clones on sv7 targeting NV #12!
	rep, err := app.AutoReplenishClanClones(AutoReplenishClanRequest{
		ProfileID: "prof_moc2_clan",
		StartMode: "none",
	})
	if err != nil {
		t.Fatalf("AutoReplenishClanClones failed: %v", err)
	}
	if rep.CreatedTotal != 2 || rep.ByServer["sv7"] != 2 {
		t.Fatalf("expected 2 replenished clones on sv7, got %+v", rep)
	}

	// Calling AutoReplenish again MUST spawn 0 (already satisfied)
	rep2, err := app.AutoReplenishClanClones(AutoReplenishClanRequest{StartMode: "none"})
	if err != nil || rep2.CreatedTotal != 0 {
		t.Fatalf("expected 0 on second replenish, got err=%v res=%+v", err, rep2)
	}

	// 3. Connect Leader fake client & send clan_leader_info -> transitions pending_probe -> ready
	clans := app.store.GetClans()
	ldrAcc, ok := app.store.GetAccountByID(clans[0].LeaderAccountID)
	if !ok {
		t.Fatalf("leader account missing")
	}
	ldrConn, ldrRd := dialFakeClient(t, port, ldrAcc)
	sendFakeEvent(t, ldrConn, ldrAcc, "clan_leader_info", "888|BangVipSV7|1|10|ChuBangX|0")

	deadline := time.Now().Add(3 * time.Second)
	for time.Now().Before(deadline) {
		cl, _ := app.store.GetClanByID(clans[0].ID)
		if cl.Status == "ready" && cl.ClanID == 888 && cl.ClanName == "BangVipSV7" {
			break
		}
		time.Sleep(25 * time.Millisecond)
	}
	clAfterProbe, _ := app.store.GetClanByID(clans[0].ID)
	if clAfterProbe.Status != "ready" || clAfterProbe.ClanName != "BangVipSV7" {
		t.Fatalf("expected clan ready after probe, got %+v", clAfterProbe)
	}

	// 4. Connect the 2 clones, emit clan_ready -> both must receive clan_assign(888, BangVipSV7, wait_accept) & leader gets clan_leader_config!
	var clones []model.Account
	for _, a := range app.store.GetAccounts() {
		if a.AccountRole != "clan_leader" {
			clones = append(clones, a)
		}
	}
	if len(clones) != 2 {
		t.Fatalf("expected 2 clone accounts, got %d", len(clones))
	}
	c0Conn, c0Rd := dialFakeClient(t, port, clones[0])
	c1Conn, c1Rd := dialFakeClient(t, port, clones[1])

	sendFakeEvent(t, c0Conn, clones[0], "clan_ready", "CutAlpha|12")
	sendFakeEvent(t, c1Conn, clones[1], "clan_ready", "CutBeta|12")

	line0 := waitForCmd(t, c0Conn, c0Rd, "clan_assign", 4*time.Second)
	line1 := waitForCmd(t, c1Conn, c1Rd, "clan_assign", 4*time.Second)
	if !strings.Contains(line0, `"BangVipSV7"`) || !strings.Contains(line1, `"BangVipSV7"`) {
		t.Fatalf("unexpected clan_assign payloads: %s | %s", line0, line1)
	}

	// Leader receives clan_leader_config containing allowed char names
	cfgLine := waitForCmd(t, ldrConn, ldrRd, "clan_leader_config", 4*time.Second)
	if !strings.Contains(cfgLine, "CutAlpha") && !strings.Contains(cfgLine, "CutBeta") {
		// Push happens on clan_request_sent too; trigger request_sent from clone 0
		sendFakeEvent(t, c0Conn, clones[0], "clan_request_sent", "BangVipSV7|888|CutAlpha")
		cfgLine = waitForCmd(t, ldrConn, ldrRd, "clan_leader_config", 4*time.Second)
	}
	if !strings.Contains(cfgLine, "CutAlpha") {
		t.Fatalf("expected leader config with CutAlpha, got %s", cfgLine)
	}

	// 5. Both clones report clan_joined -> clan becomes done (JoinedCount == 2)
	sendFakeEvent(t, c0Conn, clones[0], "clan_joined", "BangVipSV7|888|CutAlpha")
	sendFakeEvent(t, c1Conn, clones[1], "clan_joined", "BangVipSV7|888|CutBeta")

	deadline = time.Now().Add(3 * time.Second)
	for time.Now().Before(deadline) {
		cl, _ := app.store.GetClanByID(clans[0].ID)
		if cl.Status == "done" && cl.JoinedCount == 2 {
			break
		}
		time.Sleep(25 * time.Millisecond)
	}
	finalCl, _ := app.store.GetClanByID(clans[0].ID)
	if finalCl.Status != "done" || finalCl.JoinedCount != 2 {
		t.Fatalf("expected clan done with joined=2, got %+v", finalCl)
	}
}

func TestClanPipelineManualModeFullReassignAndConcurrency(t *testing.T) {
	app, _, port := newTestAppIsolated(t)

	// Import 2 manual clans on sv6
	imp, err := app.ImportManualClans(ImportManualClansRequest{
		RawText:  "BangOne|sv6|1\nBangTwo|sv6|2",
		ServerID: "sv6",
		Quota:    3,
	})
	if err != nil || imp.Added != 2 {
		t.Fatalf("ImportManualClans failed: err=%v res=%+v", err, imp)
	}
	if err := app.ToggleClanPipeline(true); err != nil {
		t.Fatalf("ToggleClanPipeline failed: %v", err)
	}

	slots, err := app.CreateAutoUserSlots(CreateAutoUserRequest{
		Count:              1,
		ServerID:           "sv6",
		ProfileID:          "prof_moc2_clan",
		TargetTaskOverride: 12,
		StartMode:          "none",
	})
	if err != nil {
		t.Fatalf("CreateAutoUserSlots failed: %v", err)
	}
	cloneAcc, _ := app.store.GetAccountByID(slots.AccountIDs[0])
	cConn, cRd := dialFakeClient(t, port, cloneAcc)

	// Clone reports ready -> gets assigned BangOne in send_only mode
	sendFakeEvent(t, cConn, cloneAcc, "clan_ready", "CutManual|12")
	assign1 := waitForCmd(t, cConn, cRd, "clan_assign", 4*time.Second)
	if !strings.Contains(assign1, `"BangOne"`) || !strings.Contains(assign1, `"send_only"`) {
		t.Fatalf("expected BangOne send_only, got %s", assign1)
	}

	// Clone reports clan_full -> must automatically reassign to BangTwo!
	sendFakeEvent(t, cConn, cloneAcc, "clan_full", "BangOne|0")
	assign2 := waitForCmd(t, cConn, cRd, "clan_assign", 4*time.Second)
	if !strings.Contains(assign2, `"BangTwo"`) {
		t.Fatalf("expected auto-reassign to BangTwo after clan_full, got %s", assign2)
	}

	// Concurrency stress: hammer CoordinateClanPoolNow & GetClanSnapshot concurrently under -race
	var wg sync.WaitGroup
	for i := 0; i < 8; i++ {
		wg.Add(2)
		go func() {
			defer wg.Done()
			for k := 0; k < 15; k++ {
				app.mgr.CoordinateClanPoolNow()
			}
		}()
		go func() {
			defer wg.Done()
			for k := 0; k < 15; k++ {
				_, _, _ = app.mgr.GetClanSnapshot()
			}
		}()
	}
	wg.Wait()

	// DeleteClans cleanly deletes both
	if err := app.DeleteClans(imp.ClanIDs); err != nil {
		t.Fatalf("DeleteClans failed: %v", err)
	}
	if len(app.store.GetClans()) != 0 {
		t.Fatalf("expected 0 clans after delete")
	}
}

func TestClanV252AntiBlowupDeadlockSyncAndDedup(t *testing.T) {
	app, _, port := newTestAppIsolated(t)

	// 1. normalizeServerToken covers all 21 official servers
	svs := app.store.GetServers()
	if normalizeServerToken("Super 1", "sv1", svs) != "super1" ||
		normalizeServerToken("VIP 2", "sv1", svs) != "vip2" ||
		normalizeServerToken("Universe 1", "sv1", svs) != "u1" ||
		normalizeServerToken("Naga", "sv1", svs) != "naga" ||
		normalizeServerToken("7", "sv1", svs) != "sv7" {
		t.Fatalf("normalizeServerToken failed on extended server names")
	}

	// 2. Anti-blowup MaxInflightPerClan=2 + RED #2 no deadlock with IDLE clones
	imp, err := app.ImportManualClans(ImportManualClansRequest{
		RawText:  "BangSafe|sv7|4",
		ServerID: "sv7",
		Quota:    4,
	})
	if err != nil || imp.Added != 1 {
		t.Fatalf("ImportManualClans failed: %v", err)
	}
	cfg := app.store.GetClanConfig()
	cfg.Enabled = true
	cfg.ManualWaitAccept = true
	cfg.MaxInflightPerClan = 2
	cfg.JoinStaggerSec = 0
	if err := app.SaveClanPipelineConfig(cfg); err != nil {
		t.Fatalf("SaveClanPipelineConfig failed: %v", err)
	}

	// Create 4 clones (3 will connect, 1 stays IDLE)
	slots, err := app.CreateAutoUserSlots(CreateAutoUserRequest{
		Count:              4,
		ServerID:           "sv7",
		ProfileID:          "prof_moc2_clan",
		TargetTaskOverride: 12,
		StartMode:          "none",
	})
	if err != nil {
		t.Fatalf("CreateAutoUserSlots failed: %v", err)
	}
	a0, _ := app.store.GetAccountByID(slots.AccountIDs[0])
	a1, _ := app.store.GetAccountByID(slots.AccountIDs[1])
	a2, _ := app.store.GetAccountByID(slots.AccountIDs[2])

	c0, r0 := dialFakeClient(t, port, a0)
	c1, r1 := dialFakeClient(t, port, a1)
	c2, r2 := dialFakeClient(t, port, a2)

	sendFakeEvent(t, c0, a0, "clan_ready", "SafeA|12")
	sendFakeEvent(t, c1, a1, "clan_ready", "SafeB|12")

	// First 2 clones fill MaxInflightPerClan=2 immediately
	_ = waitForCmd(t, c0, r0, "clan_assign", 3*time.Second)
	_ = waitForCmd(t, c1, r1, "clan_assign", 3*time.Second)

	// 3rd clone reports clan_ready -> must be blocked by MaxInflightPerClan=2!
	sendFakeEvent(t, c2, a2, "clan_ready", "SafeC|12")
	time.Sleep(180 * time.Millisecond)
	clMid, _ := app.store.GetClanByID(imp.ClanIDs[0])
	if clMid.AssignedCount != 2 {
		t.Fatalf("expected MaxInflightPerClan=2 to cap AssignedCount=2, got %d", clMid.AssignedCount)
	}

	// 3. RED #7: duplicate clan_joined for same clone counts ONLY ONCE
	sendFakeEvent(t, c0, a0, "clan_joined", "BangSafe|99|SafeA")
	sendFakeEvent(t, c0, a0, "clan_joined", "BangSafe|99|SafeA")
	deadline := time.Now().Add(2 * time.Second)
	for time.Now().Before(deadline) {
		cl, _ := app.store.GetClanByID(imp.ClanIDs[0])
		if cl.JoinedCount == 1 {
			break
		}
		time.Sleep(25 * time.Millisecond)
	}
	time.Sleep(100 * time.Millisecond)
	clAfterJoin, _ := app.store.GetClanByID(imp.ClanIDs[0])
	if clAfterJoin.JoinedCount != 1 {
		t.Fatalf("expected deduped JoinedCount=1, got %d", clAfterJoin.JoinedCount)
	}

	// Now that 1 joined, inflight dropped to 1 -> c2 slides in cleanly!
	app.mgr.CoordinateClanPoolNow()
	_ = waitForCmd(t, c2, r2, "clan_assign", 3*time.Second)

	// 4. RED #7: deleting unjoined assigned clone c1 decrements AssignedCount!
	beforeDel, _ := app.store.GetClanByID(imp.ClanIDs[0])
	if err := app.DeleteAccounts([]string{a1.ID}); err != nil {
		t.Fatalf("DeleteAccounts failed: %v", err)
	}
	afterDel, _ := app.store.GetClanByID(imp.ClanIDs[0])
	if afterDel.AssignedCount != beforeDel.AssignedCount-1 {
		t.Fatalf("expected AssignedCount %d -> %d after DeleteAccounts, got %d", beforeDel.AssignedCount, beforeDel.AssignedCount-1, afterDel.AssignedCount)
	}

	// 5. RED #3: ToggleClanPipeline(false) pushes live clan_pipeline_sync(mode:"") to connected clones!
	if err := app.ToggleClanPipeline(false); err != nil {
		t.Fatalf("ToggleClanPipeline(false) failed: %v", err)
	}
	syncLine := waitForCmd(t, c2, r2, "clan_pipeline_sync", 3*time.Second)
	if !strings.Contains(syncLine, `"mode":""`) {
		t.Fatalf("expected clan_pipeline_sync mode empty on disable, got %s", syncLine)
	}
}
