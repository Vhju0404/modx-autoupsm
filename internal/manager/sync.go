package manager

import (
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
	"sort"
	"strings"
	"time"

	"hteam/modx-autoskh/internal/launcher"
	"hteam/modx-autoskh/internal/model"
	"hteam/modx-autoskh/internal/protocol"
	"hteam/modx-autoskh/internal/store"
)

func (m *Manager) orderedDesiredAccountIDs() []string {
	accs := m.store.GetAccounts()
	m.mu.RLock()
	defer m.mu.RUnlock()
	if len(m.desiredRunning) == 0 {
		return nil
	}
	out := make([]string, 0, len(m.desiredRunning))
	seen := make(map[string]bool, len(m.desiredRunning))
	for _, a := range accs {
		if m.desiredRunning[a.ID] {
			out = append(out, a.ID)
			seen[a.ID] = true
		}
	}
	if len(out) < len(m.desiredRunning) {
		extra := make([]string, 0, len(m.desiredRunning)-len(out))
		for id, want := range m.desiredRunning {
			if want && !seen[id] {
				extra = append(extra, id)
			}
		}
		sort.Strings(extra)
		out = append(out, extra...)
	}
	return out
}

func (m *Manager) shouldContinueDelayedLaunch(accountID string) bool {
	if acc, ok := m.store.GetAccountByID(accountID); !ok || acc.Done {
		return false
	}
	m.mu.RLock()
	defer m.mu.RUnlock()
	return m.desiredRunning[accountID] && !m.inMaintenance && !m.outsideSchedule
}

func (m *Manager) finalizeStoppedRuntime(accountID string, stoppedPID int, reason string) {
	m.hub.Disconnect(accountID)
	m.mu.Lock()
	if rt, ok := m.runtimes[accountID]; ok && rt != nil && (rt.PID == 0 || rt.PID == stoppedPID) {
		rt.Running = false
		rt.Connected = false
		rt.PID = 0
		rt.HWND = 0
		rt.LaunchSeq = 0
		if rt.FSMState != "DONE" && rt.FSMState != "ERROR" {
			rt.FSMState = "IDLE"
			rt.StatusText = reason
		}
	}
	m.mu.Unlock()
	m.onClanClientDisconnect(accountID)
	m.onChallengeClientDisconnect(accountID)
}

func (m *Manager) sendGoldPumpCancel(peerIDs []string) {
	for _, pid := range peerIDs {
		if pid != "" {
			_ = m.hub.SendTo(pid, protocol.ServerCmd{Cmd: "gold_pump_cancel"})
		}
	}
}

func (m *Manager) stopOneIfSeq(accountID string, expectedSeq uint64, reason string) {
	if expectedSeq > 0 {
		m.mu.RLock()
		rt := m.runtimes[accountID]
		sameSeq := rt != nil && rt.LaunchSeq == expectedSeq
		m.mu.RUnlock()
		if !sameSeq {
			return
		}
	}
	m.StopOne(accountID, reason)
}

func (m *Manager) scheduleStopIfSeq(accountID string, expectedSeq uint64, delay time.Duration, reason string) {
	go func() {
		select {
		case <-time.After(delay):
			m.stopOneIfSeq(accountID, expectedSeq, reason)
		case <-m.ctx.Done():
		}
	}()
}

func (m *Manager) scheduleStopAfterDone(accountID, reason string) {
	go func() {
		select {
		case <-time.After(1800 * time.Millisecond):
		case <-m.ctx.Done():
			return
		}
		acc, ok := m.store.GetAccountByID(accountID)
		if !ok || !acc.Done {
			return
		}
		m.mu.RLock()
		rt, okRt := m.runtimes[accountID]
		stillActive := (okRt && rt != nil && (rt.Running || rt.PID > 0)) || m.hub.IsConnected(accountID)
		m.mu.RUnlock()
		if stillActive {
			m.StopOne(accountID, reason)
		}
	}()
}

func (m *Manager) runningCountLocked() int {
	cnt := 0
	seen := make(map[string]bool, len(m.runtimes)+len(m.launching))
	for id, rt := range m.runtimes {
		if rt != nil && rt.Running && !m.leaderIDs[id] {
			seen[id] = true
			cnt++
		}
	}
	for id, on := range m.launching {
		if on && !seen[id] && !m.leaderIDs[id] {
			seen[id] = true
			cnt++
		}
	}
	return cnt
}

func (m *Manager) validateHello(accountID, username string, pid int, sig string) bool {
	if m.validateChallengeDummyHello(accountID, sig) {
		return true
	}
	acc, exists := m.store.GetAccountByID(accountID)
	if !exists {
		return false
	}
	if username != "" && !strings.EqualFold(acc.Username, username) {
		if !(acc.PendingReg && strings.HasPrefix(strings.ToLower(strings.TrimSpace(username)), "user")) {
			return false
		}
	}
	if !store.RuntimeIntegrityOK() || !strings.EqualFold(strings.TrimSpace(sig), store.ComputeSessionSig(accountID)) {
		reason := "Phát hiện file client bị chỉnh sửa chữ ký — dừng auto"
		m.mu.Lock()
		delete(m.desiredRunning, accountID)
		m.removeFromQueueLocked(accountID)
		m.fatalErrors[accountID] = reason
		rt := m.getOrCreateRuntimeLocked(accountID)
		rt.FSMState = "ERROR"
		rt.LastError = reason
		rt.StatusText = reason
		m.mu.Unlock()
		m.addLog("ERROR", acc.Username, reason)
		m.notifyUI()
		return false
	}

	m.mu.RLock()
	rt, ok := m.runtimes[accountID]
	var keepPID int
	if ok && rt != nil && rt.Running && rt.PID > 0 && pid > 0 && rt.PID != pid && m.isAccountAliveLocked(accountID, rt) {
		keepPID = rt.PID
	}
	m.mu.RUnlock()
	if keepPID > 0 {
		return m.rejectDuplicateClientHello(accountID, acc.Username, pid, keepPID)
	}
	return true
}

