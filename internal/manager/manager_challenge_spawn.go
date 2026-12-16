package manager

import (
	"fmt"
	"strings"

	"hteam/modx-autoskh/internal/launcher"
	"hteam/modx-autoskh/internal/model"
	"hteam/modx-autoskh/internal/protocol"
)

func (m *Manager) spawnEphemeralChallengeDummy(svID, mode string, gender int, helpers []string, helperIdx int) {
	cfg := m.store.GetSettings()
	if m.swarm == nil || !launcher.IsSwarmAvailable(cfg.GameExePath) {
		m.addLog("WARN", "CHALLENGE", "Thiếu game/nro-swarm.exe nên không thể gọi acc bia ngầm -> hãy chuyển Mốc 3 tự đấm nhau")
		return
	}
	sv, ok := m.store.GetServerByID(svID)
	if !ok {
		return
	}

	var (
		user    string
		pass    string
		isGuest bool
		autoReg bool
	)
	if mode == "custom_helper" {
		if len(helpers) == 0 {
			m.addLog("WARN", "CHALLENGE", "Mốc 2 (acc phụ làm bia) đang trống danh sách -> hãy nhập tk|mk vào Profile")
			return
		}
		found := false
		for i := 0; i < len(helpers); i++ {
			idx := (helperIdx + i) % len(helpers)
			if u, p, ig, okLine := ParseChallengeHelperLine(helpers[idx]); okLine {
				user, pass, isGuest = u, p, ig
				helperIdx = (idx + 1) % len(helpers)
				found = true
				break
			}
		}
		if !found {
			m.addLog("WARN", "CHALLENGE", "Danh sách acc phụ làm bia không có dòng hợp lệ")
			return
		}
	} else {
		autoReg = true
		isGuest = true
	}

	nowMs := model.NowUnixMs()
	ephemID := fmt.Sprintf("%s%s_%d", ephemChallengePrefix, svID, nowMs%1_000_000)
	proxyID, customProxy := m.resolveChallengeDummyProxy(svID)
	fakeAcc := model.Account{
		ID:              ephemID,
		Username:        user,
		Password:        pass,
		ServerID:        svID,
		ProxyID:         proxyID,
		CustomProxy:     customProxy,
		PreferredGender: gender,
		PendingReg:      autoReg,
		IsGuestUser:     isGuest,
		AccountRole:     "pvp_dummy",
		MapID:           villageMapForGender(gender),
		ZoneMode:        "empty",
	}
	proxyStr, proxyType, _, prxErr := m.resolveProxyForAccount(fakeAcc, cfg)
	if prxErr != nil {
		m.addLog("ERROR", "NV#16", "Chặn mở acc bia tập (Proxy Fail-Closed): "+prxErr.Error())
		return
	}

	dummyProf := model.FarmProfile{
		ID:                 "ephem_pvp_dummy",
		Name:               "Challenge Dummy",
		DoMainQuest:        false,
		DynamicPowerMap:    false,
		AutoEquipGear:      false,
		AutoHarvestPea:     false,
		AutoUpPotential:    false,
		AutoBuyTDLT:        false,
		AutoBuyCharm:       false,
		AutoAskClanBean:    false,
		AutoDonateClanBean: false,
		AutoBeanHP:         0,
		AutoBeanMP:         0,
		PreferredGender:    gender,
		CharNamePrefix:     "bia",
		ChallengeQuestMode: mode,
	}

	spec := launcher.LaunchSpec{
		GameExePath: cfg.GameExePath,
		RuntimeDir:  m.store.RuntimeDir(),
		Account:     fakeAcc,
		Server:      sv,
		Profile:     dummyProf,
		ProxyStr:    proxyStr,
		ProxyType:   proxyType,
		SocketPort:  cfg.SocketPort,
		Headless:    true,
	}

	m.mu.Lock()
	m.ensureChallengeMapsLocked()
	sess := m.challengeSessions[svID]
	if sess == nil || len(sess.Hunters) == 0 {
		m.mu.Unlock()
		return
	}
	sess.TargetID = ephemID
	sess.TargetIsEphem = true
	sess.TargetGender = gender
	sess.TargetChar = ""
	sess.MapID = -1
	sess.ZoneID = -1
	sess.Ready = false
	sess.DummySpawnedAt = nowMs
	sess.LastProgressAt = nowMs
	sess.NextHelperIdx = helperIdx
	m.challengeDummies[ephemID] = &ephemChallengeDummy{
		ID:            ephemID,
		ServerID:      svID,
		Mode:          mode,
		Username:      user,
		Gender:        gender,
		MapID:         -1,
		ZoneID:        -1,
		StartedAt:     nowMs,
		LastHeartbeat: nowMs,
	}
	m.mu.Unlock()

	if _, err := m.swarm.StartAccount(spec); err != nil {
		m.addLog("WARN", "CHALLENGE", fmt.Sprintf("Không mở được acc bia %s: %v", ephemID, err))
		m.stopAndClearDummy(svID, ephemID, false)
		return
	}
	modeLabel := "User tự tạo (-101)"
	if mode == "custom_helper" {
		modeLabel = fmt.Sprintf("acc phụ %s", user)
	}
	m.addLog("INFO", "CHALLENGE", fmt.Sprintf("🤖 Gọi 1 %s chạy ngầm Rust làm bia NV #16 tại %s (không lưu vào Dàn Clone)", modeLabel, sv.Name))
}

