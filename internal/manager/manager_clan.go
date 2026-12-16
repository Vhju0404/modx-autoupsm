package manager

import (
	"fmt"
	"strconv"
	"strings"

	"hteam/modx-autoskh/internal/model"
	"hteam/modx-autoskh/internal/protocol"
)

func parseProfileClanTargets(raw string) []string {
	raw = strings.ReplaceAll(raw, "\r\n", "\n")
	raw = strings.ReplaceAll(raw, ";", "\n")
	raw = strings.ReplaceAll(raw, ",", "\n")
	seen := make(map[string]bool)
	var out []string
	for _, line := range strings.Split(raw, "\n") {
		name := strings.TrimSpace(line)
		if name == "" {
			continue
		}
		key := strings.ToLower(name)
		if !seen[key] {
			seen[key] = true
			out = append(out, name)
		}
	}
	return out
}

func (m *Manager) hasProfileClanTargets(acc model.Account) bool {
	if isAuxRole(acc.AccountRole) {
		return false
	}
	prof, ok := m.store.GetProfileByID(acc.ProfileID)
	if !ok || !prof.AutoJoinClan || stopsAtClanQuestWithoutCreating(acc, prof) {
		return false
	}
	return len(parseProfileClanTargets(prof.TargetClanName)) > 0
}

func (m *Manager) resolveClanJoinMode(acc model.Account) string {
	if isAuxRole(acc.AccountRole) {
		return ""
	}
	cfg := m.store.GetClanConfig()
	if !cfg.Enabled {
		if m.hasProfileClanTargets(acc) {
			if strings.HasPrefix(acc.AssignedClanKey, "profclan:") && acc.AssignedClanName != "" {
				return "wait_accept"
			}
			return "pipeline_wait"
		}
		return ""
	}
	if acc.AssignedClanKey != "" {
		if cl, ok := m.store.GetClanByID(acc.AssignedClanKey); ok {
			if cl.Mode == "manual_name" && !cfg.ManualWaitAccept {
				return "send_only"
			}
			return "wait_accept"
		}
	}
	return "pipeline_wait"
}

// SyncClanPipelineToConnectedClones đẩy trạng thái bật/tắt/reset Dây Chuyền Bang & giới hạn Profile xuống mọi clone đang chạy.
func (m *Manager) SyncClanPipelineToConnectedClones() {
	cfg := m.store.GetClanConfig()
	accs := m.store.GetAccounts()
	if !cfg.Enabled {
		m.mu.Lock()
		for id := range m.clanReadyPool {
			delete(m.clanReadyPool, id)
		}
		m.mu.Unlock()
	}
	for _, acc := range accs {
		if isAuxRole(acc.AccountRole) || !m.hub.IsConnected(acc.ID) {
			continue
		}
		mode := m.resolveClanJoinMode(acc)
		cid := 0
		cname := ""
		if mode == "wait_accept" || mode == "send_only" {
			if cl, ok := m.store.GetClanByID(acc.AssignedClanKey); ok {
				cid = cl.ClanID
				cname = cl.ClanName
			} else if strings.HasPrefix(acc.AssignedClanKey, "profclan:") {
				cid = acc.AssignedClanID
				cname = acc.AssignedClanName
			}
		}
		_ = m.hub.SendTo(acc.ID, protocol.ServerCmd{
			Cmd: "clan_pipeline_sync",
			Data: map[string]interface{}{
				"clan_id":   cid,
				"clan_name": cname,
				"mode":      mode,
			},
		})
	}
	go m.CoordinateClanPoolNow()
}

