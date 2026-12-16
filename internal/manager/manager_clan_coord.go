package manager

import (
	"fmt"
	"sort"
	"strings"
	"time"

	"hteam/modx-autoskh/internal/model"
	"hteam/modx-autoskh/internal/protocol"
)

type clanAssignAction struct {
	cloneID  string
	clanKey  string
	clanID   int
	clanName string
	mode     string
}

type leaderWakeAction struct {
	clanKey     string
	leaderAccID string
	clanName    string
	acceptAll   bool
}

func stopsAtClanQuestWithoutCreating(a model.Account, p model.FarmProfile) bool {
	if a.TargetTaskOverride > 0 {
		return a.TargetTaskOverride == 12
	}
	if p.MilestoneMode == "moc_2_clan" {
		return p.TargetTaskID <= 0 || p.TargetTaskID == 12
	}
	return p.TargetTaskID == 12
}

func isClanPipelineEligible(a model.Account, profByID map[string]model.FarmProfile) bool {
	if a.TargetTaskOverride > 0 {
		return a.TargetTaskOverride >= 12
	}
	prof, ok := profByID[a.ProfileID]
	if !ok {
		return true
	}
	if prof.MilestoneMode == "moc_2_clan" || prof.MilestoneMode == "moc_3_map12k" {
		return true
	}
	if prof.MilestoneMode == "moc_1_karin" {
		return prof.TargetTaskID >= 12
	}
	return prof.DoMainQuest && prof.TargetTaskID >= 12
}

