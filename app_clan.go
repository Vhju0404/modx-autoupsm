package main

import (
	"encoding/json"
	"fmt"
	"strconv"
	"strings"

	"hteam/modx-autoskh/internal/model"
	"hteam/modx-autoskh/internal/proxy"
)

type ImportClanLeadersRequest struct {
	RawText     string `json:"raw_text"`
	ServerID    string `json:"server_id"`
	Quota       int    `json:"quota"`
	ProxyID     string `json:"proxy_id"`
	CustomProxy string `json:"custom_proxy"`
	AutoProbe   bool   `json:"auto_probe"`
}

type ImportManualClansRequest struct {
	RawText  string `json:"raw_text"`
	ServerID string `json:"server_id"`
	Quota    int    `json:"quota"`
}

type ImportClansResult struct {
	Added   int      `json:"added"`
	Skipped int      `json:"skipped"`
	ClanIDs []string `json:"clan_ids"`
}

type AutoReplenishClanRequest struct {
	ProfileID       string `json:"profile_id"`
	PreferredGender int    `json:"preferred_gender"`
	ProxyID         string `json:"proxy_id"`
	CustomProxy     string `json:"custom_proxy"`
	StartMode       string `json:"start_mode"` // "headless" | "visible" | "none"
}

type AutoReplenishClanResult struct {
	CreatedTotal int            `json:"created_total"`
	ByServer     map[string]int `json:"by_server"`
	Message      string         `json:"message"`
}

func normalizeServerToken(raw, fallback string, servers ...[]model.ServerConfig) string {
	s := strings.TrimSpace(raw)
	if s == "" {
		return fallback
	}
	if n, err := strconv.Atoi(s); err == nil && n >= 1 && n <= 15 {
		return fmt.Sprintf("sv%d", n)
	}
	low := strings.ToLower(s)
	compact := strings.ReplaceAll(strings.ReplaceAll(low, " ", ""), "_", "")
	if len(servers) > 0 {
		for _, sv := range servers[0] {
			if strings.EqualFold(sv.ID, low) || strings.EqualFold(sv.ID, compact) {
				return sv.ID
			}
			svCompact := strings.ReplaceAll(strings.ReplaceAll(strings.ToLower(sv.Name), " ", ""), "_", "")
			if svCompact == compact {
				return sv.ID
			}
		}
	}
	switch compact {
	case "super1", "s1":
		return "super1"
	case "super2", "s2":
		return "super2"
	case "super3", "s3":
		return "super3"
	case "vip2", "v2":
		return "vip2"
	case "universe1", "u1":
		return "u1"
	case "naga":
		return "naga"
	}
	if strings.HasPrefix(compact, "vutru") || strings.HasPrefix(compact, "vũtrụ") {
		rest := strings.TrimPrefix(strings.TrimPrefix(compact, "vutru"), "vũtrụ")
		if n, err := strconv.Atoi(rest); err == nil && n >= 1 && n <= 15 {
			return fmt.Sprintf("sv%d", n)
		}
	}
	return compact
}