func (m *Manager) rejectDuplicateClientHello(accountID, username string, dupPID, keepPID int) bool {
	if m.isSwarmPID(dupPID) {
		if m.swarm != nil {
			m.swarm.StopAccount(accountID)
		}
		m.addLog("WARN", username, fmt.Sprintf("Đã dừng phiên Rust trùng trên daemon PID=%d (giữ tab chính PID=%d)", dupPID, keepPID))
	} else {
		go launcher.KillProcess(dupPID)
		m.addLog("WARN", username, fmt.Sprintf("Đã từ chối tiến trình trùng PID=%d (giữ tab chính PID=%d)", dupPID, keepPID))
	}
	return false
}

func (m *Manager) pushAccountConfigToClient(acc model.Account) {
	if !m.hub.IsConnected(acc.ID) {
		return
	}
	cfg := m.store.GetSettings()
	prof, _ := m.store.GetProfileByID(acc.ProfileID)
	zoneMode := acc.ZoneMode
	if zoneMode == "" || zoneMode == "profile" {
		zoneMode = prof.ZoneStrategy
	}
	zoneID := acc.ZoneID
	if acc.ZoneMode == "" || acc.ZoneMode == "profile" {
		zoneID = prof.FixedZoneID
	}
	proxyStr, proxyType, _, prxErr := m.resolveProxyForAccount(acc, cfg)
	data := map[string]interface{}{
		"map_id":                acc.MapID,
		"zone_mode":             zoneMode,
		"zone_id":               zoneID,
		"coord_x":               acc.CoordX,
		"coord_y":               acc.CoordY,
		"preferred_gender":      acc.PreferredGender,
		"is_guest_user":         acc.IsGuestUser,
		"target_task_override":  acc.TargetTaskOverride,
		"target_power_override": acc.TargetPowerOverride,
	}
	if prxErr == nil {
		data["proxy"] = proxyStr
		data["proxy_type"] = proxyType
	}
	_ = m.hub.SendTo(acc.ID, protocol.ServerCmd{
		Cmd:  "account_update",
		Data: data,
	})
}

func (m *Manager) SyncAccountsBulkAssigned(ids []string) {
	for _, id := range ids {
		acc, ok := m.store.GetAccountByID(id)
		if !ok {
			continue
		}
		m.ResetCircuitBreaker([]string{id})
		if prof, okP := m.store.GetProfileByID(acc.ProfileID); okP {
			m.mu.RLock()
			override := m.launchModeOverride[acc.ID]
			rt, okRt := m.runtimes[acc.ID]
			isVisibleMode := override == "visible" || (okRt && rt != nil && rt.Running && !rt.Headless && !rt.BlackScreen)
			isHeadless := okRt && rt != nil && rt.Headless
			m.mu.RUnlock()

			profToSync := prof
			if !isHeadless {
				profToSync.HeadlessMode = false
				if isVisibleMode {
					profToSync.BlackScreenVPS = false
				}
			}
			pFile := filepath.Join(m.store.RuntimeDir(), fmt.Sprintf("profile_%s.json", acc.ID))
			if b, err := json.Marshal(profToSync); err == nil {
				_ = os.WriteFile(pFile, b, 0o600)
			}
			if m.hub.IsConnected(acc.ID) {
				_ = m.hub.SendTo(acc.ID, protocol.ServerCmd{
					Cmd:  "profile_update",
					Data: profToSync,
				})
			}
		}
		m.pushAccountConfigToClient(acc)
	}
	m.notifyUI()
}

// IsInAnyTimeWindow kiểm tra thời điểm hiện tại có nằm trong bất kỳ khung giờ ca chạy nào không.
func IsInAnyTimeWindow(now time.Time, windows []model.TimeWindow) bool {
	validAny := false
	for _, w := range windows {
		if _, ok1 := parseHHMM(w.Start); !ok1 {
			continue
		}
		if _, ok2 := parseHHMM(w.End); !ok2 {
			continue
		}
		validAny = true
		if isInTimeWindow(now, w.Start, w.End) {
			return true
		}
	}
	return !validAny
}

// isInTimeWindow kiểm tra giờ hiện tại có nằm trong khoảng HH:MM .. HH:MM (hỗ trợ cả qua nửa đêm).
func isInTimeWindow(now time.Time, startStr, endStr string) bool {
	sMin, ok1 := parseHHMM(startStr)
	eMin, ok2 := parseHHMM(endStr)
	if !ok1 || !ok2 || sMin == eMin {
		return false
	}
	cur := now.Hour()*60 + now.Minute()
	if sMin < eMin {
		return cur >= sMin && cur < eMin
	}
	return cur >= sMin || cur < eMin
}

func parseHHMM(s string) (int, bool) {
	parts := strings.Split(strings.TrimSpace(s), ":")
	if len(parts) != 2 {
		return 0, false
	}
	var h, m int
	if _, err := fmt.Sscanf(parts[0], "%d", &h); err != nil || h < 0 || h > 23 {
		return 0, false
	}
	if _, err := fmt.Sscanf(parts[1], "%d", &m); err != nil || m < 0 || m > 59 {
		return 0, false
	}
	return h*60 + m, true
}