// CoordinateClanPoolNow điều phối ghép cặp các clone đang chờ ở NV #12 vào các Bang còn slot cùng server.
// Luôn tuân thủ khóa 1 chiều: clanCoordMu -> snapshot m.mu -> Store.MutateClans (tuyệt đối không lồng m.mu trong Store.mu!).
func (m *Manager) CoordinateClanPoolNow() {
	m.clanCoordMu.Lock()
	defer m.clanCoordMu.Unlock()

	cfg := m.store.GetClanConfig()
	settings := m.store.GetSettings()
	maxTabs := effectiveMaxTabs(settings)
	nowMs := model.NowUnixMs()

	// 1. Snapshot pool clone sẵn sàng & trạng thái active dưới m.mu rồi NHẢ m.mu trước khi chạm Store
	m.mu.RLock()
	readyIDs := make([]string, 0, len(m.clanReadyPool))
	readySince := make(map[string]int64, len(m.clanReadyPool))
	for id, ts := range m.clanReadyPool {
		if rt, ok := m.runtimes[id]; ok && rt != nil && rt.Running && rt.Connected {
			readyIDs = append(readyIDs, id)
			readySince[id] = ts
		}
	}
	activeIDs := make(map[string]bool, len(m.runtimes)+len(m.desiredRunning)+len(m.startQueueSet))
	for id, rt := range m.runtimes {
		if rt != nil && rt.Running && m.fatalErrors[id] == "" {
			activeIDs[id] = true
		}
	}
	for id, on := range m.launching {
		if on && m.fatalErrors[id] == "" {
			activeIDs[id] = true
		}
	}
	for id, on := range m.desiredRunning {
		if on && m.fatalErrors[id] == "" {
			activeIDs[id] = true
		}
	}
	for id, on := range m.startQueueSet {
		if on && m.fatalErrors[id] == "" {
			activeIDs[id] = true
		}
	}
	m.mu.RUnlock()
	if len(readyIDs) == 0 {
		return
	}
	sort.Strings(readyIDs)

	accs := m.store.GetAccounts()
	profs := m.store.GetProfiles()
	profByID := make(map[string]model.FarmProfile, len(profs))
	for _, p := range profs {
		profByID[p.ID] = p
	}
	accByID := make(map[string]model.Account, len(accs))
	inFlightByServer := make(map[string]int)
	for _, a := range accs {
		accByID[a.ID] = a
		if !isAuxRole(a.AccountRole) && !a.Done && a.AssignedClanKey == "" && activeIDs[a.ID] && isClanPipelineEligible(a, profByID) {
			inFlightByServer[a.ServerID]++
		}
	}

	// Chế độ Profile AutoJoinClan khi Dây Chuyền Bang đang TẮT: chống nổ bang bằng MaxClonesPerClan trên từng tên bang!
	if !cfg.Enabled {
		m.coordinateProfileClans(readyIDs, accs, accByID, profByID, nowMs)
		return
	}

	readyByServer := make(map[string][]string)
	oldestReadyByServer := make(map[string]int64)
	for _, id := range readyIDs {
		a, ok := accByID[id]
		if !ok || isAuxRole(a.AccountRole) || a.Done || a.AssignedClanKey != "" {
			continue
		}
		readyByServer[a.ServerID] = append(readyByServer[a.ServerID], id)
		if ts := readySince[id]; ts > 0 {
			if cur, ex := oldestReadyByServer[a.ServerID]; !ex || ts < cur {
				oldestReadyByServer[a.ServerID] = ts
			}
		}
	}
	if len(readyByServer) == 0 {
		return
	}

	// 3. Phân bổ nguyên tử dưới Store.MutateClans (ZERO gọi m.mu / network bên trong!)
	var assigns []clanAssignAction
	var leadersToWake []leaderWakeAction
	maxInflight := cfg.MaxInflightPerClan
	if maxInflight <= 0 {
		maxInflight = 2
	}
	staggerMs := int64(cfg.JoinStaggerSec) * 1000
	if staggerMs < 0 {
		staggerMs = 0
	}

	_ = m.store.MutateClans(func(clans []model.ClanTarget) bool {
		dirty := false
		for i := range clans {
			c := &clans[i]
			if c.Status != "ready" && c.Status != "accepting" {
				continue
			}
			pool := readyByServer[c.ServerID]
			if len(pool) == 0 {
				continue
			}
			if staggerMs > 0 {
				if lastAt := m.lastClanAssignAt[c.ID]; lastAt > 0 && nowMs-lastAt < staggerMs {
					continue
				}
			}
			quota := c.Quota
			if quota <= 0 {
				quota = cfg.ClonesPerClan
			}
			need := quota - c.AssignedCount
			inflight := c.AssignedCount - c.JoinedCount
			if inflight < 0 {
				inflight = 0
			}
			if c.MaxMember > 0 {
				remSlots := c.MaxMember - c.CurrMember - inflight
				if remSlots < need {
					need = remSlots
				}
			}
			if need <= 0 {
				continue
			}
			inflightRoom := maxInflight - inflight
			if inflightRoom <= 0 {
				continue
			}
			takeCap := need
			if inflightRoom < takeCap {
				takeCap = inflightRoom
			}

			// Ở chế độ Chủ Bang (leader_acc), gom đủ batch (giới hạn bởi maxTabs & inflightRoom; xả sớm sau 25s chống treo!)
			if c.Mode == "leader_acc" && c.Status == "ready" && len(pool) < takeCap {
				batchGoal := takeCap
				if maxTabs > 0 && maxTabs < batchGoal {
					batchGoal = maxTabs
				}
				oldestTs := oldestReadyByServer[c.ServerID]
				waitedLong := oldestTs > 0 && nowMs-oldestTs >= 25_000
				otherUnassigned := inFlightByServer[c.ServerID] - len(pool)
				if !waitedLong && len(pool) < batchGoal && otherUnassigned > 0 {
					continue
				}
			}

			take := takeCap
			if len(pool) < take {
				take = len(pool)
			}
			batch := pool[:take]
			readyByServer[c.ServerID] = pool[take:]

			joinMode := "wait_accept"
			if c.Mode == "manual_name" && !cfg.ManualWaitAccept {
				joinMode = "send_only"
			}
			for _, cid := range batch {
				assigns = append(assigns, clanAssignAction{
					cloneID:  cid,
					clanKey:  c.ID,
					clanID:   c.ClanID,
					clanName: c.ClanName,
					mode:     joinMode,
				})
			}
			c.AssignedCount += len(batch)
			c.UpdatedAt = nowMs
			m.lastClanAssignAt[c.ID] = nowMs
			if (c.Mode == "leader_acc" || c.Mode == "auto_created") && c.LeaderAccountID != "" {
				c.Status = "accepting"
				leadersToWake = append(leadersToWake, leaderWakeAction{
					clanKey:     c.ID,
					leaderAccID: c.LeaderAccountID,
					clanName:    c.ClanName,
					acceptAll:   cfg.LeaderAcceptAll,
				})
			}
			dirty = true
		}
		return dirty
	})

	if len(assigns) == 0 && len(leadersToWake) == 0 {
		m.tryElectAutoCreateClans(cfg, readyByServer, accByID, nowMs)
		return
	}

	// 4. Thực thi side-effects NGOÀI khóa Store.mu (giãn nhịp gửi đơn cùng bang tránh nổ bang)
	clanBatchIdx := make(map[string]int)
	for _, a := range assigns {
		_ = m.store.AssignCloneToClan(a.cloneID, a.clanKey, a.clanName, a.clanID)
		m.mu.Lock()
		delete(m.clanReadyPool, a.cloneID)
		m.mu.Unlock()
		idx := clanBatchIdx[a.clanKey]
		clanBatchIdx[a.clanKey] = idx + 1
		cmd := protocol.ServerCmd{
			Cmd: "clan_assign",
			Data: map[string]interface{}{
				"clan_id":   a.clanID,
				"clan_name": a.clanName,
				"mode":      a.mode,
			},
		}
		if idx == 0 || staggerMs <= 0 {
			_ = m.hub.SendTo(a.cloneID, cmd)
		} else {
			delay := time.Duration(int64(idx)*staggerMs) * time.Millisecond
			go func(cloneID, clanKey string, c protocol.ServerCmd, d time.Duration) {
				select {
				case <-time.After(d):
					if !m.store.GetClanConfig().Enabled {
						return
					}
					if accNow, ok := m.store.GetAccountByID(cloneID); !ok || accNow.Done || accNow.AssignedClanKey != clanKey {
						return
					}
					_ = m.hub.SendTo(cloneID, c)
				case <-m.ctx.Done():
				}
			}(a.cloneID, a.clanKey, cmd, delay)
		}
	}

	for _, lw := range leadersToWake {
		// Hủy mọi hẹn giờ đóng chủ bang cũ trước khi đánh thức
		m.mu.Lock()
		m.leaderCloseGen[lw.clanKey]++
		rt, okRt := m.runtimes[lw.leaderAccID]
		isRunning := okRt && rt != nil && rt.Running
		m.mu.Unlock()

		if isRunning {
			m.pushLeaderConfig(lw.leaderAccID, lw.clanKey, lw.acceptAll)
		} else {
			m.addLog("INFO", lw.clanName, fmt.Sprintf("🏰 Đánh thức Chủ Bang [%s] duyệt đơn clone!", lw.clanName))
			go func(accID string) {
				if err := m.StartOne(accID); err != nil {
					m.addLog("ERROR", accID, "Mở acc Chủ bang thất bại: "+err.Error())
				}
			}(lw.leaderAccID)
		}
	}
	m.notifyUI()
}

