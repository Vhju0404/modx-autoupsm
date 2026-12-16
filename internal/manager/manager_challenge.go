package manager

import (
	"fmt"
	"strconv"
	"strings"

	"hteam/modx-autoskh/internal/model"
	"hteam/modx-autoskh/internal/protocol"
	"hteam/modx-autoskh/internal/store"
)

const (
	ephemChallengePrefix     = "ephem_pvp_"
	challengeHunterTTLMs     = 45_000
	challengeDummyReadyMaxMs = 75_000
	challengeDummyHbMaxMs    = 45_000
	challengeZeroProgMaxMs   = 95_000
	challengeRespawnMinGapMs = 8_000
)

type challengeHunterInfo struct {
	AccountID  string
	CharName   string
	Gender     int
	TaskCount  int
	LastNeedAt int64
	AssignedAt int64
}

type ephemChallengeDummy struct {
	ID            string
	ServerID      string
	Mode          string // "auto_guest_user" | "custom_helper"
	Username      string
	Gender        int
	CharName      string
	MapID         int
	ZoneID        int
	CFlag         int
	StartedAt     int64
	LastHeartbeat int64
}

type challengeSession struct {
	ServerID        string
	Mode            string // "auto_guest_user" | "custom_helper" | "self_spar"
	Hunters         map[string]*challengeHunterInfo
	TargetID        string // ephemID (Mode 1/2) hoặc accountID thật (Mode 3)
	TargetIsEphem   bool
	TargetChar      string
	TargetGender    int
	MapID           int
	ZoneID          int
	Ready           bool
	HelperAccounts  []string
	NextHelperIdx   int
	DummySpawnedAt  int64
	LastProgressAt  int64
	LastRespawnAt   int64
	RespawnAttempts int
}

// NormalizeChallengeMode chuẩn hóa 3 mốc NV Thách Đấu (+ off). Rỗng mặc định "auto_guest_user".
func NormalizeChallengeMode(raw string) string {
	switch strings.ToLower(strings.TrimSpace(raw)) {
	case "custom_helper":
		return "custom_helper"
	case "self_spar":
		return "self_spar"
	case "off":
		return "off"
	default:
		return "auto_guest_user"
	}
}

// ParseChallengeHelperLine tách 1 dòng acc phụ ("user|pass" hoặc "user" Guest).
func ParseChallengeHelperLine(line string) (user, pass string, isGuest bool, ok bool) {
	s := strings.TrimSpace(line)
	if s == "" || strings.HasPrefix(s, "#") {
		return "", "", false, false
	}
	if idx := strings.IndexAny(s, "|,:\t"); idx >= 0 {
		u := strings.TrimSpace(s[:idx])
		p := strings.TrimSpace(s[idx+1:])
		if u == "" {
			return "", "", false, false
		}
		return u, p, p == "", true
	}
	return s, "", true, true
}

func villageMapForGender(gender int) int {
	switch gender {
	case 1:
		return 7
	case 2:
		return 14
	default:
		return 0
	}
}

func (m *Manager) ensureChallengeMapsLocked() {
	if m.challengeSessions == nil {
		m.challengeSessions = make(map[string]*challengeSession)
	}
	if m.challengeDummies == nil {
		m.challengeDummies = make(map[string]*ephemChallengeDummy)
	}
}

func (m *Manager) isChallengeParticipantLocked(accountID string) bool {
	for _, sess := range m.challengeSessions {
		if sess == nil {
			continue
		}
		if sess.TargetID == accountID {
			return true
		}
		if _, ok := sess.Hunters[accountID]; ok {
			return true
		}
	}
	return false
}

func (m *Manager) isEphemeralChallengeDummy(accountID string) bool {
	if !strings.HasPrefix(accountID, ephemChallengePrefix) {
		return false
	}
	m.mu.RLock()
	defer m.mu.RUnlock()
	_, ok := m.challengeDummies[accountID]
	return ok
}