func (m *Manager) onClanClientHello(acc model.Account) {
	if acc.AccountRole == "gold_mule" {
		m.onGoldMuleHello(acc)
		return
	}
	cfg := m.store.GetClanConfig()
	if cl, ok := m.findClanByLeaderID(acc.ID); ok && (acc.AccountRole == "clan_leader" || (cl.Mode == "auto_created" && cl.Status != "full" && cl.Status != "done")) {
		m.pushLeaderConfig(acc.ID, cl.ID, cfg.LeaderAcceptAll)
		return
	}
	if acc.AccountRole == "clan_leader" {
		return
	}
	nowMs := model.NowUnixMs()
	isAutoCreator := false
	isSquadFounder := false
	isDailyExhausted := false
	today := todayVNDateKey()
	var squadLeaderAllowed []string
	isSquadLeader := false
	var squadAssignClanID int
	var squadAssignClanName string
	m.mu.Lock()
	m.ensureAuxMapsLocked()
	m.ensureSquadMapsLocked()
	if ts := m.activeAutoCreators[acc.ID]; ts > 0 {
		if nowMs-ts <= 600_000 {
			isAutoCreator = true
		} else {
			delete(m.activeAutoCreators, acc.ID)
		}
	}
	if m.isAnySquadFounderLocked(acc.ServerID, acc.ID) {
		isSquadFounder = true
		isDailyExhausted = m.dailyExhaustedDay[acc.ID] == today
	}
	for _, sc := range m.squadClans {
		if sc.LeaderReleased {
			continue
		}
		if sc.LeaderID == acc.ID {
			isSquadLeader = true
			for mid := range sc.AssignedMembers {
				if mrt := m.runtimes[mid]; mrt != nil && mrt.Running && !mrt.HasClan && mrt.CharName != "" {
					squadLeaderAllowed = append(squadLeaderAllowed, mrt.CharName)
				}
			}
			break
		}
		if sc.AssignedMembers[acc.ID] && !acc.Done {
			squadAssignClanID = sc.ClanID
			squadAssignClanName = sc.ClanName
			break
		}
	}
	m.mu.Unlock()
	if isAutoCreator {
		if cfg.Enabled && (cfg.AutoCreateMode == "gold_mule" || cfg.AutoCreateMode == "daily_quest") {
			_ = m.sendPipelineAutoCreateAssign(acc.ID, cfg)
			return
		}
	}
	if isSquadLeader {
		_ = m.hub.SendTo(acc.ID, protocol.ServerCmd{
			Cmd: "clan_leader_config",
			Data: map[string]interface{}{
				"accept_all":    false,
				"allowed_chars": squadLeaderAllowed,
				"promote":       true,
			},
		})
		return
	}
	if isSquadFounder {
		if prof, ok := m.store.GetProfileByID(acc.ProfileID); ok && isSquadAutoCreateMode(prof.ProfileClanMode) {
			method := resolveSquadFounderMethod(prof.ProfileClanMode, isDailyExhausted)
			_ = m.hub.SendTo(acc.ID, buildAutoCreateClanAssignCmd(
				method,
				10000,
				"",
				false,
				true,
				prof.DailyLevel,
				prof.DailyDoMob,
				prof.DailyDoGold,
				prof.DailyDoKill,
				prof.DailyDoThief,
			))
			return
		}
	}
	if squadAssignClanID > 0 && squadAssignClanName != "" {
		_ = m.hub.SendTo(acc.ID, protocol.ServerCmd{
			Cmd: "clan_assign",
			Data: map[string]interface{}{
				"clan_id":   squadAssignClanID,
				"clan_name": squadAssignClanName,
				"mode":      "wait_accept",
			},
		})
		return
	}
	if acc.AssignedClanKey != "" {
		mode := m.resolveClanJoinMode(acc)
		if cl, ok := m.store.GetClanByID(acc.AssignedClanKey); ok {
			if mode != "" {
				_ = m.hub.SendTo(acc.ID, protocol.ServerCmd{
					Cmd: "clan_assign",
					Data: map[string]interface{}{
						"clan_id":   cl.ClanID,
						"clan_name": cl.ClanName,
						"mode":      mode,
					},
				})
			}
		} else if strings.HasPrefix(acc.AssignedClanKey, "profclan:") && acc.AssignedClanName != "" && mode != "" {
			_ = m.hub.SendTo(acc.ID, protocol.ServerCmd{
				Cmd: "clan_assign",
				Data: map[string]interface{}{
					"clan_id":   acc.AssignedClanID,
					"clan_name": acc.AssignedClanName,
					"mode":      mode,
				},
			})
		}
	}
}

