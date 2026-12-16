package manager

import (
	"fmt"
	"sort"
	"strconv"
	"strings"

	"hteam/modx-autoskh/internal/model"
	"hteam/modx-autoskh/internal/protocol"
)

type goldPumpSession struct {
	ReceiverID   string
	ReceiverChar string
	ServerID     string
	Gender       int
	NeedGold     int64
	MuleID       string
	MuleCharID   int
	SpotMap      int
	SpotZone     int
	DropX        int
	DropY        int
	State        string // "queued" | "waiting_mule" | "spot_selected" | "dropped"
	Dispatched   bool
	DispatchedAt int64
	UpdatedAt    int64
}

type pvpKillSession struct {
	HunterID   string
	HunterChar string
	ServerID   string
	MapID      int
	ZoneID     int
	NeedCount  int
	TargetIDs  []string
	StartedAt  int64
}

func isAuxRole(role string) bool {
	return role == "clan_leader" || role == "gold_mule"
}

func (m *Manager) ensureAuxMapsLocked() {
	if m.activeAutoCreators == nil {
		m.activeAutoCreators = make(map[string]int64)
	}
	if m.goldPumpSessions == nil {
		m.goldPumpSessions = make(map[string]*goldPumpSession)
	}
	if m.pvpKillSessions == nil {
		m.pvpKillSessions = make(map[string]*pvpKillSession)
	}
}

// tryElectAutoCreateClans chạy trong CoordinateClanPoolNow khi Dây Chuyền Bang BẬT
// và AutoCreateMode != "off", bầu 1 clone làm Founder tạo bang mới cho server chưa còn bang trống.
func (m *Manager) tryElectAutoCreateClans(
	cfg model.ClanPipelineConfig,
	readyByServer map[string][]string,
	accByID map[string]model.Account,
	nowMs int64,
) {
	if !cfg.Enabled || (cfg.AutoCreateMode != "gold_mule" && cfg.AutoCreateMode != "daily_quest") {
		return
	}
	clans := m.store.GetClans()
	openBySv := make(map[string]bool)
	autoCntBySv := make(map[string]int)
	for _, c := range clans {
		if c.Status == "ready" || c.Status == "accepting" || c.Status == "pending_probe" {
			openBySv[c.ServerID] = true
		}
		if c.Mode == "auto_created" {
			autoCntBySv[c.ServerID]++
		}
	}

	m.mu.Lock()
	m.ensureAuxMapsLocked()
	creatingBySv := make(map[string]bool)
	for cid, ts := range m.activeAutoCreators {
		rt := m.runtimes[cid]
		if nowMs-ts > 600_000 || rt == nil || !rt.Running || !rt.Connected {
			delete(m.activeAutoCreators, cid)
			continue
		}
		if a, ok := accByID[cid]; ok {
			creatingBySv[a.ServerID] = true
		}
	}
	var elected []struct {
		accID string
		svID  string
	}
	for svID, pool := range readyByServer {
		if len(pool) == 0 || openBySv[svID] || creatingBySv[svID] {
			continue
		}
		if cfg.AutoCreateTargetCount > 0 && autoCntBySv[svID] >= cfg.AutoCreateTargetCount {
			continue
		}
		founderID := pool[0]
		if !m.hub.IsConnected(founderID) {
			continue
		}
		m.activeAutoCreators[founderID] = nowMs
		delete(m.clanReadyPool, founderID)
		elected = append(elected, struct {
			accID string
			svID  string
		}{founderID, svID})
	}
	m.mu.Unlock()

	for _, e := range elected {
		m.addLog("INFO", e.svID, fmt.Sprintf("🏰 Tự Tạo Bang SLL (%s): giao clone %s gom vàng & tạo Bang mới!", cfg.AutoCreateMode, e.accID))
		if err := m.sendPipelineAutoCreateAssign(e.accID, cfg); err != nil {
			m.mu.Lock()
			delete(m.activeAutoCreators, e.accID)
			m.mu.Unlock()
		}
	}
}