func (m *Manager) validateChallengeDummyHello(accountID, sig string) bool {
	if !m.isEphemeralChallengeDummy(accountID) {
		return false
	}
	return store.RuntimeIntegrityOK() && strings.EqualFold(strings.TrimSpace(sig), store.ComputeSessionSig(accountID))
}

func (m *Manager) handleChallengeDummyHello(accountID, username string, pid int, sig string) bool {
	if !m.isEphemeralChallengeDummy(accountID) {
		return false
	}
	if !store.RuntimeIntegrityOK() || !strings.EqualFold(strings.TrimSpace(sig), store.ComputeSessionSig(accountID)) {
		_ = m.hub.SendTo(accountID, protocol.ServerCmd{Cmd: "exit"})
		m.hub.Disconnect(accountID)
		return true
	}

	m.mu.Lock()
	m.ensureChallengeMapsLocked()
	d := m.challengeDummies[accountID]
	var targetMap int
	var mode string
	if d != nil {
		if username != "" {
			d.Username = username
		}
		d.LastHeartbeat = model.NowUnixMs()
		targetMap = villageMapForGender(d.Gender)
		mode = d.Mode
	}
	m.mu.Unlock()

	_ = m.hub.SendTo(accountID, protocol.ServerCmd{
		Cmd: "session_sync",
		Data: map[string]string{
			"ack": store.ComputeServerAck(accountID),
			"tag": store.HudHeaderLabel(),
		},
	})
	_ = m.hub.SendTo(accountID, protocol.ServerCmd{
		Cmd: "challenge_assign",
		Data: map[string]interface{}{
			"role":         "target",
			"map_id":       targetMap,
			"zone_id":      -1,
			"no_home_bean": true,
			"mode":         mode,
		},
	})
	return true
}

func (m *Manager) handleChallengeDummyTelemetry(accountID string, t protocol.TelemetryPayload) bool {
	if !strings.HasPrefix(accountID, ephemChallengePrefix) {
		return false
	}
	m.mu.Lock()
	d := m.challengeDummies[accountID]
	if d == nil {
		m.mu.Unlock()
		_ = m.hub.SendTo(accountID, protocol.ServerCmd{Cmd: "exit"})
		m.hub.Disconnect(accountID)
		return true
	}
	d.LastHeartbeat = model.NowUnixMs()
	if t.CharName != "" {
		d.CharName = t.CharName
	}
	d.MapID = t.MapID
	d.ZoneID = t.ZoneID
	d.CFlag = t.CFlag
	m.mu.Unlock()
	return true
}

func (m *Manager) handleChallengeDummyEvent(accountID string, e protocol.EventPayload) bool {
	if !strings.HasPrefix(accountID, ephemChallengePrefix) {
		return false
	}
	m.mu.RLock()
	d := m.challengeDummies[accountID]
	var svID, mode string
	if d != nil {
		svID = d.ServerID
		mode = d.Mode
	}
	m.mu.RUnlock()
	if d == nil {
		_ = m.hub.SendTo(accountID, protocol.ServerCmd{Cmd: "exit"})
		m.hub.Disconnect(accountID)
		return true
	}

	switch e.Kind {
	case "user_registered":
		// Acc bia tạm thời: chỉ ack trong RAM, TUYỆT ĐỐI không lưu vào data/accounts.json!
		_ = m.hub.SendTo(accountID, protocol.ServerCmd{
			Cmd:  "user_registered_ack",
			Data: map[string]string{"username": strings.TrimSpace(e.Message)},
		})
	case "challenge_dummy_ready":
		m.onChallengeTargetReady(svID, accountID, e.Message)
	case "fatal_auth", "fatal_error", "challenge_dummy_fatal":
		m.addLog("WARN", "CHALLENGE", fmt.Sprintf("Acc bia %s (%s) gặp lỗi: %s -> đổi/tạo lại", accountID, mode, e.Message))
		m.stopAndClearDummy(svID, accountID, true)
	}
	return true
}

