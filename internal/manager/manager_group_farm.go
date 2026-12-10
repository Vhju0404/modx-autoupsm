package manager

import (
	"fmt"
	"regexp"
	"strconv"
	"strings"

	"hteam/modx-autoskh/internal/model"
	"hteam/modx-autoskh/internal/protocol"
)

type groupFarmState struct {
	SharedZone      int
	ZonePinned      bool
	BossZones       map[string]int64 // "mapID:zoneID" -> blacklist until unix ms
	ActivePlanterID string
	WasHoldingQuest bool
}

type groupFarmSyncData struct {
	Enabled    bool `json:"enabled"`
	MapID      int  `json:"map_id"`
	ZoneID     int  `json:"zone_id"`
	ZonePinned bool `json:"zone_pinned"`
	SatTurn    bool `json:"sat_turn"`
	SatItemID  int  `json:"sat_item_id"`
	SatTarget  int  `json:"sat_target"`
	HoldQuest  bool `json:"hold_quest"`
}

type groupFarmMember struct {
	AccountID   string
	Username    string
	OrderIndex  int
	MapID       int
	ZoneID      int
	FSMState    string
	TaskID      int
	TaskIndex   int
	TaskTitle   string
	Power       int64
	HPGoc       int
	MPGoc       int
	SDGoc       int
	SatBagCount int
	SatMapCount int
}

func (d groupFarmSyncData) sig() string {
	return fmt.Sprintf("%v|%d|%d|%v|%v|%d|%d|%v", d.Enabled, d.MapID, d.ZoneID, d.ZonePinned, d.SatTurn, d.SatItemID, d.SatTarget, d.HoldQuest)
}

var groupPowerNumRe = regexp.MustCompile(`(\d[\d\.,]*)`)

// extractGroupQuestPowerReq trích mốc Sức Mạnh yêu cầu từ TaskTitle (khớp UpSmQuestCatalog.ExtractPowerRequirement).
func extractGroupQuestPowerReq(title string) int64 {
	low := strings.ToLower(title)
	if !strings.Contains(low, "sức mạnh") && !strings.Contains(low, "suc manh") && !strings.Contains(low, "sucmanh") {
		return 0
	}
	// Cắt bỏ prefix "NV#14.0:" để regex không bắt nhầm số nhiệm vụ
	if colon := strings.IndexByte(low, ':'); colon >= 0 && colon+1 < len(low) {
		low = low[colon+1:]
	}
	m := groupPowerNumRe.FindStringSubmatch(low)
	if len(m) < 2 {
		return 0
	}
	digits := strings.ReplaceAll(strings.ReplaceAll(m[1], ".", ""), ",", "")
	val, err := strconv.ParseInt(digits, 10, 64)
	if err != nil || val <= 0 {
		return 0
	}
	if strings.Contains(low, "triệu") || strings.Contains(low, "trieu") {
		if val < 1000 {
			val *= 1_000_000
		}
	} else if strings.Contains(low, "nghìn") || strings.Contains(low, "ngàn") || strings.Contains(low, "nghin") || strings.Contains(low, "ngan") {
		if val < 1000 {
			val *= 1_000
		}
	} else if val < 1000 {
		return 0
	}
	return val
}

// minTaskForGroupMap khớp 1-1 UpSmDailyDb.MinTaskForMap (C#) & daily_db.rs (Rust).
func minTaskForGroupMap(mapID int) int {
	switch {
	case mapID == 0 || mapID == 7 || mapID == 14 || (mapID >= 21 && mapID <= 23) || (mapID >= 39 && mapID <= 41):
		return 0
	case mapID == 1 || mapID == 8 || mapID == 15:
		return 2
	case mapID >= 42 && mapID <= 44:
		return 3
	case mapID == 2 || mapID == 9 || mapID == 16 || (mapID >= 24 && mapID <= 26):
		return 4
	case mapID == 3 || mapID == 11 || mapID == 17:
		return 7
	case mapID == 4 || mapID == 12 || mapID == 18:
		return 8
	case mapID == 46 || mapID == 47:
		return 9
	case mapID == 45 || mapID == 48:
		return 10
	case mapID == 5 || mapID == 13 || mapID == 20:
		return 11
	case mapID == 27 || mapID == 28 || mapID == 31 || mapID == 32 || mapID == 35 || mapID == 36:
		return 13
	case mapID == 29 || mapID == 33 || mapID == 37:
		return 14
	case mapID == 30 || mapID == 34 || mapID == 38 || mapID == 84:
		return 15
	case mapID == 6 || mapID == 10 || mapID == 19:
		return 17
	case mapID >= 63 && mapID <= 83:
		return 20
	case mapID >= 92 && mapID <= 103:
		return 24
	case mapID >= 105 && mapID <= 110:
		return 28
	case mapID >= 155:
		return 32
	default:
		return 0
	}
}

