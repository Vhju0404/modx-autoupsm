package manager

import (
	"fmt"
	"testing"
	"time"

	"hteam/modx-autoskh/internal/model"
	"hteam/modx-autoskh/internal/store"
)

func TestSquadClanRelayTenAccBatches(t *testing.T) {
	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatal(err)
	}
	prof := model.FarmProfile{
		ID:              "prof_squad",
		Name:            "Squad 10",
		MilestoneMode:   "moc_3_map12k",
		TargetTaskID:    17,
		ProfileClanMode: "auto_create_daily",
		AutoDailyQuest:  true,
		DailyDoMob:      true,
		DailyDoKill:     true,
	}
	// Xác minh Mốc 2 (NV #12) không bao giờ bị kéo vào luồng tự tạo bang
	if !stopsAtClanQuestWithoutCreating(model.Account{}, model.FarmProfile{MilestoneMode: "moc_2_clan", TargetTaskID: 12}) {
		t.Fatal("Mốc 2 (NV#12) phải ngưng ngay không tạo bang")
	}
	if stopsAtClanQuestWithoutCreating(model.Account{}, prof) {
		t.Fatal("Mốc 3 (Map 12K / NV#17) vẫn phải được tạo bang để qua NV#12")
	}
	if err := st.SaveProfile(prof); err != nil {
		t.Fatal(err)
	}

	m := New(st, nil)
	defer m.Stop()

	// Tạo 10 acc trên cùng sv7 đều đã tới NV #12 chưa có bang, acc_3 giàu vàng nhất (6500), acc_7 nhì (5200)
	accs := make([]model.Account, 10)
	for i := 0; i < 10; i++ {
		accs[i] = model.Account{
			ID:        fmt.Sprintf("acc_%d", i),
			Username:  fmt.Sprintf("u%d", i),
			ServerID:  "sv7",
			ProfileID: prof.ID,
		}
	}
	if err := st.SaveAccounts(accs); err != nil {
		t.Fatal(err)
	}
	for i := 0; i < 10; i++ {
		a := accs[i]
		gold := int64(2000 + i*100)
		if i == 3 {
			gold = 6500
		} else if i == 7 {
			gold = 5200
		}
		m.mu.Lock()
		m.runtimes[a.ID] = &model.AccountRuntime{
			AccountID: a.ID,
			Running:   true,
			Connected: true,
			CharName:  fmt.Sprintf("char%d", i),
			TaskID:    12,
			Gold:      gold,
		}
		m.mu.Unlock()
	}

	// Bước 1: Bầu duy nhất 1 Founder giàu vàng nhất (acc_3)
	m.tickSquadClanRelay()
	m.mu.RLock()
	f1 := m.squadActiveFounder["sv7"]
	m.mu.RUnlock()
	if f1 != "acc_3" {
		t.Fatalf("expected acc_3 as first founder (highest gold 6500), got %q", f1)
	}

	// Bước 2: acc_3 hết lượt Bò Mộng chưa đủ 10k -> lập tức chuyển gậy sang acc_7 (5200 vàng)
	m.onDailyGoldFailed(accs[3], "exhausted|8200")
	m.mu.RLock()
	f2 := m.squadActiveFounder["sv7"]
	m.mu.RUnlock()
	if f2 != "acc_7" {
		t.Fatalf("expected baton relay to acc_7 (second highest gold 5200), got %q", f2)
	}

	// Bước 3: acc_7 đủ 10k tạo Bang [HTSquad] -> kéo đủ 9 acc còn lại vào Bang (10/10)
	m.mu.Lock()
	m.runtimes["acc_7"].HasClan = true
	m.runtimes["acc_7"].ClanName = "HTSquad"
	m.mu.Unlock()
	m.onClanCreated(accs[7], "777|HTSquad|1|10|char7")

	m.mu.RLock()
	sc := m.squadClans["sv7:777"]
	assignedCnt := 0
	releasedBeforeJoin := false
	if sc != nil {
		assignedCnt = len(sc.AssignedMembers)
		releasedBeforeJoin = sc.LeaderReleased
	}
	m.mu.RUnlock()
	if sc == nil || assignedCnt != 9 || releasedBeforeJoin {
		t.Fatalf("expected squad clan with 9 assigned members and unreleased leader, got sc=%v assigned=%d released=%v", sc != nil, assignedCnt, releasedBeforeJoin)
	}

	// Bước 4: Cả 9 acc vào Bang xong (đủ 10/10) -> tự động giải phóng Chủ Bang acc_7 đi cày chung!
	m.mu.Lock()
	for i := 0; i < 10; i++ {
		m.runtimes[accs[i].ID].HasClan = true
		m.runtimes[accs[i].ID].ClanName = "HTSquad"
	}
	m.mu.Unlock()
	m.tickSquadClanRelay()

	m.mu.RLock()
	releasedAfterFull := m.squadClans["sv7:777"].LeaderReleased
	m.mu.RUnlock()
	if !releasedAfterFull {
		t.Fatalf("expected leader acc_7 to be released once clan reached 10/10")
	}
}

