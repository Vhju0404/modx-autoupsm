package main

import (
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"time"

	"hteam/modx-autoskh/internal/model"
	"hteam/modx-autoskh/internal/proxy"
	"hteam/modx-autoskh/internal/store"
)

type CreateAutoUserRequest struct {
	Count               int    `json:"count"`
	ServerID            string `json:"server_id"`
	ProfileID           string `json:"profile_id"`
	TargetTaskOverride  int    `json:"target_task_override"`
	TargetPowerOverride int64  `json:"target_power_override"`
	Tag                 string `json:"tag"`
	PreferredGender     int    `json:"preferred_gender"`
	ProxyID             string `json:"proxy_id"`
	CustomProxy         string `json:"custom_proxy"`
	StartMode           string `json:"start_mode"` // "headless" | "visible" | "profile" | "none"
	AutoStart           bool   `json:"auto_start"`
}

type CreateAutoUserResult struct {
	Created    int      `json:"created"`
	AccountIDs []string `json:"account_ids"`
	Started    bool     `json:"started"`
	StartMode  string   `json:"start_mode"`
	Message    string   `json:"message"`
}

type ExportGuestUsersRequest struct {
	Format    string   `json:"format"` // "std_pipe" | "full_pipe" | "user_only" | "json"
	IDs       []string `json:"ids"`
	OnlyDone  bool     `json:"only_done"`
	OnlyGuest bool     `json:"only_guest"`
	ServerID  string   `json:"server_id"`
	SaveFile  bool     `json:"save_file"`
}

type ExportGuestUsersResult struct {
	Count     int    `json:"count"`
	Content   string `json:"content"`
	FileName  string `json:"file_name"`
	SavedPath string `json:"saved_path,omitempty"`
}

type guestExportJSONItem struct {
	Username   string `json:"username"`
	Password   string `json:"password"`
	LoginType  int    `json:"login_type"`
	ServerID   string `json:"server_id"`
	ServerName string `json:"server_name"`
	Host       string `json:"host"`
	Port       int    `json:"port"`
	CharName   string `json:"char_name"`
	Planet     string `json:"planet"`
	TaskID     int    `json:"task_id"`
	Power      int64  `json:"power"`
	Done       bool   `json:"done"`
	Tag        string `json:"tag"`
}

