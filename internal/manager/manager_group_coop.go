package manager

import (
	"math"
	"regexp"
	"strconv"
	"strings"

	"hteam/modx-autoskh/internal/model"
)

var groupPowerNumRe = regexp.MustCompile(`(\d[\d\.,]*)([kmb])?`)

// extractGroupQuestPowerReq trích mốc Sức Mạnh yêu cầu từ TaskTitle (khớp UpSmI18n.ExtractPowerRequirement VN/EN/ID).
func extractGroupQuestPowerReq(title string) int64 {
	low := strings.ToLower(title)
	if !strings.Contains(low, "sức mạnh") && !strings.Contains(low, "suc manh") && !strings.Contains(low, "sucmanh") &&
		!strings.Contains(low, "power") && !strings.Contains(low, "kekuatan") {
		return 0
	}
	if colon := strings.IndexByte(low, ':'); colon >= 0 && colon+1 < len(low) {
		low = low[colon+1:]
	}
	m := groupPowerNumRe.FindStringSubmatch(low)
	if len(m) < 2 {
		return 0
	}
	token := strings.TrimRight(m[1], ".,")
	suffix := ""
	if len(m) >= 3 {
		suffix = m[2]
	}
	mult := int64(1)
	if suffix == "b" || strings.Contains(low, "billion") || strings.Contains(low, "miliar") || strings.Contains(low, "milyar") || strings.Contains(low, " tỷ") || strings.Contains(low, " tỉ") {
		mult = 1_000_000_000
	} else if suffix == "m" || strings.Contains(low, "triệu") || strings.Contains(low, "trieu") || strings.Contains(low, "million") || strings.Contains(low, "juta") || strings.Contains(low, " mil") {
		mult = 1_000_000
	} else if suffix == "k" || strings.Contains(low, "nghìn") || strings.Contains(low, "ngàn") || strings.Contains(low, "nghin") || strings.Contains(low, "ngan") || strings.Contains(low, "thousand") || strings.Contains(low, "ribu") {
		mult = 1_000
	}
	sepCount := strings.Count(token, ".") + strings.Count(token, ",")
	if mult > 1 && sepCount == 1 {
		norm := strings.ReplaceAll(token, ",", ".")
		if dot := strings.IndexByte(norm, '.'); dot > 0 && len(norm)-dot-1 >= 1 && len(norm)-dot-1 <= 2 {
			if dv, err := strconv.ParseFloat(norm, 64); err == nil {
				out := int64(math.Round(dv * float64(mult)))
				if out >= 1000 {
					return out
				}
				return 0
			}
		}
	}
	digits := strings.ReplaceAll(strings.ReplaceAll(token, ".", ""), ",", "")
	val, err := strconv.ParseInt(digits, 10, 64)
	if err != nil || val <= 0 {
		return 0
	}
	if mult > 1 && val < 1000 {
		val *= mult
	}
	if val < 1000 {
		return 0
	}
	return val
}

const (
	defaultMoc3PostQuestMapID = 10 // Thung lũng Namếc (Namec · mở ngay sau NV #16)
	defaultMoc3PreBulonHP     = 10_000
	defaultMoc3PreBulonKI     = 1_000
	defaultMoc3PreBulonSD     = 300
)

func isMap12kPipeline(prof model.FarmProfile) bool {
	return prof.MilestoneMode == "moc_3_map12k" || (prof.MilestoneMode == "custom" && prof.TargetTaskID == 17)
}

func resolveGroupBossBucketKey(serverID, profileID string, prof model.FarmProfile, rt *model.AccountRuntime) (bucketKey string, post16 bool) {
	bucketKey = serverID + "|" + profileID
	if rt != nil {
		bucketKey = groupFarmBucketKey(serverID, profileID, prof.GroupByClan, rt.HasClan, rt.ClanID, rt.ClanName)
		if isMap12kPipeline(prof) && rt.TaskID >= 17 {
			post16 = true
			bucketKey += "|p16"
		}
	}
	return bucketKey, post16
}

func hasActiveSatelliteInZone(members []groupFarmMember, mapID, zoneID int) bool {
	for _, mem := range members {
		if mem.SatMapCount > 0 && mem.ZoneID == zoneID && (mapID < 0 || mem.MapID == mapID) {
			return true
		}
	}
	return false
}

// resolveStickySatelliteZone giữ đội ở lại khu né đang có vệ tinh tươi thay vì kéo vội về khu ghim ngay khi khóa boss 10p vừa hết.
func resolveStickySatelliteZone(st *groupFarmState, sharedMap, wantZone int, members []groupFarmMember, usedZones map[int]bool, nowMs int64) int {
	if st != nil && st.SharedZone >= 0 && st.SharedZone != wantZone &&
		!isGroupZoneBlacklisted(st, sharedMap, st.SharedZone, nowMs) &&
		!usedZones[st.SharedZone] &&
		hasActiveSatelliteInZone(members, sharedMap, st.SharedZone) {
		return st.SharedZone
	}
	return wantZone
}

func effectivePostQuestMapID(prof model.FarmProfile) int {
	if prof.PostQuestMapID > 0 {
		return prof.PostQuestMapID
	}
	return defaultMoc3PostQuestMapID
}