func (m *Manager) onClanClientDisconnect(accountID string) {
	m.mu.Lock()
	delete(m.clanReadyPool, accountID)
	m.mu.Unlock()
	m.onAuxClientDisconnect(accountID)
}

func (m *Manager) findClanByLeaderID(leaderAccID string) (model.ClanTarget, bool) {
	for _, c := range m.store.GetClans() {
		if c.LeaderAccountID == leaderAccID {
			return c, true
		}
	}
	return model.ClanTarget{}, false
}

// collectAllowedCharNamesForClan snapshot tên NV an toàn (KHÔNG giữ m.mu khi gọi m.store).
func (m *Manager) collectAllowedCharNamesForClan(clanKey string) []string {
	m.mu.RLock()
	liveNames := make(map[string]string, len(m.runtimes))
	for id, rt := range m.runtimes {
		if rt != nil && rt.CharName != "" {
			liveNames[id] = rt.CharName
		}
	}
	m.mu.RUnlock()

	accs := m.store.GetAccounts()
	seen := make(map[string]bool)
	out := make([]string, 0, 8)
	for _, a := range accs {
		if isAuxRole(a.AccountRole) || a.AssignedClanKey != clanKey {
			continue
		}
		cn := strings.TrimSpace(liveNames[a.ID])
		if cn == "" {
			cn = strings.TrimSpace(a.LastCharName)
		}
		if cn == "" {
			continue
		}
		low := strings.ToLower(cn)
		if !seen[low] {
			seen[low] = true
			out = append(out, cn)
		}
	}
	return out
}

func (m *Manager) pushLeaderConfig(leaderAccID, clanKey string, acceptAll bool) {
	if leaderAccID == "" || !m.hub.IsConnected(leaderAccID) {
		return
	}
	allowed := m.collectAllowedCharNamesForClan(clanKey)
	promote := false
	if cl, ok := m.store.GetClanByID(clanKey); ok && cl.Mode == "auto_created" {
		promote = true
	}
	_ = m.hub.SendTo(leaderAccID, protocol.ServerCmd{
		Cmd: "clan_leader_config",
		Data: map[string]interface{}{
			"accept_all":    acceptAll,
			"allowed_chars": allowed,
			"promote":       promote,
		},
	})
}

// handleClanEvent xử lý tất cả event của Dây Chuyền Bang (trả true nếu đã tiêu thụ event).
func (m *Manager) handleClanEvent(acc model.Account, e protocol.EventPayload) bool {
	switch e.Kind {
	case "clan_leader_info":
		m.onClanLeaderInfo(acc, e.Message)
		return true
	case "clan_leader_error":
		m.onClanLeaderError(acc, e.Message)
		return true
	case "clan_leader_accepted":
		m.onClanLeaderAccepted(acc, e.Message)
		return true
	case "clan_ready":
		m.onClanCloneReady(acc, e.Message)
		return true
	case "clan_request_sent":
		m.onClanRequestSent(acc, e.Message)
		return true
	case "clan_joined":
		m.onClanJoined(acc, e.Message)
		return true
	case "clan_full":
		m.onClanFull(acc, e.Message)
		return true
	case "clan_not_found":
		m.onClanNotFound(acc, e.Message)
		return true
	default:
		return m.handleAuxEvent(acc, e)
	}
}

