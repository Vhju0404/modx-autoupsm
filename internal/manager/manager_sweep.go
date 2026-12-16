package manager

import "time"

// sweepStaleMaps dọn định kỳ các map trạng thái cũ mỗi 5 phút để không phình RAM khi treo 24/7.
func (m *Manager) sweepStaleMaps(nowTime time.Time, nowMs int64) {
	m.mu.Lock()
	defer m.mu.Unlock()
	if !m.lastSweepAt.IsZero() && nowTime.Sub(m.lastSweepAt) < 5*time.Minute {
		return
	}
	m.lastSweepAt = nowTime

	for ip, t := range m.lastLaunchByIP {
		if nowTime.Sub(t) > 10*time.Minute {
			delete(m.lastLaunchByIP, ip)
		}
	}
	for id, t := range m.zoneSpreadAt {
		if nowTime.Sub(t) > 10*time.Minute {
			delete(m.zoneSpreadAt, id)
		}
	}
	for key, until := range m.profileClanBadUntil {
		if until <= nowMs {
			delete(m.profileClanBadUntil, key)
		}
	}
	today := todayVNDateKey()
	for id, day := range m.dailyExhaustedDay {
		if day != today {
			delete(m.dailyExhaustedDay, id)
		}
	}
	for key, gf := range m.groupFarms {
		if gf == nil {
			delete(m.groupFarms, key)
			continue
		}
		for bz, until := range gf.BossZones {
			if until <= nowMs {
				delete(gf.BossZones, bz)
			}
		}
		if len(gf.BossZones) == 0 && gf.ActivePlanterID == "" && !gf.ZonePinned && gf.SharedZone <= 0 {
			delete(m.groupFarms, key)
		}
	}
}
