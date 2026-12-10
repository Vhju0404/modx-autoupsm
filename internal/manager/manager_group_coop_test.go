package manager

import (
	"testing"

	"hteam/modx-autoskh/internal/model"
)

func TestMoc3PipelinePreBulonStatsGateAndPost16DefaultMap(t *testing.T) {
	prof := model.FarmProfile{
		MilestoneMode:  "moc_3_map12k",
		GroupQuestMode: "farm_first_sync",
	}
	if got := effectivePostQuestMapID(prof); got != 10 {
		t.Fatalf("expected default post-NV#16 map 10 (Thung lung Namec), got %d", got)
	}
	profCustomMap := prof
	profCustomMap.PostQuestMapID = 19
	if got := effectivePostQuestMapID(profCustomMap); got != 19 {
		t.Fatalf("expected user-selected post-NV#16 map 19 (Thanh pho Vegeta), got %d", got)
	}

	// NV#14 (lay truyen) chay 1 mach KHONG bi giu; NV#15.0/15.1 (truoc Bulon) bi giu toi HP 10k / KI 1k / SD 300
	members := []groupFarmMember{
		{AccountID: "nv14", TaskID: 14, TaskIndex: 1, Power: 1_100_000, HPGoc: 500, MPGoc: 500, SDGoc: 50},
		{AccountID: "bulon_low", TaskID: 15, TaskIndex: 1, Power: 2_100_000, HPGoc: 6_000, MPGoc: 800, SDGoc: 250},
		{AccountID: "bulon_ok", TaskID: 15, TaskIndex: 1, Power: 2_800_000, HPGoc: 10_000, MPGoc: 1_000, SDGoc: 300},
		{AccountID: "nv16", TaskID: 16, TaskIndex: 0, Power: 3_000_000, HPGoc: 8_000, MPGoc: 900, SDGoc: 280},
	}
	hold := computeMoc3HoldQuest(prof, members)
	if hold["nv14"] {
		t.Fatal("NV#14 must run straight through to NV#15 without being held")
	}
	if !hold["bulon_low"] || !hold["bulon_ok"] {
		t.Fatalf("expected farm_first_sync to hold both NV#15.1 members until whole squad hits 10k/1k/300, got %+v", hold)
	}
	if hold["nv16"] {
		t.Fatal("NV#16 must never be held by pre-Bulon gate")
	}

	// Khi ca 2 acc NV#15 dat HP 10k / KI 1k / SD 300 -> mo cong di danh Bulon!
	members[1].HPGoc, members[1].MPGoc, members[1].SDGoc = 10_000, 1_000, 300
	holdReady := computeMoc3HoldQuest(prof, members)
	if len(holdReady) != 0 {
		t.Fatalf("expected pre-Bulon gate released once stats >= 10k/1k/300, got %+v", holdReady)
	}

	// Neu nguoi dung co nhap moc SM rieng (vd 4,000,000) -> tuan theo moc SM nguoi dung nhap!
	profPower := prof
	profPower.GroupFarmTargetPowerEnabled = true
	profPower.GroupFarmTargetPower = 4_000_000
	holdPow := computeMoc3HoldQuest(profPower, members)
	if !holdPow["bulon_low"] || !holdPow["bulon_ok"] {
		t.Fatalf("expected custom SM gate 4M to hold NV#15 members below 4M, got %+v", holdPow)
	}
}

func TestClanCoopQuestZonesGroupSameClanMembersAndAvoidBossZone(t *testing.T) {
	nowMs := int64(1_000_000)
	st := &groupFarmState{
		SharedZone: 13,
		BossZones: map[string]int64{
			groupBossKey(30, 11): nowMs + 300_000, // K11 has Broly -> must pick next safe zone
		},
	}
	members := []groupFarmMember{
		{AccountID: "a1", TaskID: 15, TaskIndex: 1, TaskTitle: "NV#15.1: Tiêu diệt Bulon (20/50)"},
		{AccountID: "a2", TaskID: 15, TaskIndex: 1, TaskTitle: "NV#15.1: Tiêu diệt Bulon (5/50)"},
		{AccountID: "a3", TaskID: 14, TaskIndex: 1, TaskTitle: "NV#14.1: Đánh bọn Heo Xayda mẹ"},
	}

	// Without Clan -> never groups
	if got := computeClanCoopQuestZones(false, members, st, nowMs); len(got) != 0 {
		t.Fatalf("expected no co-op sync without clan, got %+v", got)
	}

	got := computeClanCoopQuestZones(true, members, st, nowMs)
	if len(got) != 2 {
		t.Fatalf("expected 2 co-op members on Map 30, got %+v", got)
	}
	if got["a1"].MapID != 30 || got["a2"].MapID != 30 {
		t.Fatalf("expected Map 30 for a1/a2, got %+v", got)
	}
	if got["a1"].ZoneID != got["a2"].ZoneID || got["a1"].ZoneID == 11 {
		t.Fatalf("expected same non-11 zone avoiding boss, got %+v", got)
	}
	if _, ok := got["a3"]; ok {
		t.Fatalf("NV#14 solo member must not be forced into NV#15 co-op map")
	}

	// Single member on NV#15.2 -> no co-op override
	solo := []groupFarmMember{
		{AccountID: "a1", TaskID: 15, TaskIndex: 2, TaskTitle: "NV#15.2: Tiêu diệt Ukulele"},
		{AccountID: "a2", TaskID: 15, TaskIndex: 1, TaskTitle: "NV#15.1: Tiêu diệt Bulon"},
	}
	if got2 := computeClanCoopQuestZones(true, solo, st, nowMs); len(got2) != 0 {
		t.Fatalf("single members on different quest steps must not co-op, got %+v", got2)
	}
}