func (m *Manager) onClanLeaderInfo(acc model.Account, msg string) {
	parts := strings.Split(msg, "|")
	if len(parts) < 6 {
		return
	}
	clanID, _ := strconv.Atoi(strings.TrimSpace(parts[0]))
	clanName := strings.TrimSpace(parts[1])
	currMem, _ := strconv.Atoi(strings.TrimSpace(parts[2]))
	maxMem, _ := strconv.Atoi(strings.TrimSpace(parts[3]))
	charName := strings.TrimSpace(parts[4])
	role, _ := strconv.Atoi(strings.TrimSpace(parts[5]))

	wasProbe := false
	updated, ok, _ := m.store.MutateClanByLeader(acc.ID, func(c *model.ClanTarget) bool {
		wasProbe = c.Status == "pending_probe"
		c.ClanID = clanID
		c.ClanName = clanName
		c.CurrMember = currMem
		c.MaxMember = maxMem
		if charName != "" {
			c.LeaderCharName = charName
		}
		if role != 0 {
			c.Status = "error"
			c.ErrorMsg = fmt.Sprintf("Không phải Bang chủ (role=%d)", role)
			return true
		}
		c.ErrorMsg = ""
		if maxMem > 0 && currMem >= maxMem {
			c.Status = "full"
		} else if c.Status == "pending_probe" || c.Status == "error" {
			c.Status = "ready"
		}
		return true
	})
	if !ok {
		return
	}
	if updated.Status == "error" {
		m.addLog("WARN", acc.Username, fmt.Sprintf("🏰 Chủ bang [%s]: %s", updated.ClanName, updated.ErrorMsg))
		m.scheduleLeaderIdleClose(updated.ID, acc.ID, "Không phải Bang chủ")
		return
	}
	if wasProbe {
		m.addLog("LOOT", acc.Username, fmt.Sprintf("🏰 Đã dò Bang [%s] (ID=%d, %d/%d TV) -> đóng chủ bang tiết kiệm RAM", updated.ClanName, updated.ClanID, updated.CurrMember, updated.MaxMember))
		m.scheduleLeaderIdleClose(updated.ID, acc.ID, "Đã dò xong thông tin Bang")
	} else if updated.Status == "accepting" {
		cfg := m.store.GetClanConfig()
		m.pushLeaderConfig(acc.ID, updated.ID, cfg.LeaderAcceptAll)
	}
	go m.CoordinateClanPoolNow()
}

func (m *Manager) onClanLeaderError(acc model.Account, reason string) {
	r := strings.TrimSpace(reason)
	updated, ok, _ := m.store.MutateClanByLeader(acc.ID, func(c *model.ClanTarget) bool {
		c.Status = "error"
		c.ErrorMsg = r
		return true
	})
	if ok {
		m.addLog("ERROR", acc.Username, fmt.Sprintf("🏰 Lỗi Chủ bang: %s", r))
		m.scheduleLeaderIdleClose(updated.ID, acc.ID, "Lỗi Chủ bang: "+r)
	}
}

func (m *Manager) onClanLeaderAccepted(acc model.Account, msg string) {
	parts := strings.Split(msg, "|")
	playerName := ""
	if len(parts) >= 1 {
		playerName = strings.TrimSpace(parts[0])
	}
	m.addLog("LOOT", acc.Username, fmt.Sprintf("🏰 Chủ bang đã duyệt [%s] vào bang!", playerName))
	m.touchSquadActivity(acc.ID)
}

func (m *Manager) onClanCloneReady(acc model.Account, msg string) {
	parts := strings.Split(msg, "|")
	charName := ""
	if len(parts) >= 1 {
		charName = strings.TrimSpace(parts[0])
	}
	if charName != "" {
		_ = m.store.UpdateAccountCharMeta(acc.ID, charName, "")
	}
	m.mu.Lock()
	m.clanReadyPool[acc.ID] = model.NowUnixMs()
	m.mu.Unlock()
	go m.CoordinateClanPoolNow()
}

func (m *Manager) onClanRequestSent(acc model.Account, msg string) {
	parts := strings.Split(msg, "|")
	clanName := acc.AssignedClanName
	if len(parts) >= 1 && strings.TrimSpace(parts[0]) != "" {
		clanName = strings.TrimSpace(parts[0])
	}
	m.addLog("INFO", acc.Username, fmt.Sprintf("🏰 Clone đã gửi đơn xin vào Bang [%s]", clanName))

	cfg := m.store.GetClanConfig()
	if acc.AssignedClanKey == "" {
		return
	}
	cl, ok := m.store.GetClanByID(acc.AssignedClanKey)
	if !ok {
		return
	}
	if (cl.Mode == "leader_acc" || cl.Mode == "auto_created") && cl.LeaderAccountID != "" {
		m.pushLeaderConfig(cl.LeaderAccountID, cl.ID, cfg.LeaderAcceptAll)
	} else if cl.Mode == "manual_name" && !cfg.ManualWaitAccept {
		_, _, _ = m.store.MutateClan(cl.ID, func(c *model.ClanTarget) bool {
			for _, jid := range c.JoinedAccountIDs {
				if jid == acc.ID {
					return false
				}
			}
			c.JoinedAccountIDs = append(c.JoinedAccountIDs, acc.ID)
			c.JoinedCount++
			if c.Quota > 0 && c.JoinedCount >= c.Quota {
				c.Status = "done"
			}
			return true
		})
	}
}

