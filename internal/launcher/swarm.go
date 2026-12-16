//go:build windows

package launcher

import (
	"bufio"
	"encoding/json"
	"fmt"
	"io"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"sync"
	"syscall"
	"time"
)

// SwarmDaemon quản lý 1 tiến trình Rust IOCP duy nhất (nro-swarm.exe --daemon)
// gánh hàng trăm/nghìn tài khoản treo ngầm (~45 KB RAM/acc, 0 cửa sổ, 0 GDI).
type SwarmDaemon struct {
	mu      sync.Mutex
	cmd     *exec.Cmd
	stdin   io.WriteCloser
	pid     int
	running bool
	active  map[string]uint64
	nextGen uint64
	onExit  func(accountID, reason string)
	readyCh chan struct{}
}

func NewSwarmDaemon(onAccountExit func(accountID, reason string)) *SwarmDaemon {
	return &SwarmDaemon{
		active: make(map[string]uint64),
		onExit: onAccountExit,
	}
}

// ResolveSwarmExe tìm đường dẫn nro-swarm.exe nằm cùng thư mục gameExePath (mặc định game/nro-swarm.exe).
func ResolveSwarmExe(gameExePath string) (string, string) {
	dir := filepath.Dir(gameExePath)
	if !filepath.IsAbs(dir) {
		if wd, err := os.Getwd(); err == nil {
			cand := filepath.Join(wd, dir, "nro-swarm.exe")
			if _, err := os.Stat(cand); err == nil {
				return cand, filepath.Join(wd, dir, "assets", "files", "res")
			}
		}
		if selfExe, err := os.Executable(); err == nil {
			cand := filepath.Join(filepath.Dir(selfExe), dir, "nro-swarm.exe")
			if _, err := os.Stat(cand); err == nil {
				return cand, filepath.Join(filepath.Dir(selfExe), dir, "assets", "files", "res")
			}
		}
	}
	exe := filepath.Join(dir, "nro-swarm.exe")
	res := filepath.Join(dir, "assets", "files", "res")
	return exe, res
}

func IsSwarmAvailable(gameExePath string) bool {
	exe, _ := ResolveSwarmExe(gameExePath)
	st, err := os.Stat(exe)
	return err == nil && !st.IsDir()
}

func (d *SwarmDaemon) IsAccountActive(accountID string) bool {
	d.mu.Lock()
	defer d.mu.Unlock()
	if !d.running {
		return false
	}
	_, ok := d.active[accountID]
	return ok
}

func (d *SwarmDaemon) PID() int {
	d.mu.Lock()
	defer d.mu.Unlock()
	if !d.running {
		return 0
	}
	return d.pid
}

func (d *SwarmDaemon) ActiveCount() int {
	d.mu.Lock()
	defer d.mu.Unlock()
	if !d.running {
		return 0
	}
	return len(d.active)
}

func (d *SwarmDaemon) ensureStartedLocked(gameExePath string) error {
	if d.running && d.pid > 0 && IsProcessAlive(d.pid) {
		return nil
	}
	exe, resDir := ResolveSwarmExe(gameExePath)
	if _, err := os.Stat(exe); err != nil {
		return fmt.Errorf("không tìm thấy %s", exe)
	}
	cmd := exec.Command(exe, "--daemon", "--assets", resDir)
	cmd.Dir = filepath.Dir(exe)
	cmd.SysProcAttr = &syscall.SysProcAttr{HideWindow: true}

	stdin, err := cmd.StdinPipe()
	if err != nil {
		return err
	}
	stdout, err := cmd.StdoutPipe()
	if err != nil {
		_ = stdin.Close()
		return err
	}
	if err := cmd.Start(); err != nil {
		_ = stdin.Close()
		return err
	}

	oldStdin := d.stdin
	var orphaned []string
	if len(d.active) > 0 {
		orphaned = make([]string, 0, len(d.active))
		for id := range d.active {
			orphaned = append(orphaned, id)
		}
	}
	cb := d.onExit

	d.cmd = cmd
	d.stdin = stdin
	d.pid = cmd.Process.Pid
	d.running = true
	d.active = make(map[string]uint64)
	ready := make(chan struct{})
	d.readyCh = ready

	if oldStdin != nil {
		_ = oldStdin.Close()
	}
	if len(orphaned) > 0 && cb != nil {
		go func(ids []string) {
			for _, id := range ids {
				cb(id, "swarm daemon exited")
			}
		}(orphaned)
	}

	go d.readLoop(cmd, stdout, ready)
	return nil
}

type daemonEventMsg struct {
	Ev        string `json:"ev"`
	PID       int    `json:"pid"`
	AccountID string `json:"account_id"`
	LaunchSeq uint64 `json:"launch_seq"`
	Reason    string `json:"reason"`
}

func (d *SwarmDaemon) handleStoppedEvent(accountID string, launchSeq uint64, reason string) {
	d.mu.Lock()
	curSeq, wasActive := d.active[accountID]
	matched := wasActive && (launchSeq == 0 || curSeq == 0 || curSeq == launchSeq)
	if matched {
		delete(d.active, accountID)
	}
	cb := d.onExit
	d.mu.Unlock()
	if matched && cb != nil {
		cb(accountID, reason)
	}
}

