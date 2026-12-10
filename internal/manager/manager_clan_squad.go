package manager

import (
	"fmt"
	"sort"
	"strconv"
	"strings"
	"time"

	"hteam/modx-autoskh/internal/model"
	"hteam/modx-autoskh/internal/protocol"
)

type squadClanState struct {
	ServerID        string
	ClanID          int
	ClanName        string
	LeaderID        string
	LeaderChar      string
	MaxMember       int
	CurrMember      int
	AssignedMembers map[string]bool
	LeaderReleased  bool
	CreatedAt       int64
	LastActivityAt  int64
}

func (m *Manager) ensureSquadMapsLocked() {
	if m.squadClans == nil {
		m.squadClans = make(map[string]*squadClanState)
	}
	if m.squadActiveFounder == nil {
		m.squadActiveFounder = make(map[string]string)
	}
	if m.dailyExhaustedDay == nil {
		m.dailyExhaustedDay = make(map[string]string)
	}
}

func todayVNDateKey() string {
	return time.Now().UTC().Add(7 * time.Hour).Format("2006-01-02")
}

func isSquadAutoCreateMode(mode string) bool {
	return mode == "auto_create_daily" || mode == "auto_create_gold_mule" || mode == "auto_create_farm"
}

func isSquadClanEligible(rt *model.AccountRuntime) bool {
	if rt == nil || !rt.Running || !rt.Connected || rt.CharName == "" || rt.HasClan {
		return false
	}
	if rt.TaskID >= 12 {
		return true
	}
	if rt.TaskID < 10 {
		return false
	}
	low := strings.ToLower(rt.TaskTitle)
	return strings.Contains(low, "bang hội") || strings.Contains(low, "vào 1 bang") || strings.Contains(low, "gia nhập bang")
}

// registerSquadClanOnCreated tạo 1 phòng Bang đội hình 10 acc (1 Chủ Bang + tối đa 9 thành viên)
// ngay khi Founder gom đủ 10k vàng và lập Bang xong -> kéo cả đội vào rồi giải phóng Chủ Bang đi cày chung!
func (m *Manager) registerSquadClanOnCreated(acc model.Account, cid int, cname string, currMem, maxMem int, charName string) {
	if cid <= 0 || cname == "" {
		return
	}
	if maxMem <= 0 || maxMem > 10 {
		maxMem = 10
	}
	if currMem <= 0 {
		currMem = 1
	}
	nowMs := model.NowUnixMs()
	key := fmt.Sprintf("%s:%d", acc.ServerID, cid)

	m.mu.Lock()
	m.ensureSquadMapsLocked()
	if m.squadActiveFounder[acc.ServerID] == acc.ID {
		delete(m.squadActiveFounder, acc.ServerID)
	}
	if rt := m.runtimes[acc.ID]; rt != nil {
		rt.HasClan = true
		rt.ClanID = cid
		rt.ClanName = cname
		rt.ClanCurr = currMem
		rt.ClanMax = maxMem
		rt.ClanRole = 0
	}
	m.squadClans[key] = &squadClanState{
		ServerID:        acc.ServerID,
		ClanID:          cid,
		ClanName:        cname,
		LeaderID:        acc.ID,
		LeaderChar:      charName,
		MaxMember:       maxMem,
		CurrMember:      currMem,
		AssignedMembers: make(map[string]bool),
		CreatedAt:       nowMs,
		LastActivityAt:  nowMs,
	}
	m.mu.Unlock()

	m.addLog("LOOT", acc.Username, fmt.Sprintf("🏰 Đội hình 10 acc: Bang [%s] (ID=%d, sức chứa %d) đã tạo xong -> kéo tối đa %d acc còn lại vào Bang!", cname, cid, maxMem, maxMem-1))
	m.tickSquadClanRelay()
}

