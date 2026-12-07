using System;
using System.Collections.Generic;
using System.IO;
using System.Net;
using System.Net.Sockets;
using System.Text;
using System.Threading;
using Mod.Core;
using ModKit;

namespace Mod.UpSm
{
    /// <summary>
    /// Bộ kiểm chứng Contract + DST cho Mod.UpSm (FNV-1a sig 1-1 với Go QLTK, UpSmProfile JSON,
    /// Potential x100/x10/x1, Dynamic Power Map Ladder, 3 Mốc hoàn thành, Tạo tên sạch &amp; Loopback TCP Bridge).
    /// </summary>
    public static class UpSmSelfTest
    {
        public static void Run(Action<string, bool> check)
        {
            // 1. FNV-1a 64-bit SessionSig & ServerAck (so khớp chữ ký 16 hex chữ thường)
            string sig1 = UpSmBridge.ComputeSessionSig("acc_001");
            string sig2 = UpSmBridge.ComputeSessionSig("  acc_001  ");
            string ack1 = UpSmBridge.ComputeServerAck("acc_001");
            check("UpSmBridge FNV-1a 64-bit sig & ack chuan Go layout_cache.go",
                sig1.Length == 16 && sig1 == sig2 && ack1.Length == 16 && sig1 != ack1);

            // 2. UpSmProfile parse JSON 1-1 voi Go model.FarmProfile
            const string profJson = "{\"id\":\"prof_moc1_karin\",\"milestone_mode\":\"moc_1_karin\",\"target_power\":340000,\"target_task_id\":10,\"do_main_quest\":true,\"dynamic_power_map\":true,\"on_milestone_done\":\"stop_rotate\",\"auto_bean_hp\":35,\"auto_bean_mp\":25,\"potential_mode\":\"default_400_sd\",\"attack_skill_mode\":\"slots\",\"attack_skill_slots\":[1,3],\"pick_item_ids\":[73,74,190],\"headless_mode\":true,\"game_speed\":2.5}";
            UpSmProfile p = UpSmProfile.ParseFromJson(profJson);
            check("UpSmProfile ParseFromJson khop 1-1 Go model.FarmProfile",
                p.Id == "prof_moc1_karin" && p.MilestoneMode == "moc_1_karin"
                && p.GetEffectiveTargetPower() == 340000L && p.GetEffectiveTargetTaskId() == 10
                && p.AutoBeanHP == 35 && p.AutoBeanMP == 25 && p.HeadlessMode
                && p.AttackSkillMode == "slots" && p.AttackSkillSlots.Count == 2 && p.AttackSkillSlots[1] == 3
                && p.PickItemIDs.Count == 3 && System.Math.Abs(p.GameSpeed - 2.5) < 0.01);

            // 3. Potential x100 / x10 / x1 & uu tien chi so
            int sHp = UpSmPotentialAndGear.ChooseNextPotentialStat(200, 200, 15, "default_400_sd", 0, 0, 0);
            int sKi = UpSmPotentialAndGear.ChooseNextPotentialStat(400, 200, 15, "default_400_sd", 0, 0, 0);
            int sSd = UpSmPotentialAndGear.ChooseNextPotentialStat(400, 400, 15, "default_400_sd", 0, 0, 0);
            int b10 = UpSmPotentialAndGear.ComputePotentialBatch(20000, 200, 200, 15, 100, 0, "default_400_sd", 0, 0, 0);
            int bNoOver = UpSmPotentialAndGear.ComputePotentialBatch(500000, 380, 200, 15, 100, 0, "default_400_sd", 0, 0, 0);
            int bSd100 = UpSmPotentialAndGear.ComputePotentialBatch(1000000, 400, 400, 20, 100, 2, "default_400_sd", 0, 0, 0);
            check("UpSmPotentialAndGear cong x100/x10/x1 khong vuot moc cap",
                sHp == 0 && sKi == 1 && sSd == 2 && b10 == 10 && bNoOver == 1 && bSd100 == 100);

            // 4. Dynamic Power Map Ladder (3 hanh tinh + khoa theo taskId + ha bac khi chet)
            int td0 = UpSmSurvival.SelectDynamicPowerMap(0, 500, 0, 0);
            int tdLowTask = UpSmSurvival.SelectDynamicPowerMap(0, 500000, 4, 0); // 500k SM nhung moi NV#4 -> chi toi map 2!
            int tdHigh = UpSmSurvival.SelectDynamicPowerMap(0, 500000, 10, 0);   // 500k SM + NV#10 -> map 29 Nam Kame
            int tdPenalty = UpSmSurvival.SelectDynamicPowerMap(0, 500000, 10, 1); // ha 1 bac -> map 4 Rung xuong
            int nmHigh = UpSmSurvival.SelectDynamicPowerMap(1, 500000, 10, 0);   // Namek -> map 33 Nam Guru
            int xdHigh = UpSmSurvival.SelectDynamicPowerMap(2, 1200000, 16, 0);  // Xayda 1.2M NV#16 -> map 38
            check("UpSmSurvival thang bai quai 3 hanh tinh + khoa taskId + ha bac chet",
                td0 == 0 && tdLowTask == 2 && tdHigh == 29 && tdPenalty == 4 && nmHigh == 33 && xdHigh == 38);

            // 5. Danh gia 3 Moc hoan thanh (Moc 1 Karin, Moc 2 Bang, Moc 3 1.5M)
            var m1 = new UpSmProfile { MilestoneMode = "moc_1_karin", TargetPower = 340000, TargetTaskID = 10 };
            var m2 = new UpSmProfile { MilestoneMode = "moc_2_clan", TargetPower = 0, TargetTaskID = 12, AutoJoinClan = true, TargetClanName = "HTEAM" };
            var m3 = new UpSmProfile { MilestoneMode = "moc_3_1m5", TargetPower = 1500000, TargetTaskID = 0, DoMainQuest = false };
            bool m1Ok = !UpSmPlugin.EvaluateMilestoneReached(m1, 200000, 10, false, "", "")
                && UpSmPlugin.EvaluateMilestoneReached(m1, 340000, 10, false, "", "");
            bool m2Ok = !UpSmPlugin.EvaluateMilestoneReached(m2, 300000, 12, false, "vào 1 bang hội", "")
                && UpSmPlugin.EvaluateMilestoneReached(m2, 300000, 12, true, "vào 1 bang hội", "");
            bool m3Ok = !UpSmPlugin.EvaluateMilestoneReached(m3, 1499999, 5, false, "", "")
                && UpSmPlugin.EvaluateMilestoneReached(m3, 1500000, 5, false, "", "");
            check("UpSmPlugin danh gia chuan 3 Moc (Karin / Vao Bang / 1.5M SM)", m1Ok && m2Ok && m3Ok);

            // 6. Tao ten nhan vat sach (<= 10 ky tu [a-z0-9], bat dau bang chu)
            var rnd = new Random(12345);
            string n1 = UpSmCreateChar.GenerateCleanCharName("HTeam", 1, rnd);
            string n3 = UpSmCreateChar.GenerateCleanCharName("HTeam", 3, rnd);
            bool namesOk = n1.StartsWith("hteam", StringComparison.Ordinal) && n1.Length <= 10
                && !n3.StartsWith("hteam", StringComparison.Ordinal) && n3.Length >= 7 && n3.Length <= 10
                && n3[0] >= 'a' && n3[0] <= 'z';
            check("UpSmCreateChar sinh ten sach <= 10 ky tu + doi prefix lan thu 3", namesOk);

            // 7. Loopback TCP NDJSON integration: UpSmBridge <-> Mock Go Hub (hello + sig + captcha + profile_update + captcha_answer)
            TestLoopbackBridge(check);

            // 8. Hoi quy Red-Team: ModConfig.GetServer giu dung Language cho u1/naga khi mo qua CustomHost+CustomPort
            ModConfig.ResetForTest();
            ModConfig.CustomHost = "dragon.indonaga.com";
            ModConfig.CustomPort = 14445;
            ServerEntry u1 = ModConfig.GetServer();
            ModConfig.CustomPort = 14446;
            ServerEntry naga = ModConfig.GetServer();
            ModConfig.CustomHost = "custom.local";
            ModConfig.CustomPort = 14445;
            ServerEntry cust = ModConfig.GetServer();
            ModConfig.ResetForTest();
            check("Hoi quy ServerLang: CustomHost+Port giu dung Language u1(1)/naga(2)/custom(0)",
                u1.Language == 1 && naga.Language == 2 && cust.Language == 0);

            // 9. Hoi quy Red-Team: SessionGuard khong ban left-world khi mo ClientInput & nhuong RegisterScreen 18+
            var ciScreen = new Assets.src.g.ClientInput();
            bool inWorldOnCi = SessionGuard.IsInWorldScreen(ciScreen, hasLoadedChar: true, isLoadingMap: false, isConnected: true);
            bool notInWorldIfDisc = !SessionGuard.IsInWorldScreen(ciScreen, hasLoadedChar: true, isLoadingMap: false, isConnected: false);
            bool notInWorldIfNull = !SessionGuard.IsInWorldScreen(null, hasLoadedChar: true, isLoadingMap: false, isConnected: true);
            bool yieldRegister = SessionGuard.IsYieldLoginScreenType(typeof(Assets.src.g.RegisterScreen));
            bool yieldCreate = SessionGuard.IsYieldLoginScreenType(typeof(CreateCharScr));
            bool notYieldLogin = !SessionGuard.IsYieldLoginScreenType(typeof(LoginScr)) && !SessionGuard.IsYieldLoginScreen(null);
            check("Hoi quy SessionGuard: giu InGame khi mo ClientInput & nhuong RegisterScreen 18+",
                inWorldOnCi && notInWorldIfDisc && notInWorldIfNull && yieldRegister && yieldCreate && notYieldLogin);

            // 10. Hoi quy Red-Team: AutoSellTrash 2 buoc chuan Panel.cs (mo NPC -> chon Cua hang -> hoi gia 0 -> confirm 3003 -> timeout)
            var sOpenNpc = UpSmCombatAndZone.EvaluateSellStep(false, false, false, 3, -1, 1000, 1000, 0);
            var sPickMenu = UpSmCombatAndZone.EvaluateSellStep(false, true, false, 3, -1, 1500, 1000, 0);
            var sQuote = UpSmCombatAndZone.EvaluateSellStep(true, false, false, 3, -1, 2000, 1000, 0);
            var sConfirmDlg = UpSmCombatAndZone.EvaluateSellStep(true, false, true, 3, 3, 2300, 1000, 2000);
            var sFallback = UpSmCombatAndZone.EvaluateSellStep(true, false, false, 3, 3, 3000, 1000, 2000);
            var sTimeout = UpSmCombatAndZone.EvaluateSellStep(false, false, false, 3, -1, 27000, 1000, 0);
            check("Hoi quy AutoSellTrash: mo NPC -> menu shop -> quote(0) -> confirm(3003)/fallback -> timeout",
                sOpenNpc == SellTrashAction.OpenShopNpc && sPickMenu == SellTrashAction.SelectShopMenu
                && sQuote == SellTrashAction.RequestQuote && sConfirmDlg == SellTrashAction.ConfirmSaleDialog
                && sFallback == SellTrashAction.FallbackConfirm && sTimeout == SellTrashAction.TimeoutAbort);

            // 11. Hoi quy Red-Team: CollectNewSkhDrops ghi baseline (khong bao gia), khong bao trung khi cat bag->box, bao dung khi rot SKH moi
            var known = new Dictionary<string, int>();
            bool init = false;
            var skh1Bag = new UpSmLootDto(0, "Ao vai 3 lo", 0, "Ao", true, "Songoku", 0, "bag", null);
            var skh1Box = new UpSmLootDto(0, "Ao vai 3 lo", 0, "Ao", true, "Songoku", 0, "box", null);
            var skh2Bag = new UpSmLootDto(6, "Quan vai den", 1, "Quan", true, "Kirin", 2, "bag", null);
            var nonSkh = new UpSmLootDto(12, "Rada", 4, "Rada", false, "", 3, "bag", null);
            var dBase = UpSmTelemetry.CollectNewSkhDrops(new List<UpSmLootDto> { skh1Bag, nonSkh }, known, ref init);
            var dMoveBox = UpSmTelemetry.CollectNewSkhDrops(new List<UpSmLootDto> { skh1Box, nonSkh }, known, ref init);
            var dNewDrop = UpSmTelemetry.CollectNewSkhDrops(new List<UpSmLootDto> { skh1Box, skh2Bag, nonSkh }, known, ref init);
            var dDupDrop = UpSmTelemetry.CollectNewSkhDrops(new List<UpSmLootDto> { skh1Box, skh2Bag, skh2Bag, nonSkh }, known, ref init);
            check("Hoi quy skh_drop: baseline im lang, cat bag->box khong bao trung, rot SKH moi bao dung 1 lan",
                init && dBase.Count == 0 && dMoveBox.Count == 0
                && dNewDrop.Count == 1 && dNewDrop[0].SetName == "Kirin"
                && dDupDrop.Count == 1 && dDupDrop[0].TemplateId == 6);

            // 12. Hoi quy Red-Team: ApplyBlackScreenMode tat/bat Blackout <-> Full & ProcessPendingZoneSwitch co hang cho
            EcoRender.Apply(EcoMode.Full);
            UpSmPlugin.ApplyBlackScreenMode(true);
            bool wentBlack = EcoRender.Mode == EcoMode.Blackout;
            UpSmPlugin.ApplyBlackScreenMode(false);
            bool wentFull = EcoRender.Mode == EcoMode.Full;
            var cz = new UpSmCombatAndZone();
            cz.RequestZoneSwitch(-1);
            bool pendingSet = cz.HasPendingZoneSwitch;
            check("Hoi quy Blackout<->Full & pending zone switch", wentBlack && wentFull && pendingSet);

            // 13. Hoi quy Live-Run: phan loai "Nhan vat nay da ton tai (2)" != "Ten nhan vat da ton tai" & format SessionGuard pre-world
            var ccDup2 = UpSmCreateChar.ClassifyCreateCharDialog("Nhân vật này đã tồn tại (2)");
            var ccHasChar = UpSmCreateChar.ClassifyCreateCharDialog("Tài khoản đã có nhân vật");
            var ccDupName = UpSmCreateChar.ClassifyCreateCharDialog("Tên nhân vật đã tồn tại");
            var ccMaint = UpSmCreateChar.ClassifyCreateCharDialog("Máy chủ đang bảo trì");
            var ccFatal = UpSmCreateChar.ClassifyCreateCharDialog("Tài khoản hoặc mật khẩu không chính xác");
            string cdText = UpSmPlugin.FormatPreWorldSessionStatus(SessionPhase.Cooldown, 28, "đang online");
            string boText = UpSmPlugin.FormatPreWorldSessionStatus(SessionPhase.Backoff, 8, "socket-lost");
            check("Hoi quy Live-Run: phan loai CreateChar dialog (2) & dong bo SessionGuard pre-world",
                ccDup2 == CreateCharDialogAction.DataSyncReopen
                && ccHasChar == CreateCharDialogAction.DataSyncReopen
                && ccDupName == CreateCharDialogAction.RetryName
                && ccMaint == CreateCharDialogAction.Maintenance
                && ccFatal == CreateCharDialogAction.FatalAuth
                && cdText.Contains("28s") && cdText.Contains("đang online")
                && boText.Contains("8s"));

            // 14. Hoi quy Live-Run #2: CreateCharWaitMs >= 35s chong tu dam giao dich, tranh tu nhay cam, DevPilot parse cmd
            bool cleanGenOk = true;
            var genRng = new Random(2026);
            for (int k = 0; k < 20; k++)
                if (UpSmCreateChar.ContainsBlockedToken(UpSmCreateChar.GenerateCleanCharName("", k + 1, genRng))) cleanGenOk = false;
            bool cmdOk = DevPilot.TryParseCommandLine("  goto 47  ", out string cv, out string ca) && cv == "goto" && ca == "47"
                && !DevPilot.TryParseCommandLine("# comment", out _, out _);
            check("Hoi quy CreateChar 35s + loc ten sach + DevPilot parser",
                UpSmCreateChar.CreateCharWaitMs >= 35000L && cleanGenOk && cmdOk);

            // 15. Hoi quy Live-Run #3: tat ServerListScreen.isAutoLogin chong double-login + ton trong LoginScr.timeLogin + DevPilot opt-in
            bool prevManaged = ModConfig.ManagedMode;
            string prevUser = ModConfig.Username;
            string prevPass = ModConfig.Password;
            bool prevAuto = ServerListScreen.isAutoLogin;
            short prevTL = LoginScr.timeLogin;
            try
            {
                ModConfig.ManagedMode = true;
                ModConfig.Username = "u_selftest";
                ModConfig.Password = "p_selftest";
                ServerListScreen.isAutoLogin = true;
                var sg = SessionGuard.Instance;
                sg.ResetForTest();
                sg.OnInit(null);
                bool autoDisabled = !ServerListScreen.isAutoLogin;
                LoginScr.timeLogin = 14;
                sg.OnTick(1, 50000L);
                bool honoredCountdown = LoginScr.timeLogin == 0 && sg.Phase == SessionPhase.Cooldown && sg.NextActionAtMs >= 64000L;
                sg.ResetForTest();
                check("Hoi quy Live-Run #3: chong double-login + ton trong LoginScr.timeLogin + DevPilot opt-in",
                    autoDisabled && honoredCountdown && !DevPilot.Instance.IsEnabled);
            }
            finally
            {
                ModConfig.ManagedMode = prevManaged;
                ModConfig.Username = prevUser;
                ModConfig.Password = prevPass;
                ServerListScreen.isAutoLogin = prevAuto;
                LoginScr.timeLogin = prevTL;
            }

            // 16. Hoi quy Live-Run #4: Menu quang cao goi cuoc chon Tu choi + SelectMenuIndex dong showMenu truoc khi goi action
            var promoVec = new MyVector();
            promoVec.addElement(new Command("Xem thông tin gói cước", null, 1, null));
            promoVec.addElement(new Command("Từ chối", null, 2, null));
            int promoPick = UpSmQuestCatalog.ChooseQuestMenuIndex(promoVec);

            var questVec = new MyVector();
            questVec.addElement(new Command("Nhận nhiệm vụ", null, 1, null));
            questVec.addElement(new Command("Xem thông tin gói cước", null, 2, null));
            questVec.addElement(new Command("Từ chối", null, 3, null));
            int questPick = UpSmQuestCatalog.ChooseQuestMenuIndex(questVec);

            bool menuClosedBeforeAct = false;
            bool actionRan = false;
            ActionGate.ResetDefaults();
            var testMenu = new Menu { showMenu = true, menuItems = new MyVector() };
            testMenu.menuItems.addElement(new Command("OK", new MenuActionProbe(() =>
            {
                actionRan = true;
                menuClosedBeforeAct = !testMenu.showMenu;
            }), 1, null));
            bool picked = GameOps.SelectMenuIndexCore(testMenu, 0, c => c?.actionListener?.perform(c.idAction, c.p));
            check("Hoi quy Live-Run #4: tu choi menu goi cuoc & dong showMenu truoc performAction",
                promoPick == 1 && questPick == 0 && picked && actionRan && menuClosedBeforeAct && !testMenu.showMenu);

            // 17. Hoi quy Live-Run #5: NV#0.3 uu tien lay Rada (type=4) tu ruong do
            var boxChar = new Char
            {
                arrItemBox = new[]
                {
                    new Item { template = new ItemTemplate(13, 6, 3, "Đậu thần", "", 0, 0, 0, 0, false) },
                    new Item { template = new ItemTemplate(12, 4, 3, "Rađa cấp 1", "", 0, 0, 0, 0, false) }
                }
            };
            check("Hoi quy Live-Run #5: NV#0.3 tim dung Rada trong ruong do (khong chi tim dau than)",
                UpSmQuestCatalog.FindTutorialBoxItemIndex(boxChar) == 1);

            // 18. Hoi quy Live-Run #6: IsGiftcodeInputOpen khong duoc tra true khi currentDialog == inputDlg == null
            var fakeInput = new InputDlg();
            check("Hoi quy Live-Run #6: IsGiftcodeInputOpen chong null==null & nhan dung InputDlg/ClientInput",
                !UpSmQuestCatalog.IsGiftcodeInputOpen(null, null, null)
                && !UpSmQuestCatalog.IsGiftcodeInputOpen(null, fakeInput, null)
                && UpSmQuestCatalog.IsGiftcodeInputOpen(fakeInput, fakeInput, null)
                && UpSmQuestCatalog.IsGiftcodeInputOpen(null, null, new Assets.src.g.ClientInput()));

            // 19. Hoi quy Live-Run #7: ClientInput Ma tan thu auto-fill & MagicTree uu tien Thu hoach tranh Nang cap
            var treeMenu = new MyVector();
            treeMenu.addElement(new Command("Nâng cấp 10' 5 k vàng", null, 1, null));
            treeMenu.addElement(new Command("Thu hoạch", null, 2, null));
            treeMenu.addElement(new Command("Kết hạt nhanh 1 ngọc", null, 3, null));
            int treePick = UpSmQuestCatalog.ChooseQuestMenuIndex(treeMenu);
            var qInst = new UpSmQuest();
            bool auto1 = qInst.TryResolveClientInputGiftcode("Mã tân thủ (TAN THU NRO)", "Mã tân thủ", 1000L, out string autoCode);
            bool auto2 = qInst.TryResolveClientInputGiftcode("Mã tân thủ (TAN THU NRO)", "Mã tân thủ", 2000L, out _);
            check("Hoi quy Live-Run #7: tu dien Ma tan thu 1 lan duy nhat + MagicTree chon Thu hoach",
                treePick == 1 && UpSmQuestCatalog.IsPromoMenu(promoVec) && !UpSmQuestCatalog.IsPromoMenu(treeMenu)
                && auto1 && autoCode == UpSmQuest.StarterGiftcode && !auto2);

            // 20. Hoi quy Live-Run #8: AlignStepYAboveSolidTop day y=297 ra khoi gach vach nui ve mat san y=288
            check("Hoi quy Live-Run #8: day y trong nen dat (297 -> 288) tranh kep vach nui",
                GameOps.AlignStepYAboveSolidTop(297, true) == 288
                && GameOps.AlignStepYAboveSolidTop(288, true) == 288
                && GameOps.AlignStepYAboveSolidTop(297, false) == 297);

            // 21. Hoi quy Live-Run #9: Ma tan thu TAN THU NRO + tu xac nhan dung Sach ky nang
            check("Hoi quy Live-Run #9: StarterGiftcode TAN THU NRO + nhan dung MsgDlg sach ky nang",
                UpSmQuest.StarterGiftcode == "TAN THU NRO"
                && UpSmPotentialAndGear.IsSkillBookConfirmText("Bạn có chắc muốn dùng Sách đấm Galick lv2 ?")
                && !UpSmPotentialAndGear.IsSkillBookConfirmText("Bạn có chắc muốn xóa nhân vật ?"));

            // 22. Hoi quy Live-Run #10: chon khu resync khi cong bi server tu choi (14->23)
            check("Hoi quy Live-Run #10: PickResyncZone luon doi sang khu khac de go ket cong",
                GameOps.PickResyncZone(14, -1) == 0
                && GameOps.PickResyncZone(0, -1) == 1
                && GameOps.PickResyncZone(14, 3) == 3
                && GameOps.PickResyncZone(3, 3) == 0);

            // 23. Hoi quy Live-Run #11: quai bay (targetY=312, floorY=432) phai bay len targetY thay vi keo xuong dat
            check("Hoi quy Live-Run #11: ComputeApproachY bay len cao danh quai bay (Quy bay/Than lan bay/Phi long)",
                UpSmCombatAndZone.ComputeApproachY(312, 432, 60) == 312
                && UpSmCombatAndZone.ComputeApproachY(408, 408, 60) == 408
                && UpSmCombatAndZone.ComputeApproachY(390, 408, 60) == 408);

            // 24. Hoi quy Live-Run #12: meo thao ao Thap Karin (46) -> mac lai khi Tau 77 xuat hien / >=1.6s o Rung Karin (47)
            check("Hoi quy Live-Run #12: ShouldReequipPayPayArmorNow giu thao ao 46 & mac lai dung luc o 47",
                !UpSmQuest.ShouldReequipPayPayArmorNow(46, true, 5000L)
                && !UpSmQuest.ShouldReequipPayPayArmorNow(47, false, 400L)
                && UpSmQuest.ShouldReequipPayPayArmorNow(47, true, 400L)
                && UpSmQuest.ShouldReequipPayPayArmorNow(47, false, 1800L)
                && UpSmQuest.ShouldReequipPayPayArmorNow(14, false, 100L));

            // 25. Hoi quy Live-Run #13: bao tri truoc 30p/2p -> AdvanceWarning (khong tat tab), <=1p/30s -> Imminent, dang bao tri -> Active
            check("Hoi quy Live-Run #13: phan loai canh bao bao tri (30p/2p=Warn, 1p/30s=Imminent, dang bao tri=Active)",
                SessionGuard.ClassifyMaintenanceNotice("Hệ thống sẽ bảo trì sau 30 phút nữa") == MaintenanceNoticeKind.AdvanceWarning
                && SessionGuard.ClassifyMaintenanceNotice("Hệ thống sẽ bảo trì sau 2 phút nữa") == MaintenanceNoticeKind.AdvanceWarning
                && SessionGuard.ClassifyMaintenanceNotice("Hệ thống sẽ bảo trì sau 1 phút nữa") == MaintenanceNoticeKind.Imminent
                && SessionGuard.ClassifyMaintenanceNotice("Hệ thống sẽ bảo trì sau 30 giây nữa") == MaintenanceNoticeKind.Imminent
                && SessionGuard.ClassifyMaintenanceNotice("Server đang bảo trì định kỳ") == MaintenanceNoticeKind.Active
                && SessionGuard.ClassifyMaintenanceNotice("Hệ thống đang bảo trì, vui lòng quay lại sau 30 phút") == MaintenanceNoticeKind.Active
                && SessionGuard.ClassifyNotice("Hệ thống sẽ bảo trì sau 28 phút nữa") == NoticeKind.None);

            // 26. Hoi quy Live-Run #14: ComputeSafeStepY nhac cao vuot nui (Vuc maima 288 < 384) va giu nguyen o buoc chot/map bay
            check("Hoi quy Live-Run #14: ComputeSafeStepY vuot nui giua map & giu nguyen diem chot cong/map bay",
                GameOps.ComputeSafeStepY(384, 288, isFinalExact: false, isAirMap: false) == 288
                && GameOps.ComputeSafeStepY(384, 432, isFinalExact: false, isAirMap: false) == 384
                && GameOps.ComputeSafeStepY(384, 288, isFinalExact: true, isAirMap: false) == 384
                && GameOps.ComputeSafeStepY(576, 408, isFinalExact: false, isAirMap: true) == 576);

            // 27. Hoi quy Live-Run #15: tach ma (6)/(9) thanh IpLimitReopen + watchdog 0 EXP ResyncMove/SkipMob/SwitchZone
            var wd = new UpSmHitWatchdog();
            wd.SyncLocation(2, 8);
            HitWatchdogAction act6 = HitWatchdogAction.None, act12 = HitWatchdogAction.None, act2nd12 = HitWatchdogAction.None;
            for (int i = 0; i < 13; i++)
            {
                HitWatchdogAction a = wd.RecordAttack(7, 2000, 35020, 1000L + i * 500L);
                if (i == 6) act6 = a;
                if (i == 12) act12 = a;
            }
            bool blAfter12 = wd.IsBlacklisted(7, 8000L) && !wd.IsBlacklisted(7, 30000L);
            for (int i = 0; i < 13; i++)
                act2nd12 = wd.RecordAttack(9, 2000, 35020, 8000L + i * 500L);
            HitWatchdogAction actHitLand = wd.RecordAttack(11, 2000, 35020, 20000L);
            actHitLand = wd.RecordAttack(11, 1950, 35050, 20500L);
            check("Hoi quy Live-Run #15: tach loi tao NV (6)/(9) & watchdog chong dam 0 EXP",
                UpSmCreateChar.ClassifyCreateCharDialog("Nhân vật này đã tồn tại (6)") == CreateCharDialogAction.IpLimitReopen
                && UpSmCreateChar.ClassifyCreateCharDialog("Nhân vật này đã tồn tại (9)") == CreateCharDialogAction.IpLimitReopen
                && UpSmCreateChar.ClassifyCreateCharDialog("Nhân vật này đã tồn tại (2)") == CreateCharDialogAction.DataSyncReopen
                && act6 == HitWatchdogAction.ResyncMove
                && act12 == HitWatchdogAction.SkipMob
                && blAfter12
                && act2nd12 == HitWatchdogAction.SwitchZone
                && actHitLand == HitWatchdogAction.None && wd.WhiffHits == 0);

            // 28. Auto-Reg Guest User (-101) & Clan Pipeline Coordinator contract tests
            ModConfig.ResetForTest();
            ModConfig.ManagedMode = true;
            ModConfig.Username = "User1632500001";
            ModConfig.Password = "";
            bool regularMissingPass = !SessionGuard.SyncCredentialsToRms();
            ModConfig.SetExtra("isGuestUser", "1");
            bool guestEmptyPassOk = SessionGuard.SyncCredentialsToRms();
            ModConfig.Username = "";
            ModConfig.SetExtra("isGuestUser", "0");
            ModConfig.SetExtra("autoRegUser", "1");
            bool autoRegOk = SessionGuard.SyncCredentialsToRms() && SessionGuard.Instance.IsAutomated;
            ModConfig.ResetForTest();

            var cc = new UpSmClanCoordinator();
            cc.Configure("clan_leader", 0, "", "");
            cc.ApplyLeaderConfig(false, new[] { "CloneA" });
            bool allowOk = cc.IsClanLeader && cc.IsCharAllowed("clonea") && !cc.IsCharAllowed("Stranger");
            Clan exactHit = UpSmClanCoordinator.FindExactClanCandidate(
                new[] { new Clan { ID = 1, name = "BangVip2" }, new Clan { ID = 2, name = "BangVip" } },
                "bangvip");
            var ovProf = new UpSmProfile { MilestoneMode = "moc_3_1m5", TargetPower = 1500000, TargetTaskID = 0 };
            bool ovOk = UpSmTelemetry.EvaluateMilestoneWithOverrides(ovProf, 12, 0, 100000, 12, false, "", "")
                && !UpSmTelemetry.EvaluateMilestoneWithOverrides(ovProf, 0, 0, 100000, 12, false, "", "");
            check("Auto-Reg Guest (-101) RMS/SessionGuard + ClanCoordinator exact/leader + TaskOverride",
                regularMissingPass && guestEmptyPassOk && autoRegOk && allowOk && exactHit?.ID == 2 && ovOk);
        }