// onClanCreated xử lý sự kiện clone tự tạo bang thành công ("clanId|clanName|currMem|maxMem|charName").
func (m *Manager) onClanCreated(acc model.Account, msg string) {
	parts := strings.Split(msg, "|")
	if len(parts) < 2 {
		return
	}
	cid, _ := strconv.Atoi(strings.TrimSpace(parts[0]))
	cname := strings.TrimSpace(parts[1])
	currMem := 1
	maxMem := 10
	charName := acc.LastCharName
	if len(parts) >= 3 {
		if v, err := strconv.Atoi(strings.TrimSpace(parts[2])); err == nil && v > 0 {
			currMem = v
		}
	}
	if len(parts) >= 4 {
		if v, err := strconv.Atoi(strings.TrimSpace(parts[3])); err == nil && v > 0 {
			maxMem = v
		}
	}
	if len(parts) >= 5 && strings.TrimSpace(parts[4]) != "" {
		charName = strings.TrimSpace(parts[4])
	}

	m.mu.Lock()
	m.ensureAuxMapsLocked()
	delete(m.activeAutoCreators, acc.ID)
	delete(m.clanReadyPool, acc.ID)
	m.mu.Unlock()

	m.addLog("LOOT", acc.Username, fmt.Sprintf("🏰 Tạo Bang [%s] (ID=%d) thành công!", cname, cid))

	cfg := m.store.GetClanConfig()
	if cfg.Enabled && cfg.AutoCreateMode != "off" && cid > 0 && cname != "" {
		quota := cfg.ClonesPerClan
		if quota <= 0 {
			quota = 3
		}
		ct := model.ClanTarget{
			ID:              fmt.Sprintf("ac_%s_%d", acc.ID, cid),
			Mode:            "auto_created",
			ServerID:        acc.ServerID,
			ClanID:          cid,
			ClanName:        cname,
			LeaderAccountID: acc.ID,
			LeaderUsername:  acc.Username,
			LeaderCharName:  charName,
			CurrMember:      currMem,
			MaxMember:       maxMem,
			Quota:           quota,
			Status:          "ready",
			UpdatedAt:       model.NowUnixMs(),
		}
		_ = m.store.AppendClan(ct)
		m.mu.RLock()
		poolEmpty := len(m.clanReadyPool) == 0
		m.mu.RUnlock()
		if poolEmpty {
			m.scheduleLeaderIdleClose(ct.ID, acc.ID, "Chưa có clone chờ vào Bang")
		}
		m.notifyUI()
		go m.CoordinateClanPoolNow()
		return
	}
	// Chế độ Đội hình 10 acc (Profile auto_create_*): 1 Chủ Bang + 9 thành viên -> kéo cả đội vào rồi thả đi cày!
	if cid > 0 && cname != "" {
		m.registerSquadClanOnCreated(acc, cid, cname, currMem, maxMem, charName)
	}
}

// handleAuxEvent xử lý các sự kiện Tự Tạo Bang / Acc Nhả Vàng / Đánh Người Cờ Đen.
func (m *Manager) handleAuxEvent(acc model.Account, e protocol.EventPayload) bool {
	switch e.Kind {
	case "clan_created":
		m.onClanCreated(acc, e.Message)
		return true
	case "gold_need":
		m.onGoldNeed(acc, e.Message)
		return true
	case "gold_mule_spot":
		m.onGoldMuleSpot(acc, e.Message)
		return true
	case "gold_spot_ready":
		m.onGoldSpotReady(acc, e.Message)
		return true
	case "gold_dropped":
		m.onGoldDropped(acc, e.Message)
		return true
	case "gold_picked":
		m.onGoldPicked(acc, e.Message)
		return true
	case "daily_kill_need":
		m.onDailyKillNeed(acc, e.Message)
		return true
	case "daily_kill_done":
		m.onDailyKillDone(acc, e.Message)
		return true
	case "daily_gold_failed":
		m.onDailyGoldFailed(acc, e.Message)
		return true
	default:
		return false
	}
}