func TestSquadClanReopensUnderFullClanInsteadOfSplittingAndGroupFarmPerClan(t *testing.T) {
	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatal(err)
	}
	prof := model.FarmProfile{
		ID:               "prof_split",
		Name:             "SplitGuard",
		MilestoneMode:    "custom",
		TargetTaskID:     22,
		ProfileClanMode:  "auto_create_daily",
		GroupFarmEnabled: true,
		GroupByClan:      true,
		FarmMapID:        37,
		FarmZoneID:       13,
		ClanFarmSpots: []model.ClanFarmSpot{
			{ClanName: "by57rytu", MapID: 37, ZoneID: 13},
			{ClanName: "rrkp39n", MapID: 38, ZoneID: 5},
		},
	}
	if err := st.SaveProfile(prof); err != nil {
		t.Fatal(err)
	}
	m := New(st, nil)
	defer m.Stop()

	accs := make([]model.Account, 9)
	for i := 0; i < 9; i++ {
		accs[i] = model.Account{ID: fmt.Sprintf("a%d", i), Username: fmt.Sprintf("u%d", i), ServerID: "super3", ProfileID: prof.ID}
	}
	if err := st.SaveAccounts(accs); err != nil {
		t.Fatal(err)
	}

	// 4 acc đã vào Bang [by57rytu] (4/10) và Chủ bang a0 vừa bị idleTimeout thả ra (LeaderReleased=true)
	m.mu.Lock()
	for i := 0; i < 4; i++ {
		role := 2
		if i == 0 {
			role = 0
		}
		m.runtimes[accs[i].ID] = &model.AccountRuntime{
			AccountID: accs[i].ID, Running: true, Connected: true, CharName: fmt.Sprintf("c%d", i),
			TaskID: 12, HasClan: true, ClanID: 1754429, ClanName: "by57rytu", ClanCurr: 4, ClanMax: 10, ClanRole: role,
		}
	}
	for i := 4; i < 9; i++ {
		m.runtimes[accs[i].ID] = &model.AccountRuntime{
			AccountID: accs[i].ID, Running: true, Connected: true, CharName: fmt.Sprintf("c%d", i),
			TaskID: 12, HasClan: false, Gold: 25000,
		}
	}
	m.ensureSquadMapsLocked()
	m.squadClans["super3:1754429"] = &squadClanState{
		ServerID: "super3", ClanID: 1754429, ClanName: "by57rytu", LeaderID: "a0", LeaderChar: "c0",
		MaxMember: 10, CurrMember: 4, AssignedMembers: map[string]bool{"a1": true, "a2": true, "a3": true},
		LeaderReleased: true, CreatedAt: model.NowUnixMs() - 120_000, LastActivityAt: model.NowUnixMs() - 100_000,
	}
	m.mu.Unlock()

	m.tickSquadClanRelay()
	m.mu.RLock()
	sc := m.squadClans["super3:1754429"]
	secondFounder := m.squadActiveFounder["super3"]
	m.mu.RUnlock()
	if secondFounder != "" {
		t.Fatalf("must NOT elect a second founder (%q) when existing clan by57rytu still has 4/10 slots!", secondFounder)
	}
	if sc == nil || sc.LeaderReleased || len(sc.AssignedMembers) < 8 {
		t.Fatalf("expected by57rytu to reopen and assign remaining 5 members, got released=%v assigned=%d", sc.LeaderReleased, len(sc.AssignedMembers))
	}

	// Kiểm tra tách Up chung theo từng Bang + bảng ClanFarmSpots (Bang A M37 K13, Bang B M38 K5)
	m1, z1, ez1 := resolveClanFarmSpot(prof.ClanFarmSpots, "by57rytu", 1)
	m2, z2, ez2 := resolveClanFarmSpot(prof.ClanFarmSpots, "rrkp39n", 2)
	if m1 != 37 || z1 != 13 || !ez1 || m2 != 38 || z2 != 5 || !ez2 {
		t.Fatalf("unexpected clan farm spot lookup: (%d,%d,%v) (%d,%d,%v)", m1, z1, ez1, m2, z2, ez2)
	}
	kA := groupFarmBucketKey("super3", prof.ID, true, true, 1754429, "by57rytu")
	kB := groupFarmBucketKey("super3", prof.ID, true, true, 1754430, "rrkp39n")
	if kA == kB {
		t.Fatalf("expected distinct group buckets per clan, got %q == %q", kA, kB)
	}
	used := map[int]bool{13: true}
	autoZ := pickSafeGroupZoneAvoiding(&groupFarmState{BossZones: map[string]int64{}}, 37, 13, used, model.NowUnixMs())
	if autoZ == 13 || autoZ < 0 {
		t.Fatalf("expected second clan on same map to auto-pick distinct zone != 13, got %d", autoZ)
	}
}