func (m *Manager) onClanJoined(acc model.Account, msg string) {
	parts := strings.Split(msg, "|")
	clanName := acc.AssignedClanName
	if len(parts) >= 1 && strings.TrimSpace(parts[0]) != "" {
		clanName = strings.TrimSpace(parts[0])
	}
	m.mu.Lock()
	delete(m.clanReadyPool, acc.ID)
	m.mu.Unlock()
	m.addLog("LOOT", acc.Username, fmt.Sprintf("🏰 Clone đã VÀO BANG [%s] thành công!", clanName))
	m.touchSquadActivity(acc.ID)

	if acc.AssignedClanKey == "" || strings.HasPrefix(acc.AssignedClanKey, "profclan:") {
		return
	}
	updated, ok, _ := m.store.MutateClan(acc.AssignedClanKey, func(c *model.ClanTarget) bool {
		for _, jid := range c.JoinedAccountIDs {
			if jid == acc.ID {
				return false
			}
		}
		c.JoinedAccountIDs = append(c.JoinedAccountIDs, acc.ID)
		c.JoinedCount++
		c.CurrMember++
		if (c.Quota > 0 && c.JoinedCount >= c.Quota) || (c.MaxMember > 0 && c.CurrMember >= c.MaxMember) {
			if c.MaxMember > 0 && c.CurrMember >= c.MaxMember && c.JoinedCount < c.Quota {
				c.Status = "full"
			} else {
				c.Status = "done"
			}
		}
		return true
	})
	if ok && (updated.Status == "done" || updated.Status == "full") && updated.LeaderAccountID != "" {
		m.scheduleLeaderIdleClose(updated.ID, updated.LeaderAccountID, "Đã duyệt đủ clone vào Bang")
	}
}

func (m *Manager) onClanFull(acc model.Account, msg string) {
	clanKey := acc.AssignedClanKey
	if clanKey != "" {
		updated, ok, _ := m.store.MutateClan(clanKey, func(c *model.ClanTarget) bool {
			c.Status = "full"
			c.ErrorMsg = "Bang đã đầy thành viên"
			if c.AssignedCount > 0 {
				c.AssignedCount--
			}
			return true
		})
		if ok && updated.LeaderAccountID != "" {
			m.scheduleLeaderIdleClose(updated.ID, updated.LeaderAccountID, "Bang đã đầy")
		}
	}
	if strings.HasPrefix(clanKey, "profclan:") && acc.AssignedClanName != "" {
		m.mu.Lock()
		if m.profileClanBadUntil == nil {
			m.profileClanBadUntil = make(map[string]int64)
		}
		m.profileClanBadUntil[acc.ServerID+"|"+strings.ToLower(strings.TrimSpace(acc.AssignedClanName))] = model.NowUnixMs() + 10*60_000
		m.mu.Unlock()
	}
	_ = m.store.AssignCloneToClan(acc.ID, "", "", 0)
	m.mu.Lock()
	m.clanReadyPool[acc.ID] = model.NowUnixMs()
	m.mu.Unlock()
	m.addLog("WARN", acc.Username, fmt.Sprintf("🏰 Bang [%s] đã đầy -> đưa clone về hàng đợi phân bổ bang khác", msg))
	go m.CoordinateClanPoolNow()
}