func TestPinnedGroupZoneEvacuatesOnWildBossAndReturnsAfterExpiry(t *testing.T) {
	nowMs := int64(2_000_000)
	st := &groupFarmState{
		SharedZone: 13,
		ZonePinned: true,
		BossZones:  map[string]int64{groupBossKey(37, 13): nowMs + 600_000},
	}
	used := map[int]bool{}
	evac := pickSafeGroupZoneAvoiding(st, 37, 13, used, nowMs)
	if evac == 13 || evac < 0 {
		t.Fatalf("expected pinned M37 K13 with Broly to evacuate to another zone, got %d", evac)
	}
	// After 10m boss blacklist expires, pinned K13 is restored
	ret := pickSafeGroupZoneAvoiding(st, 37, 13, used, nowMs+600_001)
	if ret != 13 {
		t.Fatalf("expected pinned M37 K13 restored after boss expiry, got %d", ret)
	}
}

func TestMoc3EmptyClanSpotsAutoSplitsDistinctZonesPerClan(t *testing.T) {
	nowMs := int64(3_000_000)
	used := map[int]bool{}
	st1 := &groupFarmState{SharedZone: -1, BossZones: map[string]int64{}}
	st2 := &groupFarmState{SharedZone: -1, BossZones: map[string]int64{}}
	st3 := &groupFarmState{SharedZone: -1, BossZones: map[string]int64{}}

	z1 := pickSafeGroupZoneAvoiding(st1, 37, 13, used, nowMs)
	used[z1] = true
	z2 := pickSafeGroupZoneAvoiding(st2, 37, 13, used, nowMs)
	used[z2] = true
	z3 := pickSafeGroupZoneAvoiding(st3, 37, 13, used, nowMs)
	if z1 != 13 || z2 == z1 || z3 == z1 || z3 == z2 {
		t.Fatalf("expected 3 clans with empty ClanFarmSpots to get 3 distinct zones, got %d, %d, %d", z1, z2, z3)
	}
	// Mốc 3 với FarmMapID = -1 mặc định gom map 37 từ NV#14+, không ép NV#13
	if m13 := resolveGroupSharedMap(37, []groupFarmMember{{AccountID: "a", TaskID: 13}}); m13 != -1 {
		t.Fatalf("expected NV#13 not forced to M37, got %d", m13)
	}
	if m15 := resolveGroupSharedMap(37, []groupFarmMember{{AccountID: "a", TaskID: 15}}); m15 != 37 {
		t.Fatalf("expected NV#15 grouped at default M37, got %d", m15)
	}
}

func TestGroupBossBucketKeySplitsPost16AndPreventsCoopMismatch(t *testing.T) {
	prof := model.FarmProfile{
		MilestoneMode: "moc_3_map12k",
		GroupByClan:   true,
	}
	rtPre := &model.AccountRuntime{HasClan: true, ClanID: 1754543, ClanName: "testclan", TaskID: 15}
	kPre, p16Pre := resolveGroupBossBucketKey("super3", "prof_1", prof, rtPre)
	if p16Pre || kPre != "super3|prof_1|clan:1754543" {
		t.Fatalf("expected pre-16 key without |p16, got key=%s post16=%v", kPre, p16Pre)
	}
	rtPost := &model.AccountRuntime{HasClan: true, ClanID: 1754543, ClanName: "testclan", TaskID: 19}
	kPost, p16Post := resolveGroupBossBucketKey("super3", "prof_1", prof, rtPost)
	if !p16Post || kPost != "super3|prof_1|clan:1754543|p16" {
		t.Fatalf("expected post-16 key with |p16 so M34 boss dodge rotates |p16 SharedZone, got key=%s post16=%v", kPost, p16Post)
	}
}

func TestStickySatelliteZonePreservesActiveSatellitesAfterBossBanExpiry(t *testing.T) {
	nowMs := int64(5_000_000)
	st := &groupFarmState{
		SharedZone: 14,
		BossZones:  map[string]int64{}, // K13 ban just expired
	}
	used := map[int]bool{}
	membersWithSat := []groupFarmMember{{AccountID: "a", MapID: 37, ZoneID: 14, SatMapCount: 3}}
	if z := resolveStickySatelliteZone(st, 37, 13, membersWithSat, used, nowMs); z != 14 {
		t.Fatalf("expected squad to stay sticky on K14 while 3 satellites are active, got %d", z)
	}
	membersNoSat := []groupFarmMember{{AccountID: "a", MapID: 37, ZoneID: 14, SatMapCount: 0}}
	if z := resolveStickySatelliteZone(st, 37, 13, membersNoSat, used, nowMs); z != 13 {
		t.Fatalf("expected squad to return to pinned K13 after satellites expire, got %d", z)
	}
}

func TestIsBusyMainQuestForPvpProtectsPreClanTasks(t *testing.T) {
	for _, tid := range []int{8, 10, 11, 12} {
		if !isBusyMainQuestForPvp(&model.AccountRuntime{TaskID: tid, FSMState: "FARM"}) {
			t.Fatalf("expected pre-clan NV#%d to be protected from Bo Mong PvP sparring", tid)
		}
	}
	if isBusyMainQuestForPvp(&model.AccountRuntime{TaskID: 15, TaskIndex: 0, FSMState: "FARM", MapID: 37}) {
		t.Fatalf("expected free NV#15.0 farm acc on M37 to remain eligible")
	}
}