// onGoldNeed nhận yêu cầu bơm vàng ("needGold|gender|charName") từ clone cần tạo bang.
func (m *Manager) onGoldNeed(acc model.Account, msg string) {
	parts := strings.Split(msg, "|")
	needGold := int64(10000)
	gender := 0
	charName := acc.LastCharName
	if len(parts) >= 1 {
		if v, err := strconv.ParseInt(strings.TrimSpace(parts[0]), 10, 64); err == nil && v > 0 {
			needGold = v
		}
	}
	if len(parts) >= 2 {
		if v, err := strconv.Atoi(strings.TrimSpace(parts[1])); err == nil && v >= 0 && v <= 2 {
			gender = v
		}
	}
	if len(parts) >= 3 && strings.TrimSpace(parts[2]) != "" {
		charName = strings.TrimSpace(parts[2])
	}

	nowMs := model.NowUnixMs()
	cfg := m.store.GetClanConfig()
	mules := m.findGoldMulesForServer(acc.ServerID)
	if len(mules) == 0 {
		return
	}

	m.mu.Lock()
	m.ensureAuxMapsLocked()
	sess, exists := m.goldPumpSessions[acc.ID]
	if !exists {
		spotMap := cfg.GoldMuleSpotMap
		if spotMap < 0 {
			spotMap = 42 + gender
		}
		sess = &goldPumpSession{
			ReceiverID:   acc.ID,
			ReceiverChar: charName,
			ServerID:     acc.ServerID,
			Gender:       gender,
			NeedGold:     needGold,
			SpotMap:      spotMap,
			SpotZone:     cfg.GoldMuleZoneID,
			State:        "waiting_mule",
			UpdatedAt:    nowMs,
		}
		m.goldPumpSessions[acc.ID] = sess
	} else {
		sess.NeedGold = needGold
		if charName != "" {
			sess.ReceiverChar = charName
		}
		sess.UpdatedAt = nowMs
	}

	// Chọn 1 acc gold_mule cùng server (ưu tiên đang chạy & rảnh nhất)
	if sess.MuleID == "" {
		busyMules := make(map[string]int)
		for _, s := range m.goldPumpSessions {
			if s.MuleID != "" {
				busyMules[s.MuleID]++
			}
		}
		sort.Slice(mules, func(i, j int) bool {
			ri := m.runtimes[mules[i].ID] != nil && m.runtimes[mules[i].ID].Running
			rj := m.runtimes[mules[j].ID] != nil && m.runtimes[mules[j].ID].Running
			if ri != rj {
				return ri
			}
			return busyMules[mules[i].ID] < busyMules[mules[j].ID]
		})
		sess.MuleID = mules[0].ID
	}
	muleID := sess.MuleID
	// Kiểm tra xem muleID có đang phục vụ receiver khác hay đã phát lệnh cho chính receiver này rồi
	otherServingMule := false
	for rid, s := range m.goldPumpSessions {
		if rid != acc.ID && s.MuleID == muleID && s.State != "queued" {
			otherServingMule = true
			break
		}
	}
	shouldDispatch := false
	if otherServingMule {
		sess.State = "queued"
		sess.Dispatched = false
	} else {
		if sess.State == "queued" {
			sess.State = "waiting_mule"
		}
		// Không gửi lại gold_pump_assign mỗi 8s nếu mule đang phục vụ chính receiver này (tránh hủy nav giữa đường)
		if !sess.Dispatched || (sess.State == "waiting_mule" && nowMs-sess.DispatchedAt >= 35_000) {
			sess.Dispatched = true
			sess.DispatchedAt = nowMs
			shouldDispatch = true
		}
	}
	spotMap := sess.SpotMap
	spotZone := sess.SpotZone
	recChar := sess.ReceiverChar
	muleRunning := m.runtimes[muleID] != nil && m.runtimes[muleID].Running
	m.mu.Unlock()

	if !muleRunning {
		m.addLog("INFO", acc.Username, fmt.Sprintf("💰 Đánh thức Acc Nhả Vàng %s cho %s...", muleID, recChar))
		go func(id string) {
			if err := m.StartOne(id); err != nil {
				m.addLog("ERROR", id, "Mở Acc Nhả Vàng thất bại: "+err.Error())
			}
		}(muleID)
		return
	}

	if shouldDispatch && m.hub.IsConnected(muleID) {
		_ = m.hub.SendTo(muleID, protocol.ServerCmd{
			Cmd: "gold_pump_assign",
			Data: map[string]interface{}{
				"role":          "mule",
				"receiver_id":   acc.ID,
				"receiver_char": recChar,
				"spot_map":      spotMap,
				"spot_zone":     spotZone,
				"allowed_chars": m.collectFleetCharNames(acc.ServerID),
			},
		})
	}
}

