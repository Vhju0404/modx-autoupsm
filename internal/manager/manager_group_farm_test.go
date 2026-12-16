package manager

import (
	"testing"

	"hteam/modx-autoskh/internal/model"
)

func TestSelectNextSatellitePlanter_OrderedHandoff(t *testing.T) {
	members := []groupFarmMember{
		{AccountID: "a1", Username: "acc1", OrderIndex: 0, MapID: 15, ZoneID: 4, FSMState: "FARM", SatBagCount: 3},
		{AccountID: "a2", Username: "acc2", OrderIndex: 1, MapID: 15, ZoneID: 4, FSMState: "FARM", SatBagCount: 5},
		{AccountID: "a3", Username: "acc3", OrderIndex: 2, MapID: 15, ZoneID: 4, FSMState: "FARM", SatBagCount: 2},
	}

	// Ban đầu chọn acc đầu tiên trong danh sách
	p := selectNextSatellitePlanter(members, "", 15, 4)
	if p != "a1" {
		t.Fatalf("expected a1 first, got %q", p)
	}

	// Acc 1 vẫn còn vệ tinh trong túi -> giữ nguyên acc 1, không nhảy cóc
	members[0].SatBagCount = 1
	p = selectNextSatellitePlanter(members, p, 15, 4)
	if p != "a1" {
		t.Fatalf("expected a1 retained while SatBagCount=1, got %q", p)
	}

	// Acc 1 tạm gồng TTNL / giải Captcha (FSMState="BUFF") tại đúng map/khu chung -> KHÔNG bị tước lượt cắm Vệ tinh!
	members[0].FSMState = "BUFF"
	p = selectNextSatellitePlanter(members, p, 15, 4)
	if p != "a1" {
		t.Fatalf("expected a1 retained during BUFF (TTNL/Captcha) on same map/zone, got %q", p)
	}
	members[0].FSMState = "FARM"

	// Acc 1 hết sạch vệ tinh -> bàn giao cho acc 2 kế tiếp trong danh sách
	members[0].SatBagCount = 0
	p = selectNextSatellitePlanter(members, p, 15, 4)
	if p != "a2" {
		t.Fatalf("expected handoff a1->a2, got %q", p)
	}

	// Acc 2 rời khu tạm thời -> bàn giao sang acc 3
	members[1].ZoneID = 0
	p = selectNextSatellitePlanter(members, p, 15, 4)
	if p != "a3" {
		t.Fatalf("expected handoff a2->a3 when a2 left zone, got %q", p)
	}

	// Acc 3 hết vệ tinh, acc 2 quay lại khu -> xoay vòng về acc 2
	members[2].SatBagCount = 0
	members[1].ZoneID = 4
	p = selectNextSatellitePlanter(members, p, 15, 4)
	if p != "a2" {
		t.Fatalf("expected wrap-around to a2, got %q", p)
	}

	// Cả nhóm hết sạch vệ tinh -> trả rỗng
	members[1].SatBagCount = 0
	p = selectNextSatellitePlanter(members, p, 15, 4)
	if p != "" {
		t.Fatalf("expected empty planter when all bags empty, got %q", p)
	}
}

func TestPickSafeGroupZone_BossRotation(t *testing.T) {
	st := &groupFarmState{
		SharedZone: 3,
		BossZones:  map[string]int64{groupBossKey(15, 3): 10_000},
	}
	z := pickSafeGroupZone(st, 15, 3, 5_000)
	if z != 4 {
		t.Fatalf("expected safe rotation 3->4 while boss blacklisted, got %d", z)
	}
	// Hết hạn blacklist 5 phút -> quay lại đúng khu ưu tiên 3
	z2 := pickSafeGroupZone(st, 15, 3, 15_000)
	if z2 != 3 {
		t.Fatalf("expected preferred zone 3 after expiry, got %d", z2)
	}
}

