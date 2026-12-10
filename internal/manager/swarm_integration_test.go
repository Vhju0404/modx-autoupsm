package manager

import (
	"bufio"
	"net"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"hteam/modx-autoskh/internal/launcher"
	"hteam/modx-autoskh/internal/model"
	"hteam/modx-autoskh/internal/store"
)

func pickFreePort(t *testing.T) int {
	t.Helper()
	ln, err := net.Listen("tcp", "127.0.0.1:0")
	if err != nil {
		t.Fatalf("pickFreePort: %v", err)
	}
	port := ln.Addr().(*net.TCPAddr).Port
	_ = ln.Close()
	return port
}

func loadFirstTwoTestAccounts(t *testing.T, path string, offset int) [][2]string {
	t.Helper()
	f, err := os.Open(path)
	if err != nil {
		t.Fatalf("open accounts file: %v", err)
	}
	defer f.Close()
	var rows [][2]string
	sc := bufio.NewScanner(f)
	for sc.Scan() {
		line := strings.TrimSpace(sc.Text())
		if line == "" || strings.HasPrefix(line, "#") {
			continue
		}
		parts := strings.SplitN(line, "|", 2)
		if len(parts) == 2 && strings.TrimSpace(parts[0]) != "" && strings.TrimSpace(parts[1]) != "" {
			rows = append(rows, [2]string{strings.TrimSpace(parts[0]), strings.TrimSpace(parts[1])})
		}
	}
	if len(rows) < offset+2 {
		t.Fatalf("need at least %d accounts in %s, got %d", offset+2, path, len(rows))
	}
	return rows[offset : offset+2]
}

func loadFirstProxyLine(t *testing.T, path string) string {
	t.Helper()
	raw, err := os.ReadFile(path)
	if err != nil {
		t.Fatalf("read proxy file: %v", err)
	}
	for _, line := range strings.Split(string(raw), "\n") {
		s := strings.TrimSpace(line)
		if s != "" && !strings.HasPrefix(s, "#") {
			return s
		}
	}
	t.Fatalf("no proxy line found in %s", path)
	return ""
}

func TestSwarmHybridCapAndLifecycleOffline(t *testing.T) {
	tmp := t.TempDir()
	st, err := store.New(tmp)
	if err != nil {
		t.Fatalf("store.New: %v", err)
	}
	cfg := st.GetSettings()
	cfg.SocketPort = pickFreePort(t)
	cfg.MaxTabs = 500
	gameExe := filepath.Join(tmp, "game", "NroClient250.exe")
	_ = os.MkdirAll(filepath.Dir(gameExe), 0755)
	_ = os.WriteFile(filepath.Join(filepath.Dir(gameExe), "nro-swarm.exe"), []byte("stub"), 0644)
	cfg.GameExePath = gameExe
	if err := st.SaveSettings(cfg); err != nil {
		t.Fatalf("SaveSettings: %v", err)
	}

	m := New(st, nil)
	defer m.Stop()

	if got := effectiveMaxTabs(cfg); got != 500 {
		t.Fatalf("expected effectiveMaxTabs=500 when nro-swarm.exe exists, got %d", got)
	}
	if m.isSwarmPID(12345) {
		t.Fatalf("expected isSwarmPID(12345)=false before daemon start")
	}

	// Regression: ValidateClientHello must reject duplicate PID using isAccountAliveLocked,
	// and never treat a non-active swarm PID as alive or kill an active shared swarm daemon.
	if err := st.SaveAccounts([]model.Account{{
		ID: "acc_dup_guard", Username: "dupuser", Password: "p", ServerID: "sv4",
	}}); err != nil {
		t.Fatalf("SaveAccounts: %v", err)
	}
	m.mu.Lock()
	m.runtimes["acc_dup_guard"] = &model.AccountRuntime{
		AccountID: "acc_dup_guard",
		Running:   true,
		PID:       os.Getpid(), // genuinely alive process
	}
	m.mu.Unlock()
	if m.validateHello("acc_dup_guard", "dupuser", 999999, store.ComputeSessionSig("acc_dup_guard")) {
		t.Fatalf("expected validateHello to reject duplicate PID when main PID is alive")
	}
	if !m.validateHello("acc_dup_guard", "dupuser", os.Getpid(), store.ComputeSessionSig("acc_dup_guard")) {
		t.Fatalf("expected validateHello to accept matching live PID")
	}
	m.mu.Lock()
	delete(m.runtimes, "acc_dup_guard")
	m.mu.Unlock()
}

