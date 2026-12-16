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
    public static partial class UpSmSelfTest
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

            // 3b. Hoi quy cong TN chat che (du TN + da tai ME_LOAD_POINT + khoa in-flight ACK) & Captcha retry
            int bUnloaded = UpSmPotentialAndGear.ComputePotentialBatch(500000, 400, 400, 187, 0, 2, "custom", 0, 0, 300);
            int bShort1 = UpSmPotentialAndGear.ComputePotentialBatch(18699, 400, 400, 187, 100, 2, "custom", 0, 0, 300);
            int bExact1 = UpSmPotentialAndGear.ComputePotentialBatch(18700, 400, 400, 187, 100, 2, "custom", 0, 0, 300);
            bool ackWait = UpSmPotentialAndGear.IsPotentialAckPending(2, 187, 18750, 1000, 187, 18750, 2500);
            bool ackDoneStat = !UpSmPotentialAndGear.IsPotentialAckPending(2, 187, 18750, 1000, 188, 18750, 2500);
            bool ackDoneTn = !UpSmPotentialAndGear.IsPotentialAckPending(2, 187, 18750, 1000, 187, 50, 2500);
            bool ackTimeout = !UpSmPotentialAndGear.IsPotentialAckPending(2, 187, 18750, 1000, 187, 18750, 6000);
            check("UpSmPotentialAndGear chi cong khi du TN/expForOneAdd>0 & chan double-send truoc ACK",
                bUnloaded == 0 && bShort1 == 0 && bExact1 == 1 && ackWait && ackDoneStat && ackDoneTn && ackTimeout);

            bool capNoRetryDraining = !UpSmPlugin.ShouldRetryCaptcha(true, 3, true, 0, 9000, 1000, 2000, 0);
            bool capRetryAfterAns = UpSmPlugin.ShouldRetryCaptcha(true, 0, true, 0, 7000, 1000, 2000, 0);
            bool capRetryNoAns = UpSmPlugin.ShouldRetryCaptcha(true, 0, true, 0, 8500, 1000, 0, 0);
            bool capStopFatal = !UpSmPlugin.ShouldRetryCaptcha(true, 0, true, 0, 8500, 1000, 0, 20000);
            check("UpSmPlugin.ShouldRetryCaptcha chong treo captcha & ton trong fatal backoff",
                capNoRetryDraining && capRetryAfterAns && capRetryNoAns && capStopFatal);

            // 4. Dynamic Power Map Ladder (3 hanh tinh + khoa theo taskId + ha bac khi chet)
            int td0 = UpSmSurvival.SelectDynamicPowerMap(0, 500, 0, 0);
            int tdLowTask = UpSmSurvival.SelectDynamicPowerMap(0, 500000, 4, 0); // 500k SM nhung moi NV#4 -> chi toi map 2!
            int xdNv12 = UpSmSurvival.SelectDynamicPowerMap(2, 310000, 12, 0);   // 310k SM + NV#12 -> map 18 (chua mo map 37!)
            int xdNv13 = UpSmSurvival.SelectDynamicPowerMap(2, 500000, 13, 0);   // 500k SM + NV#13 -> van o map 18 (phai xong Heo rung moi qua 37!)
            int tdHigh = UpSmSurvival.SelectDynamicPowerMap(0, 500000, 14, 0);   // 500k SM + NV#14 -> map 29 Nam Kame
            int tdPenalty = UpSmSurvival.SelectDynamicPowerMap(0, 500000, 14, 1); // ha 1 bac -> map 4 Rung xuong
            int nmHigh = UpSmSurvival.SelectDynamicPowerMap(1, 500000, 14, 0);   // Namek -> map 33 Nam Guru
            int xdHigh = UpSmSurvival.SelectDynamicPowerMap(2, 1200000, 16, 0);  // Xayda 1.2M NV#16 -> map 38
            check("UpSmSurvival thang bai quai 3 hanh tinh + khoa taskId + ha bac chet",
                td0 == 0 && tdLowTask == 2 && xdNv12 == 18 && xdNv13 == 18 && tdHigh == 29 && tdPenalty == 4 && nmHigh == 33 && xdHigh == 38);

            // 5. Danh gia 3 Moc hoan thanh (Moc 1 Than Meo, Moc 2 Vao Bang khong tao bang, Moc 3 Map 12K -> 20M SM)
            var m1 = new UpSmProfile { MilestoneMode = "moc_1_karin", TargetPower = 0, TargetTaskID = 10 };
            var m2 = new UpSmProfile { MilestoneMode = "moc_2_clan", TargetPower = 0, TargetTaskID = 12, AutoJoinClan = true, TargetClanName = "HTEAM", ProfileClanMode = "auto_create_daily" };
            var m3 = new UpSmProfile { MilestoneMode = "moc_3_map12k", TargetPower = 0, TargetTaskID = 17, DoMainQuest = true };
            var m3Custom = new UpSmProfile { MilestoneMode = "moc_3_map12k", TargetPower = 15_000_000, TargetTaskID = 17, PostQuestMapID = 19, DoMainQuest = true };
            bool m1Ok = !UpSmPlugin.EvaluateMilestoneReached(m1, 200000, 8, false, "", "")
                && UpSmPlugin.EvaluateMilestoneReached(m1, 200000, 10, false, "", "");
            bool m2Ok = !UpSmPlugin.EvaluateMilestoneReached(m2, 300000, 11, false, "nói chuyện quy lão", "")
                && UpSmPlugin.EvaluateMilestoneReached(m2, 300000, 12, false, "vào 1 bang hội", "");
            var gd3 = new UpSmGroupAndDrop();
            bool m3Ok = m3.GetEffectivePostQuestMapId() == 10 && m3Custom.GetEffectivePostQuestMapId() == 19
                && !UpSmPlugin.EvaluateMilestoneReached(m3, 3_000_000, 17, true, "tiêu diệt tambourine", "")
                && !UpSmPlugin.EvaluateMilestoneReached(m3, 20_000_000, 16, true, "thách đấu thắng 10 người", "")
                && UpSmPlugin.EvaluateMilestoneReached(m3, 20_000_000, 17, true, "tiêu diệt tambourine", "")
                && UpSmPlugin.EvaluateMilestoneReached(m3Custom, 15_000_000, 17, true, "tiêu diệt tambourine", "")
                && !gd3.ShouldHoldQuestForGroup(m3, 14, 1_100_000, true, 1, 500, 500, 50)
                && gd3.ShouldHoldQuestForGroup(m3, 15, 2_100_000, true, 1, 6_000, 800, 250)
                && !gd3.ShouldHoldQuestForGroup(m3, 15, 2_100_000, true, 1, 10_000, 1_000, 300);
            check("UpSmPlugin danh gia chuan 3 Moc (Than Meo / Vao Bang khong tao bang / Map 12K -> 20M SM)", m1Ok && m2Ok && m3Ok);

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

            // 24. Hoi quy Live-Run #12 + v255: meo thao ao Thap Karin (46) -> mac lai khi Tau 77 xuat hien / >=6.5s o Rung Karin (47) (tranh spam cutscene)
            check("Hoi quy Live-Run #12: ShouldReequipPayPayArmorNow giu thao ao 46 & mac lai dung luc o 47",
                !UpSmQuest.ShouldReequipPayPayArmorNow(46, true, 5000L)
                && !UpSmQuest.ShouldReequipPayPayArmorNow(47, false, 1800L)
                && UpSmQuest.ShouldReequipPayPayArmorNow(47, true, 400L)
                && UpSmQuest.ShouldReequipPayPayArmorNow(47, false, 6800L)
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
                && UpSmCreateChar.ClassifyCreateCharDialog("This character already exists (6)") == CreateCharDialogAction.IpLimitReopen
                && UpSmCreateChar.ClassifyCreateCharDialog("This character already exists (9)") == CreateCharDialogAction.IpLimitReopen
                && UpSmCreateChar.ClassifyCreateCharDialog("This character already exists (2)") == CreateCharDialogAction.DataSyncReopen
                && UpSmCreateChar.ClassifyCreateCharDialog("Karakter ini sudah ada (6)") == CreateCharDialogAction.IpLimitReopen
                && UpSmCreateChar.ClassifyCreateCharDialog("Karakter ini sudah ada (9)") == CreateCharDialogAction.IpLimitReopen
                && UpSmCreateChar.ClassifyCreateCharDialog("Karakter ini sudah ada (2)") == CreateCharDialogAction.DataSyncReopen
                && act6 == HitWatchdogAction.ResyncMove
                && act12 == HitWatchdogAction.SkipMob
                && blAfter12
                && act2nd12 == HitWatchdogAction.SwitchZone
                && actHitLand == HitWatchdogAction.None && wd.WhiffHits == 0);

            // 27b. Hoi quy In-World Dialog Guard: cam brick acc song khi gap dialog "khong ton tai" / "khong dung" / "incorrect" trong game
            var sgInGame = SessionGuard.Instance;
            sgInGame.ResetForTest();
            sgInGame.SetPhaseForTest(SessionPhase.InGame);
            sgInGame.HandleNotice("Bang hội không tồn tại", 1000L);
            sgInGame.HandleNotice("Mã quà tặng không đúng hoặc không chính xác", 2000L);
            sgInGame.HandleNotice("Giftcode is incorrect", 3000L);
            bool inGameDialogSafe = sgInGame.Phase == SessionPhase.InGame;
            sgInGame.HandleNotice("Server đang bảo trì định kỳ", 4000L);
            bool inGameMaintStillWorks = sgInGame.Phase == SessionPhase.Maintenance;
            sgInGame.ResetForTest();
            check("Hoi quy In-World Dialog Guard: khong FatalAuth khi dang InGame, van bat Maintenance",
                inGameDialogSafe && inGameMaintStillWorks);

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

            // 29. Hoi quy v252: ClanCoordinator OnReconnect/ApplyPipelineSync/false-full guard + Nappa milestones + TilePathfinder
            var cc2 = new UpSmClanCoordinator();
            cc2.Configure("clone", 55, "BangVip", "wait_accept");
            cc2.OnServerFeedback("Bạn đã đủ tiềm năng để cộng");
            cc2.ApplyPipelineSync(0, "", "");
            bool pipeDisabled = !cc2.IsClonePipelineActive && cc2.IsClonePipelineDone(null);
            cc2.Configure("clan_leader", 0, "", "");
            cc2.OnReconnect();
            var mClanOv = new UpSmProfile { MilestoneMode = "moc_2_clan", AutoJoinClan = true, TargetClanName = "BangVip", ProfileClanMode = "auto_create_daily" };
            bool clanOvGuard = !UpSmTelemetry.EvaluateMilestoneWithOverrides(mClanOv, 12, 0, 200000, 11, false, "nói chuyện quy lão", "")
                && UpSmTelemetry.EvaluateMilestoneWithOverrides(mClanOv, 12, 0, 200000, 12, false, "vào 1 bang hội", "");
            bool nappaOk = UpSmTelemetry.IsMilestoneTaskReached(21, 22, "Tiêu diệt Kuku", "")
                && UpSmTelemetry.IsMilestoneTaskReached(16, 17, "Tiêu diệt Akkuman", "")
                && !UpSmTelemetry.IsMilestoneTaskReached(15, 22, "Bulon", "");
            var cliffTypes = new int[20 * 20];
            for (int y = 14; y < 20; y++) for (int x = 0; x <= 10; x++) cliffTypes[y * 20 + x] = TileMap.T_SOLIDGROUND | TileMap.T_TOP;
            bool bfsOk = TilePathfinder.TryComputeNextHop(20, 20, cliffTypes, 228, 336, 276, 432, 96, out int bnx, out int bny, out bool bDone)
                && !bDone && bny == 336 && bnx > 228;
            check("Hoi quy v252: Clan sync/reconnect + Nappa milestones + TilePathfinder BFS",
                pipeDisabled && clanOvGuard && nappaOk && bfsOk);

            // 30. Hoi quy v253+v259: Cooldown server 320ms/cd+15ms + Global Attack Gap + Safe Punch 55% + Active-Focus FPS + Eco Grid
            bool cdFormulaOk = GameOps.ComputeEffectiveSkillCooldownMs(300, 1, 0) == 320L
                && GameOps.ComputeEffectiveSkillCooldownMs(400, 1, 0) == 415L
                && GameOps.ComputeEffectiveSkillCooldownMs(1000, 1, 1) == 1015L
                && GameOps.ComputeEffectiveSkillCooldownMs(2000, 1, 7) == 2500L
                && GameOps.ComputeEffectiveSkillCooldownMs(5000, 2, 19) == 5500L;
            GameOps.ResetAttackCadenceForTest();
            bool globalGapOk = GameOps.CanFireGlobalAttack(1000L);
            GameOps.MarkGlobalAttackSent(1000L);
            globalGapOk = globalGapOk && !GameOps.CanFireGlobalAttack(1280L) && GameOps.CanFireGlobalAttack(1320L);
            GameOps.ResetAttackCadenceForTest();
            long estDmg = UpSmCombatAndZone.EstimateConservativeHitDamage(500, 100);
            bool lockFinishOk = estDmg == 275L
                && UpSmCombatAndZone.GetMobPriorityTier(1, 500) == 0
                && UpSmCombatAndZone.GetMobPriorityTier(120, 500) == 1
                && UpSmCombatAndZone.GetMobPriorityTier(500, 500) == 2;
            bool fpsSmartOk = GameRuntime.ComputeEffectiveRenderFps(12, true, false, true) == 30
                && GameRuntime.ComputeEffectiveRenderFps(12, false, false, true) == 12
                && GameRuntime.ComputeEffectiveRenderFps(30, false, false, true) == 12
                && GameRuntime.ComputeEffectiveRenderFps(15, true, true, true) == 8
                && GameRuntime.ComputeLogicTickMs(true, true, false, true, 2.0, false, false, 55) == 40
                && GameRuntime.ComputeLogicTickMs(true, true, true, true, 2.0, false, false, 55) == 16;
            ModConfig.ResetForTest();
            EcoRender.Apply(EcoMode.Grid);
            bool ecoGridOk = EcoRender.DrawMobs && EcoRender.DrawNpcs && !EcoRender.DrawParallaxBackground && !EcoRender.DrawOtherCharacters;
            ModConfig.ResetForTest();
            check("Hoi quy v253: Cooldown 415ms + Safe Punch 55% + Active-Focus 30/12FPS + Eco Grid",
                cdFormulaOk && globalGapOk && lockFinishOk && fpsSmartOk && ecoGridOk);

            // 31. Hoi quy v254: Euclidean hop clamp + SkipSpaceship + Auto TDLT + Auto Flag + Eco RAM diet
            var (ehx, ehy, eArr) = GameOps.ComputeClampedHop(100, 100, 300, 300, 96, 1200, 600);
            double eDist = System.Math.Sqrt((ehx - 100) * (ehx - 100) + (ehy - 100) * (ehy - 100));
            bool hopEuclidOk = !eArr && eDist <= 97.5 && ehx > 100 && ehy > 100;
            var (tId1, tCost1) = UpSmBuffAndFlag.ResolveAffordableTDLTItem(1523, 5, 0);
            var (tId2, tCost2) = UpSmBuffAndFlag.ResolveAffordableTDLTItem(1523, 12, 2);
            var (tId3, _) = UpSmBuffAndFlag.ResolveAffordableTDLTItem(521, 2, 2);
            bool tdltBudgetOk = tId1 == 521 && tCost1 == 1 && tId2 == 1523 && tCost2 == 9 && tId3 == 0;
            bool flagGateOk = UpSmBuffAndFlag.ShouldRequestFlagChange(0, 8, 7, false, false, false, 10000L, 0L)
                && !UpSmBuffAndFlag.ShouldRequestFlagChange(8, 8, 7, false, false, false, 10000L, 0L)
                && !UpSmBuffAndFlag.ShouldRequestFlagChange(0, 8, 7, true, false, false, 10000L, 0L)
                && !UpSmBuffAndFlag.ShouldRequestFlagChange(0, 8, 7, false, false, false, 12000L, 10000L)
                && UpSmBuffAndFlag.ShouldRequestFlagChange(8, 0, 7, true, false, false, 20000L, 10000L);
            EcoRender.Apply(EcoMode.Lite);
            bool ecoLiteDietOk = EcoRender.UseWireframeTiles && !EcoRender.DrawParallaxBackground && !EcoRender.DrawBgItems && !EcoRender.DrawWorldChat && !EcoRender.DrawSkillEffects && !EcoRender.DrawOtherCharacters && EcoRender.DrawMobs;
            ModConfig.ResetForTest();
            UpSmProfile flagProf = UpSmProfile.ParseFromJson("{\"auto_flag_type\":8}");
            check("Hoi quy v254: Hop Euclidean + SkipSpaceship + TDLT/Flag + Eco Lite wireframe sach",
                hopEuclidOk && Teleport.SkipSpaceship && tdltBudgetOk && flagGateOk && ecoLiteDietOk && flagProf.AutoFlagType == 8);

            // 32. Hoi quy v255: Map-load transition grace + Auth stall abort + Village shop TDLT + checkLuong + Flag 5-death breaker + Wireframe Grid
            var trScr = new TransportScr();
            bool mapGraceOk = SessionGuard.IsTransitioningWorldMap(trScr, true, false, true)
                && !SessionGuard.IsTransitioningWorldMap(trScr, true, false, false)
                && !SessionGuard.ShouldAbortStalledAuth(SessionPhase.Authenticating, 1000L, 12000L)
                && SessionGuard.ShouldAbortStalledAuth(SessionPhase.Authenticating, 1000L, 16500L);
            var vTd = UpSmBuffAndFlag.ResolveTDLTShopTargetPure(0, 3, 9, 2, 1);
            var vNm = UpSmBuffAndFlag.ResolveTDLTShopTargetPure(1, 11, 11, 2, 1);
            var vXd = UpSmBuffAndFlag.ResolveTDLTShopTargetPure(2, 18, 12, 2, 5);
            var vSanta = UpSmBuffAndFlag.ResolveTDLTShopTargetPure(0, 27, 12, 4, 1);
            bool shopRouteOk = vTd == (0, 7, false) && vNm == (7, 8, false) && vXd == (14, 9, false) && vSanta == (5, 39, true);
            var gemChar = new Char { luong = 0, luongKhoa = 20 };
            bool gemSumOk = UpSmBuffAndFlag.GetAvailableGems(gemChar) == 20;
            var dRing = new Queue<long>();
            bool breakerOk = !UpSmBuffAndFlag.RecordFlagDeathAndCheckTrip(dRing, 10000L)
                && !UpSmBuffAndFlag.RecordFlagDeathAndCheckTrip(dRing, 20000L)
                && !UpSmBuffAndFlag.RecordFlagDeathAndCheckTrip(dRing, 30000L)
                && !UpSmBuffAndFlag.RecordFlagDeathAndCheckTrip(dRing, 40000L)
                && UpSmBuffAndFlag.RecordFlagDeathAndCheckTrip(dRing, 50000L);
            EcoRender.Apply(EcoMode.Grid);
            bool wireOk = EcoRender.UseWireframeTiles && EcoRender.DrawMobs && !EcoRender.DrawBgItems && !EcoRender.DrawParallaxBackground && !EcoRender.DrawWorldChat;
            TileMap.lastTileID = 5;
            TileMap.lastBgID = 3;
            EcoRender.Apply(EcoMode.Full);
            wireOk = wireOk && !EcoRender.UseWireframeTiles && EcoRender.DrawBgItems && EcoRender.DrawParallaxBackground && EcoRender.DrawWorldChat
                && TileMap.lastTileID == -1 && TileMap.lastBgID == -1;
            ModConfig.ResetForTest();
            check("Hoi quy v255: Map-load grace + Auth timeout + Village TDLT + Ruby + Flag breaker + Wireframe Grid",
                mapGraceOk && shopRouteOk && gemSumOk && breakerOk && wireOk);

            // 33. Hoi quy v256: NeedsResetToLoginScreen chong treo GameScr/TransportScr + IsInWorldScreen doi isConnected + MoveFileSafe
            var dummyWorld = new DummyScreenProbe();
            bool resetScrOk = SessionGuard.NeedsResetToLoginScreen(trScr)
                && SessionGuard.NeedsResetToLoginScreen(dummyWorld)
                && !SessionGuard.NeedsResetToLoginScreen(new SplashScr())
                && !SessionGuard.NeedsResetToLoginScreen(null);
            bool discNotInWorld = !SessionGuard.IsInWorldScreen(ciScreen, true, false, false)
                && SessionGuard.IsInWorldScreen(ciScreen, true, false, true);
            string tmpDir = Path.Combine(Path.GetTempPath(), "nro250_selftest_mv_" + Environment.ProcessId);
            bool moveSafeOk = false;
            try
            {
                Directory.CreateDirectory(tmpDir);
                string s1 = Path.Combine(tmpDir, "a.tmp");
                string d1 = Path.Combine(tmpDir, "a.bin");
                File.WriteAllBytes(s1, new byte[] { 1, 2, 3, 4 });
                moveSafeOk = Rms.MoveFileSafe(s1, d1) && File.Exists(d1) && !File.Exists(s1);
            }
            catch { moveSafeOk = false; }
            finally { try { if (Directory.Exists(tmpDir)) Directory.Delete(tmpDir, true); } catch { } }
            bool dlGateOk = SessionGuard.NeedsInitialDataDownload(loadScreen: false, bigOk: false, isGetData: false)
                && !SessionGuard.NeedsInitialDataDownload(loadScreen: true, bigOk: false, isGetData: false)
                && !SessionGuard.NeedsInitialDataDownload(loadScreen: false, bigOk: false, isGetData: true);
            check("Hoi quy v256: Reset screen chong treo LOGIN + InWorld isConnected + Rms.MoveFileSafe + Auto Tai Du Lieu",
                resetScrOk && discNotInWorld && moveSafeOk && dlGateOk);

            // 34. Hoi quy v257: Chong duplicate REQUEST_MAPTEMPLATE null-messWait disconnect + MapTemplate RAM cache
            var emptyMsg = new Message((sbyte)-24);
            var payloadMsg = new Message((sbyte)-24, new sbyte[] { 1, 2, 3 });
            bool tplGuardOk = !Controller.ShouldProcessMapTemplate(null)
                && !Controller.ShouldProcessMapTemplate(emptyMsg)
                && Controller.ShouldProcessMapTemplate(payloadMsg)
                && !Controller.ShouldRequestMapTemplate(15, 15, 10000L, 11500L)
                && Controller.ShouldRequestMapTemplate(15, 15, 10000L, 13500L)
                && Controller.ShouldRequestMapTemplate(16, 15, 10000L, 10500L);
            TileMap.ClearMapTemplateCache();
            TileMap.CacheMapTemplate(99, 2, 2, new[] { 1, 2, 3, 4 });
            bool tplCacheOk = TileMap.TryLoadCachedMapTemplate(99)
                && TileMap.tmw == 2 && TileMap.tmh == 2 && TileMap.maps != null && TileMap.maps.Length == 4 && TileMap.maps[3] == 4;
            TileMap.ClearMapTemplateCache();
            tplCacheOk = tplCacheOk && !TileMap.TryLoadCachedMapTemplate(99);
            check("Hoi quy v257: Chong duplicate REQUEST_MAPTEMPLATE null-messWait disconnect + MapTemplate RAM cache",
                tplGuardOk && tplCacheOk);

            // 35. Hoi quy v258: Khoa chat muc tieu toi chet (chong bo quai 1 HP ca o tick T+33ms truoc reply) + TDLT range cap + Gate Village Shop sau NV#7.1
            // Tick T+33ms truoc server reply: mob #1 chua doi HP (120/500) nhung dang locked -> KHONG duoc nhay sang mob #2 gan hon
            int preReplyPick = UpSmCombatAndZone.PickPreferredMobIndex(200, 336, lockedMobId: 1,
                new[] { 1, 2 }, new long[] { 120, 500 }, new long[] { 500, 500 }, new[] { 350, 210 }, new[] { 336, 336 });
            // Tick sau khi server tra cmd=-9 mob #1 con 1 HP -> van giu chat mob #1 de dut diem
            int survive1HpPick = UpSmCombatAndZone.PickPreferredMobIndex(200, 336, lockedMobId: 1,
                new[] { 1, 2 }, new long[] { 1, 500 }, new long[] { 500, 500 }, new[] { 350, 210 }, new[] { 336, 336 });
            // Khi mob #1 da chet (hp=0): uu tien quet mob #3 con 1 HP (du xa hon) truoc mob #2 day mau gan hon, va mob mat mau truoc day mau
            int sweep1HpPick = UpSmCombatAndZone.PickPreferredMobIndex(200, 336, lockedMobId: 1,
                new[] { 1, 2, 3 }, new long[] { 0, 500, 1 }, new long[] { 500, 500, 500 }, new[] { 200, 210, 520 }, new[] { 336, 336, 336 });
            int sweepWoundedPick = UpSmCombatAndZone.PickPreferredMobIndex(200, 336, lockedMobId: -1,
                new[] { 2, 4 }, new long[] { 500, 220 }, new long[] { 500, 500 }, new[] { 210, 480 }, new[] { 336, 336 });
            bool no1HpDropOk = preReplyPick == 0 && survive1HpPick == 0 && sweep1HpPick == 2 && sweepWoundedPick == 1
                && UpSmCombatAndZone.EstimateConservativeHitDamage(200, 100) == 110L;
            bool tdltRangeOk = UpSmCombatAndZone.CanTdltStandStill(true, false, 10, 0, 150, 48, 186, 84)
                && UpSmCombatAndZone.CanTdltStandStill(true, false, 10, 5, 480, 120, 52, 42)
                && !UpSmCombatAndZone.CanTdltStandStill(true, false, 10, 6, 480, 120, 52, 42)
                && !UpSmCombatAndZone.CanTdltStandStill(true, true, 10, 0, 40, 0, 52, 42)
                && !UpSmCombatAndZone.CanTdltStandStill(true, false, 0, 0, 40, 0, 52, 42);
            bool shopUnlockOk = !UpSmBuffAndFlag.IsVillageShopUnlocked(6, 0)
                && !UpSmBuffAndFlag.IsVillageShopUnlocked(7, 1)
                && UpSmBuffAndFlag.IsVillageShopUnlocked(7, 2)
                && UpSmBuffAndFlag.IsVillageShopUnlocked(8, 0);
            bool nv1WatchdogOk = UpSmCombatAndZone.ShouldRunZoneWatchdog(1, 7, 22, false)
                && !UpSmCombatAndZone.ShouldRunZoneWatchdog(0, 7, 22, false)
                && !UpSmCombatAndZone.ShouldRunZoneWatchdog(1, 22, 22, false)
                && !UpSmCombatAndZone.ShouldRunZoneWatchdog(1, 40, 22, true);
            bool karinDropOk = !MapRouter.IsAtDropThreshold(297, 552, 100, 576, 600, true)
                && MapRouter.IsAtDropThreshold(100, 576, 100, 576, 600, true)
                && MapRouter.IsAtDropThreshold(128, 552, 100, 576, 600, true);
            bool tdltTravelBackoffOk = UpSmBuffAndFlag.ShouldBackoffTdltBuy(0, 0, false, true)
                && UpSmBuffAndFlag.ShouldBackoffTdltBuy(0, 0, true, false)
                && UpSmBuffAndFlag.ShouldBackoffTdltBuy(0, 2, false, false)
                && !UpSmBuffAndFlag.ShouldBackoffTdltBuy(0, 1, false, false)
                && !UpSmBuffAndFlag.ShouldBackoffTdltBuy(10, 0, false, true);
            check("Hoi quy v258: Chong bo sot quai 1 HP (NV#8.1) + TDLT range cap + Village Shop sau NV#7.1 + NV#1 watchdog + Karin drop + travelExpired backoff",
                no1HpDropOk && tdltRangeOk && shopUnlockOk && nv1WatchdogOk && karinDropOk && tdltTravelBackoffOk);

            // 36. Hoi quy v258b: Thoat long dat Map 47 thang dung (sau >3 o gach) + TeleportTo/MoveToward/RP-settle + Watchdog ket buoc NV doi thoai
            var deepDirt = new int[40 * 20];
            for (int y = 14; y < 20; y++)
                for (int x = 0; x < 40; x++)
                    deepDirt[y * 40 + x] = y == 14 ? (TileMap.T_TOP | TileMap.T_SOLIDGROUND) : TileMap.T_SOLIDGROUND;
            bool deepClimbOk = TilePathfinder.TryComputeNextHop(40, 20, deepDirt, 139, 478, 520, 336, 48, out int dnx, out int dny, out bool dDone)
                && !dDone && dnx == 139 && dny == 336;
            // Mo phong duong di NPC#17 qua GameOps.TryPlanTeleportStep tu (139,558) > maxH=478 -> leo doc len san 336 -> di sang (520,336)
            int simX = 139, simY = 558;
            bool step1Vert = GameOps.TryPlanTeleportStep(simX, simY, 520, 336, 120, 958, 478, false, false, 40, 20, deepDirt, (_, _) => 336, false, out int s1x, out int s1y, out bool s1Done)
                && !s1Done && s1x == 139 && s1y == 438;
            bool step2Vert = GameOps.TryPlanTeleportStep(s1x, s1y, 520, 336, 120, 958, 478, false, false, 40, 20, deepDirt, (_, _) => 336, false, out int s2x, out int s2y, out bool s2Done)
                && !s2Done && s2x == 139 && s2y == 336;
            int wx = s2x, wy = s2y;
            bool reachedNpc = false, stayedAboveDirt = true;
            for (int step = 0; step < 8 && !reachedNpc; step++)
            {
                GameOps.TryPlanTeleportStep(wx, wy, 520, 336, 120, 958, 478, false, false, 40, 20, deepDirt, (_, _) => 336, false, out wx, out wy, out reachedNpc);
                if (wy > 336) stayedAboveDirt = false;
            }
            bool fallbackVertOk = GameOps.TryPlanTeleportStep(139, 470, 520, 336, 120, 958, 478, false, false, 0, 0, null, (_, _) => 336, false, out int fbx, out int fby, out bool fbDone)
                && !fbDone && fbx == 139 && fby == 350;
            GameOps.ResetMapMoveCounters();
            long rpNow = Environment.TickCount64;
            bool rpFree = GameOps.CanMoveNow(1, rpNow) && !GameOps.CanMoveNow(16, rpNow);
            GameOps.NotifyResetPoint();
            bool rpBlocked = !GameOps.CanMoveNow(1, Environment.TickCount64);
            GameOps.ResetMapMoveCounters();
            bool tolOk = GameOps.IsWithinMoveTolerance(500, 336, 520, 336)
                && !GameOps.IsWithinMoveTolerance(139, 558, 139, 336);
            bool questStallOk = !UpSmQuest.ShouldRestartStalledQuestStep(150000L, 0, 4, false)
                && !UpSmQuest.ShouldRestartStalledQuestStep(30000L, 0, 40, false)
                && !UpSmQuest.ShouldRestartStalledQuestStep(15000L, 25, 25, false)
                && UpSmQuest.ShouldRestartStalledQuestStep(20000L, 20, 20, false)
                && !UpSmQuest.ShouldRestartStalledQuestStep(25000L, 25, 25, true)
                && !UpSmQuest.ShouldRestartStalledQuestStep(85000L, 95, 4, false)
                && UpSmQuest.ShouldRestartStalledQuestStep(90000L, 90, 4, false)
                && !UpSmQuest.ShouldRestartStalledQuestStep(95000L, 95, 4, true)
                && UpSmQuest.ShouldRestartStalledQuestStep(240000L, 90, 0, false);
            check("Hoi quy v258b: Thoat long dat Map 47 thuan doc (BFS+TeleportTo+RP-settle) + Watchdog ket buoc NV doi thoai",
                deepClimbOk && step1Vert && step2Vert && reachedNpc && stayedAboveDirt && fallbackVertOk && rpFree && rpBlocked && tolOk && questStallOk);

            // 37. Hoi quy v259: Combat Core (hover 48px, cluster anchor, TDLT blink, skill picker, crowd zone >=)
            UpSmCombatSelfTest.Run(check);

            // 38. Hoi quy v260: Moc 3 xoa trong HP/KI/SD ve 0 (ke ca mode=custom) tu ap mac dinh 10k/1k/300
            var m3EmptyCustom = UpSmPotentialAndGear.ResolveEffectivePotentialConfig(new UpSmProfile
            { MilestoneMode = "moc_3_map12k", PotentialMode = "custom", TargetHP = 0, TargetKI = 0, TargetSD = 0 });
            var m3Partial = UpSmPotentialAndGear.ResolveEffectivePotentialConfig(new UpSmProfile
            { MilestoneMode = "moc_3_map12k", PotentialMode = "custom", TargetHP = 15000, TargetKI = 0, TargetSD = 0 });
            var m3Default = UpSmPotentialAndGear.ResolveEffectivePotentialConfig(new UpSmProfile
            { MilestoneMode = "moc_3_map12k", PotentialMode = "default_400_sd", TargetHP = 0, TargetKI = 0, TargetSD = 0 });
            var m1EmptyCustom = UpSmPotentialAndGear.ResolveEffectivePotentialConfig(new UpSmProfile
            { MilestoneMode = "moc_1_karin", PotentialMode = "custom", TargetHP = 0, TargetKI = 0, TargetSD = 0 });
            bool m3PotOk = m3EmptyCustom == ("custom", 10_000, 1_000, 300)
                && m3Partial == ("custom", 15_000, 1_000, 300)
                && m3Default == ("custom", 10_000, 1_000, 300)
                && m1EmptyCustom == ("default_400_sd", 0, 0, 0)
                && UpSmPotentialAndGear.ChooseNextPotentialStat(200, 100, 15, m3EmptyCustom.mode, m3EmptyCustom.targetHp, m3EmptyCustom.targetKi, m3EmptyCustom.targetSd) == 0
                && UpSmPotentialAndGear.ChooseNextPotentialStat(400, 100, 15, m3EmptyCustom.mode, m3EmptyCustom.targetHp, m3EmptyCustom.targetKi, m3EmptyCustom.targetSd) == 1
                && UpSmPotentialAndGear.ChooseNextPotentialStat(400, 400, 15, m3EmptyCustom.mode, m3EmptyCustom.targetHp, m3EmptyCustom.targetKi, m3EmptyCustom.targetSd) == 2
                && UpSmPotentialAndGear.ChooseNextPotentialStat(400, 400, 50, m3EmptyCustom.mode, m3EmptyCustom.targetHp, m3EmptyCustom.targetKi, m3EmptyCustom.targetSd) == 0
                && UpSmPotentialAndGear.ChooseNextPotentialStat(1500, 600, 120, m3EmptyCustom.mode, m3EmptyCustom.targetHp, m3EmptyCustom.targetKi, m3EmptyCustom.targetSd) == 0
                && UpSmPotentialAndGear.ChooseNextPotentialStat(10_000, 1_000, 300, m3EmptyCustom.mode, m3EmptyCustom.targetHp, m3EmptyCustom.targetKi, m3EmptyCustom.targetSd) == -1
                && UpSmCombatHelper.ShouldSwitchZoneForQuestKillStall(false, "empty", true, 1, 75_000L)
                && !UpSmCombatHelper.ShouldSwitchZoneForQuestKillStall(false, "empty", true, 0, 120_000L)
                && !UpSmCombatHelper.ShouldSwitchZoneForQuestKillStall(true, "empty", true, 2, 120_000L)
                && !UpSmCombatHelper.ShouldSwitchZoneForQuestKillStall(false, "empty", false, 2, 120_000L);
            check("Hoi quy v260: Moc 3 10k/1k/300 chia bac can bang + KS-Escape 75s + fallback non-Moc3", m3PotOk);

            // 39. Hoi quy v261: MapRouter reset clock sau 15s nghi, NV#16 resync flag, thao ao Karin tu M1
            bool v261Ok = MapRouter.ShouldResetSameMapTravelClock(18, 18, 1000L, 2000L, 17_000L)
                && !MapRouter.ShouldResetSameMapTravelClock(18, 18, 1000L, 2000L, 16_999L)
                && UpSmChallenge.ComputeChallengeFlagResyncValue(8) == 8
                && UpSmChallenge.ComputeChallengeFlagResyncValue(0) == 1
                && !UpSmQuest.ShouldReequipPayPayArmorNow(1, false, 9000L)
                && !UpSmQuest.ShouldReequipPayPayArmorNow(46, false, 9000L)
                && UpSmQuest.ShouldReequipPayPayArmorNow(47, true, 500L);
            check("Hoi quy v261: MapRouter 15s idle reset + NV#16 flag resync + thao ao M1->M47", v261Ok);

            // 40. Hoi quy da ngon ngu (VN / EN Universe 1 / ID Naga) + 15 bo SKH + RMS isolation + Gift capsule an toan
            bool skh15Ok = UpSmI18n.TryGetSkhSetName(233, "", out string s233) && s233 == "Gohan"
                && UpSmI18n.TryGetSkhSetName(237, "", out string s237) && s237 == "Nail Chiến Binh Namếc"
                && UpSmI18n.TryGetSkhSetName(241, "", out string s241) && s241 == "Cadic M"
                && UpSmI18n.TryGetSkhSetName(245, "", out string s245) && s245 == "Thần Vũ Trụ Kaio"
                && UpSmI18n.TryGetSkhSetName(254, "", out string s254) && s254 == "Thần Hủy Diệt Champa"
                && UpSmI18n.TryGetSkhSetName(268, "", out string s268) && s268 == "Thần Hủy Diệt Beerus"
                && !UpSmI18n.TryGetSkhSetName(210, "", out _) && !UpSmI18n.TryGetSkhSetName(215, "", out _);
            bool foreignOk = skh15Ok
                && UpSmI18n.ExtractMobKeyword("Gather 10 chicken drumsticks", 2) == ""
                && UpSmI18n.ExtractMobKeyword("Kill 20 Drum", 17) == "drum"
                && UpSmI18n.ExtractMobKeyword("Habisi 5 Boneka Kayu", 1) == "mộc nhân"
                && UpSmI18n.ExtractMobKeyword("Kill 10 Fat devil", 15) == "quỷ mập"
                && UpSmI18n.ExtractMobKeyword("Habisi 10 Iblis Gendut", 15) == "quỷ mập"
                && UpSmQuestCatalog.ExtractPowerRequirement("Đạt 1 triệu sức mạnh") == 1_000_000L
                && UpSmQuestCatalog.ExtractPowerRequirement("Reach 1.5 million power") == 1_500_000L
                && UpSmQuestCatalog.ExtractPowerRequirement("Capai 1.5 juta kekuatan") == 1_500_000L
                && UpSmI18n.IsSafeGiftCapsule(963, 27, "fashioncapsule")
                && !UpSmI18n.IsSafeGiftCapsule(380, 27, "fantasticcapsule")
                && !UpSmI18n.IsSafeGiftCapsule(1690, 27, "capsule")
                && UpSmI18n.IsAvatarVip(227, "vipavatar")
                && UpSmCharm.DetectCharmIdFromText(ModConfig.Fold("Imortal Charm")) == 217
                && UpSmCharm.DetectCharmIdFromText(ModConfig.Fold("Edurable Charm")) == 218
                && UpSmCharm.DetectCharmIdFromText(ModConfig.Fold("Intellect Charm x4")) == 672
                && UpSmSkill3.ClassifySkill3BookName("Book of Rescure lv1") == UpSmSkill3.SkillTriThuong
                && UpSmSkill3.ClassifySkill3BookName("Buku Energy lv1") == UpSmSkill3.SkillTtnl
                && UpSmSkill3.ClassifySkill3BookName("Solar Flare lv1") == UpSmSkill3.SkillTdhs
                && UpSmSkillLearn.MatchSkillBookItemPure("Book of Whisle lv1", 21, 1, 509)
                && UpSmSkillLearn.ParseVietnameseDurationMsPure("Time remaining 5 minutes", true) == 365_000L
                && UpSmDailyDb.TryResolveMobQuest("Kill 20 Fat devil", out int dm, out int dt, out _) && dm == 38 && dt == 24
                && UpSmDailyDb.TryResolveMobQuest("Habisi 20 Iblis Gendut", out int dm2, out int dt2, out _) && dm2 == 38 && dt2 == 24
                && Rms.ScopeStaticKey("NR_item", 0) == "NR_item"
                && Rms.ScopeStaticKey("NR_item", 1) == "L1_NR_item"
                && Rms.ScopeStaticKey("NR_item", 2) == "L2_NR_item"
                && Rms.ScopeStaticKey("acc", 1) == "acc"
                && SessionGuard.NeedsInitialDataDownload(false, false, false, true)
                && !SessionGuard.NeedsInitialDataDownload(false, false, false, false);
            check("Hoi quy da ngon ngu VN/EN/ID + 15 SKH + RMS isolation + GiftCapsule + HiddenNoDlDeadlock", foreignOk);
            RunV265Checks(check);
        }

        private sealed class DummyScreenProbe : mScreen { }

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