// coordinateProfileClans chia đều acc theo danh sách bang của Profile và chặn cứng <= MaxClonesPerClan/bang (chống nổ bang).
func (m *Manager) coordinateProfileClans(
	readyIDs []string,
	allAccs []model.Account,
	accByID map[string]model.Account,
	profByID map[string]model.FarmProfile,
	nowMs int64,
) {
	usedBySvClan := make(map[string]int)
	for _, a := range allAccs {
		if isAuxRole(a.AccountRole) || a.AssignedClanName == "" {
			continue
		}
		if strings.HasPrefix(a.AssignedClanKey, "profclan:") {
			k := a.ServerID + "|" + strings.ToLower(strings.TrimSpace(a.AssignedClanName))
			usedBySvClan[k]++
		}
	}
	assignedAny := false
	for _, id := range readyIDs {
		a, ok := accByID[id]
		if !ok || isAuxRole(a.AccountRole) || a.Done || a.AssignedClanKey != "" {
			continue
		}
		prof, okP := profByID[a.ProfileID]
		if !okP || !prof.AutoJoinClan || stopsAtClanQuestWithoutCreating(a, prof) {
			continue
		}
		targets := parseProfileClanTargets(prof.TargetClanName)
		if len(targets) == 0 {
			continue
		}
		maxCap := prof.MaxClonesPerClan
		if maxCap <= 0 {
			maxCap = 3
		}
		chosen := ""
		m.mu.RLock()
		badMap := m.profileClanBadUntil
		for _, cname := range targets {
			k := a.ServerID + "|" + strings.ToLower(cname)
			if badMap != nil && badMap[k] > nowMs {
				continue
			}
			if usedBySvClan[k] >= maxCap {
				continue
			}
			if lastAt := m.lastClanAssignAt["prof:"+k]; lastAt > 0 && nowMs-lastAt < 2500 {
				continue
			}
			chosen = cname
			usedBySvClan[k]++
			m.lastClanAssignAt["prof:"+k] = nowMs
			break
		}
		m.mu.RUnlock()
		if chosen == "" {
			continue
		}
		clanKey := "profclan:" + strings.ToLower(chosen)
		_ = m.store.AssignCloneToClan(a.ID, clanKey, chosen, 0)
		m.mu.Lock()
		delete(m.clanReadyPool, a.ID)
		m.mu.Unlock()
		_ = m.hub.SendTo(a.ID, protocol.ServerCmd{
			Cmd: "clan_assign",
			Data: map[string]interface{}{
				"clan_id":   0,
				"clan_name": chosen,
				"mode":      "wait_accept",
			},
		})
		assignedAny = true
	}
	if assignedAny {
		m.notifyUI()
	}
}