func stepDownUnlockedGroupMap(targetMap, maxTask int) int {
	if targetMap < 0 || maxTask < 14 {
		return -1
	}
	var chain []int
	switch {
	case targetMap == 38 || targetMap == 19 || (targetMap >= 63 && targetMap <= 83) || (targetMap >= 105 && targetMap <= 110):
		chain = []int{19, 38, 37}
	case targetMap == 34 || targetMap == 10:
		chain = []int{34, 33}
	case targetMap == 30 || targetMap == 6 || (targetMap >= 92 && targetMap <= 103):
		chain = []int{30, 29}
	default:
		return -1
	}
	for _, m := range chain {
		if maxTask >= minTaskForGroupMap(m) {
			return m
		}
	}
	return -1
}

// resolveGroupSharedMap chọn map chung thực tế mà nhóm ĐÃ MỞ KHÓA theo chuỗi nhiệm vụ chính:
// - Nếu người chơi chọn FarmMapID >= 0 và đã có ít nhất 1 acc mở khóa map đó -> dùng đúng FarmMapID.
// - Nếu chưa ai trong nhóm mở FarmMapID (vd cả nhóm mới NV#14 nhưng chọn map 38 cần NV#15) -> hạ bậc về bãi chung đã mở gần nhất (37) nếu maxTask >= 14;
//   nếu cả nhóm còn dưới NV#14 (đang làm NV#0..13) -> trả -1 để từng acc hoàn thành chuỗi NV chính trước rồi mới gom bãi!
func resolveGroupSharedMap(configuredMap int, members []groupFarmMember) int {
	if configuredMap >= 0 {
		needTask := minTaskForGroupMap(configuredMap)
		maxTask := 0
		for _, mem := range members {
			if mem.TaskID > maxTask {
				maxTask = mem.TaskID
			}
			if mem.TaskID >= needTask {
				return configuredMap
			}
		}
		if len(members) == 0 {
			return configuredMap
		}
		return stepDownUnlockedGroupMap(configuredMap, maxTask)
	}
	for _, mem := range members {
		if mem.MapID >= 0 && !isExemptZoneSpreadMap(mem.MapID) && mem.FSMState == "FARM" {
			return mem.MapID
		}
	}
	return -1
}