func (m *Manager) onGoldMuleSpot(acc model.Account, msg string) {
	parts := strings.Split(msg, "|")
	if len(parts) < 3 {
		return
	}
	recID := strings.TrimSpace(parts[0])
	spotMap, _ := strconv.Atoi(strings.TrimSpace(parts[1]))
	spotZone, _ := strconv.Atoi(strings.TrimSpace(parts[2]))
	nowMs := model.NowUnixMs()

	m.mu.Lock()
	m.ensureAuxMapsLocked()
	sess := m.goldPumpSessions[recID]
	hasSess := false
	var needGold int64
	if sess != nil {
		sess.SpotMap = spotMap
		sess.SpotZone = spotZone
		sess.State = "spot_selected"
		sess.UpdatedAt = nowMs
		needGold = sess.NeedGold
		hasSess = true
	}
	m.mu.Unlock()

	if hasSess && m.hub.IsConnected(recID) {
		_ = m.hub.SendTo(recID, protocol.ServerCmd{
			Cmd: "gold_pump_assign",
			Data: map[string]interface{}{
				"role":      "receiver",
				"mule_id":   acc.ID,
				"spot_map":  spotMap,
				"spot_zone": spotZone,
				"gold_need": needGold,
			},
		})
	}
}

func (m *Manager) onGoldSpotReady(acc model.Account, msg string) {
	parts := strings.Split(msg, "|")
	if len(parts) < 2 {
		return
	}
	spotMap, _ := strconv.Atoi(strings.TrimSpace(parts[0]))
	spotZone, _ := strconv.Atoi(strings.TrimSpace(parts[1]))
	charName := acc.LastCharName
	if len(parts) >= 3 && strings.TrimSpace(parts[2]) != "" {
		charName = strings.TrimSpace(parts[2])
	}

	m.mu.Lock()
	m.ensureAuxMapsLocked()
	sess := m.goldPumpSessions[acc.ID]
	muleID := ""
	if sess != nil {
		sess.UpdatedAt = model.NowUnixMs()
		muleID = sess.MuleID
	}
	m.mu.Unlock()

	if muleID != "" && m.hub.IsConnected(muleID) {
		_ = m.hub.SendTo(muleID, protocol.ServerCmd{
			Cmd: "gold_receiver_ready",
			Data: map[string]interface{}{
				"receiver_id":   acc.ID,
				"receiver_char": charName,
				"spot_map":      spotMap,
				"spot_zone":     spotZone,
			},
		})
	}
}

func (m *Manager) onGoldDropped(acc model.Account, msg string) {
	parts := strings.Split(msg, "|")
	if len(parts) < 6 {
		return
	}
	recID := strings.TrimSpace(parts[0])
	spotMap, _ := strconv.Atoi(strings.TrimSpace(parts[1]))
	spotZone, _ := strconv.Atoi(strings.TrimSpace(parts[2]))
	dx, _ := strconv.Atoi(strings.TrimSpace(parts[3]))
	dy, _ := strconv.Atoi(strings.TrimSpace(parts[4]))
	muleCid, _ := strconv.Atoi(strings.TrimSpace(parts[5]))

	m.mu.Lock()
	m.ensureAuxMapsLocked()
	if sess := m.goldPumpSessions[recID]; sess != nil {
		sess.SpotMap = spotMap
		sess.SpotZone = spotZone
		sess.DropX = dx
		sess.DropY = dy
		sess.MuleCharID = muleCid
		sess.State = "dropped"
		sess.UpdatedAt = model.NowUnixMs()
	}
	m.mu.Unlock()

	m.addLog("INFO", acc.Username, fmt.Sprintf("💰 Acc Nhả Vàng đã chết rải bãi tại Map %d K%d (%d,%d) -> về nhà chờ", spotMap, spotZone, dx, dy))
	if m.hub.IsConnected(recID) {
		_ = m.hub.SendTo(recID, protocol.ServerCmd{
			Cmd: "gold_pump_dropped",
			Data: map[string]interface{}{
				"spot_map":     spotMap,
				"spot_zone":    spotZone,
				"drop_x":       dx,
				"drop_y":       dy,
				"mule_char_id": muleCid,
			},
		})
	}
}