// handleChallengeEvent xử lý sự kiện NV Thách Đấu từ các acc thật trong dàn.
func (m *Manager) handleChallengeEvent(acc model.Account, e protocol.EventPayload) bool {
	switch e.Kind {
	case "challenge_need":
		m.onChallengeNeed(acc, e.Message)
		return true
	case "challenge_done":
		m.onChallengeDone(acc, e.Message)
		return true
	case "challenge_dummy_ready":
		m.onChallengeTargetReady(acc.ServerID, acc.ID, e.Message)
		return true
	default:
		return false
	}
}

func (m *Manager) onChallengeNeed(acc model.Account, msg string) {
	prof, _ := m.store.GetProfileByID(acc.ProfileID)
	mode := NormalizeChallengeMode(prof.ChallengeQuestMode)
	parts := strings.Split(msg, "|")
	gender := 0
	charName := acc.LastCharName
	taskCount := 0
	if len(parts) >= 1 {
		if v, err := strconv.Atoi(strings.TrimSpace(parts[0])); err == nil && v >= 0 && v <= 2 {
			gender = v
		}
	}
	if len(parts) >= 2 && strings.TrimSpace(parts[1]) != "" {
		charName = strings.TrimSpace(parts[1])
	}
	if len(parts) >= 3 {
		if v, err := strconv.Atoi(strings.TrimSpace(parts[2])); err == nil && v >= 0 {
			taskCount = v
		}
	}
	if len(parts) >= 4 && strings.TrimSpace(parts[3]) != "" {
		mode = NormalizeChallengeMode(parts[3])
	}
	if mode == "off" {
		_ = m.hub.SendTo(acc.ID, protocol.ServerCmd{Cmd: "challenge_clear"})
		return
	}

	nowMs := model.NowUnixMs()
	svID := acc.ServerID
	var (
		pushHunter   bool
		assignMap    int
		assignZone   int
		assignTarget string
		assignMode   string
		needSpawn    bool
		needPairSelf bool
		spawnGender  int
		helpersCopy  []string
		helperIdx    int
	)

	m.mu.Lock()
	m.ensureChallengeMapsLocked()
	sess := m.challengeSessions[svID]
	if sess == nil {
		sess = &challengeSession{
			ServerID:       svID,
			Mode:           mode,
			Hunters:        make(map[string]*challengeHunterInfo),
			MapID:          -1,
			ZoneID:         -1,
			HelperAccounts: append([]string(nil), prof.ChallengeHelperAccounts...),
		}
		m.challengeSessions[svID] = sess
	} else {
		// Nếu người dùng vừa đổi Mode trong Profile giữa chừng khi chưa có target sống -> cập nhật mode mới
		if sess.TargetID == "" {
			sess.Mode = mode
		}
		if len(prof.ChallengeHelperAccounts) > 0 {
			sess.HelperAccounts = append([]string(nil), prof.ChallengeHelperAccounts...)
		}
	}

	// Nếu acc này đang được phân làm Target ở Mode 3 self_spar thì không ghi đè thành hunter
	if sess.Mode == "self_spar" && sess.TargetID == acc.ID {
		m.mu.Unlock()
		return
	}

	h := sess.Hunters[acc.ID]
	if h == nil {
		h = &challengeHunterInfo{AccountID: acc.ID, TaskCount: taskCount}
		sess.Hunters[acc.ID] = h
	} else if taskCount > h.TaskCount {
		sess.LastProgressAt = nowMs
	}
	h.CharName = charName
	h.Gender = gender
	h.TaskCount = taskCount
	h.LastNeedAt = nowMs

	if sess.Ready && sess.MapID >= 0 && sess.ZoneID >= 0 && sess.TargetChar != "" {
		pushHunter = true
		assignMap = sess.MapID
		assignZone = sess.ZoneID
		assignTarget = sess.TargetChar
		assignMode = sess.Mode
		h.AssignedAt = nowMs
	} else if sess.TargetID == "" {
		if sess.Mode == "self_spar" {
			needPairSelf = true
		} else if nowMs-sess.LastRespawnAt >= challengeRespawnMinGapMs {
			needSpawn = true
			sess.LastRespawnAt = nowMs
			spawnGender = gender
			helpersCopy = append([]string(nil), sess.HelperAccounts...)
			helperIdx = sess.NextHelperIdx
			assignMode = sess.Mode
		}
	}
	m.mu.Unlock()

	if pushHunter {
		m.sendChallengeHunterAssign(acc.ID, assignMap, assignZone, assignTarget, assignMode)
		return
	}
	if needPairSelf {
		m.tryPairSelfSpar(svID)
		return
	}
	if needSpawn {
		m.spawnEphemeralChallengeDummy(svID, assignMode, spawnGender, helpersCopy, helperIdx)
	}
}

