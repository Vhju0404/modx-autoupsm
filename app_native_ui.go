package main

import (
	"fmt"
	"strings"

	"hteam/modx-autoskh/internal/launcher"
)

func (a *App) PeekOrFocusAccount(id string) {
	if a.mgr == nil || strings.TrimSpace(id) == "" {
		return
	}
	rows, _, _ := a.mgr.GetSnapshotParts()
	for _, r := range rows {
		if r.Account.ID != id {
			continue
		}
		if r.Runtime.Running && r.Runtime.Headless {
			a.mgr.PeekAccount(id)
			return
		}
		if r.Runtime.Running {
			a.mgr.FocusAccountWindow(id)
			return
		}
		a.mgr.StartVisible([]string{id})
		return
	}
}

func (a *App) BuildNativeDashboardSnapshot() (string, []launcher.NativeRow) {
	if a.mgr == nil {
		return "Đang khởi động...", nil
	}
	rows, sum, _ := a.mgr.GetSnapshotParts()
	privacy := sum.PrivacyMode
	out := make([]launcher.NativeRow, 0, len(rows))
	for i, r := range rows {
		rt := r.Runtime
		accLabel := r.Account.Username
		if privacy {
			accLabel = fmt.Sprintf("ACC-%03d", i+1)
		}
		if rt.CharName != "" {
			accLabel = rt.CharName + " (" + accLabel + ")"
		}
		state := rt.FSMState
		if !rt.Running {
			if r.Account.Done {
				state = "XONG"
			} else {
				state = "DỪNG"
			}
		} else if rt.Headless {
			state = "NGẦM·" + state
		}
		mapZone := "-"
		if rt.Running && rt.MapID >= 0 {
			mapZone = fmt.Sprintf("M%d K%d", rt.MapID, rt.ZoneID)
		}
		task := "-"
		if rt.TaskID > 0 || rt.TaskIndex > 0 {
			task = fmt.Sprintf("#%d.%d", rt.TaskID, rt.TaskIndex)
		}
		pow := "-"
		if rt.Power > 0 {
			pow = fmtCompactNum(rt.Power)
			if rt.PowerPerMin > 0 {
				pow += " (+" + fmtCompactNum(rt.PowerPerMin) + "/p)"
			}
		}
		hits := "-"
		if rt.Running {
			hits = fmt.Sprintf("%d", rt.HitsPerMin)
		}
		tdlt := "-"
		if rt.HasTDLTActive {
			tdlt = fmt.Sprintf("ON %dp", rt.TDLTMinutes)
		} else if rt.TDLTMinutes > 0 {
			tdlt = fmt.Sprintf("%dp", rt.TDLTMinutes)
		}
		flagStr := "-"
		if rt.CFlag == 8 {
			flagStr = "Đen"
		} else if rt.CFlag > 0 {
			flagStr = fmt.Sprintf("C#%d", rt.CFlag)
		}
		out = append(out, launcher.NativeRow{
			ID:       r.Account.ID,
			Account:  accLabel,
			Server:   r.ServerName,
			State:    state,
			MapZone:  mapZone,
			Task:     task,
			Power:    pow,
			Hits:     hits,
			TDLT:     tdlt,
			Flag:     flagStr,
			Status:   rt.StatusText,
			Running:  rt.Running,
			Headless: rt.Headless,
		})
	}
	summary := fmt.Sprintf("Chạy: %d/%d | Xong: %d | Tổng tốc độ: +%s SM/p | Proxy live: %d/%d | QLTK Win32 Siêu Nhẹ (~10MB · Web: http://127.0.0.1:%d)",
		sum.RunningTabs, sum.TotalAccounts, sum.DoneAccounts, fmtCompactNum(sum.TotalPowerRate),
		sum.LiveProxies, sum.TotalProxies, a.activeUIPort)
	return summary, out
}

func fmtCompactNum(v int64) string {
	if v >= 1_000_000 {
		return fmt.Sprintf("%.2fM", float64(v)/1_000_000.0)
	}
	if v >= 1_000 {
		return fmt.Sprintf("%.1fK", float64(v)/1_000.0)
	}
	return fmt.Sprintf("%d", v)
}