func (m *Manager) onGoldPicked(acc model.Account, msg string) {
	m.mu.Lock()
	m.ensureAuxMapsLocked()
	sess := m.goldPumpSessions[acc.ID]
	muleID := ""
	if sess != nil {
		muleID = sess.MuleID
		delete(m.goldPumpSessions, acc.ID)
	}
	m.mu.Unlock()

	m.addLog("LOOT", acc.Username, fmt.Sprintf("💰 Đã nhặt vàng thành công (%s)", msg))
	if muleID != "" && m.hub.IsConnected(muleID) {
		_ = m.hub.SendTo(muleID, protocol.ServerCmd{
			Cmd:  "gold_pump_ack",
			Data: map[string]interface{}{"receiver_id": acc.ID},
		})
		m.dispatchNextQueuedGoldPump(muleID)
	}
}

func (m *Manager) dispatchNextQueuedGoldPump(muleID string) {
	if muleID == "" || !m.hub.IsConnected(muleID) {
		return
	}
	nowMs := model.NowUnixMs()
	var next *goldPumpSession
	m.mu.Lock()
	m.ensureAuxMapsLocked()
	for _, s := range m.goldPumpSessions {
		if s.MuleID == muleID && s.State != "queued" {
			m.mu.Unlock()
			return
		}
	}
	for _, s := range m.goldPumpSessions {
		if s.MuleID == muleID && s.State == "queued" {
			s.State = "waiting_mule"
			s.Dispatched = true
			s.DispatchedAt = nowMs
			s.UpdatedAt = nowMs
			cp := *s
			next = &cp
			break
		}
	}
	m.mu.Unlock()
	if next != nil {
		_ = m.hub.SendTo(muleID, protocol.ServerCmd{
			Cmd: "gold_pump_assign",
			Data: map[string]interface{}{
				"role":          "mule",
				"receiver_id":   next.ReceiverID,
				"receiver_char": next.ReceiverChar,
				"spot_map":      next.SpotMap,
				"spot_zone":     next.SpotZone,
				"allowed_chars": m.collectFleetCharNames(next.ServerID),
			},
		})
	}
}

func (m *Manager) isBusyForSparringTargetLocked(svID, accID string, rt *model.AccountRuntime) bool {
	if rt == nil || !rt.Running || !rt.Connected || rt.Paused || rt.InPrivateMap {
		return true
	}
	switch rt.FSMState {
	case "CLAN", "CLAN_LEADER", "DEAD", "PVP", "BUFF", "STORE", "SELL":
		return true
	}
	if m.activeAutoCreators[accID] > 0 || m.isAnySquadFounderLocked(svID, accID) || m.isChallengeParticipantLocked(accID) {
		return true
	}
	if _, busyGold := m.goldPumpSessions[accID]; busyGold {
		return true
	}
	for hid, s := range m.pvpKillSessions {
		if hid == accID {
			return true
		}
		for _, tid := range s.TargetIDs {
			if tid == accID {
				return true
			}
		}
	}
	return false
}