func (a *App) ImportClanLeaders(req ImportClanLeadersRequest) (ImportClansResult, error) {
	cfg := a.store.GetClanConfig()
	defQuota := req.Quota
	if defQuota <= 0 {
		defQuota = cfg.ClonesPerClan
	}
	if sv, ok := a.store.GetServerByID(req.ServerID); ok {
		req.ServerID = sv.ID
	}
	defProf := "prof_moc2_clan"
	if p, ok := a.store.GetProfileByID(defProf); ok {
		defProf = p.ID
	}

	customPrx := strings.TrimSpace(req.CustomProxy)
	prxID := strings.TrimSpace(req.ProxyID)
	if customPrx != "" {
		cp, err := proxy.ParseLine(customPrx, "http")
		if err != nil {
			return ImportClansResult{}, fmt.Errorf("proxy chủ bang không hợp lệ: %v", err)
		}
		customPrx = proxy.NormalizeRaw(cp)
		prxID = "custom"
	} else if prxID == "" {
		prxID = "auto"
	}

	rawText := strings.TrimPrefix(req.RawText, "\uFEFF")
	lines := strings.Split(strings.ReplaceAll(rawText, "\r\n", "\n"), "\n")
	now := model.NowUnixMs()
	added := 0
	skipped := 0
	var candLeaders []model.Account
	var candClans []model.ClanTarget
	parsedSet := make(map[string]bool)

	for _, rawLine := range lines {
		line := strings.TrimSpace(rawLine)
		if line == "" || strings.HasPrefix(line, "#") {
			continue
		}
		sep := "|"
		if !strings.Contains(line, "|") {
			if strings.Contains(line, "\t") {
				sep = "\t"
			} else if strings.Contains(line, ":") {
				sep = ":"
			} else if strings.Contains(line, ",") {
				sep = ","
			}
		}
		parts := strings.Split(line, sep)
		if len(parts) < 2 {
			skipped++
			continue
		}
		user := strings.TrimSpace(parts[0])
		pass := strings.TrimSpace(parts[1])
		if user == "" {
			skipped++
			continue
		}
		isGuest := pass == "" && strings.HasPrefix(strings.ToLower(user), "user")
		if !isGuest && pass == "" {
			skipped++
			continue
		}

		svID := req.ServerID
		if len(parts) >= 3 && strings.TrimSpace(parts[2]) != "" {
			svID = normalizeServerToken(parts[2], req.ServerID, a.store.GetServers())
		}
		quota := defQuota
		if len(parts) >= 4 && strings.TrimSpace(parts[3]) != "" {
			if q, err := strconv.Atoi(strings.TrimSpace(parts[3])); err == nil && q > 0 {
				quota = q
			}
		}

		key := strings.ToLower(user) + "@" + svID
		if parsedSet[key] {
			skipped++
			continue
		}
		parsedSet[key] = true

		accID := newID("ldr")
		clanID := newID("clan")
		candLeaders = append(candLeaders, model.Account{
			ID:              accID,
			Tag:             "Chủ Bang",
			Username:        user,
			Password:        pass,
			ServerID:        svID,
			ProfileID:       defProf,
			MapID:           -1,
			ZoneMode:        "profile",
			PreferredGender: -1,
			ProxyID:         prxID,
			CustomProxy:     customPrx,
			IsGuestUser:     isGuest,
			AccountRole:     "clan_leader",
			Note:            "Chủ Bang (chỉ đọc bang & duyệt đơn)",
			CreatedAt:       now + int64(len(candLeaders)),
		})
		candClans = append(candClans, model.ClanTarget{
			ID:              clanID,
			Mode:            "leader_acc",
			ServerID:        svID,
			LeaderAccountID: accID,
			LeaderUsername:  user,
			Quota:           quota,
			Status:          "pending_probe",
			UpdatedAt:       now,
		})
	}

	var acceptedLeaders []model.Account
	var createdClanIDs []string
	if len(candClans) > 0 {
		if err := a.store.MutateClansSlice(func(cur []model.ClanTarget) ([]model.ClanTarget, bool) {
			seenLeader := make(map[string]bool, len(cur))
			for _, c := range cur {
				if c.LeaderUsername != "" {
					seenLeader[strings.ToLower(c.LeaderUsername)+"@"+c.ServerID] = true
				}
			}
			for i, cand := range candClans {
				key := strings.ToLower(cand.LeaderUsername) + "@" + cand.ServerID
				if seenLeader[key] {
					skipped++
					continue
				}
				seenLeader[key] = true
				cur = append(cur, cand)
				acceptedLeaders = append(acceptedLeaders, candLeaders[i])
				createdClanIDs = append(createdClanIDs, cand.ID)
				added++
			}
			return cur, added > 0
		}); err != nil {
			return ImportClansResult{}, err
		}
	}

	if added > 0 {
		if err := a.store.MutateAccounts(func(cur []model.Account) ([]model.Account, bool) {
			return append(cur, acceptedLeaders...), len(acceptedLeaders) > 0
		}); err != nil {
			return ImportClansResult{}, err
		}
		if req.AutoProbe {
			a.mgr.ProbeClanLeaders(createdClanIDs)
		}
		a.bumpAndEmitNow()
	}
	return ImportClansResult{Added: added, Skipped: skipped, ClanIDs: createdClanIDs}, nil
}

