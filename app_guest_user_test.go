package main

import (
	"bufio"
	"bytes"
	"encoding/json"
	"fmt"
	"net"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"hteam/modx-autoskh/internal/launcher"
	"hteam/modx-autoskh/internal/manager"
	"hteam/modx-autoskh/internal/model"
	"hteam/modx-autoskh/internal/store"
)

func newTestAppIsolated(t *testing.T) (*App, string, int) {
	t.Helper()
	dir := t.TempDir()
	st, err := store.New(dir)
	if err != nil {
		t.Fatalf("store.New failed: %v", err)
	}
	ln, err := net.Listen("tcp", "127.0.0.1:0")
	if err != nil {
		t.Fatalf("allocate socket port failed: %v", err)
	}
	port := ln.Addr().(*net.TCPAddr).Port
	_ = ln.Close()

	cfg := st.GetSettings()
	cfg.SocketPort = port
	cfg.GameExePath = filepath.Join(dir, "noop_game_test.exe")
	if err := st.SaveSettings(cfg); err != nil {
		t.Fatalf("SaveSettings failed: %v", err)
	}

	app := NewApp()
	app.store = st
	app.mgr = manager.New(st, app.scheduleUIEmit)
	app.started.Store(true)
	if err := app.mgr.Start(); err != nil {
		t.Fatalf("mgr.Start failed: %v", err)
	}
	t.Cleanup(func() {
		app.shutdown()
	})
	return app, dir, port
}

