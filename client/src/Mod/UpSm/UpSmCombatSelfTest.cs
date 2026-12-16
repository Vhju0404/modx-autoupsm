using System;
using System.Collections.Generic;
using Mod.Core;
using ModKit;

namespace Mod.UpSm
{
    /// <summary>
    /// Bộ kiểm chứng hồi quy chiến đấu sạch (v259):
    /// - EffectiveSkillRange: melee ry <= 42 (< 48px) triệt lỗi đứng treo bậc thềm 48px trên đầu quái đất
    /// - Phân biệt quái đất (ép đáp sàn, không suspend physics) vs quái bay (giữ độ cao + suspend physics)
    /// - ComputeClusterStandX giữ chặt anchorX (không lùi ±24px)
    /// - CanTdltStandStill chỉ bật khi thực sự trong tầm chiêu (rangeX, rangeY), không đấm gió ở 180px
    /// - ChooseSkillPure lọc SupportSkillIds, trả -1 khi đang hồi chiêu, chống spam selectSkill
    /// - Zone crowd check >= (max_players_zone=1 gặp 1 người khác -> đổi khu) + chống ping-pong.
    /// </summary>
    public static class UpSmCombatSelfTest
    {
        public static void Run(Action<string, bool> check)
        {
            // 1. EffectiveSkillRange: melee ry < 48px de bat buoc dap san khi chenh 2 o gach (48px)
            var (mRx, mRy) = UpSmCombatHelper.EffectiveSkillRangePure(0, 60, 60);
            var (m2Rx, m2Ry) = UpSmCombatHelper.EffectiveSkillRangePure(2, 52, 52);
            var (rRx, rRy) = UpSmCombatHelper.EffectiveSkillRangePure(1, 200, 100);
            bool rangeOk = mRx == 52 && mRy == 42 && mRy < 48
                && m2Rx == 44 && m2Ry == 38 && m2Ry < 48
                && rRx == 186 && rRy == 84;

            // 2. Ground mob (dy=48) phai ep dap san floorY=408 & KHONG suspend physics; fly mob giu do cao & suspend physics
            int groundStandY = UpSmCombatHelper.ComputeCombatStandY(targetY: 408, floorY: 408, isFly: false);
            int groundNearFloorY = UpSmCombatHelper.ComputeCombatStandY(targetY: 384, floorY: 408, isFly: false);
            int flyStandY = UpSmCombatHelper.ComputeCombatStandY(targetY: 288, floorY: 432, isFly: true);
            bool groundNoSuspend = !UpSmCombatHelper.ShouldSuspendCombatPhysics(isFly: false, targetY: 408, floorY: 408);
            bool flySuspend = UpSmCombatHelper.ShouldSuspendCombatPhysics(isFly: true, targetY: 288, floorY: 432);
            bool hoverFixOk = groundStandY == 408 && groundNearFloorY == 408 && flyStandY == 288
                && groundNoSuspend && flySuspend
                && UpSmCombatHelper.IsFlyMobType(Mob.TYPE_BAY)
                && UpSmCombatHelper.IsFlyMobType(Mob.TYPE_BAY_DAU)
                && !UpSmCombatHelper.IsFlyMobType(Mob.TYPE_DI);

            // 3. Cluster stand X: solo dung dung anchorX (khong lech +-24px), cum 2 quai dung tam giu chat anchorX trong rx-8
            int soloX = UpSmCombatHelper.ComputeClusterStandX(400, 408, 52, 42, Array.Empty<(int, int)>());
            int clusterX = UpSmCombatHelper.ComputeClusterStandX(400, 408, 52, 42, new[] { (460, 408), (900, 408) });
            int clampedX = UpSmCombatHelper.ComputeClusterStandX(400, 408, 44, 38, new[] { (474, 408) });
            bool clusterOk = soloX == 400 && clusterX == 430 && System.Math.Abs(clampedX - 400) <= 36;

            // 4. Respawn edge case (-13): isDie=true nhung status=5 & hp>0 van la quai song
            bool respawnAliveOk = UpSmCombatHelper.IsMobAliveForCombat(isDie: true, hp: 500, status: 5, isMobMe: false)
                && !UpSmCombatHelper.IsMobAliveForCombat(isDie: true, hp: 500, status: 0, isMobMe: false)
                && !UpSmCombatHelper.IsMobAliveForCombat(isDie: false, hp: 0, status: 5, isMobMe: false);

            // 5. TDLT CanTdltStandStill + Unified LootPick invariants (Rule 14):
            // - Stand-still drops out at whiffHits >= 6 (khớp HitWatchdog.ResyncWhiff, tránh spam RP trên quái bay)
            // - ComputeLootPickY never snaps elevated drops (>12px, e.g. 7-star y=119 vs floor=360)
            // - ShouldTryRemoteLootPickPure rejects dx=50 (>36px) and never fake-remotes on TDLT without Bua Thu Hut!
            bool tdltExactOk = UpSmCombatHelper.CanTdltStandStill(true, false, 10, 0, 180, 120, 52, 42)
                && UpSmCombatHelper.CanTdltStandStill(true, false, 10, 5, 44, 0, 52, 42)
                && !UpSmCombatHelper.CanTdltStandStill(true, false, 10, 6, 44, 0, 52, 42)
                && !UpSmCombatHelper.CanTdltStandStill(true, true, 10, 0, 44, 0, 52, 42)
                && !UpSmCombatHelper.CanTdltStandStill(true, false, 0, 0, 44, 0, 52, 42)
                && UpSmCombatHelper.ComputeLootPickY(119, 360) == (119, false)
                && UpSmCombatHelper.ComputeLootPickY(356, 360) == (360, true)
                && !UpSmCombatHelper.ShouldTryRemoteLootPickPure(true, false, 50, 0, 0)
                && !UpSmCombatHelper.ShouldTryRemoteLootPickPure(true, false, 200, 100, 0)
                && UpSmCombatHelper.ShouldTryRemoteLootPickPure(false, false, 36, 12, 0)
                && UpSmCombatHelper.ShouldTryRemoteLootPickPure(false, true, 500, 200, 0);
            ModKit.EcoRender.Apply(ModKit.EcoMode.Lite);
            bool ecoLiteCleanOk = ModKit.EcoRender.UseWireframeTiles
                && !ModKit.EcoRender.DrawBgItems
                && !ModKit.EcoRender.DrawParallaxBackground
                && !ModKit.EcoRender.DrawWorldChat
                && ModKit.EcoRender.DrawMobs;
            ModKit.EcoRender.Apply(ModKit.EcoMode.Full);

            // 5b. AIMD AutoTuner chong server nuot don + Ba Hat Mit + Bo Mong + Tao Bang
            var tuner = new UpSmAutoTuner();
            long initCd = tuner.ComputeCooldownMs(0, 1, 300); // 300 + 64 = 364ms
            tuner.OnAttackSent(1000, 0, initCd, soloZone: true, inWarmup: false);
            tuner.OnAttackSent(1400, 0, initCd, soloZone: true, inWarmup: false); // miss -> +8ms -> 72
            bool tunerOk = initCd == 364L && tuner.ExtraMarginMs == 72L && tuner.MissedHits == 1;
            bool charmOk = UpSmCharm.PickFreeCharmMenuOption(new[] { "Nói chuyện", "Cửa hàng Bùa", "Thưởng Bùa 1h ngẫu nhiên" }) == 2
                && UpSmCharm.PickCharmBuyMenuOption(new[] { "Nói chuyện", "Cửa hàng Bùa", "Thưởng Bùa 1h ngẫu nhiên" }, "1h") == 1
                && UpSmCharm.PickCharmBuyMenuOption(new[] { "Bùa Dùng 1 giờ", "Bùa Dùng 8 giờ", "Bùa Dùng 1 tháng" }, "8h") == 1
                && UpSmCharm.ParseCharmRemainTextMs("Còn lại 25 phút") == 25 * 60_000L
                && UpSmCharm.ParseCharmRemainTextMs("Chưa có") == 0L
                && UpSmCharm.ParseCharmOptionIdMs(63, 2) == 2L * 86_400_000L
                && UpSmCharm.ParseCharmOptionIdMs(64, 3) == 3L * 3_600_000L
                && UpSmCharm.ParseCharmOptionIdMs(65, 45) == 45L * 60_000L
                && UpSmCharm.ParseCharmOptionIdMs(66, 1) == 0L;
            var charmInst = new UpSmCharm();
            var cProf = new UpSmProfile { AutoBuyCharm = true, CharmDuration = "1h", CharmIDs = new List<int> { 213, 214, 218 } };
            charmInst.OnProfileChanged(cProf);
            long fakeNow = 1_700_000_000_000L;
            charmInst.ApplySyncedExpiries(new Dictionary<int, long> { { 214, fakeNow + 3_000_000L }, { 218, fakeNow + 3_000_000L } }, fakeNow);
            // Chi con 3 ngoc, Deo dai (1 ngoc) con han, Tri tue (5 ngoc) chua du ngoc -> KHONG duoc chay ve Ba Hat Mit!
            bool skipLowGem = !charmInst.NeedsShopVisitNow(cProf, 3, fakeNow)
                && charmInst.NeedsShopVisitNow(cProf, 5, fakeNow)
                && UpSmCharm.DefaultCharmGemCost(213, "1h") == 5
                && UpSmCharm.DefaultCharmGemCost(213, "8h") == 25
                && UpSmCharm.DefaultCharmGemCost(218, "1h") == 1;
            charmInst.ApplySyncedExpiries(new Dictionary<int, long> { { 213, fakeNow + 3_000_000L } }, fakeNow);
            bool skipActive = !charmInst.NeedsShopVisitNow(cProf, 10, fakeNow);
            string sumStr = charmInst.FormatCharmSummary(fakeNow);
            cProf.CharSpeed = 8; // doi setting khong lien quan Bua -> khong duoc xoa timer
            charmInst.OnProfileChanged(cProf);
            bool charmStateOk = skipLowGem && skipActive && sumStr.Contains("Mạnh mẽ") && !charmInst.NeedsShopVisitNow(cProf, 10, fakeNow);
            bool dailyOk = !UpSmDailyDb.IsMapAccessibleForTask(68, 12)
                && UpSmDailyDb.IsMapAccessibleForTask(2, 12)
                && UpSmDailyDb.ClassifyQuestText("Nhiệm vụ hằng ngày: Hạ 10 Khủng long địa điểm Đồi hoa cúc") == UpSmDailyDb.T_MOB
                && UpSmDailyDb.ClassifyQuestText("Nhiệm vụ hằng ngày: Đánh bại 3 người") == UpSmDailyDb.T_KILL
                && UpSmDailyDb.ClassifyQuestText("Hạ 5 người chơi. Thời gian nhận nhiệm vụ còn lại...") == UpSmDailyDb.T_KILL
                && UpSmDailyDb.ClassifyQuestText("Ngươi muốn làm nhiệm vụ gì?") == UpSmDailyDb.T_NONE
                && !UpSmDailyDb.IsDailyQuestMessage(ModConfig.Fold("Ngươi muốn làm nhiệm vụ gì?"))
                && UpSmDailyDb.IsDailyQuestMessage(ModConfig.Fold("Hạ 5 người chơi. Thời gian nhận nhiệm vụ"))
                && UpSmDailyDb.PickLevelMenuOption(new[] { "noichuyende", "nhiemvuhangngay", "nhiemvuthanh" }, 0) == -1
                && UpSmDailyDb.PickLevelMenuOption(new[] { "de", "kho", "sieukho" }, 0) == 0
                && UpSmDaily.TryExtractFraction("Hạ 3/5 người chơi", out int fDone, out int fTot) && fDone == 3 && fTot == 5
                && UpSmDaily.TryExtractFraction("Nhiệm vụ cấp độ Dễ: Hạ 20 Heo rừng Địa điểm Rừng Bamboo Đã hạ được 20 / 20 Thời gian", out int fSpDone, out int fSpTot) && fSpDone == 20 && fSpTot == 20
                && UpSmDaily.TryExtractFraction("Đã nhặt được 8.300 / 8.300 (100%)", out int fGDone, out int fGTot) && fGDone == 8300 && fGTot == 8300
                && !UpSmDaily.TryExtractFraction("Thời gian tìm set kích hoạt đến 2027/01/13 01:50:05", out _, out _)
                && !UpSmDaily.TryExtractFraction("Hạn dùng 01/12/2026", out _, out _)
                && UpSmClanCreate.BuildClanName("HTeam", "abc", 2) == "HTeam2";
            int dg = 1, dqt = UpSmDailyDb.T_MOB, dcb = 0, dps = 0; // G_REWARD on Tier 1 -> must click nhiemvuhangngay, NEVER hoanthanhnhanh!
            bool boMongMenuOk = UpSmDaily.SelectBoMongMenuOption(new[] { "nhiemvuthanh", "nhiemvuhangngay", "hoanthanhnhanh", "dong" }, 0, ref dg, ref dqt, ref dcb, ref dps) == 1
                && UpSmDaily.SelectBoMongMenuOption(new[] { "dongy", "tuchoi" }, 0, ref dg, ref dqt, ref dcb, ref dps, "hoanthanhnhanh1buocnhiemvuhientaivoigia200ngocxanh") == 1
                && UpSmDaily.SelectBoMongMenuOption(new[] { "dongy", "tuchoi" }, 0, ref dg, ref dqt, ref dcb, ref dps) == 0
                && UpSmDaily.SelectBoMongMenuOption(new[] { "nhanthuong", "dong" }, 0, ref dg, ref dqt, ref dcb, ref dps) == 0
                && UpSmDaily.SelectBoMongMenuOption(new[] { "de", "kho", "sieukho" }, 0, ref dg, ref dqt, ref dcb, ref dps) == 0
                && dg == 0 && dqt == UpSmDailyDb.T_NONE;
            var qCheck = new UpSmQuest();
            var sqProf = new UpSmProfile { MilestoneMode = "moc_2_clan", AutoJoinClan = true, ProfileClanMode = "auto_create_daily" };
            var meT12NoClan = new Char { ctaskId = 12, clan = null };
            var meT12HasClan = new Char { ctaskId = 12, clan = new Clan { ID = 99, name = "SquadTest" } };
            bool squadGateOk = !qCheck.ShouldRunQuestNow(meT12NoClan, sqProf, 13)
                && qCheck.ShouldRunQuestNow(meT12HasClan, sqProf, 13);
            dailyOk = dailyOk && boMongMenuOk && squadGateOk;
            int prevMap = TileMap.mapID;
            TileMap.mapID = 47;
            var tau = new Char { charID = -10, cName = "Tàu Pảy Pảy" };
            var meNv9 = new Char { ctaskId = 9 };
            var meNv10 = new Char { ctaskId = 10 };
            bool payPayGateOk = !UpSmQuestCatalog.IsCurrentQuestTargetBoss(tau, meNv9)
                && UpSmQuestCatalog.IsCurrentQuestTargetBoss(tau, meNv10);
            TileMap.mapID = prevMap;

            // 6. ChooseSkillPure: loc SupportSkillIds (6,7,8,12,13,14,19,21), cooldown -> -1, chong spam selectSkill
            var learned = new List<(int tplId, int type, bool ready, int dx)>
            {
                (0, 1, false, 60),  // Dam Dragon dang hoi chieu
                (1, 1, true, 200),  // Kamejoko san sang
                (7, 1, true, 200),  // Tri thuong (support -> cam chon)
                (12, 3, true, 0),   // De trung (support -> cam chon)
            };
            int punchOnCd = UpSmCombatHelper.ChooseSkillPure("punch_only", null, learned, 0, true);
            int autoPicksReady = UpSmCombatHelper.ChooseSkillPure("auto_all", null, learned, 0, true);
            var bothReady = new List<(int tplId, int type, bool ready, int dx)>
            {
                (0, 1, true, 60),
                (1, 1, true, 200),
                (7, 1, true, 200),
            };
            int autoPrefersFastPunch = UpSmCombatHelper.ChooseSkillPure("auto_all", null, bothReady, 0, true);
            int stickCurNoSpam = UpSmCombatHelper.ChooseSkillPure("auto_all", null, bothReady, 1, false);
            var onlySupport = new List<(int tplId, int type, bool ready, int dx)> { (7, 1, true, 200), (19, 2, true, 0) };
            int skipSupport = UpSmCombatHelper.ChooseSkillPure("auto_all", null, onlySupport, -1, true);
            bool skillPickOk = punchOnCd == -1 && autoPicksReady == 1 && autoPrefersFastPunch == 0
                && stickCurNoSpam == 1 && skipSupport == -1;

            // 7. Zone crowd check >= & PickSafeBestZone chong KS va chong ping-pong
            bool crowdSwitchOk = UpSmCombatHelper.ShouldCrowdSwitchZone(maxPlayersInZone: 1, otherPlayers: 1)
                && !UpSmCombatHelper.ShouldCrowdSwitchZone(maxPlayersInZone: 1, otherPlayers: 0)
                && UpSmCombatHelper.ShouldCrowdSwitchZone(maxPlayersInZone: 3, otherPlayers: 3)
                && !UpSmCombatHelper.ShouldCrowdSwitchZone(maxPlayersInZone: 3, otherPlayers: 2);
            var zones = new List<(int zoneId, int numPlayers, int cap, bool blacklisted)>
            {
                (0, 2, 15, false),
                (1, 0, 15, false),
                (2, 1, 15, false),
                (3, 0, 15, true), // blacklisted
            };
            int pickEmpty = UpSmCombatHelper.PickSafeBestZonePure(currentZone: 2, maxPlayers: 1, curOtherPlayers: 1, forcedSwitch: false, zones);
            var all1Zones = new List<(int zoneId, int numPlayers, int cap, bool blacklisted)>
            {
                (0, 1, 15, false),
                (1, 1, 15, false),
            };
            int noPingPong = UpSmCombatHelper.PickSafeBestZonePure(currentZone: 0, maxPlayers: 1, curOtherPlayers: 1, forcedSwitch: false, all1Zones);
            int forcedFallback = UpSmCombatHelper.PickSafeBestZonePure(currentZone: 0, maxPlayers: 1, curOtherPlayers: 1, forcedSwitch: true, all1Zones);
            bool zoneOk = crowdSwitchOk && pickEmpty == 1 && noPingPong == -1 && forcedFallback == 1;

            // 8. Adaptive cooldown: 350ms -> 365ms (stale<2), 390ms (stale>=2); 320ms floor; 360ms switch gap
            bool cdFastOk = GameOps.ComputeEffectiveSkillCooldownMs(300, 1, 0, 0) == 320L
                && GameOps.ComputeEffectiveSkillCooldownMs(350, 1, 0, 0) == 365L
                && GameOps.ComputeEffectiveSkillCooldownMs(350, 1, 0, 2) == 390L
                && GameOps.ComputeEffectiveSkillCooldownMs(400, 1, 0, 0) == 415L
                && GameOps.ComputeEffectiveSkillCooldownMs(1000, 1, 1, 0) == 1015L
                && GameOps.ComputeEffectiveSkillCooldownMs(2000, 1, 7, 0) == 2500L
                && GameOps.MinGlobalAttackGapMs == 320L
                && GameOps.MinSkillSwitchAttackGapMs == 360L;

            // 9. Skill 3 (XD: TTNL < 30%, NM: Tri thuong tu buff, TD: bo qua tuyet doi)
            bool skill3Ok = UpSmSkill3.GetAllowedSkill3Id(0) == -1
                && UpSmSkill3.GetAllowedSkill3Id(1) == UpSmSkill3.SkillTriThuong
                && UpSmSkill3.GetAllowedSkill3Id(2) == UpSmSkill3.SkillTtnl
                && UpSmSkill3.ClassifySkill3BookName("Tái tạo năng lượng lv1") == UpSmSkill3.SkillTtnl
                && UpSmSkill3.ClassifySkill3BookName("Trị thương lv1") == UpSmSkill3.SkillTriThuong
                && UpSmSkill3.ClassifySkill3BookName("Thái Dương Hạ San lv1") == UpSmSkill3.SkillTdhs
                && UpSmSkill3.ClassifySkill3BookName("Sách đấm Galick lv2") == -1
                && !UpSmSkill3.ShouldLearnSkillBook(true, true, 0, "Thái Dương Hạ San lv1")
                && UpSmSkill3.ShouldLearnSkillBook(false, true, 2, "Tái tạo năng lượng lv1")
                && !UpSmSkill3.ShouldLearnSkillBook(true, false, 2, "Tái tạo năng lượng lv1")
                && UpSmSkill3.ShouldLearnSkillBook(false, true, 1, "Trị thương lv1")
                && UpSmSkill3.IsSkill3ConfirmText("Bạn có chắc muốn dùng Tái tạo năng lượng lv1 ?", true, 2)
                && UpSmSkill3.IsSkill3ConfirmText("Bạn có chắc muốn dùng Trị thương lv1 ?", true, 1)
                && UpSmSkill3.IsSkill3ConfirmText("Bạn có muốn học Trị thương lv1 không?", true, 1)
                && UpSmSkill3.IsSkill3ConfirmText("Sử dụng sách Tái tạo năng lượng lv1?", true, 2)
                && UpSmSkill3.ComputeBookRetryCooldownMs(1) == 25000L
                && UpSmSkill3.ComputeBookRetryCooldownMs(2) == 120000L
                && UpSmSkill3.ComputeBookRetryCooldownMs(3) == 300000L
                && !UpSmSkill3.IsSkill3ConfirmText("Bạn có chắc muốn dùng Tái tạo năng lượng lv1 ?", false, 2)
                && !UpSmSkill3.IsSkill3ConfirmText("Bạn có chắc muốn dùng Thái Dương Hạ San lv1 ?", true, 0)
                && UpSmSkill3.IsForbiddenTdSkill3ConfirmText("Bạn có chắc muốn dùng Thái Dương Hạ San lv1 ?")
                && !UpSmPotentialAndGear.IsSkillBookConfirmText("Bạn có chắc muốn dùng Sách Thái Dương Hạ San lv1 ?")
                && UpSmSkill3.ExtractBookLevel("Tái tạo năng lượng lv3") == 3
                && UpSmSkill3.PickHotbarSlotForSkill3(new[] { 4, -1, -1, -1, -1, -1, -1, -1, -1, -1 }, 8) == 2
                && UpSmSkill3.PickHotbarSlotForSkill3(new[] { 4, 5, 8, -1, -1, -1, -1, -1, -1, -1 }, 8) == -1
                && UpSmSkill3.PickHotbarSlotForSkill3(new[] { 4, -1, 5, -1, -1, -1, -1, -1, -1, -1 }, 8) == 1
                && UpSmSkill3.ShouldStartXaydaTtnl(true, 2, 29, 100, 80, 100, 30)
                && UpSmSkill3.ShouldStartXaydaTtnl(true, 2, 80, 100, 29, 100, 30)
                && !UpSmSkill3.ShouldStartXaydaTtnl(true, 2, 30, 100, 30, 100, 30)
                && !UpSmSkill3.ShouldStartXaydaTtnl(false, 2, 10, 100, 10, 100, 30)
                && UpSmSkill3.ShouldStopXaydaTtnl(95, 100, 96, 100, 2000)
                && UpSmSkill3.ShouldStopXaydaTtnl(60, 100, 60, 100, UpSmSkill3.TtnlMaxDurationMs)
                && !UpSmSkill3.ShouldStopXaydaTtnl(60, 100, 60, 100, 8500)
                && !UpSmSkill3.ShouldStopXaydaTtnl(60, 100, 60, 100, 4000)
                && UpSmSkill3.ShouldCastNamekSelfHeal(true, 1, 60, 100, 100, 100, 30)
                && UpSmSkill3.ShouldCastNamekSelfHeal(true, 1, 100, 100, 60, 100, 30)
                && !UpSmSkill3.ShouldCastNamekSelfHeal(true, 1, 80, 100, 80, 100, 30)
                && !UpSmSkill3.ShouldCastNamekSelfHeal(true, 0, 10, 100, 10, 100, 30);
            var sk3Prof = UpSmProfile.ParseFromJson("{\"auto_skill3\":false,\"skill3_hp_ki_pct\":45,\"attack_skill_mode\":\"slots\",\"attack_skill_ids\":[4,5,8]}");
            skill3Ok = skill3Ok && !sk3Prof.AutoSkill3 && sk3Prof.Skill3HpKiPct == 45
                && sk3Prof.AttackSkillMode == "slots"
                && sk3Prof.AttackSkillIDs.Count == 3 && sk3Prof.AttackSkillIDs[0] == 4 && sk3Prof.AttackSkillIDs[1] == 5;

            // 10. Group Farm + Satellite + Auto-Drop + Home Chicken/PeaLv2 + Non-Spammy Clan Bean
            var gdProf = UpSmProfile.ParseFromJson("{\"farm_map_id\":37,\"farm_zone_id\":4,\"group_farm_enabled\":true,\"group_by_clan\":true,\"group_quest_mode\":\"farm_first_sync\",\"group_farm_target_power_enabled\":true,\"group_farm_target_power\":5000000,\"auto_satellite\":true,\"satellite_item_id\":343,\"satellite_target_count\":3,\"auto_drop_items\":true,\"drop_item_ids\":[225,441,457],\"drop_speed_ms\":1500,\"auto_donate_clan_bean\":true}");
            var gdEng = new UpSmGroupAndDrop();
            gdEng.ApplyGroupFarmSync(true, 37, 9, false, 343, 3, holdQuest: true);
            var gdLocalOnly = new UpSmGroupAndDrop();
            bool groupDropOk = gdProf.FarmMapID == 37 && gdProf.FarmZoneID == 4 && gdProf.GroupFarmEnabled
                && gdProf.GroupQuestMode == "farm_first_sync"
                && gdProf.GroupFarmTargetPowerEnabled && gdProf.GroupFarmTargetPower == 5_000_000L
                && gdEng.ShouldHoldQuestForGroup(14) && !gdEng.ShouldHoldQuestForGroup(2)
                && gdLocalOnly.ShouldHoldQuestForGroup(gdProf, 14, 2_000_000L, hasClan: true)
                && !gdLocalOnly.ShouldHoldQuestForGroup(gdProf, 14, 5_100_000L, hasClan: true)
                && !gdLocalOnly.ShouldHoldQuestForGroup(gdProf, 12, 500_000L, hasClan: false)
                && !gdLocalOnly.ShouldHoldQuestForGroup(gdProf, 13, 800_000L, hasClan: true)
                && gdProf.AutoSatellite && gdProf.SatelliteItemID == 343 && gdProf.SatelliteTargetCount == 3
                && gdProf.AutoDropItems && gdProf.DropSpeedMs == 1500 && gdProf.AutoDonateClanBean
                && UpSmGroupAndDrop.ShouldPlantSatellitePure(true, true, 2, 3, 1, 5000, 1000, 0)
                && !UpSmGroupAndDrop.ShouldPlantSatellitePure(true, true, 3, 3, 1, 5000, 1000, 0)
                && !UpSmGroupAndDrop.ShouldPlantSatellitePure(true, false, 0, 3, 5, 5000, 1000, 0)
                && !UpSmGroupAndDrop.ShouldPlantSatellitePure(true, true, 0, 3, 0, 5000, 1000, 0)
                && UpSmGroupAndDrop.ShouldDropItemPure(true, gdProf.DropItemIDs, 225, 14, false, 343)
                && !UpSmGroupAndDrop.ShouldDropItemPure(true, gdProf.DropItemIDs, 457, 27, false, 343) // bao ve thoi vang
                && !UpSmGroupAndDrop.ShouldDropItemPure(true, gdProf.DropItemIDs, 225, 14, true, 343)  // bao ve SKH/sao
                && !UpSmGroupAndDrop.ShouldDropItemPure(true, gdProf.DropItemIDs, 343, 12, false, 343) // bao ve ve tinh
                && !UpSmGroupAndDrop.ShouldDropItemPure(true, gdProf.DropItemIDs, 60, 6, false, 343)   // bao ve dau than
                && UpSmGroupAndDrop.ClampDropDelayMs(100) == 300L
                && UpSmGroupAndDrop.ClampDropDelayMs(1500) == 1500L;

            bool homePeaOk = UpSmSurvival.ShouldEatHomeChickenPure(true, 2, true, 50, 100, 100, 100)
                && !UpSmSurvival.ShouldEatHomeChickenPure(false, 2, true, 50, 100, 100, 100)
                && !UpSmSurvival.ShouldEatHomeChickenPure(true, 2, true, 100, 100, 100, 100)
                && UpSmSurvival.PickMagicTreeMenuOptionPure(new[] { "Thu\nhoạch", "Nâng cấp\n10'\n5 k\nvàng", "Kết hạt\nnhanh\n1 ngọc" }, true, true) == 0
                && UpSmSurvival.PickMagicTreeMenuOptionPure(new[] { "Thu\nhoạch", "Nâng cấp\n10'\n5 k\nvàng", "Kết hạt\nnhanh\n1 ngọc" }, false, true) == 1
                && UpSmSurvival.PickMagicTreeMenuOptionPure(new[] { "OK", "Từ chối" }, false, true, isConfirmStep: true) == 0
                && UpSmSurvival.IsSafeMagicTreeConfirmChatPure("Bạn có chắc chắn nâng cấp cây đậu?")
                && !UpSmSurvival.IsSafeMagicTreeConfirmChatPure("Bạn có muốn kết hạt nhanh bằng 1 ngọc?")
                && !UpSmSurvival.IsSafeMagicTreeConfirmChatPure("Ngươi muốn đi đâu?")
                && UpSmSurvival.PickMagicTreeMenuOptionPure(new[] { "Nâng cấp nhanh\n4 ngọc" }, false, true) == -1
                && UpSmSurvival.PickMagicTreeMenuOptionPure(new[] { "Không", "OK" }, false, true, isConfirmStep: true) == 1
                && UpSmSurvival.PickMagicTreeMenuOptionPure(new[] { "Có", "Từ chối" }, false, true, isConfirmStep: true) == 0
                && UpSmSurvival.PickMagicTreeMenuOptionPure(new[] { "Không", "Hủy" }, false, true, isConfirmStep: true) == -1
                && UpSmSurvival.ShouldUpgradePeaLv2Pure(true, 1, false, 5000, 1000, 0)
                && !UpSmSurvival.ShouldUpgradePeaLv2Pure(true, 1, false, 9999, 1000, 0, reserveGoldForClan: true)
                && UpSmSurvival.ShouldUpgradePeaLv2Pure(true, 1, false, 15000, 1000, 0, reserveGoldForClan: true)
                && !UpSmSurvival.ShouldUpgradePeaLv2Pure(true, 2, false, 50000, 1000, 0)
                && !UpSmSurvival.ShouldUpgradePeaLv2Pure(true, 1, true, 50000, 1000, 0)
                && !UpSmSurvival.ShouldUpgradePeaLv2Pure(true, 1, false, 4999, 1000, 0);

            var clanMsgs = new List<(int msgId, int type, int playerId, int recv, int maxCap)>
            {
                (101, 1, 999, 0, 5), // tin cua minh -> bo qua
                (102, 1, 888, 5, 5), // da du 5/5 -> bo qua
                (103, 1, 777, 2, 5), // hop le
            };
            var msgCd = new Dictionary<int, long>();
            var msgTries = new Dictionary<int, int>();
            bool clanBeanOk = UpSmClanBean.ShouldAskClanBeanPure(true, true, 0, 10_000, 0)
                && !UpSmClanBean.ShouldAskClanBeanPure(true, true, 0, 50_000, 10_000)
                && UpSmClanBean.ShouldAskClanBeanPure(true, true, 0, 320_000, 10_000)
                && !UpSmClanBean.ShouldAskClanBeanPure(true, false, 0, 320_000, 0)
                && UpSmClanBean.PickDonateMessageIdPure(true, true, 0, 999, 10_000, 0, 0, clanMsgs, msgCd, msgTries) == -1 // HET DAU -> CAM CHO!
                && UpSmClanBean.PickDonateMessageIdPure(true, true, 3, 999, 10_000, 0, 0, clanMsgs, msgCd, msgTries) == 103
                && UpSmClanBean.PickDonateMessageIdPure(true, true, 3, 999, 12_000, 10_000, 0, clanMsgs, msgCd, msgTries) == -1; // global cooldown 5.5s

            bool nv14CombatOk = UpSmQuestCatalog.ShouldUseCombatPure(14, 1, 1, 20, "danhbonheoxaydamelaytruyen")
                && !UpSmQuestCatalog.ShouldUseCombatPure(14, 1, 1, 46, "danhbonheoxaydamelaytruyen");

            // 11. Hoi quy mo khoa map chuan TeaMobi: map 42..44 (Ba Hat Mit) chi mo tu NV#3, 37 tu NV#14, 38 tu NV#15 + step-down bai chung
            bool mapGateOk = !UpSmDailyDb.IsMapAccessibleForTask(42, 2)
                && UpSmDailyDb.IsMapAccessibleForTask(42, 3)
                && !UpSmDailyDb.IsMapAccessibleForTask(37, 13)
                && UpSmDailyDb.IsMapAccessibleForTask(37, 14)
                && !UpSmDailyDb.IsMapAccessibleForTask(38, 14)
                && UpSmDailyDb.IsMapAccessibleForTask(38, 15)
                && UpSmDailyDb.StepDownUnlockedGroupMap(38, 12) == -1
                && UpSmDailyDb.StepDownUnlockedGroupMap(38, 13) == -1
                && UpSmDailyDb.StepDownUnlockedGroupMap(38, 14) == 37
                && UpSmDailyDb.StepDownUnlockedGroupMap(38, 15) == 38;
            var meNv2 = new Char { cgender = 0, ctaskId = 2, luong = 10 };
            var charmNv2 = new UpSmCharm();
            bool charmLockedBeforeNv3 = !charmNv2.HandleAutoBuyCharm(meNv2, cProf, 5000L, null, null);
            bool homeReviveAliveOk = !GameOps.EvaluateIsDeadPure(true, 1, 1, 21, 21)
                && !GameOps.EvaluateIsDeadPure(true, 1, 14, 21, 21)
                && GameOps.EvaluateIsDeadPure(false, 0, 14, 21, 21)
                && GameOps.EvaluateIsDeadPure(true, 100, 1, 37, 21)
                && !Info.ShouldPaintBubblePure("", 0)
                && !Info.ShouldPaintBubblePure("   ", 0)
                && !Info.ShouldPaintBubblePure("Xin chào", 1)
                && Info.ShouldPaintBubblePure("Lụm", 0);
            var pickIds = new List<int> { 73, 74, 77, 78, 85, 190, 861 };
            var dropIds = new List<int> { 225, 141 };
            bool lootVacuumOk = UpSmCombatHelper.ClassifyLootPriorityPure(true, false, false, dropIds, pickIds, 188, 9, 100) == 2 // vang 188 van nhat khi full ruong
                && UpSmCombatHelper.ClassifyLootPriorityPure(true, false, false, dropIds, pickIds, 76, 9, 0) == 2 // vang 76 + playerId=0
                && UpSmCombatHelper.ClassifyLootPriorityPure(true, false, false, dropIds, pickIds, 861, 34, -1) == 3 // hong ngoc full ruong
                && UpSmCombatHelper.ClassifyLootPriorityPure(false, false, false, dropIds, pickIds, 17, 12, 100) == 3 // ngoc rong 4 sao
                && UpSmCombatHelper.ClassifyLootPriorityPure(false, false, false, dropIds, pickIds, 20, 12, 100) == 3 // ngoc rong 7 sao
                && UpSmCombatHelper.ClassifyLootPriorityPure(false, false, false, dropIds, pickIds, 6, 1, 100) == 3 // quan/ao trang bi
                && UpSmCombatHelper.ClassifyLootPriorityPure(true, false, false, dropIds, pickIds, 6, 1, 100) == 0 // full ruong bo qua trang bi
                && UpSmCombatHelper.ClassifyLootPriorityPure(false, true, false, dropIds, pickIds, 343, 22, -2) == 0 // cam nhat ve tinh
                && UpSmCombatHelper.ClassifyLootPriorityPure(false, true, true, dropIds, pickIds, 225, 14, 100) == 0 // khong nhat lai rac da vut
                && UpSmCombatHelper.IsLootOwnerAccessiblePure(0, 100, 0)
                && UpSmCombatHelper.IsLootOwnerAccessiblePure(-1, 100, 0)
                && !UpSmCombatHelper.IsLootOwnerAccessiblePure(-2, 100, 60_000)
                && !UpSmCombatHelper.IsLootOwnerAccessiblePure(999, 100, 35_000)
                && UpSmCombatHelper.IsLootOwnerAccessiblePure(999, 100, 46_000)
                && UpSmCombatHelper.ComputeLootPickY(352, 360) == (360, true)
                && UpSmCombatHelper.ComputeLootPickY(340, 360) == (340, false)
                && UpSmCombatHelper.ComputeLootPickY(119, 360) == (119, false)
                && !UpSmCombatHelper.ShouldTryRemoteLootPickPure(true, false, 600, 120, 0) // Khong Bua Thu Hut -> cam hut xa gia theo TDLT
                && !UpSmCombatHelper.ShouldTryRemoteLootPickPure(true, false, 50, 0, 0) // 50px > 36px -> phai ap sat
                && UpSmCombatHelper.ShouldTryRemoteLootPickPure(false, true, 600, 120, 5) // Bua Thu Hut that -> luon hut xa
                && UpSmCombatHelper.ShouldTryRemoteLootPickPure(false, false, 36, 16, 0) // gan <=36x16 nhat ngay
                && UpSmCharm.IsCharmShopMatchingDurationPure("1h", "Bùa 1 giờ", 1, 5)
                && !UpSmCharm.IsCharmShopMatchingDurationPure("1h", "Bùa 8 giờ", 4, 20)
                && !UpSmCharm.IsCharmShopMatchingDurationPure("1h", "", 4, 20)
                && UpSmCharm.IsCharmShopMatchingDurationPure("8h", "Bùa 8 giờ", 4, 20)
                && UpSmCombatAndZone.ShouldRestartHomeStuckPure(15, 22, 22, 125, 95)
                && !UpSmCombatAndZone.ShouldRestartHomeStuckPure(15, 22, 22, 60, 95)
                && !UpSmCombatAndZone.ShouldRestartHomeStuckPure(15, 37, 22, 200, 95)
                && !UpSmGroupAndDrop.ShouldDropItemPure(true, new List<int> { 17, 20, 225 }, 17, 12, false, 343)
                && UpSmSurvival.ShouldRecoverEmptyKiAtHomePure(13, 32, 21, false, false, false, false, 54, 4000, 10000, 0)
                && !UpSmSurvival.ShouldRecoverEmptyKiAtHomePure(13, 32, 21, false, true, false, false, 54, 4000, 10000, 0)
                && !UpSmSurvival.ShouldRecoverEmptyKiAtHomePure(13, 32, 21, false, false, true, false, 54, 4000, 10000, 0)
                && !UpSmSurvival.ShouldRecoverEmptyKiAtHomePure(13, 32, 21, false, false, false, true, 54, 4000, 10000, 0)
                && !UpSmSurvival.ShouldRecoverEmptyKiAtHomePure(13, 32, 21, false, false, false, false, 20, 4000, 10000, 0)
                && !UpSmSurvival.ShouldRecoverEmptyKiAtHomePure(13, 32, 21, false, false, false, false, 54, 2000, 10000, 0);
            mapGateOk = mapGateOk && charmLockedBeforeNv3 && homeReviveAliveOk && lootVacuumOk;

            // 12. Tu hoc ky nang tuan tu tai Su Phu (0 ton ngoc) + Namek buff/hoi sinh dong doi (Lv1 vs Lv2+ AOE)
            var learnProf = new UpSmProfile
            {
                AutoLearnSkills = true,
                AutoUpgradePunchLv2 = true,
                LearnSkillPlan = new List<SkillLearnRule>
                {
                    new SkillLearnRule { SkillId = 7, TargetLevel = 4 },
                    new SkillLearnRule { SkillId = 8, TargetLevel = 3 }, // XD -> bo qua voi NM
                    new SkillLearnRule { SkillId = 19, TargetLevel = 2 }, // Khien NL (150M SM)
                }
            };
            var nmPlan = UpSmSkillLearn.BuildEffectivePlanPure(learnProf, 1);
            var nmLvls = new Dictionary<int, int> { { 7, 1 }, { 2, 1 } };
            bool gotT1 = UpSmSkillLearn.PickNextLearnTargetPure(nmPlan, nmLvls, 500_000, out var t1);
            nmLvls[7] = 4;
            bool gotT2 = UpSmSkillLearn.PickNextLearnTargetPure(nmPlan, nmLvls, 500_000, out var t2);
            bool skillLearnOk = nmPlan.Count == 3 && nmPlan[0].SkillId == 7 && nmPlan[1].SkillId == 19 && nmPlan[2].SkillId == 2
                && gotT1 && t1.SkillId == 7 && t1.NextLevel == 2 && t1.RequiredTn == 120_000
                && gotT2 && t2.SkillId == 2 && t2.NextLevel == 2 && t2.RequiredTn == 10_000
                && UpSmSkillLearn.MatchSkillBookItemPure("Sách đấm Demon lv7", 2, 7)
                && !UpSmSkillLearn.MatchSkillBookItemPure("Sách đấm Demon lv6", 2, 7)
                && UpSmSkillLearn.MatchSkillBookItemPure("Sách Trị thương lv2", 7, 2)
                && UpSmSkillLearn.IsSafeLearnConfirmChatPure("Con có muốn học kỹ năng Chiêu Antomic\nCần 20.000 tiềm năng và thời gian học là 5 phút ")
                && !UpSmSkillLearn.IsSafeLearnConfirmChatPure("Con có muốn học Cấp tốc tốn 10 ngọc?")
                && UpSmSkillLearn.ParseVietnameseDurationMsPure("Ta sẽ dạy con kỹ năng Chiêu Antomic cấp 2 trong vòng 5 phút ", false) == 312_000L
                && UpSmSkillLearn.ParseVietnameseDurationMsPure("Con đang học kỹ năng Chiêu Antomic cấp 2 Thời gian còn lại 1 phút ", true) == 125_000L
                && UpSmSkillLearn.PickNearestMasterNpcPure(4, 1) == (5, 13)
                && UpSmSkillLearn.PickNearestMasterNpcPure(12, 1) == (13, 14)
                && UpSmSkillLearn.PickNearestMasterNpcPure(18, 2) == (20, 15);

            var healCands = new List<UpSmSkill3.HealCandidate>
            {
                new UpSmSkill3.HealCandidate(201, "Boss", -1, 8, 5, 100, 300, 10, 1000, false),
                new UpSmSkill3.HealCandidate(202, "$Pet", 77, 8, 0, 100, 300, 10, 1000, false),
                new UpSmSkill3.HealCandidate(203, "EnemyFlag", 77, 2, 0, 100, 300, 0, 1000, true),
                new UpSmSkill3.HealCandidate(209, "StrangerBlackFlag", 99, 8, 0, 105, 300, 0, 1000, true),
                new UpSmSkill3.HealCandidate(204, "AllyLowSolo", 77, 8, 0, 110, 300, 350, 1000, false),
                new UpSmSkill3.HealCandidate(205, "AllyClusterA", 77, 8, 0, 300, 300, 400, 1000, false),
                new UpSmSkill3.HealCandidate(206, "AllyClusterB", 77, 8, 0, 320, 300, 420, 1000, false),
                new UpSmSkill3.HealCandidate(207, "AllyClusterC", 77, 8, 0, 340, 300, 430, 1000, false),
            };
            var emptyBackoff = new Dictionary<int, long>();
            int lv1Pick = UpSmSkill3.PickNamekHealTargetPure(100, 77, 8, 100, 300, 900, 1000, 900, 1000, 1, 100, true, true, true, 30, 55, healCands, emptyBackoff, 5000L);
            int lv2Pick = UpSmSkill3.PickNamekHealTargetPure(100, 77, 8, 100, 300, 900, 1000, 900, 1000, 2, 105, true, true, true, 30, 55, healCands, emptyBackoff, 5000L);
            healCands.Add(new UpSmSkill3.HealCandidate(208, "AllyDead", 77, 8, 0, 420, 300, 0, 1000, true));
            int revivePick = UpSmSkill3.PickNamekHealTargetPure(100, 77, 8, 100, 300, 900, 1000, 900, 1000, 2, 105, true, true, true, 30, 55, healCands, emptyBackoff, 5000L);
            bool nmTeamHealOk = lv1Pick == 204 && lv2Pick == 205 && revivePick == 208
                && !UpSmSkill3.IsFriendlyHealCandidatePure(100, 77, 8, true, new UpSmSkill3.HealCandidate(209, "Stranger", 99, 8, 0, 105, 300, 0, 1000, true))
                && !UpSmSkill3.IsFriendlyHealCandidatePure(100, 0, 8, true, new UpSmSkill3.HealCandidate(209, "Stranger", 0, 8, 0, 105, 300, 0, 1000, true));

            // 13. Ket hop khong xung dot (Pre-clan khu vang ne tool pha <-> Post-clan gom bai theo Bang) + Hanh trang Doc/Ngang (khong #) + sach skill + OK dialog
            var zPreClan = UpSmCombatHelper.ResolveEffectiveZoneConfigPure(true, true, false, true, 37, 13, 37, 13, 12, "empty", -1);
            var zPreClanOn37 = UpSmCombatHelper.ResolveEffectiveZoneConfigPure(true, true, false, false, -1, -1, 37, 13, 37, "empty", -1);
            var zPostWrongMap = UpSmCombatHelper.ResolveEffectiveZoneConfigPure(true, true, true, true, 37, 13, 37, 13, 18, "empty", -1);
            var zPostClanMap = UpSmCombatHelper.ResolveEffectiveZoneConfigPure(true, true, true, true, 37, 13, 37, 13, 37, "empty", -1);
            var zSoloWrongMap = UpSmCombatHelper.ResolveEffectiveZoneConfigPure(false, true, false, false, -1, -1, 37, 13, 12, "empty", -1);
            var zSoloRightMap = UpSmCombatHelper.ResolveEffectiveZoneConfigPure(false, true, false, false, -1, -1, 37, 13, 37, "empty", -1);
            bool zeroConflictZoneOk = zPreClan == ("empty", -1, false)
                && zPreClanOn37 == ("empty", -1, false)
                && zPostWrongMap == ("empty", -1, false)
                && zPostClanMap == ("fixed", 13, true)
                && zSoloWrongMap == ("empty", -1, false)
                && zSoloRightMap == ("fixed", 13, false);

            int cellW = BagViewMod.GetGridCellW(172);
            int invMaxScr = BagViewMod.ComputeInventoryHorizontalMaxScroll(bodyLen: 6, bagLen: 20, itemHeight: 24, hScroll: 144);
            bool bagViewOk = cellW == 33 && invMaxScr > 0
                && BagViewMod.GetPageTabWidth(172, 2) == 63
                && BagViewMod.HitTestToggleButton(160, 88, 2, 80, 172, false)
                && !BagViewMod.HitTestToggleButton(50, 88, 2, 80, 172, false)
                && BagViewMod.HitTestInventoryHorizontal(40, 80 + 21 + 10, 2, 80, 172, 0, 6, 20, 24) == 1
                && BagViewMod.HitTestInventoryHorizontal(40, 80 + 21 + 6 * 24 + 4 + 5, 2, 80, 172, 0, 6, 20, 24) == 8
                && BagViewMod.HitTestBoxHorizontal(2 + 2 + 4 * cellW + 5, 80 + 24 + 3 * 28 + 5, 2, 80, 172, 0, 20) == 20
                && BagViewMod.StepHorizontalSelection(6, 6, 20, 0, 1) == 7
                && BagViewMod.StepHorizontalSelection(7, 6, 20, 0, 1) == 12
                && BagViewMod.StepHorizontalSelection(12, 6, 20, 0, -1) == 7
                && BagViewMod.StepHorizontalSelection(7, 6, 20, 0, -1) == 6
                && BagViewMod.FormatItemTitle(225, "Mảnh đá vụn") == "[225] Mảnh đá vụn"
                && !BagViewMod.FormatItemTitle(225, "Mảnh đá vụn").Contains('#')
                && !BagViewMod.FormatDetailIdLine(225).Contains('#')
                && !UpSmPotentialAndGear.ShouldAutoUseBagSkillBookPure(false, false, "Sách đấm Galick lv3")
                && !UpSmPotentialAndGear.ShouldAutoUseBagSkillBookPure(true, false, "Sách đấm Galick lv3", 2, 1)
                && UpSmPotentialAndGear.ShouldAutoUseBagSkillBookPure(true, false, "Sách đấm Galick lv3", 2, 2)
                && !UpSmPotentialAndGear.ShouldAutoUseBagSkillBookPure(true, false, "Sách đấm Galick lv2", 2, 2)
                && !UpSmPotentialAndGear.ShouldAutoUseBagSkillBookPure(true, false, "Sách Antomic lv1", 2, 0)
                && UpSmPotentialAndGear.ShouldAutoUseBagSkillBookPure(false, true, "Sách Antomic lv1", 2, 0)
                && UpSmQuestCatalog.GetHintMapForMob("akkuman", 2) == 19
                && UpSmQuestCatalog.GetHintMapForMob("drum", 1) == 10
                && UpSmQuestCatalog.GetHintMapForMob("tambourine", 0) == 6
                && UpSmQuestCatalog.GetHintMapForMob("heo xayda mẹ", 2) == 37
                && UpSmCombatHelper.IsSafeTownOrNpcMap(5) && UpSmCombatHelper.IsSafeTownOrNpcMap(13) && UpSmCombatHelper.IsSafeTownOrNpcMap(44)
                && !UpSmCombatHelper.IsSafeTownOrNpcMap(37)
                && !UpSmCombatAndZone.ShouldRunZoneWatchdog(14, 13, 22, false)
                && !UpSmCombatAndZone.ShouldRunZoneWatchdog(14, 5, 21, false)
                && UpSmCombatAndZone.ShouldRunZoneWatchdog(1, 14, 23, false)
                && UpSmCombatAndZone.ShouldRunZoneWatchdog(14, 37, 23, false)
                && UpSmCombatHelper.ShouldAutoDismissInGameOkDialogPure(false, false, true, false, "Vui lòng đợi 10 giây để đổi khu vực")
                && !UpSmCombatHelper.ShouldAutoDismissInGameOkDialogPure(true, true, false, false, "Bạn có chắc muốn dùng Sách?");

            // 14. Auto Shop Gear theo moc SM (ban rac + mua do vang 0 ton ngoc trong khoang [min..max])
            var sgProf = UpSmProfile.ParseFromJson("{\"auto_shop_gear_enabled\":true,\"auto_shop_gear_milestones\":[100000,500000,1500000],\"auto_shop_gear_min_power\":100000,\"auto_shop_gear_max_power\":2000000,\"auto_shop_gear_slot_order\":[1,2,0]}");
            var sgItems = new List<UpSmShopGear.ShopGearCandidate>
            {
                new UpSmShopGear.ShopGearCandidate(10, "Áo Ngọc", 0, 2, 200_000, 50_000, 5, 9999), // buyGold > 0 -> CAM MUA!
                new UpSmShopGear.ShopGearCandidate(11, "Găng Sơ Sinh", 2, 2, 50_000, 5_000, 0, 200), // < minPower 100K -> BO QUA!
                new UpSmShopGear.ShopGearCandidate(12, "Găng Xayda 150K", 2, 2, 150_000, 30_000, 0, 500),
                new UpSmShopGear.ShopGearCandidate(13, "Găng Xayda 500K", 2, 2, 500_000, 120_000, 0, 900),
                new UpSmShopGear.ShopGearCandidate(14, "Găng Xayda 5M", 2, 2, 5_000_000, 50_000, 0, 5000), // > charPower & > maxPower -> BO QUA!
                new UpSmShopGear.ShopGearCandidate(15, "Quần Xayda 200K", 1, 2, 200_000, 40_000, 0, 600),
            };
            var sgOwnedScores = new[] { 100, 100, 150, 100, 100 };
            var sgOwnedHas = new[] { true, true, true, true, true };
            bool shopGearOk = sgProf.AutoShopGearEnabled && sgProf.AutoShopGearMilestones.Count == 3
                && sgProf.AutoShopGearSlotOrder.Count == 3 && sgProf.AutoShopGearSlotOrder[0] == 1
                && UpSmShopGear.PickPendingMilestonePure(true, sgProf.AutoShopGearMilestones, 600_000, 0) == 500_000L
                && UpSmShopGear.PickPendingMilestonePure(true, sgProf.AutoShopGearMilestones, 600_000, 500_000) == 0L
                && UpSmShopGear.PickBestAffordableShopGearPure(sgItems, 2, 600_000, 150_000, 100_000, 2_000_000, false, sgOwnedScores, sgOwnedHas, null) == 3 // mac dinh uu tien Gang (500K)!
                && UpSmShopGear.PickBestAffordableShopGearPure(sgItems, 2, 600_000, 150_000, 100_000, 2_000_000, false, sgOwnedScores, sgOwnedHas, null, sgProf.AutoShopGearSlotOrder) == 5 // thu tu [1,2,0] -> mua Quan truoc!
                && UpSmShopGear.PickBestAffordableShopGearPure(sgItems, 2, 600_000, 50_000, 100_000, 2_000_000, false, sgOwnedScores, sgOwnedHas, null) == 2  // 50k -> mua Gang 150K!
                && UpSmShopGear.PickBestAffordableShopGearPure(sgItems, 2, 600_000, 10_000, 100_000, 2_000_000, false, sgOwnedScores, sgOwnedHas, null) == -1; // thieu vang -> nhin!
            var t7Bounds = UpSmShopGear.ResolveEffectiveGearPowerBoundsPure(3_200_000, 3_200_000);
            var revBounds = UpSmShopGear.ResolveEffectiveGearPowerBoundsPure(5_000_000, 1_000_000);
            var t7Items = new List<UpSmShopGear.ShopGearCandidate>
            {
                new UpSmShopGear.ShopGearCandidate(176, "Găng Bậc 6", 2, 2, 800_000, 60_000, 0, 800),
                new UpSmShopGear.ShopGearCandidate(182, "Giày lông XD", 3, 2, 1_400_000, 150_000, 0, 1500),
                new UpSmShopGear.ShopGearCandidate(174, "Quần lông XD", 1, 2, 1_800_000, 180_000, 0, 1900),
                new UpSmShopGear.ShopGearCandidate(177, "Găng vàng", 2, 2, 3_200_000, 120_000, 0, 3300),
            };
            var t7Order = new[] { 2, 1, 0, 3, 4 };
            var boughtSlots = new HashSet<int>();
            shopGearOk = shopGearOk
                && t7Bounds.effMin == 1_280_000L && t7Bounds.effMax == 3_200_000L
                && revBounds.effMin == 1_000_000L && revBounds.effMax == 5_000_000L
                && UpSmShopGear.PickBestAffordableShopGearPure(t7Items, 2, 3_300_000, 350_000, 3_200_000, 3_200_000, false, sgOwnedScores, sgOwnedHas, null, t7Order, boughtSlots) == 3
                && (boughtSlots.Add(2) && UpSmShopGear.PickBestAffordableShopGearPure(t7Items, 2, 3_300_000, 230_000, 3_200_000, 3_200_000, false, sgOwnedScores, sgOwnedHas, null, t7Order, boughtSlots) == 2)
                && (boughtSlots.Add(1) && UpSmShopGear.PickBestAffordableShopGearPure(t7Items, 2, 3_300_000, 230_000, 3_200_000, 3_200_000, false, sgOwnedScores, sgOwnedHas, null, t7Order, boughtSlots) == 1);

            // 15. Audit regression: Map 44 template poisoning + live SkillLearn confirm + GetGearScore + TDLT MinGemKeep
            TileMap.tmw = 52; TileMap.tmh = 24; TileMap.maps = new int[52 * 24];
            TileMap.maps[17 * 52 + 51] = 7;
            bool map44FixOk = !Controller.ShouldAcceptMapTemplateReply(14, 44, hasMoreQueuedForWaiting: true)
                && Controller.ShouldAcceptMapTemplateReply(44, 44, hasMoreQueuedForWaiting: false)
                && TileMap.IsMapTemplateTooSmall(52, 24, 1440, 432)
                && !TileMap.IsMapTemplateTooSmall(60, 24, 1440, 432)
                && TileMap.ExpandGridToFit(1440, 432)
                && TileMap.tmw == 60 && TileMap.tmh == 24 && TileMap.pxw == 1440 && TileMap.maps[17 * 60 + 59] == 7
                && UpSmSkillLearn.IsSafeLearnConfirmChatPure("Con có muốn học kỹ năng Chiêu đấm Galick | Cần 66.000 tiềm năng và thời gian học là 30 phút ")
                && UpSmSkillLearn.IsSafeLearnConfirmChatPure("Con có muốn học kỹ năng Tái tạo năng lượng | Cần 120.000 tiềm năng và thời gian học là 30 phút ")
                && UpSmSkillLearn.IsSafeLearnConfirmChatPure("Con có muốn học kỹ năng Khiên năng lượng | Cần 10.000.000 tiềm năng và thời gian học là 1 ngày ")
                && !UpSmSkillLearn.IsSafeLearnConfirmChatPure("Con có muốn mua nhanh với 5 lượng không?")
                && UpSmSkillLearn.BuildSkillLabel(8, 2) == "TTNL Lv2"
                && UpSmSkillLearn.ParseVietnameseDurationMsPure("Ta sẽ dạy con kỹ năng Chiêu đấm Galick cấp 4 trong vòng 30 phút ", false) == 1_812_000L;
            Item MakeTestGear(int tplId, sbyte type, sbyte gender, int strReq, params (int oid, int param)[] opts)
            {
                var arr = new ItemOption[opts.Length];
                for (int i = 0; i < opts.Length; i++)
                    arr[i] = new ItemOption { optionTemplate = new ItemOptionTemplate { id = opts[i].oid, name = "" }, param = opts[i].param };
                return new Item { template = new ItemTemplate((short)tplId, type, gender, "Test", "", 0, strReq, 0, 0, false), itemOption = arr };
            }
            Item pants500 = MakeTestGear(6, 1, 2, 1000, (6, 500));
            Item pants2k = MakeTestGear(27, 1, 2, 1000, (22, 2)); // HP+2K (Panel.cs:6501 *1000)
            Item boots500 = MakeTestGear(21, 3, 2, 1000, (7, 500));
            Item boots2k = MakeTestGear(31, 3, 2, 1000, (23, 2)); // KI+2K (*1000)
            Item radaCrit = MakeTestGear(12, 4, 3, 1000, (14, 3)); // Chi mang+3%
            Item bilGear = MakeTestGear(555, 0, 2, 0, (21, 15)); // 15 ti SM
            var trashChar = new Char { cgender = 2, cPower = 500_000, arrItemBody = new Item[] { null, pants500, null, null, null }, arrItemBag = new Item[] { pants2k, MakeTestGear(1, 1, 2, 100, (6, 50)) } };
            bool auditFixOk = UpSmPotentialAndGear.GetGearScore(pants2k) > UpSmPotentialAndGear.GetGearScore(pants500)
                && UpSmPotentialAndGear.GetGearScore(boots2k) > UpSmPotentialAndGear.GetGearScore(boots500)
                && UpSmPotentialAndGear.GetGearScore(radaCrit) >= 1200
                && UpSmPotentialAndGear.GetEffectiveStrRequire(bilGear) == 15_000_000_000L
                && UpSmCombatHelper.FindTrashBagIndex(trashChar, sgProf) == 1 // bo qua pants2k (manh hon dang mac), chi ban mon yeu slot 1!
                && UpSmBuffAndFlag.PickAffordableShopTdltPure(521, false, false, 1, true, 9, true, 22, spendableGems: 2) == 0 // khong vuot MinGemKeep!
                && UpSmBuffAndFlag.PickAffordableShopTdltPure(1523, true, true, 1, true, 9, true, 22, spendableGems: 10) == 1523
                && UpSmCombatHelper.ShouldRestartTravelStuckPure(false, false, 80, 95, 95)
                && !UpSmCombatHelper.ShouldRestartTravelStuckPure(false, true, 80, 95, 95)
                && Mod.Core.MapRouter.ComputePortalTarget(1236, 360, 1260, 416, false, false, 1272, 432, 2).x == 1248
                && Mod.Core.MapRouter.ComputePortalTarget(1236, 360, 1260, 416, false, false, 1272, 432, 3).x == 1256;

            var chProf = UpSmProfile.ParseFromJson("{\"challenge_quest_mode\":\"custom_helper\",\"challenge_helper_accounts\":[\"bia1|123\",\"User999\"]}");
            var chEng = new UpSmChallenge();
            chEng.HandleServerCommand("challenge_assign", "{\"role\":\"target\",\"map_id\":14,\"zone_id\":-1,\"no_home_bean\":true}");
            bool chTargetSet = chEng.IsTargetRole && chEng.NoHomeBeanActive;
            chEng.HandleServerCommand("challenge_clear", "{}");
            bool challengeOk = chProf.ChallengeQuestMode == "custom_helper" && chProf.ChallengeHelperAccounts.Count == 2
                && UpSmChallenge.IsChallengeQuestStepPure(16, 0, "thachdauthang10nguoi")
                && !UpSmChallenge.IsChallengeQuestStepPure(16, 1, "baocaovoi")
                && !UpSmChallenge.IsChallengeQuestStepPure(10, 0, "thachdauthanmeokarin")
                && UpSmChallenge.CleanCharName("[rrk] $hero02") == "hero02"
                && UpSmChallenge.PickEmptyVillageZonePure(new[] { 0, 1, 5, 12 }, new[] { 0, 2, 0, 0 }, new[] { 15, 15, 15, 15 }) == 12
                && chTargetSet && !chEng.IsActive && !chEng.NoHomeBeanActive
                && UpSmPlugin.IsGuestProtectWallNotice("Hãy vào menu chọn đăng ký để bảo vệ tài khoản")
                && !UpSmPlugin.IsGuestProtectWallNotice("Bạn vừa nhận được 1000 vàng")
                && UpSmDailyDb.PickAlternateDailyZonePure(1, new[] { 1, 2, 3 }, new[] { 2, 0, 1 }, new[] { 15, 15, 15 }, z => z == 2) == 3
                && UpSmDailyDb.PickAlternateDailyZonePure(1, null, null, null, z => z == 2) == 3
                && Mod.Core.GameOps.IsTdltBlinkPausedPure(2, 10_000, 15_000)
                && !Mod.Core.GameOps.IsTdltBlinkPausedPure(2, 10_000, 20_000)
                && Mod.Core.GameOps.IsTdltBlinkPausedPure(6, 10_000, 40_000)
                && !Mod.Core.GameOps.IsTdltBlinkPausedPure(6, 10_000, 60_000);

            var zSurv = new UpSmSurvival();
            bool zoneDeathLockOk = !zSurv.RecordZoneDeathAndCheckBlacklist(30, 0, 23, 10_000L)
                && !zSurv.IsZoneBlacklisted(30, 0, 15_000L)
                && zSurv.RecordZoneDeathAndCheckBlacklist(30, 0, 23, 45_000L)
                && zSurv.IsZoneBlacklisted(30, 0, 50_000L)
                && !zSurv.RecordZoneDeathAndCheckBlacklist(23, 0, 23, 60_000L)
                && UpSmCombatHelper.ShouldSkipSuperMob(1, 420L)
                && !UpSmCombatHelper.ShouldSkipSuperMob(0, 420L)
                && !UpSmCombatHelper.ShouldSkipSuperMob(1, 20_000L)
                && UpSmCombatHelper.EffectiveLowHpThresholdPct(30, 420L) == 60
                && UpSmCombatHelper.EffectiveLowHpThresholdPct(30, 5_000L) == 30
                && UpSmCombatHelper.PickFallbackUnblacklistedZone(2, z => z == 3 || z == 4) == 5
                && UpSmShopGear.ShouldTriggerSurvivalGearRescuePure(true, 15, 420L, 30_000L, 1, 50_000L, 0L)
                && !UpSmShopGear.ShouldTriggerSurvivalGearRescuePure(true, 15, 420L, 30_000L, 0, 50_000L, 0L)
                && !UpSmShopGear.ShouldTriggerSurvivalGearRescuePure(true, 15, 2_500L, 30_000L, 1, 50_000L, 0L)
                && !UpSmShopGear.ShouldTriggerSurvivalGearRescuePure(true, 13, 420L, 30_000L, 1, 50_000L, 0L)
                && !UpSmShopGear.ShouldTriggerSurvivalGearRescuePure(true, 15, 420L, 4_999L, 1, 50_000L, 0L)
                && UpSmCombatHelper.PickSafeTtnlSpotPure(500, 1200, new[] { 520, 650, 800 }) == 84
                && UpSmCombatHelper.PickSafeTtnlSpotPure(84, 1200, new[] { 520, 650, 800 }) == -1;

            var expCz = new UpSmCombatAndZone();
            var expMe = new Char { cPower = 2_600_000L, cTiemNang = 1_000L };
            expCz.TrackExpProgress(expMe, 10_000L);
            expMe.cTiemNang = 2_500L; // passive TDLT TN must NOT reset NoExp watchdog
            expCz.TrackExpProgress(expMe, 70_000L);
            bool pass14Ok = expCz.GetLastExpSec(70_000L) == 60;
            expMe.cPower = 2_600_500L;
            expCz.TrackExpProgress(expMe, 72_000L);
            pass14Ok &= expCz.GetLastExpSec(72_000L) == 0;
            // Pass 15b: SurvivalGuard under Bùa Bất tử (effBeanHp=5): skips at 20% HP, heals at <=5% (1 HP) or low KI/stamina!
            pass14Ok &= SurvivalGuard.DecideAction(false, 20, 80, true, 5, 20, true, true) == SurvivalAction.None
                && SurvivalGuard.DecideAction(false, 0, 80, true, 5, 20, true, true) == SurvivalAction.EatBean
                && SurvivalGuard.DecideAction(false, 50, 15, true, 5, 20, true, true) == SurvivalAction.EatBean;
            // Pass 16: NV#16 challenge zone settle (1800ms), dummy stand_x settle before ready, and ghost-zone recovery!
            pass14Ok &= UpSmChallenge.ShouldWaitChallengeZoneSettle(10_900L, 10_000L)
                && !UpSmChallenge.ShouldWaitChallengeZoneSettle(11_800L, 10_000L)
                && !UpSmChallenge.IsDummySettledAtStandX(588, 420, 10_000L, 12_000L)
                && !UpSmChallenge.IsDummySettledAtStandX(420, 420, 10_000L, 10_300L)
                && UpSmChallenge.IsDummySettledAtStandX(420, 420, 10_000L, 10_500L)
                && UpSmChallenge.ClassifyChallengeGhostRecovery(10_000L, false, 20_000L) == 0
                && UpSmChallenge.ClassifyChallengeGhostRecovery(10_000L, false, 28_000L) == 1
                && UpSmChallenge.ClassifyChallengeGhostRecovery(10_000L, true, 28_000L) == 0
                && UpSmChallenge.ClassifyChallengeGhostRecovery(10_000L, true, 38_000L) == 2;
            // Pass 18: Clan Co-op Quest Sync (GroupEnabled=true, Map=32/36, HoldQuest=false) must NOT hijack NV#13 into FARM!
            var gdCoop = new UpSmGroupAndDrop();
            gdCoop.ApplyGroupFarmSync(true, 32, 11, false, 343, 3, holdQuest: false, zonePinned: false);
            pass14Ok &= !gdCoop.ShouldHoldQuestForGroup(gdProf, 13, 500_000L, hasClan: true);
            gdCoop.ApplyGroupFarmSync(true, 36, 11, false, 343, 3, holdQuest: false, zonePinned: false);
            pass14Ok &= !gdCoop.ShouldHoldQuestForGroup(gdProf, 13, 600_000L, hasClan: true);
            gdCoop.ApplyGroupFarmSync(true, 37, 11, false, 343, 3, holdQuest: true, zonePinned: false);
            pass14Ok &= gdCoop.ShouldHoldQuestForGroup(gdProf, 14, 2_000_000L, hasClan: true);
            gdCoop.ApplyGroupFarmSync(true, 37, 11, false, 343, 3, holdQuest: false, zonePinned: false);
            pass14Ok &= !gdCoop.ShouldHoldQuestForGroup(gdProf, 14, 2_000_000L, hasClan: true);
            // Pass 20: PostBlinkSettleMs >= 200ms so TeaMobi RESET_POINT RTT lands before pickItem fires!
            pass14Ok &= UpSmLootPick.PostBlinkSettleMs >= 200L && UpSmLootPick.PostMoveSettleMs == 100L;
            // Pass 23: Flying mob (Thằn lằn mẹ y=168 vs floor y=360) + hoverKeep ±4px/2.5s + 30px/200ms air-glide + other-player 7-star owner lock!
            bool pass23Ok = !UpSmCombatHelper.CanTdltStandStillForMob(true, false, 10, true, 0, 0, 192, 52, 40)
                && UpSmCombatHelper.CanTdltStandStillForMob(true, false, 10, true, 0, 0, 12, 52, 40)
                && UpSmCombatHelper.CanTdltStandStillForMob(true, false, 3, false, 0, 180, 0, 52, 40)
                && UpSmCombatHelper.ComputeEffectiveVerticalRange(40, true) == 18
                && UpSmCombatHelper.ComputeEffectiveVerticalRange(40, false) == 40
                && !UpSmCombatHelper.ShouldHoverKeepNudge(true, 612, 168, 612, 168, 10_000L, 12_400L)
                && UpSmCombatHelper.ShouldHoverKeepNudge(true, 612, 168, 612, 168, 10_000L, 12_500L)
                && !UpSmCombatHelper.ShouldHoverKeepNudge(false, 612, 360, 612, 360, 10_000L, 15_000L)
                && !UpSmCombatHelper.IsLootOwnerAccessibleForItem(999, 100, 60_000L, 20, 12) // other player's 7-star NEVER unlocks!
                && !UpSmCombatHelper.IsLootOwnerAccessibleForItem(999, 100, 60_000L, 78, 21) // other player's quest drop NEVER unlocks!
                && !UpSmCombatHelper.IsLootOwnerAccessibleForItem(999, 100, 35_000L, 190, 9) // Pass 26: 35s still owner-locked
                && UpSmCombatHelper.IsLootOwnerAccessibleForItem(999, 100, 46_000L, 190, 9) // other player's gold unlocks >= 45s
                && UpSmCombatHelper.IsLootOwnerAccessibleForItem(100, 100, 0L, 20, 12)
                && UpSmCombatHelper.ComputeLootPickY(344, 360) == (360, true) // slight ground offset snaps cleanly
                && UpSmCombatHelper.ComputeLootPickY(340, 360) == (340, false); // 1-tile step preserved!
            // Pass 23: TryPlanTeleportStep caps mid-air upward climb to AirGlideStepPx (30px)!
            bool airCapOk = Mod.Core.GameOps.TryPlanTeleportStep(
                612, 360, 612, 168, 108, 1200, 500, false, false, 0, 0, null, null, false,
                out int airNx, out int airNy, out bool airArrived)
                && !airArrived && airNx == 612 && (360 - airNy) <= Mod.Core.GameOps.AirGlideStepPx;
            pass23Ok &= airCapOk
                && UpSmDailyDb.ComputeDailyPvpStandX(1200) == 220
                && UpSmDailyDb.ClampDailyPvpAttackX(60, 1200) == 130
                && UpSmDailyDb.ClampDailyPvpAttackX(1180, 1200) == 1070;
            // Pass 25: Flying stand ±20px beside mob (never dx=0), flipSide resync, AutoTuner 220ms cap, and 30px chasm-escape clamp!
            int[] pitTypes = new int[40 * 24];
            for (int y = 18; y < 24; y++) for (int x = 0; x < 40; x++) pitTypes[y * 40 + x] = TileMap.T_SOLIDGROUND;
            bool pitOk = Mod.Core.GameOps.TryPlanTeleportStep(
                    587, 520, 516, 144, 30, 958, 574, false, false, 40, 24, pitTypes, (_, _) => 432, false,
                    out int pnx, out int pny, out _)
                && pnx == 587 && pny < 520 && (520 - pny) <= 30
                && Mod.Core.TilePathfinder.TryComputeNextHop(40, 24, pitTypes, 587, 360, 516, 144, 30, out int bnx, out int bny, out _)
                && System.Math.Abs(bnx - 587) <= 30 && System.Math.Abs(bny - 360) <= 30;
            bool pass25Ok = UpSmCombatHelper.ComputeFlyingStandX(500, 612, 1200) == 592
                && UpSmCombatHelper.ComputeFlyingStandX(700, 612, 1200) == 632
                && UpSmCombatHelper.ComputeFlyingStandX(612, 612, 1200) == 592
                && UpSmCombatHelper.ComputeFlyingStandX(592, 612, 1200, flipSide: true) == 632
                && UpSmAutoTuner.MaxExtraMarginMs == 220L
                && pitOk
                && UpSmShopGear.ShouldSkipEmptyShopTripPure(false, 1_076L, false)
                && !UpSmShopGear.ShouldSkipEmptyShopTripPure(false, 3_000L, false)
                && !UpSmShopGear.ShouldSkipEmptyShopTripPure(false, 0L, true)
                && !UpSmShopGear.ShouldSkipEmptyShopTripPure(true, 1_000L, false);

            // Pass 27: T_CENTER block + inward portal goal + ApproachEscState + seeded zone rotation
            int[] tcTypes = new int[40 * 20];
            for (int x = 0; x < 40; x++) tcTypes[15 * 40 + x] = TileMap.T_TOP;
            for (int y = 4; y < 20; y++) tcTypes[y * 40 + 39] = TileMap.T_SOLIDGROUND;
            tcTypes[14 * 40 + 18] = TileMap.T_CENTER;
            bool tcWallOk = Mod.Core.TilePathfinder.TryComputeNextHop(40, 20, tcTypes, 420, 360, 468, 360, 48, out int tcx, out int tcy, out _)
                && !(tcx == 444 && tcy == 360);
            bool tcGoalOk = Mod.Core.TilePathfinder.TryComputeNextHop(40, 20, tcTypes, 120, 360, 956, 360, 48, out int tgx, out int tgy, out _)
                && tgx > 120 && tgy <= 360 && tgy >= 312;
            var esc = new Mod.Core.ApproachEscState();
            bool escOk = esc.Evaluate(5, 200, 0, 1000) == Mod.Core.ApproachMode.Ground
                && esc.Evaluate(5, 200, 1, 1500) == Mod.Core.ApproachMode.FlyOver
                && esc.Evaluate(5, 180, 2, 2600) == Mod.Core.ApproachMode.Unreachable;
            var eqZones = new List<(int zoneId, int numPlayers, int cap, bool blacklisted)>();
            for (int z = 0; z < 15; z++) eqZones.Add((z, 0, 15, false));
            int zs1 = UpSmCombatHelper.PickSafeBestZoneSeededPure(0, 3, 4, true, eqZones, 101);
            int zs2 = UpSmCombatHelper.PickSafeBestZoneSeededPure(0, 3, 4, true, eqZones, 102);
            bool pass27Ok = tcWallOk && tcGoalOk && escOk && zs1 >= 0 && zs2 >= 0 && zs1 != zs2;

            // Audit regression: custom profile parity + Store/Sell slot blacklist & 5-try unstorable cap
            var custProf = new UpSmProfile { MilestoneMode = "custom", TargetPower = 0, TargetTaskID = 15, DoMainQuest = false };
            var custProfQ = new UpSmProfile { MilestoneMode = "custom", TargetPower = 0, TargetTaskID = 15, DoMainQuest = true };
            var m1m5Prof = new UpSmProfile { MilestoneMode = "moc_3_1m5", TargetPower = 0 };
            var czGuard = new UpSmCombatAndZone();
            czGuard.MarkUnsellableSlot(0, 10, 10_000L);
            bool unsellGuardOk = czGuard.IsUnsellableSlot(0, 10, 20_000L)
                && !czGuard.IsUnsellableSlot(0, 11, 20_000L)
                && !czGuard.IsUnsellableSlot(0, 10, 620_000L);
            bool storeCapOk = true;
            for (int attempt = 1; attempt <= 5; attempt++) storeCapOk &= !czGuard.RecordStoreAttempt(2, 20, 10_000L + attempt * 1000L);
            storeCapOk &= czGuard.RecordStoreAttempt(2, 20, 20_000L) && czGuard.IsUnstorableSlot(2, 20, 25_000L);
            var tplA = new ItemTemplate(10, 0, 0, "Ao", "", 0, 0, 0, 0, false);
            var tplB = new ItemTemplate(11, 0, 0, "Ao2", "", 0, 0, 0, 0, false);
            var bagChar = new Char
            {
                cgender = 0,
                cPower = 1000,
                arrItemBody = new[] { new Item { template = tplA, itemOption = new[] { new ItemOption { optionTemplate = new ItemOptionTemplate { id = 47, name = "" }, param = 999 } } } },
                arrItemBag = new[]
                {
                    new Item { indexUI = 0, template = tplA, itemOption = new[] { new ItemOption { optionTemplate = new ItemOptionTemplate { id = 107, name = "" }, param = 4 } } },
                    new Item { indexUI = 1, template = tplB, itemOption = new[] { new ItemOption { optionTemplate = new ItemOptionTemplate { id = 107, name = "" }, param = 4 } } },
                }
            };
            var ssProf = new UpSmProfile { KeepAllSKH = false, MinKeepStars = 3 };
            int storableFiltered = UpSmCombatHelper.FindStorableLootBagIndex(bagChar, ssProf, (s, t) => s == 0 && t == 10);
            var trashProf = new UpSmProfile { KeepAllSKH = false, MinKeepStars = 99 };
            int trashFiltered = UpSmCombatHelper.FindTrashBagIndex(bagChar, trashProf, (s, t) => czGuard.IsUnsellableSlot(s, t, 20_000L));
            bool auditV264Ok = custProf.GetEffectiveTargetPower() == 0L
                && custProf.GetEffectiveTargetTaskId() == 0
                && custProfQ.GetEffectiveTargetTaskId() == 15
                && m1m5Prof.GetEffectiveTargetPower() == 1_500_000L
                && unsellGuardOk && storeCapOk
                && storableFiltered == 1 && trashFiltered == 1;

            check("Hoi quy v263: TDLT + AIMD + Bua + Bo Mong + Tao Bang + Skill 3 + Hoc Skill Su Phu + Namek Buff Team + MapGate + ZeroConflictZone + BagView + ShopGear + AuditFix + ChallengeNV16 + Pass14 + Pass23 + Pass25 + Pass27 + AuditV264",
                rangeOk && hoverFixOk && clusterOk && respawnAliveOk && tdltExactOk && ecoLiteCleanOk && tunerOk && charmOk && charmStateOk && dailyOk && payPayGateOk && skillPickOk && zoneOk && cdFastOk && skill3Ok && groupDropOk && homePeaOk && clanBeanOk && nv14CombatOk && mapGateOk && skillLearnOk && nmTeamHealOk && zeroConflictZoneOk && bagViewOk && shopGearOk && map44FixOk && auditFixOk && challengeOk && zoneDeathLockOk && pass14Ok && pass23Ok && pass25Ok && pass27Ok && auditV264Ok);
        }
    }
}
