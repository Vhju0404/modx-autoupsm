package manager

import (
	"hteam/modx-autoskh/internal/model"
	"hteam/modx-autoskh/internal/protocol"
)

// sendCharmSyncOnHello gửi bảng hạn Bùa đã lưu xuống client ngay khi tab mở/kết nối lại
// để client biết bùa nào còn hạn và KHÔNG chạy thừa về Bà Hạt Mít kiểm tra lại.
func (m *Manager) sendCharmSyncOnHello(acc model.Account) {
	if len(acc.CharmExpiries) == 0 {
		return
	}
	nowMs := model.NowUnixMs()
	active := make(map[string]int64, len(acc.CharmExpiries))
	for k, exp := range acc.CharmExpiries {
		if exp > nowMs+30_000 {
			active[k] = exp
		}
	}
	if len(active) == 0 {
		return
	}
	_ = m.hub.SendTo(acc.ID, protocol.ServerCmd{
		Cmd:  "charm_sync",
		Data: map[string]interface{}{"expiries": active},
	})
}

// persistCharmExpiriesIfChanged lưu hạn bùa vào accounts.json chỉ khi có bùa mới hoặc lệch >= 90s.
func (m *Manager) persistCharmExpiriesIfChanged(accountID string, incoming map[string]int64) {
	acc, ok := m.store.GetAccountByID(accountID)
	if !ok {
		return
	}
	nowMs := model.NowUnixMs()
	clean := make(map[string]int64, len(incoming))
	for k, exp := range incoming {
		if exp > nowMs+30_000 {
			clean[k] = exp
		}
	}
	changed := len(clean) != len(acc.CharmExpiries)
	if !changed {
		for k, exp := range clean {
			oldExp, has := acc.CharmExpiries[k]
			diff := exp - oldExp
			if diff < 0 {
				diff = -diff
			}
			if !has || diff >= 90_000 {
				changed = true
				break
			}
		}
	}
	if !changed {
		return
	}
	acc.CharmExpiries = clean
	_ = m.store.UpdateAccount(acc)
}

// sendSkillLearnSyncOnHello gửi mốc hẹn nhận kỹ năng đã lưu xuống client khi mở/restart tab
// để biết còn bao lâu nữa quay lại Sư Phụ nhận skill (kể cả khi đã hết giờ lúc tắt tab).
func (m *Manager) sendSkillLearnSyncOnHello(acc model.Account) {
	if acc.SkillLearnReadyAt <= 0 {
		return
	}
	_ = m.hub.SendTo(acc.ID, protocol.ServerCmd{
		Cmd: "skill_learn_sync",
		Data: map[string]interface{}{
			"ready_at":   acc.SkillLearnReadyAt,
			"label":      acc.SkillLearnLabel,
			"master_map": acc.SkillLearnMasterMap,
			"master_npc": acc.SkillLearnMasterNpc,
		},
	})
}

// persistSkillLearnIfChanged lưu hoặc xóa mốc hẹn nhận skill vào accounts.json.
func (m *Manager) persistSkillLearnIfChanged(accountID string, readyAt int64, label string, masterMap int, masterNpc int) {
	acc, ok := m.store.GetAccountByID(accountID)
	if !ok {
		return
	}
	if readyAt <= 0 {
		if acc.SkillLearnReadyAt == 0 && acc.SkillLearnLabel == "" {
			return
		}
		acc.SkillLearnReadyAt = 0
		acc.SkillLearnLabel = ""
		acc.SkillLearnMasterMap = 0
		acc.SkillLearnMasterNpc = 0
		_ = m.store.UpdateAccount(acc)
		return
	}
	diff := readyAt - acc.SkillLearnReadyAt
	if diff < 0 {
		diff = -diff
	}
	if acc.SkillLearnReadyAt > 0 && diff < 30_000 && acc.SkillLearnLabel == label && acc.SkillLearnMasterMap == masterMap {
		return
	}
	acc.SkillLearnReadyAt = readyAt
	acc.SkillLearnLabel = label
	acc.SkillLearnMasterMap = masterMap
	acc.SkillLearnMasterNpc = masterNpc
	_ = m.store.UpdateAccount(acc)
}