// onDailyGoldFailed nhận báo hiệu Founder làm hết lượt NV hằng ngày / bị hủy 5 lần liên tiếp mà chưa đủ 10k vàng ->
// lập tức chuyển gậy gom vàng sang acc NV #12 kế tiếp trong đội!
func (m *Manager) onDailyGoldFailed(acc model.Account, msg string) {
	today := todayVNDateKey()
	clearCmd := false

	m.mu.Lock()
	m.ensureSquadMapsLocked()
	m.dailyExhaustedDay[acc.ID] = today
	if m.squadActiveFounder[acc.ServerID] == acc.ID {
		delete(m.squadActiveFounder, acc.ServerID)
		clearCmd = true
	}
	m.mu.Unlock()

	if clearCmd && m.hub.IsConnected(acc.ID) {
		_ = m.hub.SendTo(acc.ID, protocol.ServerCmd{Cmd: "clan_create_clear"})
	}
	m.addLog("INFO", acc.Username, fmt.Sprintf("🔁 Hết lượt Bò Mộng chưa đủ 10k vàng (%s) -> chuyển gậy sang acc kế tiếp!", strings.TrimSpace(msg)))
	m.tickSquadClanRelay()
}

// tickSquadClanRelay điều phối đội hình 10 acc / Bang (1 Chủ Bang + 9 thành viên):
// 1) Chỉ bầu đúng 1 Founder mỗi server đi gom 10k vàng (ưu tiên vàng cao nhất, chưa hết lượt hôm nay).
// 2) Founder tạo Bang xong -> lập tức đẩy clan_assign cho tối đa 9 acc cùng server + cấu hình Chủ Bang duyệt.
// 3) Khi cả đội đã vào đủ (hoặc full 10/10) -> thả Chủ Bang khỏi trạng thái trực duyệt để cả 10 acc đi cày & làm NV Bang chung!
func (m *Manager) tickSquadClanRelay() {
	cfg := m.store.GetClanConfig()
	if cfg.Enabled && cfg.AutoCreateMode != "off" {
		return
	}

	accs := m.store.GetAccounts()
	profs := m.store.GetProfiles()
	profMap := make(map[string]model.FarmProfile, len(profs))
	for _, p := range profs {
		profMap[p.ID] = p
	}
	accMap := make(map[string]model.Account, len(accs))
	for _, a := range accs {
		accMap[a.ID] = a
	}

	today := todayVNDateKey()
	nowMs := model.NowUnixMs()

	type cmdOut struct {
		accID string
		cmd   protocol.ServerCmd
	}
	var outCmds []cmdOut
	var logs []struct{ lvl, acc, msg string }

	m.mu.Lock()
	m.ensureSquadMapsLocked()

	// Gom danh sách acc thuộc chế độ auto_create_* theo từng server (bỏ qua Mốc 2 NV#12 vì đến NV vào bang là ngưng, không tạo bang)
	squadBySv := make(map[string][]model.Account)
	for _, a := range accs {
		if isAuxRole(a.AccountRole) {
			continue
		}
		p, ok := profMap[a.ProfileID]
		if !ok || !isSquadAutoCreateMode(p.ProfileClanMode) || stopsAtClanQuestWithoutCreating(a, p) {
			continue
		}
		squadBySv[a.ServerID] = append(squadBySv[a.ServerID], a)
	}

	assignedElsewhere := make(map[string]bool)
	openSquadBySv := make(map[string]*squadClanState)

	// Pha 0: Khôi phục / MỞ LẠI tự động Bang đội hình đang có Chủ Bang (role=0) còn slot (kể cả vừa bị idleTimeout thả tạm trước đó!)
	activeSquadSv := make(map[string]bool)
	for _, sc := range m.squadClans {
		if !sc.LeaderReleased {
			activeSquadSv[sc.ServerID] = true
		}
	}
	for svID, list := range squadBySv {
		if activeSquadSv[svID] {
			continue
		}
		hasClanless := false
		var existingLeader model.Account
		var existingRt *model.AccountRuntime
		for _, a := range list {
			rt := m.runtimes[a.ID]
			if rt == nil || !rt.Running || !rt.Connected || rt.CharName == "" {
				continue
			}
			if !rt.HasClan && isSquadClanEligible(rt) {
				hasClanless = true
			} else if rt.HasClan && rt.ClanID > 0 && rt.ClanName != "" && rt.ClanRole == 0 && rt.ClanMax > 1 && rt.ClanCurr < rt.ClanMax {
				if existingRt == nil || rt.ClanCurr < existingRt.ClanCurr {
					existingLeader = a
					existingRt = rt
				}
			}
		}
		if hasClanless && existingRt != nil {
			key := fmt.Sprintf("%s:%d", svID, existingRt.ClanID)
			maxM := existingRt.ClanMax
			if maxM > 10 {
				maxM = 10
			}
			if sc, exists := m.squadClans[key]; exists {
				if sc.LeaderReleased && existingRt.ClanCurr < maxM {
					sc.LeaderReleased = false
					sc.CurrMember = existingRt.ClanCurr
					sc.MaxMember = maxM
					sc.CreatedAt = nowMs
					sc.LastActivityAt = nowMs
					for mid := range sc.AssignedMembers {
						if mrt := m.runtimes[mid]; mrt == nil || !mrt.Running || !mrt.HasClan {
							delete(sc.AssignedMembers, mid)
						}
					}
					logs = append(logs, struct{ lvl, acc, msg string }{
						"LOOT", existingLeader.Username,
						fmt.Sprintf("🏰 Mở lại Bang đội hình [%s] (ID=%d, %d/%d) -> đón đồng đội mới lên NV#12 vào chung Bang!", existingRt.ClanName, existingRt.ClanID, existingRt.ClanCurr, maxM),
					})
				}
			} else {
				m.squadClans[key] = &squadClanState{
					ServerID:        svID,
					ClanID:          existingRt.ClanID,
					ClanName:        existingRt.ClanName,
					LeaderID:        existingLeader.ID,
					LeaderChar:      existingRt.CharName,
					MaxMember:       maxM,
					CurrMember:      existingRt.ClanCurr,
					AssignedMembers: make(map[string]bool),
					CreatedAt:       nowMs,
					LastActivityAt:  nowMs,
				}
				logs = append(logs, struct{ lvl, acc, msg string }{
					"LOOT", existingLeader.Username,
					fmt.Sprintf("🏰 Khôi phục Bang đội hình [%s] (ID=%d, %d/%d) -> kéo nốt đồng đội vào Bang!", existingRt.ClanName, existingRt.ClanID, existingRt.ClanCurr, maxM),
				})
			}
		}
	}

	// Pha 1: Cập nhật các Bang đội hình đang mở, kéo tối đa 9 thành viên vào và giải phóng Chủ Bang khi đủ
	for key, sc := range m.squadClans {
		if sc.LeaderReleased {
			continue
		}
		assignedElsewhere[sc.LeaderID] = true
		if nowMs-sc.CreatedAt > 900_000 {
			delete(m.squadClans, key)
			continue
		}
		leaderRt := m.runtimes[sc.LeaderID]
		if leaderRt == nil || !leaderRt.Running || !leaderRt.Connected {
			// Chủ Bang tạm mất kết nối -> chờ tối đa 60s trước khi gỡ
			if nowMs-sc.LastActivityAt > 60_000 {
				sc.LeaderReleased = true
			}
			continue
		}

		joinedCnt := 1 // Chủ Bang
		allAssignedJoined := true
		allowedChars := make([]string, 0, len(sc.AssignedMembers))
		for mid := range sc.AssignedMembers {
			assignedElsewhere[mid] = true
			mrt := m.runtimes[mid]
			if mrt != nil && mrt.HasClan {
				joinedCnt++
			} else if mrt != nil && mrt.Running && mrt.Connected {
				allAssignedJoined = false
				if mrt.CharName != "" {
					allowedChars = append(allowedChars, mrt.CharName)
				}
			}
		}
		if joinedCnt > sc.CurrMember {
			sc.CurrMember = joinedCnt
		}
		if leaderRt.ClanCurr > sc.CurrMember {
			sc.CurrMember = leaderRt.ClanCurr
		}

		// Kéo thêm thành viên NV #12 chưa có bang cùng server cho tới đủ MaxMember (10 = 1 chủ + 9 mem)
		pendingCnt := 0
		for mid := range sc.AssignedMembers {
			if mrt := m.runtimes[mid]; mrt != nil && mrt.Running && mrt.Connected && !mrt.HasClan {
				pendingCnt++
			}
		}
		addedAny := false
		remainingClanless := 0
		for _, cand := range squadBySv[sc.ServerID] {
			if cand.ID == sc.LeaderID || assignedElsewhere[cand.ID] {
				continue
			}
			crt := m.runtimes[cand.ID]
			if !isSquadClanEligible(crt) {
				if crt != nil && crt.Running && !crt.HasClan {
					remainingClanless++
				}
				continue
			}
			if sc.CurrMember+pendingCnt < sc.MaxMember {
				sc.AssignedMembers[cand.ID] = true
				assignedElsewhere[cand.ID] = true
				pendingCnt++
				sc.LastActivityAt = nowMs
				addedAny = true
				allAssignedJoined = false
				if crt.CharName != "" {
					allowedChars = append(allowedChars, crt.CharName)
				}
				outCmds = append(outCmds, cmdOut{
					accID: cand.ID,
					cmd: protocol.ServerCmd{
						Cmd: "clan_assign",
						Data: map[string]interface{}{
							"clan_id":   sc.ClanID,
							"clan_name": sc.ClanName,
							"mode":      "wait_accept",
						},
					},
				})
				logs = append(logs, struct{ lvl, acc, msg string }{
					"INFO", cand.Username,
					fmt.Sprintf("🏰 Đội hình 10 acc: điều %s xin vào Bang [%s] (%d/%d)", crt.CharName, sc.ClanName, sc.CurrMember+pendingCnt, sc.MaxMember),
				})
			} else {
				remainingClanless++
			}
		}

		if addedAny || len(allowedChars) > 0 {
			outCmds = append(outCmds, cmdOut{
				accID: sc.LeaderID,
				cmd: protocol.ServerCmd{
					Cmd: "clan_leader_config",
					Data: map[string]interface{}{
						"accept_all":    false,
						"allowed_chars": allowedChars,
						"promote":       true,
					},
				},
			})
		}

		full := sc.CurrMember >= sc.MaxMember
		doneAllTeam := allAssignedJoined && remainingClanless == 0 && len(sc.AssignedMembers) > 0 && nowMs-sc.LastActivityAt >= 12_000
		idleTimeout := allAssignedJoined && nowMs-sc.LastActivityAt >= 90_000
		if full || doneAllTeam || idleTimeout {
			sc.LeaderReleased = true
			outCmds = append(outCmds, cmdOut{
				accID: sc.LeaderID,
				cmd:   protocol.ServerCmd{Cmd: "clan_leader_release"},
			})
			logs = append(logs, struct{ lvl, acc, msg string }{
				"LOOT", accMap[sc.LeaderID].Username,
				fmt.Sprintf("🏰 Bang [%s] đã nhận đủ %d/%d người -> giải phóng Chủ Bang cùng cả đội đi đánh quái/làm NV!", sc.ClanName, sc.CurrMember, sc.MaxMember),
			})
			continue
		}

		if sc.CurrMember+pendingCnt < sc.MaxMember {
			openSquadBySv[sc.ServerID] = sc
		}
	}

	// Pha 2: Với mỗi server CHƯA có Bang đội hình còn chỗ -> bầu đúng 1 Founder gom 10k vàng
	for svID, list := range squadBySv {
		hasExistingLeaderWithRoom := false
		for _, a := range list {
			if rt := m.runtimes[a.ID]; rt != nil && rt.Running && rt.Connected && rt.HasClan && rt.ClanRole == 0 && rt.ClanMax > 1 && rt.ClanCurr < rt.ClanMax {
				hasExistingLeaderWithRoom = true
				break
			}
		}
		if openSquadBySv[svID] != nil || hasExistingLeaderWithRoom {
			// Đang có Bang còn chỗ -> thu hồi Founder cũ (nếu có) để nó xin vào Bang luôn!
			if fid := m.squadActiveFounder[svID]; fid != "" {
				delete(m.squadActiveFounder, svID)
				outCmds = append(outCmds, cmdOut{accID: fid, cmd: protocol.ServerCmd{Cmd: "clan_create_clear"}})
			}
			continue
		}

		curFounder := m.squadActiveFounder[svID]
		if curFounder != "" {
			frt := m.runtimes[curFounder]
			// Nếu trong đội có acc khác đã cán mốc >= 10k vàng trước trong khi Founder hiện tại chưa đủ -> chuyển gậy ngay để lập Bang tức thì!
			fasterRichID := ""
			if frt != nil && frt.Gold < 10_000 {
				for _, a := range list {
					if a.ID == curFounder || assignedElsewhere[a.ID] {
						continue
					}
					if crt := m.runtimes[a.ID]; isSquadClanEligible(crt) && crt.Gold >= 10_000 {
						fasterRichID = a.ID
						break
					}
				}
			}
			if !isSquadClanEligible(frt) || assignedElsewhere[curFounder] || fasterRichID != "" {
				delete(m.squadActiveFounder, svID)
				if frt != nil && frt.Connected {
					outCmds = append(outCmds, cmdOut{accID: curFounder, cmd: protocol.ServerCmd{Cmd: "clan_create_clear"}})
				}
				curFounder = ""
			}
		}
		if curFounder != "" {
			continue
		}

		// Tập hợp ứng viên NV #12 chưa có bang, chưa được gán Bang nào
		var fresh, exhausted []model.Account
		for _, a := range list {
			if assignedElsewhere[a.ID] {
				continue
			}
			rt := m.runtimes[a.ID]
			if !isSquadClanEligible(rt) {
				continue
			}
			if m.dailyExhaustedDay[a.ID] == today {
				exhausted = append(exhausted, a)
			} else {
				fresh = append(fresh, a)
			}
		}
		pool := fresh
		allExhausted := false
		if len(pool) == 0 {
			pool = exhausted
			allExhausted = true
		}
		if len(pool) == 0 {
			continue
		}
		// Ưu tiên acc đang nhiều vàng nhất (acc >= 10k lập Bang ngay trong vài giây!)
		sort.Slice(pool, func(i, j int) bool {
			gi := int64(0)
			gj := int64(0)
			if r := m.runtimes[pool[i].ID]; r != nil {
				gi = r.Gold
			}
			if r := m.runtimes[pool[j].ID]; r != nil {
				gj = r.Gold
			}
			if gi != gj {
				return gi > gj
			}
			return pool[i].ID < pool[j].ID
		})

		best := pool[0]
		prof := profMap[best.ProfileID]
		method := "daily_quest"
		switch prof.ProfileClanMode {
		case "auto_create_gold_mule":
			method = "gold_mule"
		case "auto_create_farm":
			method = "farm"
		default:
			if allExhausted {
				method = "farm"
			}
		}
		m.squadActiveFounder[svID] = best.ID
		goldNow := int64(0)
		charNow := best.LastCharName
		if r := m.runtimes[best.ID]; r != nil {
			goldNow = r.Gold
			if r.CharName != "" {
				charNow = r.CharName
			}
		}
		outCmds = append(outCmds, cmdOut{
			accID: best.ID,
			cmd: protocol.ServerCmd{
				Cmd: "clan_create_assign",
				Data: map[string]interface{}{
					"method":         method,
					"gold_need":      int64(10000),
					"name_prefix":    "",
					"sll_pipeline":   false,
					"squad_leader":   true,
					"daily_level":    prof.DailyLevel,
					"daily_do_mob":   prof.DailyDoMob,
					"daily_do_gold":  prof.DailyDoGold,
					"daily_do_kill":  prof.DailyDoKill,
					"daily_do_thief": prof.DailyDoThief,
				},
			},
		})
		logs = append(logs, struct{ lvl, acc, msg string }{
			"INFO", best.Username,
			fmt.Sprintf("🏰 Đội hình 10 acc (%s): bầu %s (%s vàng) làm Chủ Bang gom 10k (%s), các acc còn lại đợi vào chung 1 Bang!", svID, charNow, strconv.FormatInt(goldNow, 10), method),
		})
	}
	m.mu.Unlock()

	for _, l := range logs {
		m.addLog(l.lvl, l.acc, l.msg)
	}
	for _, c := range outCmds {
		if m.hub.IsConnected(c.accID) {
			_ = m.hub.SendTo(c.accID, c.cmd)
		}
	}
}