// CreateAutoUserSlots tạo N slot tài khoản User (-101) sẵn sàng tự reg & cày theo Profile (hoặc override NV/SM nếu > 0).
func (a *App) CreateAutoUserSlots(req CreateAutoUserRequest) (CreateAutoUserResult, error) {
	if req.Count < 1 {
		req.Count = 1
	} else if req.Count > 500 {
		req.Count = 500
	}
	if req.TargetTaskOverride < 0 {
		req.TargetTaskOverride = 0
	}
	if req.TargetPowerOverride < 0 {
		req.TargetPowerOverride = 0
	}

	sv, okSv := a.store.FindServerByID(req.ServerID)
	if !okSv {
		return CreateAutoUserResult{}, fmt.Errorf("không tìm thấy server %s", req.ServerID)
	}
	prof, okP := a.store.FindProfileByID(req.ProfileID)
	if !okP {
		return CreateAutoUserResult{}, fmt.Errorf("không tìm thấy profile %s", req.ProfileID)
	}

	// Hỗ trợ dán 1 dòng Sticky FlashProxy (tự chia session theo acc) hoặc nhiều dòng Proxy (chia vòng tròn)
	var customProxies []string
	rawProxyBlock := strings.TrimSpace(req.CustomProxy)
	if rawProxyBlock != "" {
		for _, line := range strings.Split(strings.ReplaceAll(rawProxyBlock, "\r\n", "\n"), "\n") {
			line = strings.TrimSpace(line)
			if line == "" || strings.HasPrefix(line, "#") {
				continue
			}
			cp, err := proxy.ParseLine(line, "http")
			if err != nil {
				return CreateAutoUserResult{}, fmt.Errorf("proxy riêng không hợp lệ (%s): %v", line, err)
			}
			customProxies = append(customProxies, proxy.NormalizeRaw(cp))
		}
	}
	proxyID := strings.TrimSpace(req.ProxyID)
	if len(customProxies) > 0 {
		proxyID = "custom"
	} else if proxyID == "" {
		proxyID = "auto"
	}

	tag := strings.TrimSpace(req.Tag)
	if tag == "" {
		if req.TargetTaskOverride > 0 {
			tag = fmt.Sprintf("User-NV%d", req.TargetTaskOverride)
		} else {
			tag = "AutoUser"
		}
	}
	gender := req.PreferredGender
	if gender < -1 || gender > 2 {
		gender = -1
	}

	createdIDs := make([]string, 0, req.Count)
	now := model.NowUnixMs()
	newSlots := make([]model.Account, 0, req.Count)
	for i := 0; i < req.Count; i++ {
		id := newID("acc")
		cprx := ""
		if len(customProxies) > 0 {
			cprx = customProxies[i%len(customProxies)]
		}
		newSlots = append(newSlots, model.Account{
			ID:                  id,
			Tag:                 tag,
			Username:            fmt.Sprintf("AUTO_REG_%03d_%s", i+1, id[len(id)-4:]),
			Password:            "",
			ServerID:            sv.ID,
			ProfileID:           prof.ID,
			MapID:               -1,
			ZoneMode:            "profile",
			ZoneID:              0,
			PreferredGender:     gender,
			ProxyID:             proxyID,
			CustomProxy:         cprx,
			IsGuestUser:         true,
			PendingReg:          true,
			TargetTaskOverride:  req.TargetTaskOverride,
			TargetPowerOverride: req.TargetPowerOverride,
			AccountRole:         "clone",
			Note:                store.AutoRegPlaceholderNote,
			CreatedAt:           now + int64(i),
		})
		createdIDs = append(createdIDs, id)
	}

	if err := a.store.MutateAccounts(func(cur []model.Account) ([]model.Account, bool) {
		return append(cur, newSlots...), len(newSlots) > 0
	}); err != nil {
		return CreateAutoUserResult{}, err
	}
	a.bumpAndEmitNow()

	startMode := strings.ToLower(strings.TrimSpace(req.StartMode))
	if startMode == "" {
		if req.AutoStart {
			startMode = "headless"
		} else {
			startMode = "none"
		}
	}
	started := false
	switch startMode {
	case "headless":
		a.mgr.ResetCircuitBreaker(createdIDs)
		a.mgr.StartHeadless(createdIDs)
		started = true
	case "visible":
		a.mgr.ResetCircuitBreaker(createdIDs)
		a.mgr.StartVisible(createdIDs)
		started = true
	case "profile":
		a.mgr.ResetCircuitBreaker(createdIDs)
		a.mgr.StartAccounts(createdIDs)
		started = true
	}

	return CreateAutoUserResult{
		Created:    len(createdIDs),
		AccountIDs: createdIDs,
		Started:    started,
		StartMode:  startMode,
		Message:    fmt.Sprintf("Đã tạo %d slot Auto-Reg User trên %s", len(createdIDs), sv.Name),
	}, nil
}