// tickClanCoordinator chạy định kỳ trong supervisorLoop: thu gom timeout chủ bang & ghép pool đang chờ.
func (m *Manager) tickClanCoordinator() {
	cfg := m.store.GetClanConfig()
	if cfg.Enabled {
		timeoutMs := int64(cfg.LeaderAcceptTimeoutSec) * 1000
		if timeoutMs < 20000 {
			timeoutMs = 90000
		}
		nowMs := model.NowUnixMs()

		var timedOutLeaders []struct {
			clanID      string
			leaderAccID string
			clanName    string
		}
		_ = m.store.MutateClans(func(clans []model.ClanTarget) bool {
			dirty := false
			for i := range clans {
				c := &clans[i]
				if c.Status == "accepting" && c.UpdatedAt > 0 && nowMs-c.UpdatedAt >= timeoutMs {
					c.Status = "ready"
					c.UpdatedAt = nowMs
					if c.LeaderAccountID != "" {
						timedOutLeaders = append(timedOutLeaders, struct {
							clanID      string
							leaderAccID string
							clanName    string
						}{c.ID, c.LeaderAccountID, c.ClanName})
					}
					dirty = true
				}
			}
			return dirty
		})

		for _, item := range timedOutLeaders {
			m.addLog("WARN", item.clanName, fmt.Sprintf("🏰 Hết timeout duyệt (%ds) -> tạm đóng Chủ Bang [%s] chờ đợt sau", cfg.LeaderAcceptTimeoutSec, item.clanName))
			m.scheduleLeaderIdleClose(item.clanID, item.leaderAccID, "Hết thời gian chờ duyệt")
		}
	}

	m.tickAutoCreateAndHelpers()

	m.mu.RLock()
	hasReady := len(m.clanReadyPool) > 0
	m.mu.RUnlock()
	if hasReady {
		go m.CoordinateClanPoolNow()
	}
}

// scheduleLeaderIdleClose đóng acc Chủ Bang sau 3.5s nếu không có đợt duyệt mới chen ngang (kiểm tra lại latest.Status!).
func (m *Manager) scheduleLeaderIdleClose(clanID, leaderAccID, reason string) {
	if leaderAccID == "" {
		return
	}
	m.mu.Lock()
	m.leaderCloseGen[clanID]++
	gen := m.leaderCloseGen[clanID]
	m.mu.Unlock()

	go func() {
		select {
		case <-time.After(3500 * time.Millisecond):
		case <-m.ctx.Done():
			return
		}
		m.mu.RLock()
		curGen := m.leaderCloseGen[clanID]
		m.mu.RUnlock()
		if curGen != gen {
			return
		}
		if latest, ok := m.store.GetClanByID(clanID); ok && latest.Status == "accepting" {
			return
		}
		m.StopOne(leaderAccID, reason)
	}()
}

// ProbeClanLeaders mở các acc Chủ Bang đang pending_probe/error để đọc tên Bang + sĩ số thật rồi tự đóng.
func (m *Manager) ProbeClanLeaders(clanIDs []string) int {
	want := make(map[string]bool, len(clanIDs))
	for _, id := range clanIDs {
		want[id] = true
	}
	clans := m.store.GetClans()
	launched := 0
	for _, c := range clans {
		if c.Mode != "leader_acc" || c.LeaderAccountID == "" {
			continue
		}
		if len(want) > 0 && !want[c.ID] {
			continue
		}
		if len(want) == 0 && c.Status != "pending_probe" && c.Status != "error" {
			continue
		}
		_, _, _ = m.store.MutateClan(c.ID, func(ct *model.ClanTarget) bool {
			ct.Status = "pending_probe"
			ct.ErrorMsg = ""
			return true
		})
		accID := c.LeaderAccountID
		launched++
		go func() {
			if err := m.StartOne(accID); err != nil {
				m.addLog("ERROR", accID, "Dò Chủ bang lỗi: "+err.Error())
			}
		}()
	}
	if launched > 0 {
		m.notifyUI()
	}
	return launched
}

func (m *Manager) StartClanLeaders(clanIDs []string) int {
	want := make(map[string]bool, len(clanIDs))
	for _, id := range clanIDs {
		want[id] = true
	}
	launched := 0
	for _, c := range m.store.GetClans() {
		if c.Mode != "leader_acc" || c.LeaderAccountID == "" {
			continue
		}
		if len(want) > 0 && !want[c.ID] {
			continue
		}
		accID := c.LeaderAccountID
		launched++
		go func() {
			if err := m.StartOne(accID); err != nil {
				m.addLog("ERROR", accID, "Mở Chủ bang lỗi: "+err.Error())
			}
		}()
	}
	return launched
}

func (m *Manager) StopClanLeaders(clanIDs []string) int {
	want := make(map[string]bool, len(clanIDs))
	for _, id := range clanIDs {
		want[id] = true
	}
	var accIDs []string
	for _, c := range m.store.GetClans() {
		if c.LeaderAccountID == "" {
			continue
		}
		if len(want) > 0 && !want[c.ID] {
			continue
		}
		accIDs = append(accIDs, c.LeaderAccountID)
	}
	if len(accIDs) > 0 {
		m.StopAccounts(accIDs)
	}
	return len(accIDs)
}