// onDailyKillNeed gom 1-3 acc đang rảnh/train cùng server về 1 khu vắng bật Cờ Đen đứng im cho acc làm NV Bò Mộng đấm.
func (m *Manager) onDailyKillNeed(acc model.Account, msg string) {
	parts := strings.Split(msg, "|")
	needCnt := 1
	gender := 0
	charName := acc.LastCharName
	if len(parts) >= 1 {
		if v, err := strconv.Atoi(strings.TrimSpace(parts[0])); err == nil && v > 0 {
			needCnt = v
		}
	}
	if len(parts) >= 2 {
		if v, err := strconv.Atoi(strings.TrimSpace(parts[1])); err == nil && v >= 0 && v <= 2 {
			gender = v
		}
	}
	if len(parts) >= 3 && strings.TrimSpace(parts[2]) != "" {
		charName = strings.TrimSpace(parts[2])
	}

	accs := m.store.GetAccounts()
	nowMs := model.NowUnixMs()

	m.mu.Lock()
	m.ensureAuxMapsLocked()
	if ex := m.pvpKillSessions[acc.ID]; ex != nil && nowMs-ex.StartedAt < 90_000 {
		m.mu.Unlock()
		return
	}
	// Giới hạn tối đa 2 phiên PvP đồng thời / server (tránh kéo cả dàn 10 acc đi đấm nhau cùng lúc)
	svSessions := 0
	usedZones := make(map[int]bool)
	busyTargets := make(map[string]bool)
	for hid, s := range m.pvpKillSessions {
		if s.ServerID == acc.ServerID {
			svSessions++
			usedZones[s.ZoneID] = true
		}
		busyTargets[hid] = true
		for _, tid := range s.TargetIDs {
			busyTargets[tid] = true
		}
	}
	if svSessions >= 2 {
		m.mu.Unlock()
		return
	}
	hunterRt := m.runtimes[acc.ID]
	hunterNv12 := (hunterRt != nil && hunterRt.TaskID == 12 && !hunterRt.HasClan) || m.isAnySquadFounderLocked(acc.ServerID, acc.ID)
	var targets, dailyFallback, nv12Sibling []model.Account
	for _, cand := range accs {
		if cand.ID == acc.ID || cand.ServerID != acc.ServerID || isAuxRole(cand.AccountRole) || busyTargets[cand.ID] {
			continue
		}
		rt := m.runtimes[cand.ID]
		if rt == nil || rt.CharName == "" || rt.TaskID < 8 || m.isBusyForSparringTargetLocked(acc.ServerID, cand.ID, rt) {
			continue
		}
		if isBusyMainQuestForPvp(rt) {
			if hunterNv12 && len(nv12Sibling) == 0 && rt.TaskID == 12 && !rt.HasClan && rt.FSMState != "QUEST" {
				nv12Sibling = append(nv12Sibling, cand)
			}
			continue
		}
		if rt.FSMState == "DAILY" {
			if len(dailyFallback) == 0 {
				dailyFallback = append(dailyFallback, cand)
			}
			continue
		}
		targets = append(targets, cand)
		if len(targets) >= 1 {
			break
		}
	}
	if len(targets) == 0 && len(dailyFallback) > 0 {
		targets = dailyFallback
	} else if len(targets) == 0 && len(nv12Sibling) > 0 {
		targets = nv12Sibling
	}
	if len(targets) == 0 {
		m.mu.Unlock()
		return
	}
	spotMap := gender*7 + 1 // Map 1 (Đồi hoa cúc) / 8 (Đồi nấm tím) / 15 (Đồi hoang) — map PK mở từ NV #1!
	spotZone := 7
	for z := 7; z <= 13; z++ {
		if !usedZones[z] {
			spotZone = z
			break
		}
	}
	tIDs := make([]string, 0, len(targets))
	tChars := make([]string, 0, len(targets))
	for _, t := range targets {
		tIDs = append(tIDs, t.ID)
		cn := t.LastCharName
		if rt := m.runtimes[t.ID]; rt != nil && rt.CharName != "" {
			cn = rt.CharName
		}
		tChars = append(tChars, cn)
	}
	m.pvpKillSessions[acc.ID] = &pvpKillSession{
		HunterID:   acc.ID,
		HunterChar: charName,
		ServerID:   acc.ServerID,
		MapID:      spotMap,
		ZoneID:     spotZone,
		NeedCount:  needCnt,
		TargetIDs:  tIDs,
		StartedAt:  nowMs,
	}
	m.mu.Unlock()

	m.addLog("INFO", acc.Username, fmt.Sprintf("🏴 Gom %d acc bạn đấu cờ đen về Map %d K%d làm NV Bò Mộng đánh người!", len(tIDs), spotMap, spotZone))
	_ = m.hub.SendTo(acc.ID, protocol.ServerCmd{
		Cmd: "pvp_sparring_assign",
		Data: map[string]interface{}{
			"role":         "hunter",
			"map_id":       spotMap,
			"zone_id":      spotZone,
			"target_chars": tChars,
		},
	})
	for _, tid := range tIDs {
		_ = m.hub.SendTo(tid, protocol.ServerCmd{
			Cmd: "pvp_sparring_assign",
			Data: map[string]interface{}{
				"role":        "target",
				"map_id":      spotMap,
				"zone_id":     spotZone,
				"hunter_char": charName,
			},
		})
	}
}