func TestPreClanAccountsStaySoloEmptyZoneWhileClansGroupSeparately(t *testing.T) {
	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatal(err)
	}
	prof := model.FarmProfile{
		ID:               "prof_preclan",
		Name:             "PreClanZeroConflict",
		GroupFarmEnabled: true,
		GroupByClan:      true,
		AutoSatellite:    true,
		FarmMapID:        37,
		FarmZoneID:       13,
		ClanFarmSpots: []model.ClanFarmSpot{
			{ClanName: "by57rytu", MapID: 37, ZoneID: 13},
			{ClanName: "rrkp39n", MapID: 38, ZoneID: 5},
		},
	}
	if err := st.SaveProfile(prof); err != nil {
		t.Fatal(err)
	}
	accs := []model.Account{
		{ID: "pre1", Username: "pre1", ServerID: "super3", ProfileID: prof.ID},
		{ID: "clanA", Username: "clanA", ServerID: "super3", ProfileID: prof.ID},
		{ID: "clanB", Username: "clanB", ServerID: "super3", ProfileID: prof.ID},
	}
	if err := st.SaveAccounts(accs); err != nil {
		t.Fatal(err)
	}
	m := New(st, nil)
	defer m.Stop()

	m.mu.Lock()
	m.runtimes["pre1"] = &model.AccountRuntime{
		AccountID: "pre1", Running: true, Connected: true, TaskID: 8, MapID: 12, ZoneID: 13, HasClan: false, SatBagCount: 5,
	}
	m.runtimes["clanA"] = &model.AccountRuntime{
		AccountID: "clanA", Running: true, Connected: true, TaskID: 15, MapID: 37, ZoneID: 13, FSMState: "FARM",
		HasClan: true, ClanID: 101, ClanName: "by57rytu", SatBagCount: 5,
	}
	m.runtimes["clanB"] = &model.AccountRuntime{
		AccountID: "clanB", Running: true, Connected: true, TaskID: 15, MapID: 38, ZoneID: 5, FSMState: "FARM",
		HasClan: true, ClanID: 202, ClanName: "rrkp39n", SatBagCount: 5,
	}
	m.mu.Unlock()

	m.tickGroupFarm()

	m.mu.RLock()
	sigPre := m.groupFarmLastSig["pre1"]
	sigA := m.groupFarmLastSig["clanA"]
	sigB := m.groupFarmLastSig["clanB"]
	m.mu.RUnlock()

	if sigPre != "false|-1|-1|false|false|343|3|false" {
		t.Fatalf("pre-clan account must stay solo empty-zone with SatTurn=false, got %q", sigPre)
	}
	if sigA != "true|37|13|true|true|343|3|false" {
		t.Fatalf("clanA expected M37 K13 ZonePinned=true SatTurn=true, got %q", sigA)
	}
	if sigB != "true|38|5|true|true|343|3|false" {
		t.Fatalf("clanB expected M38 K5 ZonePinned=true SatTurn=true, got %q", sigB)
	}
}