func (m *Manager) onClanNotFound(acc model.Account, clanName string) {
	clanKey := acc.AssignedClanKey
	if clanKey != "" {
		_, _, _ = m.store.MutateClan(clanKey, func(c *model.ClanTarget) bool {
			c.Status = "error"
			c.ErrorMsg = "Không tìm thấy tên bang trên server"
			if c.AssignedCount > 0 {
				c.AssignedCount--
			}
			return true
		})
	}
	if strings.HasPrefix(clanKey, "profclan:") && acc.AssignedClanName != "" {
		m.mu.Lock()
		if m.profileClanBadUntil == nil {
			m.profileClanBadUntil = make(map[string]int64)
		}
		m.profileClanBadUntil[acc.ServerID+"|"+strings.ToLower(strings.TrimSpace(acc.AssignedClanName))] = model.NowUnixMs() + 10*60_000
		m.mu.Unlock()
	}
	_ = m.store.AssignCloneToClan(acc.ID, "", "", 0)
	m.mu.Lock()
	m.clanReadyPool[acc.ID] = model.NowUnixMs()
	m.mu.Unlock()
	m.addLog("WARN", acc.Username, fmt.Sprintf("🏰 Không thấy Bang [%s] -> phân bổ lại bang khác", clanName))
	go m.CoordinateClanPoolNow()
}

// GetClanSnapshot trả dữ liệu live cho tab Dây Chuyền Bang.
func (m *Manager) GetClanSnapshot() ([]model.ClanTargetRow, model.ClanPipelineSummary, model.ClanPipelineConfig) {
	clans := m.store.GetClans()
	cfg := m.store.GetClanConfig()
	accs := m.store.GetAccounts()
	servers := m.store.GetServers()

	svMap := make(map[string]string, len(servers))
	for _, sv := range servers {
		svMap[sv.ID] = sv.Name
	}
	assignedByClan := make(map[string][]string)
	for _, a := range accs {
		if !isAuxRole(a.AccountRole) && a.AssignedClanKey != "" {
			label := a.Username
			if a.LastCharName != "" {
				label = a.LastCharName
			}
			assignedByClan[a.AssignedClanKey] = append(assignedByClan[a.AssignedClanKey], label)
		}
	}

	m.mu.RLock()
	readyPoolCnt := len(m.clanReadyPool)
	rtSnap := make(map[string]model.AccountRuntime, len(m.runtimes))
	for id, rt := range m.runtimes {
		if rt != nil {
			rtSnap[id] = *rt
		}
	}
	m.mu.RUnlock()

	rows := make([]model.ClanTargetRow, 0, len(clans))
	sum := model.ClanPipelineSummary{
		Enabled:         cfg.Enabled,
		TotalClans:      len(clans),
		ClonesReadyPool: readyPoolCnt,
		AutoCreateMode:  cfg.AutoCreateMode,
	}
	for _, a := range accs {
		if a.AccountRole == "gold_mule" {
			sum.GoldMulesTotal++
			if rt, ok := rtSnap[a.ID]; ok && rt.Running {
				sum.GoldMulesRunning++
			}
		}
	}
	for _, c := range clans {
		if c.Mode == "auto_created" {
			sum.AutoCreatedClans++
		}
		svName := svMap[c.ServerID]
		if svName == "" {
			svName = c.ServerID
		}
		row := model.ClanTargetRow{
			Clan:           c,
			ServerName:     svName,
			AssignedClones: assignedByClan[c.ID],
		}
		if c.LeaderAccountID != "" {
			if rt, ok := rtSnap[c.LeaderAccountID]; ok {
				row.LeaderRunning = rt.Running
				row.LeaderConnected = rt.Connected
				row.LeaderFSMState = rt.FSMState
				row.LeaderStatus = rt.StatusText
			}
		}
		rows = append(rows, row)

		sum.TotalQuota += c.Quota
		sum.TotalAssigned += c.AssignedCount
		sum.TotalJoined += c.JoinedCount
		switch c.Status {
		case "ready", "pending_probe":
			sum.ReadyClans++
		case "accepting":
			sum.AcceptingClans++
		case "done", "full":
			sum.DoneClans++
		case "error":
			sum.ErrorClans++
		}
	}
	return rows, sum, cfg
}