func (m *Manager) tryPairSelfSpar(svID string) {
	accs := m.store.GetAccounts()
	var (
		pickTargetID string
		pickGender   int
		pickName     string
	)

	m.mu.Lock()
	m.ensureChallengeMapsLocked()
	sess := m.challengeSessions[svID]
	if sess == nil || sess.Mode != "self_spar" || sess.TargetID != "" || len(sess.Hunters) == 0 {
		m.mu.Unlock()
		return
	}
	if len(sess.Hunters) >= 2 {
		for _, a := range accs {
			if a.ServerID != svID {
				continue
			}
			if _, ok := sess.Hunters[a.ID]; ok {
				if rt := m.runtimes[a.ID]; rt != nil && rt.Connected && rt.Running {
					pickTargetID = a.ID
					pickGender = rt.Gender
					pickName = a.Username
					break
				}
			}
		}
	}
	if pickTargetID == "" {
		for _, a := range accs {
			if a.ServerID != svID || isAuxRole(a.AccountRole) {
				continue
			}
			if _, isHunter := sess.Hunters[a.ID]; isHunter {
				continue
			}
			rt := m.runtimes[a.ID]
			if rt == nil || rt.TaskID < 2 || isBusyMainQuestForPvp(rt) || m.isBusyForSparringTargetLocked(svID, a.ID, rt) {
				continue
			}
			pickTargetID = a.ID
			pickGender = rt.Gender
			pickName = a.Username
			break
		}
	}
	if pickTargetID == "" {
		m.mu.Unlock()
		return
	}
	delete(sess.Hunters, pickTargetID)
	sess.TargetID = pickTargetID
	sess.TargetIsEphem = false
	sess.TargetGender = pickGender
	sess.TargetChar = ""
	sess.MapID = -1
	sess.ZoneID = -1
	sess.Ready = false
	sess.DummySpawnedAt = model.NowUnixMs()
	sess.LastProgressAt = sess.DummySpawnedAt
	m.mu.Unlock()

	targetMap := villageMapForGender(pickGender)
	m.addLog("INFO", "CHALLENGE", fmt.Sprintf("🥊 Mốc 3 tự đấm nhau: điều %s ra Làng Map %d khu vắng làm bia (tắt ăn đậu)", pickName, targetMap))
	_ = m.hub.SendTo(pickTargetID, protocol.ServerCmd{
		Cmd: "challenge_assign",
		Data: map[string]interface{}{
			"role":         "target",
			"map_id":       targetMap,
			"zone_id":      -1,
			"no_home_bean": true,
			"mode":         "self_spar",
		},
	})
}

func (m *Manager) stopAndClearDummy(svID, dummyID string, advanceHelper bool) {
	var hunterIDs []string
	m.mu.Lock()
	m.ensureChallengeMapsLocked()
	delete(m.challengeDummies, dummyID)
	delete(m.fatalErrors, dummyID)
	if sess := m.challengeSessions[svID]; sess != nil && sess.TargetID == dummyID {
		sess.TargetID = ""
		sess.TargetIsEphem = false
		sess.TargetChar = ""
		sess.MapID = -1
		sess.ZoneID = -1
		sess.Ready = false
		sess.DummySpawnedAt = 0
		if advanceHelper && len(sess.HelperAccounts) > 0 {
			sess.NextHelperIdx = (sess.NextHelperIdx + 1) % len(sess.HelperAccounts)
		}
		for hid := range sess.Hunters {
			hunterIDs = append(hunterIDs, hid)
		}
	}
	m.mu.Unlock()

	_ = m.hub.SendTo(dummyID, protocol.ServerCmd{Cmd: "exit"})
	m.hub.Disconnect(dummyID)
	if m.swarm != nil {
		m.swarm.StopAccount(dummyID)
	}
	m.stickyMu.Lock()
	delete(m.stickySessions, dummyID)
	m.stickyMu.Unlock()
	for _, hid := range hunterIDs {
		_ = m.hub.SendTo(hid, protocol.ServerCmd{Cmd: "challenge_clear"})
	}
}