func TestAutoRegUserEndToEndAndExportRoundTrip(t *testing.T) {
	app, dir, port := newTestAppIsolated(t)

	// 1. Default TargetTaskOverride = 0 (follow Profile!), multi-line proxy round-robin
	res, err := app.CreateAutoUserSlots(CreateAutoUserRequest{
		Count:       2,
		ServerID:    "sv7",
		ProfileID:   "prof_moc2_clan",
		CustomProxy: "1.2.3.4:8080:u1:p1\n5.6.7.8:9090:u2:p2",
		StartMode:   "none",
	})
	if err != nil {
		t.Fatalf("CreateAutoUserSlots failed: %v", err)
	}
	if res.Created != 2 || len(res.AccountIDs) != 2 {
		t.Fatalf("expected 2 created slots, got %+v", res)
	}
	acc0, ok := app.store.GetAccountByID(res.AccountIDs[0])
	if !ok || !acc0.PendingReg || !acc0.IsGuestUser || acc0.TargetTaskOverride != 0 {
		t.Fatalf("unexpected slot 0: %+v", acc0)
	}
	acc1, _ := app.store.GetAccountByID(res.AccountIDs[1])
	if acc0.CustomProxy == acc1.CustomProxy || acc0.CustomProxy == "" || acc1.CustomProxy == "" {
		t.Fatalf("expected distinct round-robin custom proxies, got %q and %q", acc0.CustomProxy, acc1.CustomProxy)
	}

	// Verify BuildLaunchPayload includes all -101 & override keys
	sv, _ := app.store.GetServerByID("sv7")
	prof, _ := app.store.GetProfileByID("prof_moc2_clan")
	payloadBytes, err := launcher.BuildLaunchPayload(launcher.LaunchSpec{
		Account:    acc0,
		Server:     sv,
		Profile:    prof,
		SocketPort: port,
	}, "prof.json", "title")
	if err != nil {
		t.Fatalf("BuildLaunchPayload failed: %v", err)
	}
	if !strings.Contains(string(payloadBytes), `"autoRegUser":"1"`) || !strings.Contains(string(payloadBytes), `"isGuestUser":"1"`) {
		t.Fatalf("missing autoRegUser/isGuestUser in launch payload: %s", string(payloadBytes))
	}

	// 2. Simulate live TCP NDJSON client sending hello + user_registered -> verify ACK, atomic commit & placeholder note cleared
	conn, err := net.DialTimeout("tcp", fmt.Sprintf("127.0.0.1:%d", port), 3*time.Second)
	if err != nil {
		t.Fatalf("dial hub failed: %v", err)
	}
	defer conn.Close()
	_ = conn.SetDeadline(time.Now().Add(5 * time.Second))

	helloLine := fmt.Sprintf(`{"type":"hello","account_id":%q,"username":%q,"pid":12345,"sig":%q}`+"\n",
		acc0.ID, acc0.Username, store.ComputeSessionSig(acc0.ID))
	if _, err := conn.Write([]byte(helloLine)); err != nil {
		t.Fatalf("write hello failed: %v", err)
	}

	regEvent := fmt.Sprintf(`{"type":"event","account_id":%q,"username":%q,"payload":{"kind":"user_registered","message":"User1632598765"}}`+"\n",
		acc0.ID, acc0.Username)
	if _, err := conn.Write([]byte(regEvent)); err != nil {
		t.Fatalf("write user_registered failed: %v", err)
	}

	rd := bufio.NewReader(conn)
	gotAck := false
	for i := 0; i < 12; i++ {
		line, err := rd.ReadString('\n')
		if err != nil {
			break
		}
		if strings.Contains(line, `"user_registered_ack"`) && strings.Contains(line, `"User1632598765"`) {
			gotAck = true
			break
		}
	}
	if !gotAck {
		t.Fatalf("did not receive user_registered_ack from Go hub")
	}

	committed, _ := app.store.GetAccountByID(acc0.ID)
	if committed.Username != "User1632598765" || committed.PendingReg || !committed.IsGuestUser || committed.Note != "" {
		t.Fatalf("committed account invalid: %+v", committed)
	}
	backupRaw, err := os.ReadFile(filepath.Join(dir, "registered_users.txt"))
	if err != nil || !strings.Contains(string(backupRaw), "User1632598765||sv7") {
		t.Fatalf("registered_users.txt missing entry: err=%v content=%q", err, string(backupRaw))
	}

	// 3. Export std_pipe & json -> skips pending acc1, exports committed acc0, saves to data/exports/
	expPipe, err := app.ExportGuestUsers(ExportGuestUsersRequest{
		Format:    "std_pipe",
		OnlyGuest: true,
		SaveFile:  true,
	})
	if err != nil {
		t.Fatalf("ExportGuestUsers std_pipe failed: %v", err)
	}
	if expPipe.Count != 1 || strings.TrimSpace(expPipe.Content) != "User1632598765||sv7" {
		t.Fatalf("unexpected std_pipe export: %+v", expPipe)
	}
	if expPipe.SavedPath == "" {
		t.Fatalf("expected SavedPath when SaveFile=true")
	}
	if _, err := os.Stat(expPipe.SavedPath); err != nil {
		t.Fatalf("saved export file missing: %v", err)
	}

	expJSON, err := app.ExportGuestUsers(ExportGuestUsersRequest{
		Format:    "json",
		OnlyGuest: true,
	})
	if err != nil || expJSON.Count != 1 || !strings.Contains(expJSON.Content, `"login_type": 1`) {
		t.Fatalf("unexpected json export: err=%v res=%+v", err, expJSON)
	}

	// 4. Round-trip import into fresh server (sv8) via AddAccountsBulk + BulkAssignAccounts profile reset
	impRes, err := app.AddAccountsBulk(BulkAddRequest{
		RawText:   "User1632598765||sv8\nUser1632511111",
		ServerID:  "sv8",
		ProfileID: "prof_moc1_karin",
	})
	if err != nil || impRes.Added != 2 {
		t.Fatalf("AddAccountsBulk guest round-trip failed: err=%v res=%+v", err, impRes)
	}

	// BulkAssignAccounts changing Profile without SetTargetTask MUST reset TargetTaskOverride to 0
	if err := app.BulkAssignAccounts(BulkAssignRequest{
		IDs:                []string{acc0.ID},
		SetTargetTask:      true,
		TargetTaskOverride: 10,
	}); err != nil {
		t.Fatalf("BulkAssign set task failed: %v", err)
	}
	aCheck, _ := app.store.GetAccountByID(acc0.ID)
	if aCheck.TargetTaskOverride != 10 {
		t.Fatalf("expected TargetTaskOverride=10, got %d", aCheck.TargetTaskOverride)
	}
	if err := app.BulkAssignAccounts(BulkAssignRequest{
		IDs:       []string{acc0.ID},
		SetProf:   true,
		ProfileID: "prof_moc3_1m5",
	}); err != nil {
		t.Fatalf("BulkAssign change profile failed: %v", err)
	}
	aCheck2, _ := app.store.GetAccountByID(acc0.ID)
	if aCheck2.TargetTaskOverride != 0 || aCheck2.ProfileID != "prof_moc3_1m5" {
		t.Fatalf("expected Profile switch to reset TargetTaskOverride to 0, got %+v", aCheck2)
	}
}

func TestGuestUserHTTPRPCRoutes(t *testing.T) {
	app, _, _ := newTestAppIsolated(t)
	h := app.HTTPHandler(os.DirFS("."), nil)

	body, _ := json.Marshal(rpcRequest{Args: []json.RawMessage{
		json.RawMessage(`{"count":1,"server_id":"sv6","profile_id":"prof_moc2_clan","start_mode":"none"}`),
	}})
	req := httptest.NewRequest(http.MethodPost, "/api/CreateAutoUserSlots", bytes.NewReader(body))
	w := httptest.NewRecorder()
	h.ServeHTTP(w, req)
	if w.Code != http.StatusOK {
		t.Fatalf("expected 200 OK, got %d: %s", w.Code, w.Body.String())
	}
}

var _ = model.Account{}