func TestComputeGroupHoldQuest_TwoModesAndNoMidQuestAbort(t *testing.T) {
	if got := extractGroupQuestPowerReq("NV#14.0: Đạt 1.000.000 sức mạnh"); got != 1_000_000 {
		t.Fatalf("expected 1_000_000, got %d", got)
	}
	if got := extractGroupQuestPowerReq("NV#14.0: Reach 1.5 million power"); got != 1_500_000 {
		t.Fatalf("expected EN 1_500_000, got %d", got)
	}
	if got := extractGroupQuestPowerReq("NV#14.0: Capai 1.5 juta kekuatan"); got != 1_500_000 {
		t.Fatalf("expected ID 1_500_000, got %d", got)
	}
	if got := extractGroupQuestPowerReq("NV#14.1: Đánh bọn Heo Xayda mẹ lấy truyện"); got != 0 {
		t.Fatalf("expected 0 for non-power step, got %d", got)
	}

	// Phase 1: a1 đã lên NV#14.1 (đạt 1M SM), a2 vẫn đang cày NV#14.0 (850K/1M SM)
	phase1 := []groupFarmMember{
		{AccountID: "a1", TaskID: 14, TaskIndex: 1, TaskTitle: "NV#14.1: Đánh bọn Heo Xayda mẹ lấy truyện", Power: 1_050_000},
		{AccountID: "a2", TaskID: 14, TaskIndex: 0, TaskTitle: "NV#14.0: Đạt 1.000.000 sức mạnh", Power: 850_000},
	}
	// Mode 1 (quest_first): không giữ a1 -> a1 tự đi làm NV ngay
	if h := computeGroupHoldQuest("quest_first", 37, false, 0, phase1); len(h) != 0 {
		t.Fatalf("quest_first must not hold any member, got %v", h)
	}
	// Mode 2 (farm_first_sync): giữ a1 ở bãi up chung chờ a2 đạt 1M SM
	h1 := computeGroupHoldQuest("farm_first_sync", 37, false, 0, phase1)
	if !h1["a1"] || h1["a2"] {
		t.Fatalf("farm_first_sync phase1 expected hold a1 only, got %v", h1)
	}
	// Mode 2 same-stage bugfix: a1 đang ở NV#14.0 nhưng đã >= 1M SM, a2 cùng NV#14.0 mới 850K -> giữ a1 không chạy đi trả NV lẻ!
	sameStage := []groupFarmMember{
		{AccountID: "a1", TaskID: 14, TaskIndex: 0, TaskTitle: "NV#14.0: Đạt 1.000.000 sức mạnh", Power: 1_050_000},
		{AccountID: "a2", TaskID: 14, TaskIndex: 0, TaskTitle: "NV#14.0: Đạt 1.000.000 sức mạnh", Power: 850_000},
	}
	hs := computeGroupHoldQuest("farm_first_sync", 37, false, 0, sameStage)
	if !hs["a1"] || hs["a2"] {
		t.Fatalf("farm_first_sync sameStage expected hold a1 only, got %v", hs)
	}

	// Phase 2: cả a1 và a2 đều đã đạt 1M SM (cùng ở NV#14.1) -> thả cả 2 cùng đi làm NV
	phase2 := []groupFarmMember{
		{AccountID: "a1", TaskID: 14, TaskIndex: 1, TaskTitle: "NV#14.1: Đánh bọn Heo Xayda mẹ lấy truyện", Power: 1_050_000},
		{AccountID: "a2", TaskID: 14, TaskIndex: 1, TaskTitle: "NV#14.1: Đánh bọn Heo Xayda mẹ lấy truyện", Power: 1_010_000},
	}
	if h2 := computeGroupHoldQuest("farm_first_sync", 37, false, 0, phase2); len(h2) != 0 {
		t.Fatalf("farm_first_sync phase2 expected release all, got %v", h2)
	}

	// Phase 3: a1 xong NV#14.1 -> lên NV#15.0 (cần 2M SM), a2 vẫn đang làm dở NV#14.1 -> TUYỆT ĐỐI không kéo a2 khỏi NV#14.1!
	phase3 := []groupFarmMember{
		{AccountID: "a1", TaskID: 15, TaskIndex: 0, TaskTitle: "NV#15.0: Đạt 2.000.000 sức mạnh", Power: 1_550_000},
		{AccountID: "a2", TaskID: 14, TaskIndex: 1, TaskTitle: "NV#14.1: Đánh bọn Heo Xayda mẹ lấy truyện", Power: 1_010_000},
	}
	if h3 := computeGroupHoldQuest("farm_first_sync", 37, false, 0, phase3); len(h3) != 0 {
		t.Fatalf("farm_first_sync phase3 must NOT abort a2 mid-quest, got %v", h3)
	}

	// Phase 4: acc đang làm NV#12/13 (chưa mở map 37/38) KHÔNG bao giờ bị giữ và KHÔNG khóa nhóm NV#14+
	mixed := []groupFarmMember{
		{AccountID: "early", TaskID: 12, TaskIndex: 0, TaskTitle: "NV#12.0: Vào 1 bang hội", Power: 340_000},
		{AccountID: "a1", TaskID: 14, TaskIndex: 1, TaskTitle: "NV#14.1: Đánh bọn Heo Xayda mẹ lấy truyện", Power: 1_050_000},
		{AccountID: "a2", TaskID: 14, TaskIndex: 0, TaskTitle: "NV#14.0: Đạt 1.000.000 sức mạnh", Power: 850_000},
	}
	h4 := computeGroupHoldQuest("farm_first_sync", 37, false, 0, mixed)
	if h4["early"] || !h4["a1"] || h4["a2"] {
		t.Fatalf("expected early member never held while a1 waits for a2, got %v", h4)
	}

	// Phase 5: Tích chọn Cùng nhau Up tới mốc SM (5M SM) -> giữ cả nhóm (NV#14+) cho tới khi TẤT CẢ đạt >= 5M SM, không giữ acc NV#12
	holdTeam := []groupFarmMember{
		{AccountID: "early", TaskID: 12, TaskIndex: 0, TaskTitle: "NV#12.0: Vào 1 bang hội", Power: 340_000},
		{AccountID: "a1", TaskID: 15, TaskIndex: 1, TaskTitle: "NV#15.1: Đánh Bulon", Power: 5_200_000},
		{AccountID: "a2", TaskID: 14, TaskIndex: 1, TaskTitle: "NV#14.1: Đánh bọn Heo Xayda mẹ lấy truyện", Power: 2_100_000},
	}
	// Chưa tích chọn -> không giữ theo mốc 5M
	if hOff := computeGroupHoldQuest("quest_first", 37, false, 5_000_000, holdTeam); len(hOff) != 0 {
		t.Fatalf("unchecked holdPower must not hold, got %v", hOff)
	}
	// Đã tích chọn -> giữ cả a1 (5.2M) và a2 (2.1M) chờ a2 lên 5M; không giữ early (NV#12)
	hOn := computeGroupHoldQuest("quest_first", 37, true, 5_000_000, holdTeam)
	if hOn["early"] || !hOn["a1"] || !hOn["a2"] {
		t.Fatalf("checked holdPower 5M expected hold a1+a2 only, got %v", hOn)
	}
	// Khi cả a1 và a2 đều >= 5M -> thả đồng loạt đi làm NV
	holdTeam[2].Power = 5_050_000
	if hDone := computeGroupHoldQuest("quest_first", 37, true, 5_000_000, holdTeam); len(hDone) != 0 {
		t.Fatalf("checked holdPower 5M once all >=5M must release all, got %v", hDone)
	}
	// Kể cả tạm chỉ có 1 acc online (đồng đội đang reconnect) mà < 5M -> vẫn giữ không cho chạy lẻ
	soloReconnect := []groupFarmMember{
		{AccountID: "solo", TaskID: 14, TaskIndex: 1, TaskTitle: "NV#14.1: Đánh bọn Heo Xayda mẹ lấy truyện", Power: 2_000_000},
	}
	if hSolo := computeGroupHoldQuest("quest_first", 37, true, 5_000_000, soloReconnect); !hSolo["solo"] {
		t.Fatalf("single online member below 5M must still be held, got %v", hSolo)
	}

	// resolveGroupSharedMap: chọn map 38 (cần NV#15)
	// - Cả nhóm mới NV#12..13 -> trả -1 (làm NV chính trước)
	if m := resolveGroupSharedMap(38, []groupFarmMember{{AccountID: "a", TaskID: 12}, {AccountID: "b", TaskID: 13}}); m != -1 {
		t.Fatalf("expected -1 before NV#14 for map 38, got %d", m)
	}
	// - Cả nhóm ở NV#14 -> hạ bậc về map 37 (Thung lũng Đen) để cả nhóm up chung lên 1M SM
	if m := resolveGroupSharedMap(38, []groupFarmMember{{AccountID: "a", TaskID: 14}, {AccountID: "b", TaskID: 14}}); m != 37 {
		t.Fatalf("expected step-down 38->37 at NV#14, got %d", m)
	}
	// - Đã có acc lên NV#15 -> mở thẳng map 38
	if m := resolveGroupSharedMap(38, []groupFarmMember{{AccountID: "a", TaskID: 14}, {AccountID: "b", TaskID: 15}}); m != 38 {
		t.Fatalf("expected map 38 once any member reaches NV#15, got %d", m)
	}
	// resolveClanFarmSpot: Bang có khu riêng -> explicitZone=true kể cả khi Profile FarmZoneID=-1
	if sm, sz, exp := resolveClanFarmSpot([]model.ClanFarmSpot{{ClanName: "by57rytu", MapID: 37, ZoneID: 11}}, "BY57RYTU", 1); sm != 37 || sz != 11 || !exp {
		t.Fatalf("expected pinned clan spot (37, 11, true), got (%d, %d, %v)", sm, sz, exp)
	}
	// Pre-reserved explicit clan zone (K11) must be avoided by non-explicit clan even if its preferred zone is 11
	st := &groupFarmState{SharedZone: -1, BossZones: map[string]int64{}}
	if z := pickSafeGroupZoneAvoiding(st, 37, 11, map[int]bool{11: true, 12: true}, 1000); z == 11 || z == 12 {
		t.Fatalf("expected non-colliding zone away from reserved 11/12, got %d", z)
	}
}