// computeGroupHoldQuest điều phối giữ NV khi Up cùng nhau:
// 1. Nếu bật holdPowerEnabled && holdTargetPower > 0:
//    - CHỈ áp dụng cho các acc ĐÃ MỞ KHÓA bãi up chung (TaskID >= minEligibleTask; acc NV #0..13 chưa mở bãi luôn làm NV chính trước).
//    - Nếu CÒN ÍT NHẤT 1 acc đủ điều kiện trong nhóm chưa đạt holdTargetPower (kể cả nhóm hiện mới 1 acc online khi đồng đội đang reconnect)
//      -> giữ TOÀN BỘ acc đủ điều kiện ở lại bãi up chung cho tới khi CẢ NHÓM đạt >= holdTargetPower!
//    - Khi TẤT CẢ acc đủ điều kiện đã >= holdTargetPower -> xả cổng mốc SM, tiếp tục kiểm tra chế độ farm_first_sync bên dưới.
// 2. Chế độ "farm_first_sync" (khi len(members) >= 2):
//    - Nếu tại bậc nhỏ nhất (minStage) còn acc thiếu SM yêu cầu của NV game -> giữ các acc vượt trước (hoặc đã đủ SM ở đúng minStage) chờ cả nhóm đủ SM.
// 3. Chế độ "quest_first" (và không bị chặn bởi cổng mốc SM) -> không giữ ai.
func computeGroupHoldQuest(mode string, sharedMap int, holdPowerEnabled bool, holdTargetPower int64, members []groupFarmMember) map[string]bool {
	res := make(map[string]bool, len(members))
	if len(members) == 0 {
		return res
	}
	minEligibleTask := 14
	if sharedMap >= 0 {
		minEligibleTask = 3
		if req := minTaskForGroupMap(sharedMap); req > minEligibleTask {
			minEligibleTask = req
		}
	}

	if holdPowerEnabled && holdTargetPower > 0 {
		anyBelowTarget := false
		for _, mem := range members {
			if mem.TaskID < minEligibleTask {
				continue
			}
			if mem.Power < holdTargetPower {
				anyBelowTarget = true
				break
			}
		}
		if anyBelowTarget {
			for _, mem := range members {
				if mem.TaskID >= minEligibleTask {
					res[mem.AccountID] = true
				}
			}
			return res
		}
	}

	if mode != "farm_first_sync" || len(members) < 2 {
		return res
	}
	minStage := -1
	for _, mem := range members {
		if mem.TaskID < minEligibleTask {
			continue
		}
		stage := mem.TaskID*100 + mem.TaskIndex
		if minStage < 0 || stage < minStage {
			minStage = stage
		}
	}
	if minStage < 0 {
		return res
	}
	minStageNeedsPower := false
	for _, mem := range members {
		if mem.TaskID < minEligibleTask {
			continue
		}
		if mem.TaskID*100+mem.TaskIndex == minStage {
			req := extractGroupQuestPowerReq(mem.TaskTitle)
			if req > 0 && mem.Power < req {
				minStageNeedsPower = true
				break
			}
		}
	}
	if !minStageNeedsPower {
		return res
	}
	for _, mem := range members {
		if mem.TaskID < minEligibleTask {
			continue
		}
		st := mem.TaskID*100 + mem.TaskIndex
		if st > minStage {
			res[mem.AccountID] = true
		} else if st == minStage {
			req := extractGroupQuestPowerReq(mem.TaskTitle)
			if req > 0 && mem.Power >= req {
				res[mem.AccountID] = true
			}
		}
	}
	return res
}

func groupBossKey(mapID, zoneID int) string {
	return fmt.Sprintf("%d:%d", mapID, zoneID)
}

func isGroupZoneBlacklisted(st *groupFarmState, mapID, zoneID int, nowMs int64) bool {
	if st == nil || st.BossZones == nil || mapID < 0 || zoneID < 0 {
		return false
	}
	until, ok := st.BossZones[groupBossKey(mapID, zoneID)]
	if !ok {
		return false
	}
	if nowMs >= until {
		delete(st.BossZones, groupBossKey(mapID, zoneID))
		return false
	}
	return true
}

func pickSafeGroupZone(st *groupFarmState, mapID, preferredZone int, nowMs int64) int {
	if preferredZone >= 0 && !isGroupZoneBlacklisted(st, mapID, preferredZone, nowMs) {
		return preferredZone
	}
	start := preferredZone + 1
	if start < 0 {
		start = 0
	}
	for step := 0; step < 15; step++ {
		z := (start + step) % 15
		if !isGroupZoneBlacklisted(st, mapID, z, nowMs) {
			return z
		}
	}
	if preferredZone >= 0 {
		return preferredZone
	}
	return 0
}