func (d *SwarmDaemon) readLoop(cmd *exec.Cmd, stdout io.ReadCloser, ready chan struct{}) {
	readyClosed := false
	closeReady := func() {
		if !readyClosed {
			readyClosed = true
			close(ready)
		}
	}
	sc := bufio.NewScanner(stdout)
	buf := make([]byte, 0, 16*1024)
	sc.Buffer(buf, 256*1024)
	for sc.Scan() {
		line := strings.TrimSpace(sc.Text())
		if line == "" {
			continue
		}
		var ev daemonEventMsg
		if err := json.Unmarshal([]byte(line), &ev); err != nil {
			continue
		}
		switch ev.Ev {
		case "ready":
			closeReady()
		case "stopped":
			d.handleStoppedEvent(ev.AccountID, ev.LaunchSeq, ev.Reason)
		}
	}
	closeReady()
	_ = cmd.Wait()

	d.mu.Lock()
	var orphaned []string
	if d.cmd == cmd {
		for id := range d.active {
			orphaned = append(orphaned, id)
		}
		d.active = make(map[string]uint64)
		d.running = false
		d.pid = 0
		d.cmd = nil
		d.stdin = nil
	}
	cb := d.onExit
	d.mu.Unlock()

	if cb != nil {
		for _, id := range orphaned {
			cb(id, "swarm daemon exited")
		}
	}
}

func (d *SwarmDaemon) StartAccount(spec LaunchSpec) (int, error) {
	d.mu.Lock()
	if err := d.ensureStartedLocked(spec.GameExePath); err != nil {
		d.mu.Unlock()
		return 0, err
	}
	ready := d.readyCh
	d.mu.Unlock()

	select {
	case <-ready:
	case <-time.After(4 * time.Second):
	}

	zoneMode := spec.Account.ZoneMode
	if zoneMode == "" || zoneMode == "profile" {
		zoneMode = spec.Profile.ZoneStrategy
	}
	zoneID := spec.Account.ZoneID
	if spec.Account.ZoneMode == "" || spec.Account.ZoneMode == "profile" {
		zoneID = spec.Profile.FixedZoneID
	}

	d.mu.Lock()
	mySeq := spec.LaunchSeq
	if mySeq == 0 {
		d.nextGen++
		mySeq = d.nextGen
	} else if mySeq > d.nextGen {
		d.nextGen = mySeq
	}
	d.mu.Unlock()

	req := map[string]interface{}{
		"op":                    "start",
		"account_id":            spec.Account.ID,
		"username":              spec.Account.Username,
		"password":              spec.Account.Password,
		"server_id":             spec.Server.ID,
		"host":                  spec.Server.Host,
		"port":                  spec.Server.Port,
		"proxy":                 FormatProxyURI(spec.ProxyStr, spec.ProxyType),
		"hub_port":              spec.SocketPort,
		"map_id":                spec.Account.MapID,
		"zone_mode":             zoneMode,
		"zone_id":               zoneID,
		"preferred_gender":      spec.Account.PreferredGender,
		"auto_reg":              spec.Account.PendingReg,
		"is_guest_user":         spec.Account.IsGuestUser,
		"target_task_override":  spec.Account.TargetTaskOverride,
		"target_power_override": spec.Account.TargetPowerOverride,
		"account_role":          spec.Account.AccountRole,
		"assigned_clan_id":      spec.Account.AssignedClanID,
		"assigned_clan_name":    spec.Account.AssignedClanName,
		"clan_join_mode":        spec.ClanJoinMode,
		"launch_seq":            mySeq,
		"profile":               spec.Profile,
	}
	b, err := json.Marshal(req)
	if err != nil {
		return 0, err
	}
	b = append(b, '\n')

	d.mu.Lock()
	defer d.mu.Unlock()
	if !d.running || d.stdin == nil {
		return 0, fmt.Errorf("swarm daemon chưa sẵn sàng")
	}
	if _, err := d.stdin.Write(b); err != nil {
		return 0, fmt.Errorf("ghi lệnh swarm thất bại: %w", err)
	}
	d.active[spec.Account.ID] = mySeq
	return d.pid, nil
}

func (d *SwarmDaemon) StopAccount(accountID string) {
	d.StopAccountWithSeq(accountID, 0)
}

func (d *SwarmDaemon) StopAccountWithSeq(accountID string, launchSeq uint64) {
	req := map[string]interface{}{
		"op":         "stop",
		"account_id": accountID,
		"launch_seq": launchSeq,
	}
	b, _ := json.Marshal(req)
	b = append(b, '\n')

	d.mu.Lock()
	if curSeq, ok := d.active[accountID]; ok {
		if launchSeq == 0 || curSeq == 0 || curSeq == launchSeq {
			delete(d.active, accountID)
		} else {
			d.mu.Unlock()
			return
		}
	}
	if d.running && d.stdin != nil {
		_, _ = d.stdin.Write(b)
	}
	d.mu.Unlock()
}

func (d *SwarmDaemon) Shutdown() {
	d.mu.Lock()
	stdin := d.stdin
	pid := d.pid
	running := d.running
	d.active = make(map[string]uint64)
	d.running = false
	d.stdin = nil
	d.cmd = nil
	d.pid = 0
	if running && stdin != nil {
		_, _ = stdin.Write([]byte("{\"op\":\"shutdown\"}\n"))
		_ = stdin.Close()
	}
	d.mu.Unlock()

	if pid > 0 {
		for waited := 0; waited < 600 && IsProcessAlive(pid); waited += 50 {
			time.Sleep(50 * time.Millisecond)
		}
		if IsProcessAlive(pid) {
			_ = KillProcess(pid)
		}
	}
}
