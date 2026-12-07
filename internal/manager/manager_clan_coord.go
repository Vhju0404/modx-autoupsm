package manager

import (
	"fmt"
	"sort"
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

// CoordinateClanPoolNow điều phối ghép cặp các clone đang chờ ở NV #12 vào các Bang còn slot cùng server.
// Luôn tuân thủ khóa 1 chiều: clanCoordMu -> snapshot m.mu -> Store.MutateClans (tuyệt đối không lồng m.mu trong Store.mu!).
func (m *Manager) CoordinateClanPoolNow() {
	m.clanCoordMu.Lock()
	defer m.clanCoordMu.Unlock()

	cfg := m.store.GetClanConfig()
	if !cfg.Enabled {
		return
	}

	// 1. Snapshot pool clone sẵn sàng dưới m.mu rồi NHẢ m.mu trước khi chạm Store
	m.mu.RLock()
	readyIDs := make([]string, 0, len(m.clanReadyPool))
	for id := range m.clanReadyPool {
		if rt, ok := m.runtimes[id]; ok && rt != nil && rt.Running && rt.Connected {
			readyIDs = append(readyIDs, id)
		}
	}
	m.mu.RUnlock()
	if len(readyIDs) == 0 {
		return
	}
	sort.Strings(readyIDs)

	// 2. Gom clone chưa gắn bang theo từng ServerID
	accs := m.store.GetAccounts()
	accByID := make(map[string]model.Account, len(accs))
	inFlightByServer := make(map[string]int)
	for _, a := range accs {
		accByID[a.ID] = a
		if a.AccountRole != "clan_leader" && !a.Done && a.AssignedClanKey == "" {
			inFlightByServer[a.ServerID]++
		}
	}

	readyByServer := make(map[string][]string)
	for _, id := range readyIDs {
		a, ok := accByID[id]
		if !ok || a.AccountRole == "clan_leader" || a.Done || a.AssignedClanKey != "" {
			continue
		}
		readyByServer[a.ServerID] = append(readyByServer[a.ServerID], id)
	}
	if len(readyByServer) == 0 {
		return
	}

	// 3. Phân bổ nguyên tử dưới Store.MutateClans (ZERO gọi m.mu / network bên trong!)
	var assigns []clanAssignAction
	var leadersToWake []leaderWakeAction
	nowMs := model.NowUnixMs()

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
			quota := c.Quota
			if quota <= 0 {
				quota = cfg.ClonesPerClan
			}
			need := quota - c.AssignedCount
			if c.MaxMember > 0 {
				remSlots := c.MaxMember - c.CurrMember - (c.AssignedCount - c.JoinedCount)
				if remSlots < need {
					need = remSlots
				}
			}
			if need <= 0 {
				continue
			}

			// Ở chế độ Chủ Bang (leader_acc), gom đủ batch (hoặc xả hết nếu không còn clone nào đang cày trên SV này)
			if c.Mode == "leader_acc" && c.Status == "ready" && len(pool) < need {
				otherUnassigned := inFlightByServer[c.ServerID] - len(pool)
				if otherUnassigned > 0 {
					continue
				}
			}

			take := need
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
			if c.Mode == "leader_acc" && c.LeaderAccountID != "" {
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
		return
	}

	// 4. Thực thi side-effects NGOÀI khóa Store.mu
	for _, a := range assigns {
		_ = m.store.AssignCloneToClan(a.cloneID, a.clanKey, a.clanName, a.clanID)
		m.mu.Lock()
		delete(m.clanReadyPool, a.cloneID)
		m.mu.Unlock()
		_ = m.hub.SendTo(a.cloneID, protocol.ServerCmd{
			Cmd: "clan_assign",
			Data: map[string]interface{}{
				"clan_id":   a.clanID,
				"clan_name": a.clanName,
				"mode":      a.mode,
			},
		})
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

// tickClanCoordinator chạy định kỳ trong supervisorLoop: thu gom timeout chủ bang & ghép pool đang chờ.
func (m *Manager) tickClanCoordinator() {
	cfg := m.store.GetClanConfig()
	if !cfg.Enabled {
		return
	}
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