// selectNextSatellitePlanter chọn ĐÚNG 1 acc đang cầm lượt cắm Vệ tinh theo đúng thứ tự danh sách tài khoản:
// - Chỉ phát lượt khi đã xác định rõ targetMap & sharedZone VÀ acc đã vào đúng map + khu chung ở trạng thái FARM.
// - Giữ nguyên acc hiện tại cho tới khi hết Vệ tinh trong túi (SatBagCount == 0), rớt mạng, hoặc rời map/khu chung.
// - Khi acc hiện tại hết lượt -> chuyển sang acc kế tiếp theo thứ tự danh sách còn SatBagCount > 0 (xoay vòng 1 lượt).
func selectNextSatellitePlanter(orderedMembers []groupFarmMember, currentPlanterID string, targetMap, sharedZone int) string {
	if len(orderedMembers) == 0 || targetMap < 0 || sharedZone < 0 {
		return ""
	}
	eligible := make([]groupFarmMember, 0, len(orderedMembers))
	for _, mem := range orderedMembers {
		if mem.SatBagCount <= 0 {
			continue
		}
		// Giữ lượt ổn định khi acc đang gồng TTNL / hồi máu / giải Captcha ("BUFF") ngay tại đúng bãi chung
		if mem.FSMState != "FARM" && mem.FSMState != "BUFF" {
			continue
		}
		if mem.MapID != targetMap || mem.ZoneID != sharedZone {
			continue
		}
		eligible = append(eligible, mem)
	}
	if len(eligible) == 0 {
		return ""
	}
	// Giữ chặt người đang cắm hiện tại cho tới khi họ hết Vệ tinh trong túi
	if currentPlanterID != "" {
		for _, mem := range eligible {
			if mem.AccountID == currentPlanterID {
				return currentPlanterID
			}
		}
	}
	// Tìm vị trí thứ tự danh sách của người vừa hết lượt để bàn giao cho người ngay sau họ
	prevOrder := -1
	if currentPlanterID != "" {
		for _, mem := range orderedMembers {
			if mem.AccountID == currentPlanterID {
				prevOrder = mem.OrderIndex
				break
			}
		}
	}
	if prevOrder >= 0 {
		for _, mem := range eligible {
			if mem.OrderIndex > prevOrder {
				return mem.AccountID
			}
		}
	}
	return eligible[0].AccountID
}

func groupFarmBucketKey(serverID, profileID string, groupByClan bool, hasClan bool, clanID int, clanName string) string {
	base := serverID + "|" + profileID
	if !groupByClan {
		return base
	}
	if hasClan {
		if clanID > 0 {
			return fmt.Sprintf("%s|clan:%d", base, clanID)
		}
		if cn := strings.ToLower(strings.TrimSpace(clanName)); cn != "" {
			return base + "|clan:" + cn
		}
	}
	return base + "|noclan"
}

// resolveClanFarmSpot tra bảng phân bãi riêng theo từng Bang (khớp tên Bang không phân biệt hoa/thường hoặc #1, #2...).
func resolveClanFarmSpot(spots []model.ClanFarmSpot, clanName string, clanOrdinal int) (mapID int, zoneID int, explicitZone bool) {
	mapID = -1
	zoneID = -1
	if len(spots) == 0 {
		return mapID, zoneID, false
	}
	cn := strings.ToLower(strings.TrimSpace(clanName))
	ordAlias := fmt.Sprintf("#%d", clanOrdinal)
	var byOrd *model.ClanFarmSpot
	for i := range spots {
		k := strings.ToLower(strings.TrimSpace(spots[i].ClanName))
		if k == "" {
			continue
		}
		if cn != "" && k == cn {
			return spots[i].MapID, spots[i].ZoneID, spots[i].ZoneID >= 0
		}
		if clanOrdinal > 0 && k == ordAlias && byOrd == nil {
			byOrd = &spots[i]
		}
	}
	if byOrd != nil {
		return byOrd.MapID, byOrd.ZoneID, byOrd.ZoneID >= 0
	}
	return -1, -1, false
}

func pickSafeGroupZoneAvoiding(st *groupFarmState, mapID, preferredZone int, usedZones map[int]bool, nowMs int64) int {
	if preferredZone >= 0 && !isGroupZoneBlacklisted(st, mapID, preferredZone, nowMs) && !usedZones[preferredZone] {
		return preferredZone
	}
	start := preferredZone + 1
	if start < 0 {
		start = 0
	}
	for step := 0; step < 15; step++ {
		z := (start + step) % 15
		if !isGroupZoneBlacklisted(st, mapID, z, nowMs) && !usedZones[z] {
			return z
		}
	}
	return pickSafeGroupZone(st, mapID, preferredZone, nowMs)
}