func (a *App) ImportManualClans(req ImportManualClansRequest) (ImportClansResult, error) {
	cfg := a.store.GetClanConfig()
	defQuota := req.Quota
	if defQuota <= 0 {
		defQuota = cfg.ClonesPerClan
	}
	if sv, ok := a.store.GetServerByID(req.ServerID); ok {
		req.ServerID = sv.ID
	}

	rawText := strings.TrimPrefix(req.RawText, "\uFEFF")
	lines := strings.Split(strings.ReplaceAll(rawText, "\r\n", "\n"), "\n")
	now := model.NowUnixMs()
	added := 0
	skipped := 0
	var candClans []model.ClanTarget
	parsedSet := make(map[string]bool)

	for _, rawLine := range lines {
		line := strings.TrimSpace(rawLine)
		if line == "" || strings.HasPrefix(line, "#") {
			continue
		}
		parts := strings.Split(line, "|")
		name := strings.TrimSpace(parts[0])
		if name == "" {
			skipped++
			continue
		}
		svID := req.ServerID
		if len(parts) >= 2 && strings.TrimSpace(parts[1]) != "" {
			svID = normalizeServerToken(parts[1], req.ServerID, a.store.GetServers())
		}
		quota := defQuota
		if len(parts) >= 3 && strings.TrimSpace(parts[2]) != "" {
			if q, err := strconv.Atoi(strings.TrimSpace(parts[2])); err == nil && q > 0 {
				quota = q
			}
		}

		key := strings.ToLower(name) + "@" + svID
		if parsedSet[key] {
			skipped++
			continue
		}
		parsedSet[key] = true

		id := newID("clan")
		candClans = append(candClans, model.ClanTarget{
			ID:        id,
			Mode:      "manual_name",
			ServerID:  svID,
			ClanName:  name,
			Quota:     quota,
			Status:    "ready",
			UpdatedAt: now,
		})
	}

	var createdIDs []string
	if len(candClans) > 0 {
		if err := a.store.MutateClansSlice(func(cur []model.ClanTarget) ([]model.ClanTarget, bool) {
			seen := make(map[string]bool, len(cur))
			for _, c := range cur {
				if c.ClanName != "" {
					seen[strings.ToLower(strings.TrimSpace(c.ClanName))+"@"+c.ServerID] = true
				}
			}
			for _, cand := range candClans {
				key := strings.ToLower(strings.TrimSpace(cand.ClanName)) + "@" + cand.ServerID
				if seen[key] {
					skipped++
					continue
				}
				seen[key] = true
				cur = append(cur, cand)
				createdIDs = append(createdIDs, cand.ID)
				added++
			}
			return cur, added > 0
		}); err != nil {
			return ImportClansResult{}, err
		}
	}

	if added > 0 {
		go a.mgr.CoordinateClanPoolNow()
		a.bumpAndEmitNow()
	}
	return ImportClansResult{Added: added, Skipped: skipped, ClanIDs: createdIDs}, nil
}

func (a *App) DeleteClans(ids []string) error {
	leaderAccIDs, err := a.store.DeleteClans(ids)
	if err != nil {
		return err
	}
	if len(leaderAccIDs) > 0 {
		a.mgr.PurgeAccounts(leaderAccIDs)
		_ = a.store.DeleteAccounts(leaderAccIDs)
	}
	a.mgr.SyncClanPipelineToConnectedClones()
	a.bumpAndEmitNow()
	return nil
}