func (m *Manager) onChallengeTargetReady(svID, targetID, msg string) {
	parts := strings.Split(msg, "|")
	if len(parts) < 3 {
		return
	}
	mapID, err1 := strconv.Atoi(strings.TrimSpace(parts[0]))
	zoneID, err2 := strconv.Atoi(strings.TrimSpace(parts[1]))
	charName := strings.TrimSpace(parts[2])
	if err1 != nil || err2 != nil || mapID < 0 || zoneID < 0 || charName == "" {
		return
	}

	var hunterIDs []string
	var mode string
	var justReady bool

	m.mu.Lock()
	m.ensureChallengeMapsLocked()
	sess := m.challengeSessions[svID]
	if sess == nil || sess.TargetID != targetID {
		m.mu.Unlock()
		return
	}
	justReady = !sess.Ready || sess.MapID != mapID || sess.ZoneID != zoneID || sess.TargetChar != charName
	sess.MapID = mapID
	sess.ZoneID = zoneID
	sess.TargetChar = charName
	sess.Ready = true
	mode = sess.Mode
	nowMs := model.NowUnixMs()
	if justReady || sess.LastProgressAt == 0 {
		sess.LastProgressAt = nowMs
	}
	for hid, h := range sess.Hunters {
		if hid == targetID {
			continue
		}
		h.AssignedAt = nowMs
		hunterIDs = append(hunterIDs, hid)
	}
	m.mu.Unlock()

	if justReady {
		m.addLog("INFO", "CHALLENGE", fmt.Sprintf("🥊 Bia Thách Đấu %s sẵn sàng tại Map %d K%d (cờ đen) -> kéo %d acc tới làm NV #16!", charName, mapID, zoneID, len(hunterIDs)))
	}
	for _, hid := range hunterIDs {
		m.sendChallengeHunterAssign(hid, mapID, zoneID, charName, mode)
	}
}

func (m *Manager) onChallengeDone(acc model.Account, reason string) {
	_ = m.hub.SendTo(acc.ID, protocol.ServerCmd{Cmd: "challenge_clear"})
	m.removeChallengeHunter(acc.ServerID, acc.ID, fmt.Sprintf("%s xong NV Thách Đấu (%s)", acc.Username, reason))
}