// ExportGuestUsers xuất danh sách acc User chuẩn để nhập thẳng sang các tool khác (loại bỏ pending & clan_leader).
func (a *App) ExportGuestUsers(req ExportGuestUsersRequest) (ExportGuestUsersResult, error) {
	format := strings.ToLower(strings.TrimSpace(req.Format))
	if format == "" {
		format = "std_pipe"
	}

	rows := a.mgr.GetAccountRows()
	servers := a.store.GetServers()
	svByID := make(map[string]model.ServerConfig, len(servers))
	for _, sv := range servers {
		svByID[sv.ID] = sv
	}

	filterIDs := len(req.IDs) > 0
	idSet := make(map[string]bool, len(req.IDs))
	for _, id := range req.IDs {
		idSet[id] = true
	}

	var lines []string
	var jsonItems []guestExportJSONItem

	for _, r := range rows {
		acc := r.Account
		if acc.AccountRole == "clan_leader" || acc.AccountRole == "gold_mule" || acc.PendingReg {
			continue
		}
		if filterIDs && !idSet[acc.ID] {
			continue
		}
		if req.OnlyGuest && !acc.IsGuestUser && !strings.HasPrefix(strings.ToLower(acc.Username), "user") {
			continue
		}
		if req.OnlyDone && !acc.Done {
			continue
		}
		if req.ServerID != "" && acc.ServerID != req.ServerID {
			continue
		}

		pow := r.Runtime.Power
		if acc.ReachedPower > pow {
			pow = acc.ReachedPower
		}
		tid := r.Runtime.TaskID
		if acc.ReachedTask > tid {
			tid = acc.ReachedTask
		}
		charName := strings.TrimSpace(r.Runtime.CharName)
		if charName == "" {
			charName = acc.LastCharName
		}
		planet := strings.TrimSpace(r.Runtime.Planet)
		if planet == "" {
			planet = acc.LastPlanet
		}
		stTag := "DANG_UP"
		if acc.Done {
			stTag = "DA_XONG"
		}
		sv := svByID[acc.ServerID]

		isGuestAcc := acc.IsGuestUser || (acc.Password == "" && strings.HasPrefix(strings.ToLower(acc.Username), "user"))
		exportPass := acc.Password
		loginType := 0
		if isGuestAcc {
			exportPass = ""
			loginType = 1
		}

		switch format {
		case "user_only":
			lines = append(lines, acc.Username)
		case "full_pipe":
			lines = append(lines, fmt.Sprintf("%s|%s|%s|%s|%s|NV:%d|SM:%d|%s", acc.Username, exportPass, acc.ServerID, charName, planet, tid, pow, stTag))
		case "json":
			jsonItems = append(jsonItems, guestExportJSONItem{
				Username:   acc.Username,
				Password:   exportPass,
				LoginType:  loginType,
				ServerID:   acc.ServerID,
				ServerName: r.ServerName,
				Host:       sv.Host,
				Port:       sv.Port,
				CharName:   charName,
				Planet:     planet,
				TaskID:     tid,
				Power:      pow,
				Done:       acc.Done,
				Tag:        acc.Tag,
			})
		default: // "std_pipe" -> User||sv7 (guest) hoặc user|pass|sv7 (acc thường)
			lines = append(lines, fmt.Sprintf("%s|%s|%s", acc.Username, exportPass, acc.ServerID))
		}
	}

	var content string
	ext := "txt"
	count := len(lines)
	if format == "json" {
		ext = "json"
		count = len(jsonItems)
		if jsonItems == nil {
			jsonItems = []guestExportJSONItem{}
		}
		b, err := json.MarshalIndent(jsonItems, "", "  ")
		if err != nil {
			return ExportGuestUsersResult{}, err
		}
		content = string(b)
	} else {
		content = strings.Join(lines, "\n")
		if content != "" {
			content += "\n"
		}
	}

	fileName := fmt.Sprintf("nro_users_%s_%s.%s", format, time.Now().Format("20060102_150405"), ext)
	savedPath := ""
	if req.SaveFile {
		exportDir := filepath.Join(a.store.DataDir(), "exports")
		if err := os.MkdirAll(exportDir, 0o755); err != nil {
			return ExportGuestUsersResult{}, err
		}
		fullPath := filepath.Join(exportDir, fileName)
		if err := os.WriteFile(fullPath, []byte(content), 0o600); err != nil {
			return ExportGuestUsersResult{}, err
		}
		savedPath = fullPath
	}

	return ExportGuestUsersResult{
		Count:     count,
		Content:   content,
		FileName:  fileName,
		SavedPath: savedPath,
	}, nil
}

// isGuestImportLine kiểm tra 1 dòng bulk import có phải acc User chuẩn (User...||sv7 hoặc User...) không.
func isGuestImportLine(line, user, pass string, numParts int) bool {
	if pass != "" {
		return false
	}
	uLow := strings.ToLower(strings.TrimSpace(user))
	if strings.HasPrefix(uLow, "user") {
		return true
	}
	return numParts >= 3 && strings.Contains(line, "||")
}
