package main

import (
	"fmt"
	"strings"

	"hteam/modx-autoskh/internal/model"
	"hteam/modx-autoskh/internal/proxy"
)

type ImportGoldMulesRequest struct {
	RawText     string `json:"raw_text"`
	ServerID    string `json:"server_id"`
	ProxyID     string `json:"proxy_id"`
	CustomProxy string `json:"custom_proxy"`
}

type ImportGoldMulesResult struct {
	Added   int `json:"added"`
	Skipped int `json:"skipped"`
}

// ImportGoldMules thêm acc phụ chuyên Nhả Vàng (AccountRole="gold_mule") tách biệt khỏi dàn clone cày.
func (a *App) ImportGoldMules(req ImportGoldMulesRequest) (ImportGoldMulesResult, error) {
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
			return ImportGoldMulesResult{}, fmt.Errorf("proxy acc nhả vàng không hợp lệ: %v", err)
		}
		customPrx = proxy.NormalizeRaw(cp)
		prxID = "custom"
	} else if prxID == "" {
		prxID = "auto"
	}

	existing := a.store.GetAccounts()
	seen := make(map[string]bool, len(existing))
	for _, acc := range existing {
		if acc.AccountRole == "gold_mule" {
			seen[strings.ToLower(acc.Username)+"@"+acc.ServerID] = true
		}
	}

	rawText := strings.TrimPrefix(req.RawText, "\uFEFF")
	lines := strings.Split(strings.ReplaceAll(rawText, "\r\n", "\n"), "\n")
	now := model.NowUnixMs()
	added := 0
	skipped := 0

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
		key := strings.ToLower(user) + "@" + svID
		if seen[key] {
			skipped++
			continue
		}
		seen[key] = true

		existing = append(existing, model.Account{
			ID:              newID("gold"),
			Tag:             "Nhả Vàng",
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
			AccountRole:     "gold_mule",
			Note:            "Acc phụ Nhả Vàng tạo Bang (chết về nhà chờ acc kia nhặt)",
			CreatedAt:       now + int64(added),
		})
		added++
	}

	if added > 0 {
		if err := a.store.SaveAccounts(existing); err != nil {
			return ImportGoldMulesResult{}, err
		}
		a.bumpAndEmitNow()
	}
	return ImportGoldMulesResult{Added: added, Skipped: skipped}, nil
}

func (a *App) DeleteGoldMules(ids []string) error {
	if len(ids) == 0 {
		return nil
	}
	a.mgr.StopAccounts(ids)
	if err := a.store.DeleteAccounts(ids); err != nil {
		return err
	}
	a.bumpAndEmitNow()
	return nil
}

func (a *App) StartGoldMules(ids []string) int {
	mules := a.mgr.GetGoldMuleRows()
	want := make(map[string]bool, len(ids))
	for _, id := range ids {
		want[id] = true
	}
	launched := 0
	for _, m := range mules {
		if len(want) > 0 && !want[m.AccountID] {
			continue
		}
		accID := m.AccountID
		launched++
		go func() { _ = a.mgr.StartOne(accID) }()
	}
	return launched
}

func (a *App) StopGoldMules(ids []string) int {
	if len(ids) == 0 {
		mules := a.mgr.GetGoldMuleRows()
		for _, m := range mules {
			ids = append(ids, m.AccountID)
		}
	}
	if len(ids) > 0 {
		a.mgr.StopAccounts(ids)
	}
	return len(ids)
}