// TestSwarmHybridLiveIntegration boots a real Manager + Hub + singleton game/nro-swarm.exe
// daemon with 2 real accounts via sticky SOCKS5 proxy when NRO_SWARM_LIVE_TEST=1.
func TestSwarmHybridLiveIntegration(t *testing.T) {
	if os.Getenv("NRO_SWARM_LIVE_TEST") != "1" {
		t.Skip("set NRO_SWARM_LIVE_TEST=1 to run live Go QLTK + Rust IOCP hybrid integration test")
	}
	accFile := os.Getenv("NRO_SWARM_ACCOUNTS_FILE")
	proxyFile := os.Getenv("NRO_SWARM_PROXY_FILE")
	gameExe := os.Getenv("NRO_SWARM_GAME_EXE")
	if accFile == "" || proxyFile == "" || gameExe == "" {
		t.Fatalf("missing required env vars NRO_SWARM_ACCOUNTS_FILE/PROXY_FILE/GAME_EXE")
	}
	if !launcher.IsSwarmAvailable(gameExe) {
		t.Fatalf("nro-swarm.exe not found next to %s", gameExe)
	}

	creds := loadFirstTwoTestAccounts(t, accFile, 2) // offsets 2 & 3 (existing chars on sv6, zero cooldown)
	proxyLine := loadFirstProxyLine(t, proxyFile)

	tmp := t.TempDir()
	st, err := store.New(tmp)
	if err != nil {
		t.Fatalf("store.New: %v", err)
	}

	cfg := st.GetSettings()
	cfg.SocketPort = pickFreePort(t)
	cfg.GameExePath = gameExe
	cfg.MaxTabs = 100
	cfg.LoginDelayMinMs = 200
	cfg.LoginDelayMaxMs = 400
	cfg.ScheduleEnabled = false
	cfg.MaintenanceEnabled = false
	if err := st.SaveSettings(cfg); err != nil {
		t.Fatalf("SaveSettings: %v", err)
	}

	profs := st.GetProfiles()
	if len(profs) == 0 {
		t.Fatalf("expected default profiles")
	}
	profID := profs[0].ID

	accs := []model.Account{
		{
			ID: "swarm_acc_1", Username: creds[0][0], Password: creds[0][1],
			ServerID: "sv6", ProfileID: profID, MapID: -1, ZoneMode: "profile",
			PreferredGender: -1, ProxyID: "custom", CustomProxy: proxyLine,
		},
		{
			ID: "swarm_acc_2", Username: creds[1][0], Password: creds[1][1],
			ServerID: "sv6", ProfileID: profID, MapID: -1, ZoneMode: "profile",
			PreferredGender: -1, ProxyID: "custom", CustomProxy: proxyLine,
		},
	}
	if err := st.SaveAccounts(accs); err != nil {
		t.Fatalf("SaveAccounts: %v", err)
	}

	m := New(st, nil)
	if err := m.Start(); err != nil {
		t.Fatalf("Manager.Start: %v", err)
	}
	defer m.Stop()

	// Route both accounts into headless Rust IOCP Swarm mode
	m.mu.Lock()
	m.launchModeOverride["swarm_acc_1"] = "headless"
	m.launchModeOverride["swarm_acc_2"] = "headless"
	m.mu.Unlock()

	if err := m.StartOne("swarm_acc_1"); err != nil {
		t.Fatalf("StartOne(swarm_acc_1): %v", err)
	}
	if err := m.StartOne("swarm_acc_2"); err != nil {
		t.Fatalf("StartOne(swarm_acc_2): %v", err)
	}

	// Wait up to 45s for BOTH accounts to authenticate hello (FNV-1a sig) + send live telemetry
	deadline := time.Now().Add(45 * time.Second)
	var pid1, pid2 int
	for time.Now().Before(deadline) {
		m.mu.RLock()
		rt1 := m.runtimes["swarm_acc_1"]
		rt2 := m.runtimes["swarm_acc_2"]
		ok1 := rt1 != nil && rt1.Running && rt1.Connected && rt1.CharName != "" && rt1.Power > 0
		ok2 := rt2 != nil && rt2.Running && rt2.Connected && rt2.CharName != "" && rt2.Power > 0
		if ok1 && ok2 {
			pid1, pid2 = rt1.PID, rt2.PID
			t.Logf("LIVE TELEMETRY acc1: char=%s map=%d SM=%d NV#%d.%d state=%s pid=%d",
				rt1.CharName, rt1.MapID, rt1.Power, rt1.TaskID, rt1.TaskIndex, rt1.FSMState, rt1.PID)
			t.Logf("LIVE TELEMETRY acc2: char=%s map=%d SM=%d NV#%d.%d state=%s pid=%d",
				rt2.CharName, rt2.MapID, rt2.Power, rt2.TaskID, rt2.TaskIndex, rt2.FSMState, rt2.PID)
			m.mu.RUnlock()
			break
		}
		m.mu.RUnlock()
		time.Sleep(500 * time.Millisecond)
	}
	if pid1 == 0 || pid2 == 0 {
		m.mu.RLock()
		t.Logf("TIMEOUT state acc1=%+v acc2=%+v", m.runtimes["swarm_acc_1"], m.runtimes["swarm_acc_2"])
		m.mu.RUnlock()
		t.Fatalf("expected both swarm accounts to authenticate & stream live telemetry within 45s")
	}
	if pid1 != pid2 {
		t.Fatalf("expected singleton nro-swarm.exe PID for both accounts, got pid1=%d pid2=%d", pid1, pid2)
	}
	if !m.isSwarmPID(pid1) {
		t.Fatalf("expected isSwarmPID(%d)=true", pid1)
	}

	// Stop ONLY acc1 -> acc2 MUST remain alive on the EXACT SAME daemon PID!
	m.StopOne("swarm_acc_1", "integration test single stop")
	time.Sleep(2500 * time.Millisecond)

	m.mu.RLock()
	rt1After := m.runtimes["swarm_acc_1"]
	rt2After := m.runtimes["swarm_acc_2"]
	acc1Stopped := rt1After != nil && !rt1After.Running
	acc2StillUp := rt2After != nil && rt2After.Running && rt2After.Connected && rt2After.PID == pid1
	m.mu.RUnlock()

	if !acc1Stopped {
		t.Fatalf("expected swarm_acc_1 to be stopped after StopOne")
	}
	if !acc2StillUp {
		t.Fatalf("expected swarm_acc_2 to remain alive & connected on shared PID=%d after stopping acc1", pid1)
	}
	if m.swarm.PID() != pid1 {
		t.Fatalf("expected singleton swarm daemon PID=%d to stay alive, got %d", pid1, m.swarm.PID())
	}
	t.Logf("SINGLE-STOP ISOLATION OK: acc1 stopped cleanly, acc2 still live on shared PID=%d", pid1)

	// Full Manager.Stop() must shut down nro-swarm.exe cleanly with 0 orphans!
	m.Stop()
	time.Sleep(800 * time.Millisecond)
	if m.swarm.PID() != 0 {
		t.Fatalf("expected swarm daemon PID=0 after Manager.Stop(), got %d", m.swarm.PID())
	}
	if launcher.IsProcessAlive(pid1) {
		t.Fatalf("expected nro-swarm.exe PID=%d to exit cleanly after Manager.Stop(), still running", pid1)
	}
	t.Logf("CLEAN SHUTDOWN OK: nro-swarm.exe PID=%d exited with 0 orphan processes", pid1)
}