func (m *Manager) resolveChallengeDummyProxy(svID string) (string, string) {
	accs := m.store.GetAccounts()
	cfg := m.store.GetSettings()
	m.mu.RLock()
	sess := m.challengeSessions[svID]
	hunterSet := make(map[string]bool)
	if sess != nil {
		for hid := range sess.Hunters {
			hunterSet[hid] = true
		}
	}
	m.mu.RUnlock()

	fallbackCustom := ""
	hunterFixedProxy := ""
	hunterUsesHome := false
	for _, a := range accs {
		cp := strings.TrimSpace(a.CustomProxy)
		if hunterSet[a.ID] {
			if cp != "" {
				return "custom", cp
			}
			pid := strings.TrimSpace(a.ProxyID)
			if pid != "" && pid != "auto" && pid != "home" && hunterFixedProxy == "" {
				hunterFixedProxy = pid
			}
			if pid == "home" {
				hunterUsesHome = true
			}
		} else if cp != "" && fallbackCustom == "" && a.ServerID == svID {
			fallbackCustom = cp
		}
	}
	if hunterFixedProxy != "" {
		return hunterFixedProxy, ""
	}
	if cfg.MaxAccPerProxy > 0 {
		for _, p := range m.store.GetProxies() {
			if p.Host != "" && p.Port > 0 && p.Status != "die" {
				return "auto", ""
			}
		}
	}
	if fallbackCustom != "" {
		return "custom", fallbackCustom
	}
	if hunterUsesHome {
		return "home", ""
	}
	return "auto", ""
}

func (m *Manager) onChallengeClientDisconnect(accountID string) {
	var (
		clearHunters []string
		affectedSv   string
		wasHunter    bool
		stopEphemID  string
	)
	m.mu.Lock()
	m.ensureChallengeMapsLocked()
	if d, ok := m.challengeDummies[accountID]; ok {
		affectedSv = d.ServerID
		stopEphemID = accountID
		delete(m.challengeDummies, accountID)
		if sess := m.challengeSessions[affectedSv]; sess != nil && sess.TargetID == accountID {
			sess.TargetID = ""
			sess.TargetIsEphem = false
			sess.TargetChar = ""
			sess.MapID = -1
			sess.ZoneID = -1
			sess.Ready = false
			for hid := range sess.Hunters {
				clearHunters = append(clearHunters, hid)
			}
		}
	} else {
		for sv, sess := range m.challengeSessions {
			if sess.TargetID == accountID {
				sess.TargetID = ""
				sess.TargetChar = ""
				sess.MapID = -1
				sess.ZoneID = -1
				sess.Ready = false
				for hid := range sess.Hunters {
					clearHunters = append(clearHunters, hid)
				}
			}
			if _, ok := sess.Hunters[accountID]; ok {
				affectedSv = sv
				wasHunter = true
			}
		}
	}
	m.mu.Unlock()

	if stopEphemID != "" {
		_ = m.hub.SendTo(stopEphemID, protocol.ServerCmd{Cmd: "exit"})
		m.hub.Disconnect(stopEphemID)
		if m.swarm != nil {
			m.swarm.StopAccount(stopEphemID)
		}
	}
	for _, hid := range clearHunters {
		_ = m.hub.SendTo(hid, protocol.ServerCmd{Cmd: "challenge_clear"})
	}
	if wasHunter && affectedSv != "" {
		m.removeChallengeHunter(affectedSv, accountID, "")
	}
}