        private sealed class MenuActionProbe : IActionListener
        {
            private readonly Action fn;
            public MenuActionProbe(Action fn) { this.fn = fn; }
            public void perform(int idAction, object p) => fn?.Invoke();
        }

        private static void TestLoopbackBridge(Action<string, bool> check)
        {
            var ln = new TcpListener(IPAddress.Loopback, 0);
            ln.Start();
            try
            {
                int port = ((IPEndPoint)ln.LocalEndpoint).Port;
                string helloLine = "";
                string capLine = "";
                var receivedCmds = new List<string>();
                var bridge = new UpSmBridge();

                var srv = new Thread(() =>
                {
                    try
                    {
                        using TcpClient c = ln.AcceptTcpClient();
                        c.ReceiveTimeout = 2000;
                        using NetworkStream ns = c.GetStream();
                        using var r = new StreamReader(ns, Encoding.UTF8);
                        using var w = new StreamWriter(ns, new UTF8Encoding(false)) { AutoFlush = true };

                        helloLine = r.ReadLine() ?? "";
                        w.WriteLine("{\"cmd\":\"session_sync\",\"data\":{\"ack\":\"" + UpSmBridge.ComputeServerAck("acc_test_99") + "\"}}");
                        w.WriteLine("{\"cmd\":\"profile_update\",\"data\":{\"milestone_mode\":\"moc_3_1m5\",\"target_power\":1500000}}");
                        w.WriteLine("{\"cmd\":\"captcha_answer\",\"data\":{\"request_id\":\"c1\",\"answer\":\"k7m2p\"}}");
                        capLine = r.ReadLine() ?? "";
                    }
                    catch { }
                }) { IsBackground = true };
                srv.Start();

                bridge.Start(port, "acc_test_99", "user_demo");
                long deadline = Environment.TickCount64 + 2500;
                while (!bridge.IsConnected && Environment.TickCount64 < deadline) Thread.Sleep(20);

                bridge.SendCaptcha(new byte[] { 0x89, 0x50, 0x4E, 0x47, 1, 2, 3, 4 }, "abcde");

                deadline = Environment.TickCount64 + 2000;
                while (receivedCmds.Count < 3 && Environment.TickCount64 < deadline)
                {
                    bridge.PumpInbound(cmd => receivedCmds.Add(cmd.Cmd));
                    Thread.Sleep(25);
                }
                Thread.Sleep(100);
                bridge.Stop();
                srv.Join(1000);

                string expectedSig = UpSmBridge.ComputeSessionSig("acc_test_99");
                bool ok = helloLine.Contains("\"type\":\"hello\"")
                    && helloLine.Contains("\"sig\":\"" + expectedSig + "\"")
                    && capLine.Contains("\"type\":\"captcha\"") && capLine.Contains("\"image_b64\"")
                    && receivedCmds.Contains("session_sync")
                    && receivedCmds.Contains("profile_update")
                    && receivedCmds.Contains("captcha_answer");
                check("UpSmBridge loopback NDJSON 1-1 Go Hub (hello/sig/captcha/cmds)", ok);
            }
            finally { ln.Stop(); }
        }
    }
}