func TestParallelSquadFoundersAndPreClanZoneSpread(t *testing.T) {
	st, err := store.New(t.TempDir())
	if err != nil {
		t.Fatal(err)
	}
	prof := model.FarmProfile{
		ID:               "prof_sll_1sv",
		Name:             "SLL1SV",
		MilestoneMode:    "moc_3_map12k",
		TargetTaskID:     17,
		ProfileClanMode:  "auto_create_daily",
		GroupFarmEnabled: true,
		GroupByClan:      true,
		ZoneStrategy:     "fixed",
		FixedZoneID:      13,
	}
	if err := st.SaveProfile(prof); err != nil {
		t.Fatal(err)
	}
	accs := make([]model.Account, 35)
	for i := 0; i < 35; i++ {
		accs[i] = model.Account{
			ID:        fmt.Sprintf("sll_%02d", i),
			Username:  fmt.Sprintf("u%02d", i),
			ServerID:  "sv7",
			ProfileID: prof.ID,
			ZoneMode:  "profile",
		}
	}
	if err := st.SaveAccounts(accs); err != nil {
		t.Fatal(err)
	}
	m := New(st, nil)
	defer m.Stop()

	nowMs := model.NowUnixMs()
	m.mu.Lock()
	for i, a := range accs {
		m.runtimes[a.ID] = &model.AccountRuntime{
			AccountID: a.ID, Running: true, Connected: true, CharName: fmt.Sprintf("c%02d", i),
			TaskID: 12, MapID: 9, ZoneID: 5, FSMState: "QUEST", HasClan: false, Gold: int64(3000 + i*100),
			StartedAt: nowMs - 30_000,
		}
	}
	m.mu.Unlock()

	// 1) 35 clanless NV#12 accs on 1 SV MUST elect 4 parallel founders (1 primary + 3 extra)
	m.tickSquadClanRelay()
	m.mu.RLock()
	allF := m.allSquadFoundersLocked("sv7")
	m.mu.RUnlock()
	if len(allF) != 4 {
		t.Fatalf("expected 4 parallel founders for 35 clanless accs on sv7, got %d (%v)", len(allF), allF)
	}

	// 2) Pre-clan accs in M9 K5 with GroupFarmEnabled+GroupByClan MUST NOT be skipped by spreadCrowdedOwnZones
	m.spreadCrowdedOwnZones(time.Now(), nowMs)
	m.mu.RLock()
	spreadCnt := 0
	for _, a := range accs {
		if _, ok := m.zoneSpreadAt[a.ID]; ok {
			spreadCnt++
		}
	}
	m.mu.RUnlock()
	if spreadCnt == 0 {
		t.Fatalf("expected pre-clan accs crowded in M9 K5 to be spread by spreadCrowdedOwnZones, got 0")
	}
}