func (m *Manager) tickChallengeSessions() {
	nowMs := model.NowUnixMs()
	type staleHunter struct{ sv, id string }
	type staleDummy struct{ sv, id, reason string }
	type staleSelfTarget struct {
		sv      string
		id      string
		reason  string
		hunters []string
	}
	var (
		staleHunters     []staleHunter
		staleDummies     []staleDummy
		staleSelfTargets []staleSelfTarget
		selfPairSvs      []string
	)

	m.mu.Lock()
	m.ensureChallengeMapsLocked()
	for sv, sess := range m.challengeSessions {
		for hid, h := range sess.Hunters {
			done := false
			if rt := m.runtimes[hid]; rt != nil && rt.Connected && (rt.TaskID > 16 || (rt.TaskID == 16 && rt.TaskIndex > 0)) {
				done = true
			}
			if done || nowMs-h.LastNeedAt > challengeHunterTTLMs {
				staleHunters = append(staleHunters, staleHunter{sv, hid})
			}
		}
		if sess.TargetIsEphem && sess.TargetID != "" {
			if !sess.Ready && sess.DummySpawnedAt > 0 && nowMs-sess.DummySpawnedAt > challengeDummyReadyMaxMs {
				staleDummies = append(staleDummies, staleDummy{sv, sess.TargetID, fmt.Sprintf("quá %ds chưa sẵn sàng", challengeDummyReadyMaxMs/1000)})
			} else if d := m.challengeDummies[sess.TargetID]; d != nil && d.LastHeartbeat > 0 && nowMs-d.LastHeartbeat > challengeDummyHbMaxMs {
				staleDummies = append(staleDummies, staleDummy{sv, sess.TargetID, fmt.Sprintf("mất nhịp tim >%ds", challengeDummyHbMaxMs/1000)})
			} else if sess.Ready && len(sess.Hunters) > 0 && sess.LastProgressAt > 0 && nowMs-sess.LastProgressAt > challengeZeroProgMaxMs {
				staleDummies = append(staleDummies, staleDummy{sv, sess.TargetID, fmt.Sprintf("quá %ds không tăng tiến độ NV #16", challengeZeroProgMaxMs/1000)})
			}
		} else if !sess.TargetIsEphem && sess.TargetID != "" {
			rt := m.runtimes[sess.TargetID]
			reason := ""
			if rt == nil || !rt.Running || !rt.Connected {
				reason = "mất kết nối"
			} else if !sess.Ready && sess.DummySpawnedAt > 0 && nowMs-sess.DummySpawnedAt > challengeDummyReadyMaxMs {
				reason = fmt.Sprintf("quá %ds chưa sẵn sàng", challengeDummyReadyMaxMs/1000)
			} else if sess.Ready && len(sess.Hunters) > 0 && sess.LastProgressAt > 0 && nowMs-sess.LastProgressAt > challengeZeroProgMaxMs {
				reason = fmt.Sprintf("quá %ds không tăng tiến độ NV #16", challengeZeroProgMaxMs/1000)
			}
			if reason != "" {
				st := staleSelfTarget{sv: sv, id: sess.TargetID, reason: reason}
				for hid := range sess.Hunters {
					st.hunters = append(st.hunters, hid)
				}
				sess.TargetID = ""
				sess.TargetChar = ""
				sess.MapID = -1
				sess.ZoneID = -1
				sess.Ready = false
				sess.DummySpawnedAt = 0
				staleSelfTargets = append(staleSelfTargets, st)
			}
		}
		if sess.Mode == "self_spar" && sess.TargetID == "" && len(sess.Hunters) > 0 {
			selfPairSvs = append(selfPairSvs, sv)
		}
	}
	m.mu.Unlock()

	for _, sh := range staleHunters {
		_ = m.hub.SendTo(sh.id, protocol.ServerCmd{Cmd: "challenge_clear"})
		m.removeChallengeHunter(sh.sv, sh.id, "")
	}
	for _, sd := range staleDummies {
		m.addLog("WARN", "CHALLENGE", fmt.Sprintf("Acc bia %s %s -> tạo lại acc bia mới", sd.id, sd.reason))
		m.stopAndClearDummy(sd.sv, sd.id, true)
	}
	for _, st := range staleSelfTargets {
		m.addLog("WARN", "CHALLENGE", fmt.Sprintf("Acc bia tự đấu %s %s -> giải phóng & ghép lại cặp khác", st.id, st.reason))
		_ = m.hub.SendTo(st.id, protocol.ServerCmd{Cmd: "challenge_clear"})
		for _, hid := range st.hunters {
			_ = m.hub.SendTo(hid, protocol.ServerCmd{Cmd: "challenge_clear"})
		}
	}
	for _, sv := range selfPairSvs {
		m.tryPairSelfSpar(sv)
	}
}

func (m *Manager) stopAllChallengeDummies() {
	m.mu.Lock()
	m.ensureChallengeMapsLocked()
	ephemIDs := make([]string, 0, len(m.challengeDummies))
	for id := range m.challengeDummies {
		ephemIDs = append(ephemIDs, id)
	}
	realTargets := make([]string, 0, len(m.challengeSessions))
	for _, sess := range m.challengeSessions {
		if !sess.TargetIsEphem && sess.TargetID != "" {
			realTargets = append(realTargets, sess.TargetID)
		}
	}
	m.challengeDummies = make(map[string]*ephemChallengeDummy)
	m.challengeSessions = make(map[string]*challengeSession)
	m.mu.Unlock()

	for _, id := range ephemIDs {
		_ = m.hub.SendTo(id, protocol.ServerCmd{Cmd: "exit"})
		m.hub.Disconnect(id)
		if m.swarm != nil {
			m.swarm.StopAccount(id)
		}
	}
	for _, id := range realTargets {
		_ = m.hub.SendTo(id, protocol.ServerCmd{Cmd: "challenge_clear"})
	}
}
