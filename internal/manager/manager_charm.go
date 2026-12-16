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

func isValidSkillMasterPair(masterMap, masterNpc int) bool {
	return (masterMap == 5 && masterNpc == 13) ||
		(masterMap == 13 && masterNpc == 14) ||
		(masterMap == 20 && masterNpc == 15)
}

// persistCharmExpiriesIfChanged lưu hạn bùa vào accounts.json nguyên tử (không ghi đè struct/không hồi sinh acc đã xóa).
func (m *Manager) persistCharmExpiriesIfChanged(accountID string, incoming map[string]int64) {
	nowMs := model.NowUnixMs()
	clean := make(map[string]int64, len(incoming))
	for k, exp := range incoming {
		if exp > nowMs+30_000 {
			clean[k] = exp
		}
	}
	_ = m.store.MutateAccounts(func(list []model.Account) ([]model.Account, bool) {
		for i := range list {
			if list[i].ID != accountID {
				continue
			}
			changed := len(clean) != len(list[i].CharmExpiries)
			if !changed {
				for k, exp := range clean {
					oldExp, has := list[i].CharmExpiries[k]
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
				return list, false
			}
			list[i].CharmExpiries = clean
			return list, true
		}
		return list, false
	})
}

// sendSkillLearnSyncOnHello gửi mốc hẹn nhận kỹ năng đã lưu xuống client khi mở/restart tab
// để biết còn bao lâu nữa quay lại Sư Phụ nhận skill (kể cả khi đã hết giờ lúc tắt tab).
func (m *Manager) sendSkillLearnSyncOnHello(acc model.Account) {
	if acc.SkillLearnReadyAt <= 0 {
		return
	}
	masterMap := -1
	masterNpc := -1
	if isValidSkillMasterPair(acc.SkillLearnMasterMap, acc.SkillLearnMasterNpc) {
		masterMap = acc.SkillLearnMasterMap
		masterNpc = acc.SkillLearnMasterNpc
	}
	_ = m.hub.SendTo(acc.ID, protocol.ServerCmd{
		Cmd: "skill_learn_sync",
		Data: map[string]interface{}{
			"ready_at":   acc.SkillLearnReadyAt,
			"label":      acc.SkillLearnLabel,
			"master_map": masterMap,
			"master_npc": masterNpc,
		},
	})
}

// persistSkillLearnIfChanged lưu hoặc xóa mốc hẹn nhận skill nguyên tử vào accounts.json.
func (m *Manager) persistSkillLearnIfChanged(accountID string, readyAt int64, label string, masterMap int, masterNpc int) {
	validPair := isValidSkillMasterPair(masterMap, masterNpc)
	_ = m.store.MutateAccounts(func(list []model.Account) ([]model.Account, bool) {
		for i := range list {
			if list[i].ID != accountID {
				continue
			}
			if readyAt <= 0 {
				if list[i].SkillLearnReadyAt == 0 && list[i].SkillLearnLabel == "" && list[i].SkillLearnMasterMap <= 0 {
					return list, false
				}
				list[i].SkillLearnReadyAt = 0
				list[i].SkillLearnLabel = ""
				list[i].SkillLearnMasterMap = -1
				list[i].SkillLearnMasterNpc = -1
				return list, true
			}
			effMap := list[i].SkillLearnMasterMap
			effNpc := list[i].SkillLearnMasterNpc
			if validPair {
				effMap = masterMap
				effNpc = masterNpc
			} else if !isValidSkillMasterPair(effMap, effNpc) {
				effMap = -1
				effNpc = -1
			}
			diff := readyAt - list[i].SkillLearnReadyAt
			if diff < 0 {
				diff = -diff
			}
			if list[i].SkillLearnReadyAt > 0 && diff < 30_000 && list[i].SkillLearnLabel == label &&
				list[i].SkillLearnMasterMap == effMap && list[i].SkillLearnMasterNpc == effNpc {
				return list, false
			}
			list[i].SkillLearnReadyAt = readyAt
			list[i].SkillLearnLabel = label
			list[i].SkillLearnMasterMap = effMap
			list[i].SkillLearnMasterNpc = effNpc
			return list, true
		}
		return list, false
	})
}
