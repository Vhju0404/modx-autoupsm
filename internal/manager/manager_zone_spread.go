package manager

import (
	"fmt"
	"strings"
	"time"

	"hteam/modx-autoskh/internal/model"
	"hteam/modx-autoskh/internal/protocol"
)

// spreadCrowdedOwnZones giữ mật độ tối đa 3 acc đội mình / khu trên cùng (server, map)
// cho cả acc solo lẫn acc chưa vào Bang (GroupFarmEnabled + GroupByClan + !HasClan),
// đồng thời điều thẳng sang khu ít acc đội mình nhất để tránh bầy đàn nhảy trùng 1 khu.
func (m *Manager) spreadCrowdedOwnZones(nowTime time.Time, nowMs int64) {
	accs := m.store.GetAccounts()
	if len(accs) <= 3 {
		return
	}
	accMap := make(map[string]model.Account, len(accs))
	for _, a := range accs {
		accMap[a.ID] = a
	}

	type zoneKey struct {
		serverID string
		mapID    int
		zoneID   int
	}
	type mapKey struct {
		serverID string
		mapID    int
	}
	buckets := make(map[zoneKey][]string)
	ownCounts := make(map[mapKey][15]int)
	mapZoneSpan := make(map[mapKey]int)

	m.mu.RLock()
	for id, rt := range m.runtimes {
		if rt == nil || !rt.Running || !rt.Connected || rt.Paused || rt.InPrivateMap {
			continue
		}
		acc, ok := accMap[id]
		if !ok {
			continue
		}
		if rt.ZoneID >= 0 && rt.ZoneID < 15 {
			mk := mapKey{serverID: acc.ServerID, mapID: rt.MapID}
			c := ownCounts[mk]
			c[rt.ZoneID]++
			ownCounts[mk] = c
			if rt.ZoneID >= 10 && mapZoneSpan[mk] < 15 {
				mapZoneSpan[mk] = 15
			}
		}
		if rt.FSMState != "FARM" && rt.FSMState != "QUEST" {
			continue
		}
		if rt.ZoneID < 0 || isExemptZoneSpreadMap(rt.MapID) || m.isChallengeParticipantLocked(id) || nowMs-rt.StartedAt < 12000 {
			continue
		}
		if acc.ZoneMode == "fixed" {
			continue
		}
		if prof, okP := m.store.GetProfileByID(acc.ProfileID); okP {
			inActiveGroup := prof.GroupFarmEnabled && (!prof.GroupByClan || rt.HasClan)
			useProfileZone := acc.ZoneMode == "" || acc.ZoneMode == "profile"
			fixedSolo := !prof.GroupFarmEnabled && useProfileZone &&
				(prof.ZoneStrategy == "fixed" || (prof.FarmZoneID >= 0 && (prof.FarmMapID < 0 || rt.MapID == prof.FarmMapID)))
			if inActiveGroup || fixedSolo {
				continue
			}
		}
		k := zoneKey{serverID: acc.ServerID, mapID: rt.MapID, zoneID: rt.ZoneID}
		buckets[k] = append(buckets[k], id)
	}
	m.mu.RUnlock()

	type zoneMove struct {
		accID  string
		zoneID int
	}
	var toSwitch []zoneMove
	m.mu.Lock()
	for k, ids := range buckets {
		excess := len(ids) - 3
		if excess <= 0 {
			continue
		}
		bucketKey := fmt.Sprintf("__bucket_%s_%d_%d", k.serverID, k.mapID, k.zoneID)
		if lastB, okB := m.zoneSpreadAt[bucketKey]; okB && nowTime.Sub(lastB) < 6*time.Second {
			continue
		}
		mk := mapKey{serverID: k.serverID, mapID: k.mapID}
		counts := ownCounts[mk]
		span := mapZoneSpan[mk]
		if span < 10 {
			span = 10
		}
		moved := 0
		maxMove := excess
		if maxMove > 2 {
			maxMove = 2
		}
		for _, id := range ids {
			if moved >= maxMove {
				break
			}
			if lastA, okA := m.zoneSpreadAt[id]; okA && nowTime.Sub(lastA) < 20*time.Second {
				continue
			}
			targetZ := -1
			bestCnt := 3
			for step := 1; step < span; step++ {
				z := (k.zoneID + step) % span
				if z == k.zoneID {
					continue
				}
				if counts[z] < bestCnt {
					bestCnt = counts[z]
					targetZ = z
					if bestCnt == 0 {
						break
					}
				}
			}
			if targetZ >= 0 {
				counts[targetZ]++
				if k.zoneID >= 0 && k.zoneID < 15 && counts[k.zoneID] > 0 {
					counts[k.zoneID]--
				}
				ownCounts[mk] = counts
			}
			m.zoneSpreadAt[id] = nowTime
			m.zoneSpreadAt[bucketKey] = nowTime
			toSwitch = append(toSwitch, zoneMove{accID: id, zoneID: targetZ})
			moved++
		}
	}
	m.mu.Unlock()

	for _, mv := range toSwitch {
		_ = m.hub.SendTo(mv.accID, protocol.ServerCmd{
			Cmd:  "switch_zone",
			Data: map[string]int{"zone_id": mv.zoneID},
		})
	}
}

// isBusyMainQuestForPvp chặn Bò Mộng Đánh người cướp acc đang chạy bước NV chính tuyến (Luật 14).
// Cho phép acc đang cày mốc SM tự do (NV#14.0 / NV#15.0 / NV#17+), kể cả khi đang đứng nhận Bò Mộng tại Rừng Karin(47).
func isBusyMainQuestForPvp(rt *model.AccountRuntime) bool {
	if rt == nil {
		return false
	}
	if rt.FSMState == "QUEST" || strings.HasPrefix(rt.StatusText, "Làm NV#") {
		return true
	}
	switch {
	case rt.TaskID <= 12 || rt.TaskID == 13 || rt.TaskID == 16:
		return true
	case rt.TaskID == 14 && rt.TaskIndex >= 1:
		return true
	case rt.TaskID == 15 && rt.TaskIndex >= 1:
		return true
	case rt.MapID == 46 || (rt.MapID == 47 && rt.TaskID < 12):
		return true
	}
	return false
}