func (a *App) ResetClans(ids []string) error {
	want := make(map[string]bool, len(ids))
	for _, id := range ids {
		want[id] = true
	}
	all := len(want) == 0
	if err := a.store.MutateClans(func(clans []model.ClanTarget) bool {
		dirty := false
		for i := range clans {
			if !all && !want[clans[i].ID] {
				continue
			}
			clans[i].AssignedCount = 0
			clans[i].JoinedCount = 0
			clans[i].JoinedAccountIDs = nil
			clans[i].ErrorMsg = ""
			if clans[i].Mode == "leader_acc" && clans[i].ClanName == "" {
				clans[i].Status = "pending_probe"
			} else {
				clans[i].Status = "ready"
			}
			dirty = true
		}
		return dirty
	}); err != nil {
		return err
	}
	_ = a.store.MutateAccounts(func(accs []model.Account) ([]model.Account, bool) {
		accDirty := false
		for i := range accs {
			if accs[i].AssignedClanKey != "" && (all || want[accs[i].AssignedClanKey]) {
				accs[i].AssignedClanKey = ""
				accs[i].AssignedClanName = ""
				accs[i].AssignedClanID = 0
				accDirty = true
			}
		}
		return accs, accDirty
	})
	a.mgr.SyncClanPipelineToConnectedClones()
	a.bumpAndEmitNow()
	return nil
}

func (a *App) SaveClanPipelineConfig(cfg model.ClanPipelineConfig) error {
	if err := a.store.SaveClanConfig(cfg); err != nil {
		return err
	}
	a.mgr.SyncClanPipelineToConnectedClones()
	a.bumpAndEmitNow()
	return nil
}

func (a *App) ToggleClanPipeline(on bool) error {
	cfg := a.store.GetClanConfig()
	cfg.Enabled = on
	return a.SaveClanPipelineConfig(cfg)
}

// AutoReplenishClanClones tự tính đúng số acc User còn thiếu trên từng Server để bơm đủ mọi Bang rồi tự sinh & chạy.
func (a *App) AutoReplenishClanClones(req AutoReplenishClanRequest) (AutoReplenishClanResult, error) {
	cfg := a.store.GetClanConfig()
	clans := a.store.GetClans()
	accs := a.store.GetAccounts()

	needBySv := make(map[string]int)
	for _, c := range clans {
		if c.Status == "done" || c.Status == "full" || c.Status == "error" {
			continue
		}
		q := c.Quota
		if q <= 0 {
			q = cfg.ClonesPerClan
		}
		rem := q - c.AssignedCount
		if rem > 0 {
			needBySv[c.ServerID] += rem
		}
	}
	for _, acc := range accs {
		if acc.AccountRole == "clan_leader" || acc.AccountRole == "gold_mule" || acc.Done || acc.AssignedClanKey != "" {
			continue
		}
		if needBySv[acc.ServerID] > 0 {
			needBySv[acc.ServerID]--
		}
	}

	profID := strings.TrimSpace(req.ProfileID)
	if profID == "" {
		profID = "prof_moc2_clan"
	}
	startMode := strings.TrimSpace(req.StartMode)
	if startMode == "" {
		startMode = "headless"
	}

	hasMissing := false
	for _, missing := range needBySv {
		if missing > 0 {
			hasMissing = true
			break
		}
	}
	// Bật Dây Chuyền Bang TRƯỚC khi mở slot mới để launchSpec đọc đúng clan_join_mode="pipeline_wait"!
	if hasMissing && !cfg.Enabled {
		cfg.Enabled = true
		_ = a.store.SaveClanConfig(cfg)
	}

	bySv := make(map[string]int)
	total := 0
	for svID, missing := range needBySv {
		if missing <= 0 {
			continue
		}
		res, err := a.CreateAutoUserSlots(CreateAutoUserRequest{
			Count:              missing,
			ServerID:           svID,
			ProfileID:          profID,
			TargetTaskOverride: 12,
			Tag:                "Clan-NV12",
			PreferredGender:    req.PreferredGender,
			ProxyID:            req.ProxyID,
			CustomProxy:        req.CustomProxy,
			StartMode:          startMode,
		})
		if err != nil {
			return AutoReplenishClanResult{CreatedTotal: total, ByServer: bySv}, err
		}
		bySv[svID] = res.Created
		total += res.Created
	}

	if total > 0 {
		a.mgr.SyncClanPipelineToConnectedClones()
	}
	msg := fmt.Sprintf("Đã tự sinh %d acc User (NV #12) để bơm đủ các Bang", total)
	if total == 0 {
		msg = "Số acc Clone hiện tại đã đủ hạn mức cho tất cả các Bang!"
	}
	a.bumpAndEmitNow()
	return AutoReplenishClanResult{CreatedTotal: total, ByServer: bySv, Message: msg}, nil
}