func (m *Manager) onDailyKillDone(acc model.Account, _ string) {
	m.releasePvpSession(acc.ID)
}

func (m *Manager) releasePvpSession(hunterID string) {
	m.mu.Lock()
	m.ensureAuxMapsLocked()
	sess := m.pvpKillSessions[hunterID]
	delete(m.pvpKillSessions, hunterID)
	m.mu.Unlock()
	if sess == nil {
		return
	}
	for _, tid := range sess.TargetIDs {
		_ = m.hub.SendTo(tid, protocol.ServerCmd{Cmd: "pvp_sparring_clear"})
	}
	_ = m.hub.SendTo(hunterID, protocol.ServerCmd{Cmd: "pvp_sparring_clear"})
}

func (m *Manager) onAuxClientDisconnect(accountID string) {
	var cancelGoldPeers, dropHunters, freedMules []string
	m.mu.Lock()
	m.ensureAuxMapsLocked()
	m.ensureSquadMapsLocked()
	delete(m.activeAutoCreators, accountID)
	if sess := m.goldPumpSessions[accountID]; sess != nil {
		if sess.State != "queued" {
			cancelGoldPeers = append(cancelGoldPeers, sess.MuleID)
			freedMules = append(freedMules, sess.MuleID)
		}
		delete(m.goldPumpSessions, accountID)
	}
	for rid, sess := range m.goldPumpSessions {
		if sess.MuleID == accountID && sess.State != "dropped" {
			cancelGoldPeers = append(cancelGoldPeers, rid)
			delete(m.goldPumpSessions, rid)
		}
	}
	for sv := range m.squadActiveFounder {
		m.removeSquadFounderLocked(sv, accountID)
	}
	for sv := range m.squadExtraFounders {
		m.removeSquadFounderLocked(sv, accountID)
	}
	for hid, s := range m.pvpKillSessions {
		if hid == accountID {
			dropHunters = append(dropHunters, hid)
		} else {
			kept := s.TargetIDs[:0]
			for _, tid := range s.TargetIDs {
				if tid != accountID {
					kept = append(kept, tid)
				}
			}
			s.TargetIDs = kept
			if len(s.TargetIDs) == 0 {
				dropHunters = append(dropHunters, hid)
			}
		}
	}
	m.mu.Unlock()
	m.sendGoldPumpCancel(cancelGoldPeers)
	for _, mid := range freedMules {
		m.dispatchNextQueuedGoldPump(mid)
	}
	for _, hid := range dropHunters {
		m.releasePvpSession(hid)
	}
}