func effectivePreBulonStatGoals(prof model.FarmProfile) (hp, ki, sd int) {
	hp = prof.TargetHP
	if hp <= 0 {
		hp = defaultMoc3PreBulonHP
	}
	ki = prof.TargetKI
	if ki <= 0 {
		ki = defaultMoc3PreBulonKI
	}
	sd = prof.TargetSD
	if sd <= 0 {
		sd = defaultMoc3PreBulonSD
	}
	return hp, ki, sd
}

func isMemberReadyForBulon(prof model.FarmProfile, mem groupFarmMember) bool {
	if prof.GroupFarmTargetPowerEnabled && prof.GroupFarmTargetPower > 0 {
		return mem.Power >= prof.GroupFarmTargetPower
	}
	hp, ki, sd := effectivePreBulonStatGoals(prof)
	return mem.HPGoc >= hp && mem.MPGoc >= ki && mem.SDGoc >= sd
}

// computeMoc3HoldQuest cài cứng luồng Mốc 3 (Map 12K -> 20M SM):
// - NV #0..14 (Tạo/vào bang -> Heo rừng -> 1M SM -> đánh quái lấy truyện): chạy 1 mạch, KHÔNG bị giữ.
// - Tới NV #15 (Bulon / Ukulele / Quỷ mập, TaskIndex <= 1): giữ các acc ở bãi up chung mỗi bang 1 khu
//   cho tới khi đạt mốc SM người dùng nhập (nếu có) HOẶC chỉ số gốc mặc định HP 10k / KI 1k / SĐ 300.
// - Sau khi mở cổng (hoặc đã qua Bulon / đang NV#16 / đã lên NV#17 Map 12K): không giữ nữa.
func computeMoc3HoldQuest(prof model.FarmProfile, members []groupFarmMember) map[string]bool {
	res := make(map[string]bool, len(members))
	if len(members) == 0 {
		return res
	}
	anyUnready := false
	for _, mem := range members {
		if mem.TaskID == 15 && mem.TaskIndex <= 1 && !isMemberReadyForBulon(prof, mem) {
			anyUnready = true
			if prof.GroupQuestMode != "farm_first_sync" {
				res[mem.AccountID] = true
			}
		}
	}
	if prof.GroupQuestMode == "farm_first_sync" && anyUnready {
		for _, mem := range members {
			if mem.TaskID == 15 && mem.TaskIndex <= 1 {
				res[mem.AccountID] = true
			}
		}
	}
	return res
}

type coopQuestTarget struct {
	MapID  int
	ZoneID int
}

// isClanCoopQuestMap nhận diện 6 map NV đồng đội Bang (NV#13 Heo 27/32/36 & NV#15 Bulon/Ukulele/Quỷ mập 30/34/38).
func isClanCoopQuestMap(mapID int) bool {
	switch mapID {
	case 27, 32, 36, 30, 34, 38:
		return true
	default:
		return false
	}
}

// clanCoopQuestMapForMember ánh xạ bước NV hiện tại của 1 thành viên Bang sang map đánh quái chung (hoặc -1 nếu không thuộc NV#13/15).
func clanCoopQuestMapForMember(mem groupFarmMember) int {
	low := strings.ToLower(mem.TaskTitle)
	switch mem.TaskID {
	case 13:
		switch mem.TaskIndex {
		case 0:
			return 27 // Heo rừng (Rừng Bamboo)
		case 1:
			return 32 // Heo da xanh (Núi hoa tím)
		case 2:
			return 36 // Heo Xayda (Rừng đá)
		}
	case 15:
		switch mem.TaskIndex {
		case 1:
			return 30 // Bulon (Đảo Bulông)
		case 2:
			return 34 // Ukulele (Đông Nam Guru)
		case 3:
			return 38 // Quỷ mập (Bờ vực đen)
		}
		if strings.Contains(low, "bulon") {
			return 30
		}
		if strings.Contains(low, "ukulele") {
			return 34
		}
		if strings.Contains(low, "quỷ mập") || strings.Contains(low, "quy map") || strings.Contains(low, "fat devil") || strings.Contains(low, "iblis gendut") {
			return 38
		}
	}
	return -1
}

// computeClanCoopQuestZones gom các thành viên CÙNG BANG đang ở cùng bước NV#13 hoặc NV#15
// vào chung 1 khu vắng an toàn (ưu tiên K11, né khu có Boss trong st.BossZones) để đánh phụ & chia sẻ tiến độ tiêu diệt.
func computeClanCoopQuestZones(hasClan bool, members []groupFarmMember, st *groupFarmState, nowMs int64) map[string]coopQuestTarget {
	if !hasClan || len(members) < 2 {
		return nil
	}
	byMap := make(map[int][]string, 4)
	for _, mem := range members {
		if qMap := clanCoopQuestMapForMember(mem); qMap >= 0 {
			byMap[qMap] = append(byMap[qMap], mem.AccountID)
		}
	}
	var out map[string]coopQuestTarget
	for qMap, accIDs := range byMap {
		if len(accIDs) < 2 {
			continue
		}
		zone := pickSafeGroupZone(st, qMap, 11, nowMs)
		if zone < 0 {
			zone = 11
		}
		if out == nil {
			out = make(map[string]coopQuestTarget, len(members))
		}
		for _, id := range accIDs {
			out[id] = coopQuestTarget{MapID: qMap, ZoneID: zone}
		}
	}
	return out
}