func (a *App) dispatchClanAPI(method string, args []json.RawMessage) (interface{}, bool, error) {
	switch method {
	case "CreateAutoUserSlots":
		req, err := decodeArg[CreateAutoUserRequest](args, 0)
		if err != nil {
			return nil, true, err
		}
		res, err := a.CreateAutoUserSlots(req)
		return res, true, err
	case "ExportGuestUsers":
		req, err := decodeArg[ExportGuestUsersRequest](args, 0)
		if err != nil {
			return nil, true, err
		}
		res, err := a.ExportGuestUsers(req)
		return res, true, err
	case "ImportClanLeaders":
		req, err := decodeArg[ImportClanLeadersRequest](args, 0)
		if err != nil {
			return nil, true, err
		}
		res, err := a.ImportClanLeaders(req)
		return res, true, err
	case "ImportManualClans":
		req, err := decodeArg[ImportManualClansRequest](args, 0)
		if err != nil {
			return nil, true, err
		}
		res, err := a.ImportManualClans(req)
		return res, true, err
	case "DeleteClans":
		ids, err := decodeArg[[]string](args, 0)
		if err != nil {
			return nil, true, err
		}
		return nil, true, a.DeleteClans(ids)
	case "ResetClans":
		ids, err := decodeArg[[]string](args, 0)
		if err != nil {
			return nil, true, err
		}
		return nil, true, a.ResetClans(ids)
	case "ProbeClanLeaders":
		ids, err := decodeArg[[]string](args, 0)
		if err != nil {
			return nil, true, err
		}
		return a.mgr.ProbeClanLeaders(ids), true, nil
	case "StartClanLeaders":
		ids, err := decodeArg[[]string](args, 0)
		if err != nil {
			return nil, true, err
		}
		return a.mgr.StartClanLeaders(ids), true, nil
	case "StopClanLeaders":
		ids, err := decodeArg[[]string](args, 0)
		if err != nil {
			return nil, true, err
		}
		return a.mgr.StopClanLeaders(ids), true, nil
	case "SaveClanPipelineConfig":
		cfg, err := decodeArg[model.ClanPipelineConfig](args, 0)
		if err != nil {
			return nil, true, err
		}
		return nil, true, a.SaveClanPipelineConfig(cfg)
	case "ToggleClanPipeline":
		on, err := decodeArg[bool](args, 0)
		if err != nil {
			return nil, true, err
		}
		return nil, true, a.ToggleClanPipeline(on)
	case "AutoReplenishClanClones":
		req, err := decodeArg[AutoReplenishClanRequest](args, 0)
		if err != nil {
			return nil, true, err
		}
		res, err := a.AutoReplenishClanClones(req)
		return res, true, err
	case "ImportGoldMules":
		req, err := decodeArg[ImportGoldMulesRequest](args, 0)
		if err != nil {
			return nil, true, err
		}
		res, err := a.ImportGoldMules(req)
		return res, true, err
	case "DeleteGoldMules":
		ids, err := decodeArg[[]string](args, 0)
		if err != nil {
			return nil, true, err
		}
		return nil, true, a.DeleteGoldMules(ids)
	case "StartGoldMules":
		ids, err := decodeArg[[]string](args, 0)
		if err != nil {
			return nil, true, err
		}
		return a.StartGoldMules(ids), true, nil
	case "StopGoldMules":
		ids, err := decodeArg[[]string](args, 0)
		if err != nil {
			return nil, true, err
		}
		return a.StopGoldMules(ids), true, nil
	default:
		return nil, false, nil
	}
}