// handleGroupBossZoneEvent ghi nhận khu có Boss dã ngoại (Broly/Kuku/Fide) và xoay toàn bộ nhóm sang khu an toàn mới 10 phút,
// kể cả khi Khu Up đang ghim cố định (>=0) hoặc đã cắm Vệ tinh (hết 10p tự quay về khu cũ).
func (m *Manager) handleGroupBossZoneEvent(accountID string, rawMsg string) {
	parts := strings.Split(strings.TrimSpace(rawMsg), ":")
	if len(parts) != 2 {
		return
	}
	mapID, err1 := strconv.Atoi(strings.TrimSpace(parts[0]))
	zoneID, err2 := strconv.Atoi(strings.TrimSpace(parts[1]))
	if err1 != nil || err2 != nil || mapID < 0 || zoneID < 0 {
		return
	}
	acc, ok := m.store.GetAccountByID(accountID)
	if !ok {
		return
	}
	prof, okP := m.store.GetProfileByID(acc.ProfileID)
	if !okP || !prof.GroupFarmEnabled {
		return
	}
	nowMs := model.NowUnixMs()
	newZone := -1

	m.mu.Lock()
	rt0 := m.runtimes[accountID]
	if prof.GroupByClan && (rt0 == nil || !rt0.HasClan) {
		m.mu.Unlock()
		return
	}
	bucketKey, post16 := resolveGroupBossBucketKey(acc.ServerID, acc.ProfileID, prof, rt0)
	if m.groupFarms == nil {
		m.groupFarms = make(map[string]*groupFarmState)
	}
	st, okS := m.groupFarms[bucketKey]
	if !okS {
		st = &groupFarmState{SharedZone: -1, BossZones: make(map[string]int64)}
		m.groupFarms[bucketKey] = st
	}
	if st.BossZones == nil {
		st.BossZones = make(map[string]int64)
	}
	bKey := groupBossKey(mapID, zoneID)
	alreadyBanned := st.BossZones[bKey] > nowMs+570_000
	if !post16 && isClanCoopQuestMap(mapID) {
		st.BossZones[bKey] = nowMs + 600_000
		newZone = pickSafeGroupZone(st, mapID, zoneID, nowMs)
		m.mu.Unlock()
		if !alreadyBanned && newZone >= 0 && newZone != zoneID {
			m.addLog("INFO", "GROUP", fmt.Sprintf("🛡 Né Boss NV Bang M%d K%d → xoay cả đội [%s] sang K%d", mapID, zoneID, prof.Name, newZone))
			m.tickGroupFarm()
		}
		return
	}
	if st.SharedZone >= 0 && zoneID != st.SharedZone {
		m.mu.Unlock()
		return
	}
	st.BossZones[bKey] = nowMs + 600_000
	newZone = pickSafeGroupZone(st, mapID, zoneID, nowMs)
	st.SharedZone = newZone
	m.mu.Unlock()

	if !alreadyBanned && newZone >= 0 && newZone != zoneID {
		m.addLog("INFO", "GROUP", fmt.Sprintf("🛡 Né Boss map %d K%d (khóa 10p) → kéo cả nhóm [%s] sang K%d", mapID, zoneID, prof.Name, newZone))
		m.tickGroupFarm()
	}
}

// resetGroupFarmSyncLocked ép gửi lại lệnh group_farm_sync ở nhịp kế tiếp (khi profile đổi hoặc acc reconnect).
func (m *Manager) resetGroupFarmSyncForAccountLocked(accountID string) {
	if m.groupFarmLastSig != nil {
		delete(m.groupFarmLastSig, accountID)
	}
}

func (m *Manager) resetAllGroupFarmSyncLocked() {
	if m.groupFarmLastSig != nil {
		for k := range m.groupFarmLastSig {
			delete(m.groupFarmLastSig, k)
		}
	}
}