func (m *Manager) tickAutoCreateAndHelpers() {
	nowMs := model.NowUnixMs()
	var expiredHunters, expiredGoldPeers, freedMules []string
	m.mu.Lock()
	m.ensureAuxMapsLocked()
	for rid, s := range m.goldPumpSessions {
		if nowMs-s.UpdatedAt > 120_000 {
			expiredGoldPeers = append(expiredGoldPeers, rid)
			if s.State != "queued" && s.MuleID != "" {
				expiredGoldPeers = append(expiredGoldPeers, s.MuleID)
				freedMules = append(freedMules, s.MuleID)
			}
			delete(m.goldPumpSessions, rid)
		}
	}
	for hid, s := range m.pvpKillSessions {
		if nowMs-s.StartedAt > 95_000 {
			expiredHunters = append(expiredHunters, hid)
		}
	}
	m.mu.Unlock()
	m.sendGoldPumpCancel(expiredGoldPeers)
	for _, mid := range freedMules {
		m.dispatchNextQueuedGoldPump(mid)
	}
	for _, hid := range expiredHunters {
		m.releasePvpSession(hid)
	}
	m.tickSquadClanRelay()
	m.tickChallengeSessions()
}

func (m *Manager) findGoldMulesForServer(svID string) []model.Account {
	accs := m.store.GetAccounts()
	var out []model.Account
	for _, a := range accs {
		if a.AccountRole == "gold_mule" && a.ServerID == svID {
			out = append(out, a)
		}
	}
	return out
}

func (m *Manager) collectFleetCharNames(svID string) []string {
	accs := m.store.GetAccounts()
	m.mu.RLock()
	defer m.mu.RUnlock()
	out := make([]string, 0, 16)
	for _, a := range accs {
		if a.ServerID != svID {
			continue
		}
		if rt := m.runtimes[a.ID]; rt != nil && rt.CharName != "" {
			out = append(out, rt.CharName)
		} else if a.LastCharName != "" {
			out = append(out, a.LastCharName)
		}
	}
	return out
}

func (m *Manager) onGoldMuleHello(acc model.Account) {
	nowMs := model.NowUnixMs()
	m.mu.Lock()
	var pending *goldPumpSession
	for _, s := range m.goldPumpSessions {
		if s.MuleID == acc.ID && s.State == "waiting_mule" {
			s.Dispatched = true
			s.DispatchedAt = nowMs
			s.UpdatedAt = nowMs
			cp := *s
			pending = &cp
			break
		}
	}
	m.mu.Unlock()
	if pending != nil {
		_ = m.hub.SendTo(acc.ID, protocol.ServerCmd{
			Cmd: "gold_pump_assign",
			Data: map[string]interface{}{
				"role":          "mule",
				"receiver_id":   pending.ReceiverID,
				"receiver_char": pending.ReceiverChar,
				"spot_map":      pending.SpotMap,
				"spot_zone":     pending.SpotZone,
				"allowed_chars": m.collectFleetCharNames(acc.ServerID),
			},
		})
		return
	}
	m.dispatchNextQueuedGoldPump(acc.ID)
}

// GetGoldMuleRows trả trạng thái live của tất cả acc Nhả Vàng để hiển thị trong Tab Dây Chuyền Bang.
func (m *Manager) GetGoldMuleRows() []model.GoldMuleRow {
	accs := m.store.GetAccounts()
	servers := m.store.GetServers()
	svMap := make(map[string]string, len(servers))
	for _, sv := range servers {
		svMap[sv.ID] = sv.Name
	}
	m.mu.RLock()
	rtSnap := make(map[string]model.AccountRuntime, len(m.runtimes))
	for id, rt := range m.runtimes {
		if rt != nil {
			rtSnap[id] = *rt
		}
	}
	m.mu.RUnlock()

	out := make([]model.GoldMuleRow, 0, 4)
	for _, a := range accs {
		if a.AccountRole != "gold_mule" {
			continue
		}
		svName := svMap[a.ServerID]
		if svName == "" {
			svName = a.ServerID
		}
		row := model.GoldMuleRow{
			AccountID:  a.ID,
			Username:   a.Username,
			ServerID:   a.ServerID,
			ServerName: svName,
			CharName:   a.LastCharName,
		}
		if rt, ok := rtSnap[a.ID]; ok {
			row.Running = rt.Running
			row.Connected = rt.Connected
			row.FSMState = rt.FSMState
			row.StatusText = rt.StatusText
			row.Gold = rt.Gold
			if rt.CharName != "" {
				row.CharName = rt.CharName
			}
		}
		out = append(out, row)
	}
	return out
}