func (m *Manager) removeChallengeHunter(svID, hunterID, logMsg string) {
	var (
		stopEphemID    string
		clearTargetID  string
		swapOldTarget  string
		swapNewTarget  string
		swapTargetMap  int
		remainingCount int
	)

	m.mu.Lock()
	m.ensureChallengeMapsLocked()
	sess := m.challengeSessions[svID]
	if sess == nil {
		m.mu.Unlock()
		return
	}
	delete(sess.Hunters, hunterID)
	sess.LastProgressAt = model.NowUnixMs()
	remainingCount = len(sess.Hunters)

	if remainingCount == 0 {
		if sess.Mode == "self_spar" && sess.TargetID != "" && !sess.TargetIsEphem {
			// Nếu Target cũ của Mode 3 vẫn đang ở NV#16.0 -> đảo vai: hunter vừa xong đứng làm bia cho Target cũ!
			oldTgt := sess.TargetID
			oldTgtNeeds := false
			if rt := m.runtimes[oldTgt]; rt != nil && rt.Connected && rt.Running && rt.TaskID == 16 && rt.TaskIndex == 0 {
				oldTgtNeeds = true
			}
			hunterAlive := false
			hunterGender := 0
			if rt := m.runtimes[hunterID]; rt != nil && rt.Connected && rt.Running {
				hunterAlive = true
				hunterGender = rt.Gender
			}
			if oldTgtNeeds && hunterAlive && oldTgt != hunterID {
				swapOldTarget = oldTgt
				swapNewTarget = hunterID
				swapTargetMap = villageMapForGender(hunterGender)
				sess.TargetID = hunterID
				sess.TargetGender = hunterGender
				sess.TargetChar = ""
				sess.MapID = -1
				sess.ZoneID = -1
				sess.Ready = false
				nowMs := model.NowUnixMs()
				sess.DummySpawnedAt = nowMs
				sess.LastProgressAt = nowMs
				oldChar := ""
				oldGender := 0
				if rt := m.runtimes[oldTgt]; rt != nil {
					oldChar = rt.CharName
					oldGender = rt.Gender
				}
				sess.Hunters[oldTgt] = &challengeHunterInfo{
					AccountID:  oldTgt,
					CharName:   oldChar,
					Gender:     oldGender,
					LastNeedAt: nowMs,
				}
			} else {
				clearTargetID = oldTgt
				delete(m.challengeSessions, svID)
			}
		} else {
			if sess.TargetIsEphem && sess.TargetID != "" {
				stopEphemID = sess.TargetID
				delete(m.challengeDummies, stopEphemID)
			} else if sess.TargetID != "" {
				clearTargetID = sess.TargetID
			}
			delete(m.challengeSessions, svID)
		}
	}
	m.mu.Unlock()

	if logMsg != "" {
		m.addLog("LOOT", "CHALLENGE", "🏆 "+logMsg)
	}
	if swapOldTarget != "" && swapNewTarget != "" {
		m.addLog("INFO", "CHALLENGE", fmt.Sprintf("🔄 Đảo vai tự đấm nhau: %s sang làm bia (tắt ăn đậu) cho %s làm nốt NV #16", swapNewTarget, swapOldTarget))
		_ = m.hub.SendTo(swapOldTarget, protocol.ServerCmd{Cmd: "challenge_clear"})
		_ = m.hub.SendTo(swapNewTarget, protocol.ServerCmd{
			Cmd: "challenge_assign",
			Data: map[string]interface{}{
				"role":         "target",
				"map_id":       swapTargetMap,
				"zone_id":      -1,
				"no_home_bean": true,
				"mode":         "self_spar",
			},
		})
		return
	}
	if stopEphemID != "" {
		_ = m.hub.SendTo(stopEphemID, protocol.ServerCmd{Cmd: "exit"})
		m.hub.Disconnect(stopEphemID)
		if m.swarm != nil {
			m.swarm.StopAccount(stopEphemID)
		}
		m.addLog("INFO", "CHALLENGE", fmt.Sprintf("🗑 Đã xong toàn bộ NV #16 server %s -> tắt & vứt acc bia tạm %s", svID, stopEphemID))
	}
	if clearTargetID != "" {
		_ = m.hub.SendTo(clearTargetID, protocol.ServerCmd{Cmd: "challenge_clear"})
		m.addLog("INFO", "CHALLENGE", fmt.Sprintf("✅ Trả acc bia %s về cày & ăn đậu bình thường", clearTargetID))
	}
}

func (m *Manager) sendChallengeHunterAssign(hunterID string, mapID, zoneID int, targetChar, mode string) {
	_ = m.hub.SendTo(hunterID, protocol.ServerCmd{
		Cmd: "challenge_assign",
		Data: map[string]interface{}{
			"role":         "hunter",
			"map_id":       mapID,
			"zone_id":      zoneID,
			"target_chars": []string{targetChar},
			"no_home_bean": true,
			"mode":         mode,
		},
	})
}