// tickGroupFarm điều phối Up cùng nhau (gom 1 map + 1 khu) và luân phiên cắm Vệ tinh theo thứ tự danh sách tài khoản.
func (m *Manager) tickGroupFarm() {
	accs := m.store.GetAccounts()
	if len(accs) == 0 {
		return
	}
	nowMs := model.NowUnixMs()

	type bucketInfo struct {
		key       string
		serverID  string
		profileID string
		hasClan   bool
		post16    bool
		clanName  string
		prof      model.FarmProfile
		members   []groupFarmMember
	}
	buckets := make(map[string]*bucketInfo)
	bucketOrder := make([]string, 0, 8)
	soloConnected := make(map[string]model.FarmProfile)

	m.mu.RLock()
	for idx, acc := range accs {
		rt := m.runtimes[acc.ID]
		if rt == nil || !rt.Running || !rt.Connected || rt.Paused || rt.InPrivateMap {
			continue
		}
		prof, okP := m.store.GetProfileByID(acc.ProfileID)
		if !okP {
			continue
		}
		// Chưa vào Bang (khi bật GroupByClan) -> tuyệt đối KHÔNG gom vào khu chung để acc tự tìm khu vắng né tool phá!
		if !prof.GroupFarmEnabled || (prof.GroupByClan && !rt.HasClan) {
			soloConnected[acc.ID] = prof
			continue
		}
		post16 := isMap12kPipeline(prof) && rt.TaskID >= 17
		bKey := groupFarmBucketKey(acc.ServerID, acc.ProfileID, prof.GroupByClan, rt.HasClan, rt.ClanID, rt.ClanName)
		if post16 {
			bKey += "|p16"
		}
		bi, exists := buckets[bKey]
		if !exists {
			bi = &bucketInfo{
				key:       bKey,
				serverID:  acc.ServerID,
				profileID: acc.ProfileID,
				hasClan:   prof.GroupByClan && rt.HasClan,
				post16:    post16,
				clanName:  rt.ClanName,
				prof:      prof,
			}
			buckets[bKey] = bi
			bucketOrder = append(bucketOrder, bKey)
		} else if bi.clanName == "" && rt.ClanName != "" {
			bi.clanName = rt.ClanName
		}
		bi.members = append(bi.members, groupFarmMember{
			AccountID:   acc.ID,
			Username:    acc.Username,
			OrderIndex:  idx,
			MapID:       rt.MapID,
			ZoneID:      rt.ZoneID,
			FSMState:    rt.FSMState,
			TaskID:      rt.TaskID,
			TaskIndex:   rt.TaskIndex,
			TaskTitle:   rt.TaskTitle,
			Power:       rt.Power,
			HPGoc:       rt.HPGoc,
			MPGoc:       rt.MPGoc,
			SDGoc:       rt.SDGoc,
			SatBagCount: rt.SatBagCount,
			SatMapCount: rt.SatMapCount,
		})
	}
	m.mu.RUnlock()

	type outbound struct {
		accountID string
		data      groupFarmSyncData
	}
	var toSend []outbound
	var handoffLogs []string

	m.mu.Lock()
	if m.groupFarms == nil {
		m.groupFarms = make(map[string]*groupFarmState)
	}
	if m.groupFarmLastSig == nil {
		m.groupFarmLastSig = make(map[string]string)
	}

	// Theo dõi thứ tự Bang (#1, #2...) và đặt cọc trước các Khu cố định (ClanFarmSpots) để Bang khác không cướp khu
	clanOrdBySvProf, preOrd := make(map[string]int), make(map[string]int)
	usedZonesBySvMap := make(map[string]map[int]bool)
	for _, bKey := range bucketOrder {
		bi, ord := buckets[bKey], 0
		if bi.hasClan {
			sp := bi.serverID + "|" + bi.profileID
			preOrd[sp]++
			ord = preOrd[sp]
		}
		if sm, sz, expZ := resolveClanFarmSpot(bi.prof.ClanFarmSpots, bi.clanName, ord); expZ && sz >= 0 {
			em := bi.prof.FarmMapID
			if sm >= 0 { em = sm }
			if shMap := resolveGroupSharedMap(em, bi.members); shMap >= 0 {
				smKey := fmt.Sprintf("%s|%d", bi.serverID, shMap)
				if usedZonesBySvMap[smKey] == nil { usedZonesBySvMap[smKey] = make(map[int]bool) }
				usedZonesBySvMap[smKey][sz] = true
			}
		}
	}

	// 1. Nhóm đang bật Up cùng nhau (tách riêng từng Bang nếu bật group_by_clan)
	for _, bKey := range bucketOrder {
		bi := buckets[bKey]
		st, okS := m.groupFarms[bKey]
		if !okS {
			st = &groupFarmState{SharedZone: -1, BossZones: make(map[string]int64)}
			m.groupFarms[bKey] = st
		}

		clanOrd := 0
		if bi.hasClan {
			sp := bi.serverID + "|" + bi.profileID
			clanOrdBySvProf[sp]++
			clanOrd = clanOrdBySvProf[sp]
		}
		spotMap, spotZone, explicitSpotZone := resolveClanFarmSpot(bi.prof.ClanFarmSpots, bi.clanName, clanOrd)
		effConfiguredMap := bi.prof.FarmMapID
		if bi.post16 {
			effConfiguredMap = effectivePostQuestMapID(bi.prof)
		} else if spotMap >= 0 {
			effConfiguredMap = spotMap
		} else if effConfiguredMap < 0 && isMap12kPipeline(bi.prof) {
			effConfiguredMap = 37 // Mốc 3 để Map Up = -1: mặc định gom bãi Thung lũng Đen (6K HP, mở NV#14) trước Bulon
		}

		// Xác định Map chung đã mở khóa theo từng nhóm/Bang
		sharedMap := resolveGroupSharedMap(effConfiguredMap, bi.members)

		smKey := fmt.Sprintf("%s|%d", bi.serverID, sharedMap)
		if usedZonesBySvMap[smKey] == nil {
			usedZonesBySvMap[smKey] = make(map[int]bool)
		}
		usedZones := usedZonesBySvMap[smKey]

		// Xác định Khu chung: ClanFarmSpots/FarmZoneID >= 0 tôn trọng khu cố định, nhưng tạm xoay 10p nếu khu đó đang dính Boss Broly!
		sharedZone := -1
		if explicitSpotZone {
			if isGroupZoneBlacklisted(st, sharedMap, spotZone, nowMs) {
				sharedZone = pickSafeGroupZoneAvoiding(st, sharedMap, spotZone, usedZones, nowMs)
			} else {
				sharedZone = resolveStickySatelliteZone(st, sharedMap, spotZone, bi.members, usedZones, nowMs)
			}
		} else if bi.prof.FarmZoneID >= 0 {
			if isGroupZoneBlacklisted(st, sharedMap, bi.prof.FarmZoneID, nowMs) || (bi.hasClan && usedZones[bi.prof.FarmZoneID]) {
				sharedZone = pickSafeGroupZoneAvoiding(st, sharedMap, bi.prof.FarmZoneID, usedZones, nowMs)
			} else {
				sharedZone = resolveStickySatelliteZone(st, sharedMap, bi.prof.FarmZoneID, bi.members, usedZones, nowMs)
			}
		} else {
			preferredZone := -1
			if bi.prof.ZoneStrategy == "fixed" && bi.prof.FixedZoneID >= 0 {
				preferredZone = bi.prof.FixedZoneID
			} else if st.SharedZone >= 0 {
				preferredZone = st.SharedZone
			} else {
				for _, mem := range bi.members {
					if mem.ZoneID >= 0 && (sharedMap < 0 || mem.MapID == sharedMap) {
						preferredZone = mem.ZoneID
						break
					}
				}
				if preferredZone < 0 {
					preferredZone = 0
				}
			}
			sharedZone = pickSafeGroupZoneAvoiding(st, sharedMap, preferredZone, usedZones, nowMs)
		}
		if sharedZone >= 0 && sharedMap >= 0 {
			usedZones[sharedZone] = true
		}
		st.SharedZone = sharedZone

		// Luân phiên cắm Vệ tinh theo đúng thứ tự danh sách tài khoản
		satItemID := bi.prof.SatelliteItemID
		if satItemID <= 0 {
			satItemID = 343
		}
		satTarget := bi.prof.SatelliteTargetCount
		if satTarget <= 0 {
			satTarget = 3
		} else if satTarget > 3 {
			satTarget = 3
		}

		prevPlanter := st.ActivePlanterID
		activePlanter := ""
		if bi.prof.AutoSatellite {
			activePlanter = selectNextSatellitePlanter(bi.members, prevPlanter, sharedMap, sharedZone)
		}
		st.ActivePlanterID = activePlanter
		if bi.prof.AutoSatellite && activePlanter != "" && activePlanter != prevPlanter {
			for _, mem := range bi.members {
				if mem.AccountID == activePlanter {
					if mem.SatMapCount < satTarget {
						handoffLogs = append(handoffLogs, fmt.Sprintf("🛰️ [%s] Đến lượt %s cắm Vệ tinh #%d (túi còn %d, mục tiêu %d cái/map)",
							bi.prof.Name, mem.Username, satItemID, mem.SatBagCount, satTarget))
					}
					break
				}
			}
		}

		var holdMap map[string]bool
		if isMap12kPipeline(bi.prof) {
			holdMap = computeMoc3HoldQuest(bi.prof, bi.members)
		} else {
			holdMap = computeGroupHoldQuest(bi.prof.GroupQuestMode, sharedMap, bi.prof.GroupFarmTargetPowerEnabled, bi.prof.GroupFarmTargetPower, bi.members)
		}
		anyHolding := len(holdMap) > 0
		if anyHolding && !st.WasHoldingQuest {
			if bi.prof.GroupFarmTargetPowerEnabled && bi.prof.GroupFarmTargetPower > 0 {
				handoffLogs = append(handoffLogs, fmt.Sprintf("⏳ [%s] Cùng nhau Up tới mốc %d SM: giữ %d acc ở bãi chờ cả nhóm đạt đủ SM rồi mới đi làm NV",
					bi.prof.Name, bi.prof.GroupFarmTargetPower, len(holdMap)))
			} else if isMap12kPipeline(bi.prof) {
				hp, ki, sd := effectivePreBulonStatGoals(bi.prof)
				handoffLogs = append(handoffLogs, fmt.Sprintf("⏳ [%s] Mốc 3 trước Bulon: giữ %d acc up chung tới HP %d / KI %d / SĐ %d rồi mới đi làm NV",
					bi.prof.Name, len(holdMap), hp, ki, sd))
			} else {
				handoffLogs = append(handoffLogs, fmt.Sprintf("⏳ [%s] Ưu tiên Up SM trước: giữ %d acc đạt SM ở lại bãi chờ đồng đội đủ SM rồi cùng làm NV",
					bi.prof.Name, len(holdMap)))
			}
		} else if !anyHolding && st.WasHoldingQuest && (isMap12kPipeline(bi.prof) || bi.prof.GroupQuestMode == "farm_first_sync" || (bi.prof.GroupFarmTargetPowerEnabled && bi.prof.GroupFarmTargetPower > 0)) {
			handoffLogs = append(handoffLogs, fmt.Sprintf("🏁 [%s] Cả nhóm đã đạt đủ mốc chỉ số/SM -> đồng loạt đi làm nhiệm vụ!", bi.prof.Name))
		}
		st.WasHoldingQuest = anyHolding

		zonePinned := explicitSpotZone || bi.prof.FarmZoneID >= 0
		st.ZonePinned = zonePinned
		coopZones := computeClanCoopQuestZones(bi.hasClan, bi.members, st, nowMs)
		for _, mem := range bi.members {
			payload := groupFarmSyncData{
				Enabled: true, MapID: sharedMap, ZoneID: sharedZone, ZonePinned: zonePinned,
				SatTurn: bi.prof.AutoSatellite && activePlanter == mem.AccountID,
				SatItemID: satItemID, SatTarget: satTarget, HoldQuest: holdMap[mem.AccountID],
			}
			if !payload.HoldQuest {
				if cz, ok := coopZones[mem.AccountID]; ok {
					payload.MapID, payload.ZoneID, payload.ZonePinned, payload.SatTurn = cz.MapID, cz.ZoneID, false, false
				}
			}
			sig := payload.sig()
			if m.groupFarmLastSig[mem.AccountID] != sig {
				m.groupFarmLastSig[mem.AccountID] = sig
				toSend = append(toSend, outbound{accountID: mem.AccountID, data: payload})
			}
		}
	}

	// 2. Các acc đang tắt Up cùng nhau HOẶC chưa vào Bang (chờ vào Bang mới gom bãi chung, trước đó tự tìm khu vắng né tool phá)
	for accID, prof := range soloConnected {
		satItemID, satTarget := prof.SatelliteItemID, prof.SatelliteTargetCount
		if satItemID <= 0 { satItemID = 343 }
		if satTarget <= 0 { satTarget = 3 } else if satTarget > 3 { satTarget = 3 }
		soloSat := !prof.GroupFarmEnabled && prof.AutoSatellite
		payload := groupFarmSyncData{Enabled: false, MapID: -1, ZoneID: -1, SatTurn: soloSat, SatItemID: satItemID, SatTarget: satTarget}
		sig := payload.sig()
		prevSig, hadPrev := m.groupFarmLastSig[accID]
		if (hadPrev && prevSig != sig) || (!hadPrev && (soloSat || prof.GroupFarmEnabled)) {
			m.groupFarmLastSig[accID] = sig
			toSend = append(toSend, outbound{accountID: accID, data: payload})
		}
	}
	m.mu.Unlock()
	for _, line := range handoffLogs { m.addLog("INFO", "GROUP", line) }
	for _, item := range toSend {
		if m.hub.IsConnected(item.accountID) { _ = m.hub.SendTo(item.accountID, protocol.ServerCmd{Cmd: "group_farm_sync", Data: item.data}) }
	}
}
