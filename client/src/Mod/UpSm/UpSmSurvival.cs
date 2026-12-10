using System;
using System.Collections.Generic;
using Mod.Core;
using ModKit;

namespace Mod.UpSm
{
    /// <summary>
    /// Sinh tồn 0 tốn ngọc (Đùi gà nhà 74 + hái đậu + rút đậu rương + tự sát về nhà siêu tốc),
    /// né Boss dã ngoại (khóa khu 5 phút) và Thang bãi quái động theo sức mạnh (Dynamic Power Ladder).
    /// </summary>
    public sealed class UpSmSurvival
    {
        private const string LeaseName = "upsm.survival";

        private bool needHomeRecovery;
        private long emptyKiSinceMs;
        private long homeRecoveryStartedAtMs;
        private long homeRecoveryCooldownUntilMs;
        private long homeEnteredAtMs;
        private long homeChoreStartedAtMs;
        private long homeChoreCooldownUntilMs;
        private long lastPeaHarvestMs;
        private long peaHarvestBackoffUntilMs;
        private int peaHarvestTries;
        private int lastPeaCountSeen = -1;
        private long lastPeaUpgradeMs;
        private long peaUpgradeBackoffUntilMs;
        private int peaUpgradeTries;
        private bool peaUpgradeConfirmPending;
        private long peaUpgradeConfirmSentAtMs;
        private int knownTreeLevel;
        private bool knownTreeUpdating;
        private long lastBoxWithdrawMs;
        private readonly UpSmLootPick homeLoot = new UpSmLootPick();
        private long chickenPickPendingUntilMs;
        private int chickenPickTries;
        private long chickenGiveUpUntilMs;
        private long lastGrapeMs;

        private bool wasDeadLastTick;
        private long lastDeathAtMs;
        private int recentFieldDeaths;
        private int mapTierPenalty;
        private long mapPenaltyResetMs;
        private long bossPowerGate;
        private int bossFailCount;

        private readonly Dictionary<int, long> bossBlacklistedZones = new Dictionary<int, long>();
        private readonly Dictionary<int, int> lockedMapsUntilTask = new Dictionary<int, int>();
        private long lastBossLogMs;
        private long lastBossSwitchMs;
        private int lastZoneDeathKey = -1;
        private long lastZoneDeathAtMs;
        private int zoneDeathStreak;

        public long BossPowerGate => bossPowerGate;
        public int MapTierPenalty => mapTierPenalty;
        public bool IsRecoveringHome => needHomeRecovery;

        public void Reset()
        {
            needHomeRecovery = false;
            emptyKiSinceMs = 0;
            homeRecoveryStartedAtMs = 0;
            homeRecoveryCooldownUntilMs = 0;
            homeEnteredAtMs = 0;
            homeChoreStartedAtMs = 0;
            homeChoreCooldownUntilMs = 0;
            peaHarvestTries = 0;
            peaUpgradeTries = 0;
            peaUpgradeConfirmPending = false;
            peaUpgradeConfirmSentAtMs = 0;
            chickenPickPendingUntilMs = 0;
            chickenPickTries = 0;
            chickenGiveUpUntilMs = 0;
            mapTierPenalty = 0;
            bossPowerGate = 0;
            bossFailCount = 0;
            bossBlacklistedZones.Clear();
            lastZoneDeathKey = -1;
            lastZoneDeathAtMs = 0;
            zoneDeathStreak = 0;
        }

        public void OnServerFeedback(string text, long nowMs)
        {
            if (string.IsNullOrWhiteSpace(text)) return;
            string f = ModConfig.Fold(text);
            if (f.Contains("khongduvang") || f.Contains("thieuvang") || (f.Contains("nangcap") && f.Contains("khongdu")))
                peaUpgradeBackoffUntilMs = nowMs + 180_000L;
            if (f.Contains("hanhtrangday") || f.Contains("dauday") || f.Contains("khongthethuhoach") || (f.Contains("toida") && f.Contains("dau")))
                peaHarvestBackoffUntilMs = nowMs + 60_000L;
        }

        /// <summary>Chọn đúng chỉ số menu Cây Đậu Thần (888392 hoặc menu xác nhận tầng 2) mà TUYỆT ĐỐI không bao giờ bấm dòng tốn ngọc / nâng nhanh.</summary>
        public static int PickMagicTreeMenuOptionPure(IList<string> rawOptions, bool wantHarvest, bool wantUpgrade, bool isConfirmStep = false)
        {
            if (rawOptions == null || rawOptions.Count == 0) return -1;
            if (!isConfirmStep)
            {
                for (int i = 0; i < rawOptions.Count; i++)
                {
                    string f = ModConfig.Fold(rawOptions[i]);
                    if (f.Contains("ngoc") || f.Contains("luong") || f.Contains("nhanh")) continue;
                    if (wantHarvest && f.Contains("thuhoach")) return i;
                }
            }
            if (wantUpgrade)
            {
                for (int i = 0; i < rawOptions.Count; i++)
                {
                    string f = ModConfig.Fold(rawOptions[i]);
                    if (f.Length == 0 || f.Contains("ngoc") || f.Contains("luong") || f.Contains("nhanh")) continue;
                    if (isConfirmStep)
                    {
                        if (f == "khong" || f == "huy" || f == "tuchoi" || f == "dong" || f.StartsWith("khong", StringComparison.Ordinal))
                            continue;
                        if (f.Contains("dongy") || f.Contains("xacnhan") || f.Contains("nangcap") || f == "ok" || f == "co" || f.StartsWith("co ", StringComparison.Ordinal))
                            return i;
                    }
                    else if (f.Contains("nangcap") || f.Contains("dongy"))
                    {
                        return i;
                    }
                }
            }
            return -1;
        }

        /// <summary>Kiểm tra nội dung thoại xác nhận cmd=32 của Cây Đậu Thần: chặn tuyệt đối ngọc/nhanh và thoại NPC lạ.</summary>
        public static bool IsSafeMagicTreeConfirmChatPure(string confirmChat)
        {
            if (string.IsNullOrWhiteSpace(confirmChat)) return true;
            string f = ModConfig.Fold(confirmChat);
            if (f.Length == 0) return true;
            if (f.Contains("ngoc") || f.Contains("luong") || f.Contains("nhanh")) return false;
            return f.Contains("nangcap") || f.Contains("caydau") || f.Contains("dauthan");
        }

        public static bool ShouldEatHomeChickenPure(bool onHomeMap, int taskId, bool hasChicken, long hp, long hpFull, long mp, long mpFull)
            => onHomeMap && taskId >= 1 && hasChicken && (hp < hpFull || mp < mpFull);

        public static bool ShouldUpgradePeaLv2Pure(bool enabled, int treeLevel, bool isUpdating, long gold, long nowMs, long backoffUntilMs, bool reserveGoldForClan = false)
            => enabled && treeLevel == 1 && !isUpdating && gold >= (reserveGoldForClan ? 15000L : 5000L) && nowMs >= backoffUntilMs;

        public void MarkMapLocked(int mapId, int unlockTaskId)
        {
            if (mapId >= 0) lockedMapsUntilTask[mapId] = unlockTaskId;
        }

        public bool IsMapLocked(int mapId, int currentTaskId)
        {
            if (!lockedMapsUntilTask.TryGetValue(mapId, out int unlock)) return false;
            if (currentTaskId < unlock) return true;
            lockedMapsUntilTask.Remove(mapId);
            return false;
        }

        public void MarkBossZone(int mapId, int zoneId, long untilMs)
        {
            if (mapId < 0 || zoneId < 0) return;
            if (bossBlacklistedZones.Count > 128) bossBlacklistedZones.Clear();
            bossBlacklistedZones[mapId * 1000 + zoneId] = untilMs;
        }

        public bool IsZoneBlacklisted(int mapId, int zoneId, long nowMs)
        {
            if (mapId < 0 || zoneId < 0) return false;
            int key = mapId * 1000 + zoneId;
            if (!bossBlacklistedZones.TryGetValue(key, out long until)) return false;
            if (nowMs < until) return true;
            bossBlacklistedZones.Remove(key);
            return false;
        }

        /// <summary>Thang bãi train Sức Mạnh động 3 hành tinh x 9 bậc (từ Mộc nhân tới 20K HP &amp; Nappa 68).</summary>
        public static int SelectDynamicPowerMap(int gender, long power, int taskId, int tierPenalty,
            Func<int, bool> isMapLocked = null)
        {
            int[] ladder = gender == 1
                ? new[] { 7, 8, 9, 11, 12, 33, 34, 10, 68 }
                : (gender == 2 ? new[] { 14, 15, 16, 17, 18, 37, 38, 19, 68 } : new[] { 0, 1, 2, 3, 4, 29, 30, 6, 68 });
            int[] minTask = { 0, 2, 4, 7, 8, 14, 15, 17, 21 };

            int tier = power < 1600L ? 0
                : power < 12000L ? 1
                : power < 45000L ? 2
                : power < 135000L ? 3
                : power < 290000L ? 4
                : power < 950000L ? 5
                : power < 2500000L ? 6
                : power < 7000000L ? 7 : 8;

            tier = System.Math.Max(0, tier - System.Math.Max(0, tierPenalty));
            if (power >= 1600L && tier == 0 && taskId >= 2) tier = 1;

            for (int i = tier; i >= 0; i--)
            {
                if (taskId >= minTask[i] && (isMapLocked == null || !isMapLocked(ladder[i])))
                    return ladder[i];
            }
            return ladder[0];
        }

        public bool TrackDeathAndPenalty(Char me, long nowMs, bool wasFightingQuestBoss, Action<string> logEvent)
        {
            bool deadNow = GameOps.IsDead;
            bool killedByWildBoss = false;
            if (deadNow && !wasDeadLastTick)
            {
                Char wildBoss = FindDangerousWildBoss(me);
                if (wildBoss != null && TileMap.zoneID >= 0)
                {
                    MarkBossZone(TileMap.mapID, TileMap.zoneID, nowMs + 600000L);
                    killedByWildBoss = true;
                    logEvent?.Invoke($"Bị {wildBoss.cName} hạ tại K{TileMap.zoneID} -> khóa khu 10 phút");
                }
                else if (wasFightingQuestBoss || TileMap.mapID == 46 || TileMap.mapID == 47)
                {
                    bossFailCount++;
                    long bump = System.Math.Max((me?.cPower ?? 0) + 45000L, bossFailCount == 1 ? 260000L : 320000L);
                    if (bump > bossPowerGate) bossPowerGate = bump;
                    logEvent?.Invoke($"Chưa đủ lực hạ Boss NV -> tự ra bãi up lên {UpSmProfile.FormatNumber(bossPowerGate)} SM");
                }
                else if (!needHomeRecovery)
                {
                    recentFieldDeaths = (nowMs - lastDeathAtMs <= 90000L) ? recentFieldDeaths + 1 : 1;
                    lastDeathAtMs = nowMs;
                    if (recentFieldDeaths >= 2)
                    {
                        recentFieldDeaths = 0;
                        mapTierPenalty = System.Math.Min(3, mapTierPenalty + 1);
                        mapPenaltyResetMs = nowMs + 300000L;
                    }
                    int homeMap = me != null ? me.cgender + 21 : -1;
                    if (RecordZoneDeathAndCheckBlacklist(TileMap.mapID, TileMap.zoneID, homeMap, nowMs))
                        logEvent?.Invoke($"Bị hạ liên tiếp 2 lần tại M{TileMap.mapID} K{TileMap.zoneID} -> khóa khu 5p");
                }
            }
            wasDeadLastTick = deadNow;

            if (mapTierPenalty > 0 && nowMs >= mapPenaltyResetMs) mapTierPenalty = 0;
            if (bossPowerGate > 0 && me != null && (UpSmQuest.GetCurrentTaskId(me) >= 11 || me.cPower >= bossPowerGate))
                bossPowerGate = 0;
            return killedByWildBoss;
        }

        public void SetBossPowerGate(long targetPower)
        {
            if (targetPower > bossPowerGate) bossPowerGate = targetPower;
        }

        private static bool IsMagicTreeMenuOpen()
        {
            if (GameCanvas.menu == null || !GameCanvas.menu.showMenu || GameCanvas.menu.menuItems == null || GameCanvas.menu.menuItems.size() == 0)
                return false;
            for (int i = 0; i < GameCanvas.menu.menuItems.size(); i++)
            {
                if (GameCanvas.menu.menuItems.elementAt(i) is Command c && c.idAction == 888392)
                    return true;
            }
            return false;
        }

        private static bool CanAcceptHarvestedBean(Char me)
        {
            if (me?.arrItemBag == null || me.arrItemBag.Length == 0 || GameOps.FreeBagSlots() > 0) return true;
            int bagBeans = UpSmClanBean.CountBeansInBag(me);
            return bagBeans > 0 && bagBeans < 10;
        }

        private void ObserveHomeMagicTree(Char me)
        {
            if (me == null || TileMap.mapID != me.cgender + 21) return;
            MagicTree tree = GameScr.instance?.magicTree;
            if (tree != null && tree.id != 0)
            {
                knownTreeLevel = tree.level;
                knownTreeUpdating = tree.isUpdate;
                if (lastPeaCountSeen >= 0 && tree.currPeas < lastPeaCountSeen)
                    peaHarvestTries = 0;
                lastPeaCountSeen = tree.currPeas;
                if (tree.level >= 2 || tree.isUpdate)
                {
                    peaUpgradeTries = 0;
                    peaUpgradeConfirmPending = false;
                    peaUpgradeConfirmSentAtMs = 0;
                }
            }
        }

        private bool TryStepMagicTreeAction(Char me, UpSmProfile prof, bool wantHarvest, bool wantUpgrade, long nowMs, Action<string> logEvent)
        {
            if (me == null || TileMap.mapID != me.cgender + 21) return false;
            MagicTree tree = GameScr.instance?.magicTree;
            if (tree == null || tree.id == 0) return false;

            // 1. Nếu server hiện hộp thoại xác nhận nâng cấp (KHÔNG tốn ngọc / KHÔNG nâng nhanh) -> xác nhận và chờ server cập nhật cây!
            if (wantUpgrade && peaUpgradeConfirmPending && nowMs - lastPeaUpgradeMs <= 6500L
                && GameCanvas.currentDialog == GameCanvas.msgdlg && (GameCanvas.msgdlg?.left != null || GameCanvas.msgdlg?.center != null))
            {
                string dlgText = GameCanvas.msgdlg.info != null ? ModConfig.Fold(string.Join(" ", GameCanvas.msgdlg.info)) : "";
                if (!dlgText.Contains("ngoc") && !dlgText.Contains("luong") && !dlgText.Contains("nhanh"))
                {
                    if (ActionGate.TryPass(ActionChannel.Npc, nowMs))
                    {
                        peaUpgradeConfirmPending = false;
                        peaUpgradeConfirmSentAtMs = nowMs;
                        lastPeaUpgradeMs = nowMs;
                        (GameCanvas.msgdlg.left ?? GameCanvas.msgdlg.center)?.performAction();
                        logEvent?.Invoke("Xác nhận nâng cấp Cây Đậu Thần lên Cấp 2");
                    }
                    return true;
                }
                GameCanvas.endDlg();
                peaUpgradeConfirmPending = false;
                peaUpgradeConfirmSentAtMs = 0;
                peaUpgradeBackoffUntilMs = nowMs + 180_000L;
                return false;
            }

            // 2. Nếu menu Cây Đậu Thần (888392) hoặc menu xác nhận nâng đậu tầng 2 (Đồng ý / OK / Có) đang mở -> chọn đúng dòng!
            bool isTreeMenu = IsMagicTreeMenuOpen();
            bool isUpgradeConfirmMenu = !isTreeMenu && wantUpgrade && peaUpgradeConfirmPending && nowMs - lastPeaUpgradeMs <= 6500L
                && GameCanvas.menu != null && GameCanvas.menu.showMenu && GameCanvas.menu.menuItems != null;
            if (isTreeMenu || isUpgradeConfirmMenu)
            {
                if (isUpgradeConfirmMenu)
                {
                    ChatPopup confirmPop = Char.chatPopup ?? ChatPopup.currChatPopup ?? ChatPopup.serverChatPopUp;
                    string confirmChat = confirmPop?.says != null ? string.Join(" ", confirmPop.says) : "";
                    if (!IsSafeMagicTreeConfirmChatPure(confirmChat))
                    {
                        GameCanvas.menu.doCloseMenu();
                        peaUpgradeConfirmPending = false;
                        peaUpgradeConfirmSentAtMs = 0;
                        peaUpgradeBackoffUntilMs = nowMs + 120_000L;
                        return false;
                    }
                }
                var caps = new List<string>(GameCanvas.menu.menuItems.size());
                for (int i = 0; i < GameCanvas.menu.menuItems.size(); i++)
                    caps.Add(GameOps.GetCommandText(GameCanvas.menu.menuItems.elementAt(i) as Command));
                int pickIdx = PickMagicTreeMenuOptionPure(caps, wantHarvest, wantUpgrade, isConfirmStep: isUpgradeConfirmMenu);
                if (pickIdx >= 0)
                {
                    if (nowMs - lastPeaHarvestMs >= 350L && nowMs - lastPeaUpgradeMs >= 350L && GameOps.SelectMenuIndex(pickIdx))
                    {
                        string chosenFold = ModConfig.Fold(caps[pickIdx]);
                        if (!isUpgradeConfirmMenu && chosenFold.Contains("thuhoach"))
                        {
                            lastPeaHarvestMs = nowMs;
                            peaHarvestTries++;
                            if (peaHarvestTries >= 3) { peaHarvestBackoffUntilMs = nowMs + 60_000L; peaHarvestTries = 0; }
                        }
                        else if (isUpgradeConfirmMenu)
                        {
                            peaUpgradeConfirmPending = false;
                            peaUpgradeConfirmSentAtMs = nowMs;
                            lastPeaUpgradeMs = nowMs;
                            logEvent?.Invoke("Xác nhận nâng cấp Cây Đậu Thần lên Cấp 2");
                        }
                        else
                        {
                            lastPeaUpgradeMs = nowMs;
                            peaUpgradeConfirmPending = true;
                            peaUpgradeTries++;
                            if (peaUpgradeTries >= 4) { peaUpgradeBackoffUntilMs = nowMs + 180_000L; peaUpgradeTries = 0; peaUpgradeConfirmPending = false; }
                            logEvent?.Invoke("Đang nâng Cây Đậu Thần lên Cấp 2");
                        }
                    }
                    return true;
                }
                // Không thấy dòng hợp lệ -> đóng menu sạch tránh treo
                GameCanvas.menu.doCloseMenu();
                peaUpgradeConfirmPending = false;
                if (wantHarvest) peaHarvestBackoffUntilMs = nowMs + 30_000L;
                if (wantUpgrade) peaUpgradeBackoffUntilMs = nowMs + 120_000L;
                return false;
            }

            // 3. Nếu đang chờ xác nhận nâng đậu mà server bật ChatPopup thoại NPC -> bấm tiếp để bật menu/xác nhận
            ChatPopup treePop = ChatPopup.currChatPopup ?? ChatPopup.serverChatPopUp;
            if (wantUpgrade && peaUpgradeConfirmPending && treePop != null)
            {
                if (nowMs - lastPeaUpgradeMs >= 350L && ActionGate.TryPass(ActionChannel.Npc, nowMs))
                {
                    lastPeaUpgradeMs = nowMs;
                    ChatPopup.performDelay = 0;
                    if (treePop.cmdNextLine != null) treePop.cmdNextLine.performAction();
                    else if (treePop.cmdMsg1 != null) treePop.cmdMsg1.performAction();
                    else if (treePop.cmdMsg2 != null) treePop.cmdMsg2.performAction();
                }
                return true;
            }

            if ((GameCanvas.menu != null && GameCanvas.menu.showMenu) || treePop != null) return false;

            // 4. Đã bấm Nâng cấp hoặc đã bấm Xác nhận -> chờ server trả cmd=32 confirm / gói -34 isUpdate=true (KHÔNG bỏ đi hay spam magicTree(1))
            if (wantUpgrade && peaUpgradeConfirmPending && nowMs - lastPeaUpgradeMs < 4500L) return true;
            if (wantUpgrade && peaUpgradeConfirmSentAtMs > 0 && nowMs - peaUpgradeConfirmSentAtMs < 3000L) return true;
            if (peaUpgradeConfirmPending && nowMs - lastPeaUpgradeMs >= 4500L) peaUpgradeConfirmPending = false;

            if (wantHarvest && nowMs - lastPeaHarvestMs >= 1600L && ActionGate.TryPass(ActionChannel.Item, nowMs))
            {
                lastPeaHarvestMs = nowMs;
                Service.gI().magicTree(1);
                return true;
            }
            if (wantUpgrade && nowMs - lastPeaUpgradeMs >= 1800L && ActionGate.TryPass(ActionChannel.Item, nowMs))
            {
                lastPeaUpgradeMs = nowMs;
                Service.gI().magicTree(1);
                return true;
            }
            return wantHarvest || wantUpgrade;
        }

        /// <summary>
        /// Mỗi lần nhân vật đang ở Nhà (sau hồi sinh, mới login hoặc về cất/hồi phục):
        /// 1) Ăn Đùi gà nướng (ID 74) nếu chưa đầy HP/KI
        /// 2) Thu hoạch Cây Đậu Thần (click đúng "Thu hoạch" trên menu 888392)
        /// 3) Nâng cấp Cây Đậu Thần lên Lv2 nếu bật AutoUpgradePeaLv2 &amp; đủ 5k vàng
        /// 4) Rút đậu từ rương nhà nếu hành trang hết đậu.
        /// Giữ tối đa 7.5s/lượt về nhà để tuyệt đối không bao giờ kẹt ở nhà.
        /// </summary>
        public bool HandleHomeChores(Char me, UpSmProfile prof, long nowMs, Action<string, string> setStatus, Action<string> logEvent)
        {
            if (me == null || prof == null) return false;
            int homeMap = me.cgender + 21;
            if (TileMap.mapID != homeMap)
            {
                homeEnteredAtMs = 0;
                homeChoreStartedAtMs = 0;
                homeChoreCooldownUntilMs = 0;
                chickenPickPendingUntilMs = 0;
                chickenPickTries = 0;
                chickenGiveUpUntilMs = 0;
                peaUpgradeConfirmPending = false;
                peaUpgradeConfirmSentAtMs = 0;
                return false;
            }
            if (homeEnteredAtMs == 0) homeEnteredAtMs = nowMs;
            ObserveHomeMagicTree(me);

            int tid = UpSmQuest.GetCurrentTaskId(me);
            if (tid < 1) return false;
            bool upgradeBusy = (peaUpgradeConfirmPending && nowMs - lastPeaUpgradeMs <= 6500L)
                || (peaUpgradeConfirmSentAtMs > 0 && nowMs - peaUpgradeConfirmSentAtMs < 3000L);
            if (nowMs < homeChoreCooldownUntilMs && !IsMagicTreeMenuOpen() && !upgradeBusy) return false;

            MagicTree tree = GameScr.instance?.magicTree;
            ItemMap chicken = FindHomeChickenLeg();
            bool waitChickenFinish = chickenPickPendingUntilMs > 0 && nowMs < chickenPickPendingUntilMs
                && (me.cHP < me.cHPFull || me.cMP < me.cMPFull);
            bool wantChicken = nowMs >= chickenGiveUpUntilMs
                && ShouldEatHomeChickenPure(true, tid, chicken != null, me.cHP, me.cHPFull, me.cMP, me.cMPFull);
            bool waitPeaAnim = tree != null && tree.id != 0 && tree.isPeasEffect;
            bool wantHarvest = prof.AutoHarvestPea && tree != null && tree.id != 0 && tree.currPeas > 0
                && !tree.isUpdate && !tree.isPeasEffect && CanAcceptHarvestedBean(me) && nowMs >= peaHarvestBackoffUntilMs;
            bool reserveForClan = me.clan == null && tid >= 12
                && (prof.ProfileClanMode ?? "").StartsWith("auto_create_", StringComparison.OrdinalIgnoreCase);
            bool wantUpgrade = tree != null && tree.id != 0 && !tree.isPeasEffect
                && ShouldUpgradePeaLv2Pure(prof.AutoUpgradePeaLv2, tree.level, tree.isUpdate, me.xu, nowMs, peaUpgradeBackoffUntilMs, reserveForClan);
            int boxPea = FindPeaIndexInBox(me);
            bool wantBoxWithdraw = !GameOps.HasBeanInBag() && boxPea >= 0 && GameOps.FreeBagSlots() > 0;

            if (!wantChicken && !waitChickenFinish && !waitPeaAnim && !wantHarvest && !wantUpgrade && !wantBoxWithdraw)
            {
                // Chờ tải Đùi gà (vItemMap 74/73) & Cây Đậu (-34): khi vừa hồi sinh (HP<=1 hoặc hết KI) chờ đủ 3.5s tránh lag proxy chạy ra cửa sớm!
                long waitMs = (me.cHP <= 1 || me.cMP <= 1) ? 3500L : 1500L;
                bool stillWaitingHomeLoad = nowMs - homeEnteredAtMs < waitMs
                    && (me.cHP < me.cHPFull || me.cMP < me.cMPFull || tree == null || tree.id == 0 || tree.level <= 0);
                if (stillWaitingHomeLoad)
                {
                    if (MapRouter.Instance.IsBusy) MapRouter.Instance.Cancel();
                    setStatus?.Invoke("BUFF", "Chờ tải Đùi gà & Cây đậu ở nhà...");
                    return true;
                }
                if (IsMagicTreeMenuOpen()) GameCanvas.menu.doCloseMenu();
                homeChoreStartedAtMs = 0;
                if (ControlLease.IsHeldBy(LeaseName, nowMs)) ControlLease.Release(LeaseName);
                return false;
            }

            if (homeChoreStartedAtMs == 0) homeChoreStartedAtMs = nowMs;
            if (nowMs - homeChoreStartedAtMs > 15_000L)
            {
                if (IsMagicTreeMenuOpen()) GameCanvas.menu.doCloseMenu();
                homeChoreStartedAtMs = 0;
                peaUpgradeConfirmPending = false;
                peaUpgradeConfirmSentAtMs = 0;
                chickenPickPendingUntilMs = 0;
                homeChoreCooldownUntilMs = nowMs + 18_000L;
                if (ControlLease.IsHeldBy(LeaseName, nowMs)) ControlLease.Release(LeaseName);
                return false;
            }

            if (MapRouter.Instance.IsBusy) MapRouter.Instance.Cancel();
            if (!ControlLease.TryAcquire(LeaseName, LeaseTier.Survival, 1500, nowMs)) return true;

            // 1. Ăn Đùi gà nhà (74/73) — dùng xEnd/yEnd + ComputeLootPickY chống lệch độ cao bàn ở Nhà Gôhan, giữ chờ đủ 1.8s sau pickItem
            if (wantChicken)
            {
                if (chicken.status == 2)
                {
                    chickenPickPendingUntilMs = System.Math.Max(chickenPickPendingUntilMs, nowMs + 1800L);
                    setStatus?.Invoke("BUFF", "Đang ăn Đùi gà nướng ở nhà...");
                    return true;
                }
                if (me.cy <= 24)
                {
                    GameOps.MoveToward(me.cx, GameOps.FindFloorY(me.cx, 336), 240, snapFloor: true);
                    setStatus?.Invoke("BUFF", "Đáp đất ở nhà ăn Đùi gà...");
                    return true;
                }
                LootStepResult lres = homeLoot.StepPickItem(me, chicken, nowMs, allowTdltBlink: false, hasThuHut: false,
                    hopPx: 120, pickGapMs: 550L, holdMs: 500L, maxTries: 6, blacklistMs: 15_000L);
                if (lres == LootStepResult.Picked)
                {
                    chickenPickPendingUntilMs = nowMs + 1800L;
                    chickenPickTries++;
                    if (chickenPickTries >= 6)
                    {
                        chickenGiveUpUntilMs = nowMs + 15_000L;
                        chickenPickTries = 0;
                    }
                }
                setStatus?.Invoke("BUFF", "Đang ăn Đùi gà nướng ở nhà...");
                return true;
            }
            if (waitChickenFinish)
            {
                setStatus?.Invoke("BUFF", "Chờ Đùi gà nướng hồi máu/KI...");
                return true;
            }
            if (waitPeaAnim)
            {
                setStatus?.Invoke("BUFF", "Đang hoàn tất thu hoạch Đậu thần...");
                return true;
            }

            // 2 & 3. Thu hoạch đậu thần & nâng cấp Cây Đậu Lv2
            if (wantHarvest || wantUpgrade)
            {
                TryStepMagicTreeAction(me, prof, wantHarvest, wantUpgrade, nowMs, logEvent);
                setStatus?.Invoke("BUFF", wantHarvest ? "Đang thu hoạch Đậu thần ở nhà..." : "Đang nâng Cây Đậu Thần lên Cấp 2...");
                return true;
            }

            // 4. Rút đậu từ rương nhà
            if (wantBoxWithdraw && nowMs - lastBoxWithdrawMs >= 1200L && ActionGate.TryPass(ActionChannel.Item, nowMs))
            {
                lastBoxWithdrawMs = nowMs;
                Service.gI().getItem(0, (sbyte)boxPea);
                setStatus?.Invoke("BUFF", "Rút đậu từ rương nhà...");
                return true;
            }
            return true;
        }

        public void TrySilentHarvestHomePea(Char me, UpSmProfile prof, long nowMs)
        {
            ObserveHomeMagicTree(me);
            if (me == null || TileMap.mapID != me.cgender + 21) return;
            if (prof != null && !prof.AutoHarvestPea) return;
            if (UpSmQuest.GetCurrentTaskId(me) < 1 || !CanAcceptHarvestedBean(me) || nowMs < peaHarvestBackoffUntilMs) return;

            MagicTree tree = GameScr.instance?.magicTree;
            if (tree != null && tree.id != 0 && tree.currPeas > 0 && !tree.isUpdate && !tree.isPeasEffect)
                TryStepMagicTreeAction(me, prof, wantHarvest: true, wantUpgrade: false, nowMs, null);
        }

        public void TryEatGrapeIfLowStamina(Char me, UpSmProfile prof, long nowMs)
        {
            if (me == null || prof == null || prof.AutoPurpleGrape <= 0 || me.cMaxStamina <= 0) return;
            if (nowMs - lastGrapeMs < 3000L) return;
            int pct = me.cStamina * 100 / System.Math.Max(1, (int)me.cMaxStamina);
            if (pct > prof.AutoPurpleGrape) return;
            int idx = GameOps.FindBagIndexByTemplate(212);
            if (idx < 0) idx = GameOps.FindBagIndexByTemplate(211);
            if (idx >= 0 && GameOps.UseBagItem(idx)) lastGrapeMs = nowMs;
        }

        /// <summary>
        /// Chỉ chủ động chạy về nhà ăn Đùi gà / thu đậu khi: HẾT SẠCH KI (không ra nổi bất kỳ skill đánh nào),
        /// không còn đậu trong túi, không có TTNL tự hồi KI, và HP > 25% (quái đánh -1/-2 không chết được, đứng đực ra chờ hồi).
        /// </summary>
        public static bool ShouldRecoverEmptyKiAtHomePure(
            int taskId, int mapId, int homeMapId, bool isBossOrTrainingMap,
            bool hasAttackMp, bool hasBeanInBag, bool canSelfRecoverKi, int hpPct,
            long emptyKiElapsedMs, long nowMs, long cooldownUntilMs)
        {
            if (taskId < 2 || mapId == homeMapId || isBossOrTrainingMap) return false;
            if (hasAttackMp || hasBeanInBag || canSelfRecoverKi) return false;
            if (hpPct <= 25) return false;
            if (nowMs < cooldownUntilMs) return false;
            return emptyKiElapsedMs >= 3500L;
        }

        public bool HandleZeroGemHomeRecovery(Char me, UpSmProfile prof, long nowMs, Action<string, string> setStatus)
        {
            if (me == null || prof == null || GameOps.IsDead)
            {
                emptyKiSinceMs = 0;
                if (needHomeRecovery) FinishHomeRecovery(0);
                return false;
            }
            int homeMap = me.cgender + 21;
            int tid = UpSmQuest.GetCurrentTaskId(me);
            bool inBossOrTrain = TileMap.isTrainingMap() || TileMap.mapID == 45 || TileMap.mapID == 46 || TileMap.mapID == 47;
            bool hasBean = GameOps.HasBeanInBag();
            bool hasAtkMp = UpSmCombatHelper.HasAnyOffensiveSkillWithMp(me, prof);
            Skill ttnl = (prof.AutoSkill3 && me.cgender == 2) ? UpSmSkill3.FindLearnedSkill(me, UpSmSkill3.SkillTtnl) : null;
            bool canTtnl = ttnl != null && UpSmCombatHelper.HasEnoughMp(me, ttnl);

            if (!needHomeRecovery)
            {
                bool uiBusy = (GameCanvas.menu != null && GameCanvas.menu.showMenu)
                    || (GameCanvas.panel != null && GameCanvas.panel.isShow && GameCanvas.panel.type == Panel.TYPE_SHOP);
                if (uiBusy || MapRouter.Instance.IsBusy || TileMap.mapID == homeMap || inBossOrTrain || tid < 2 || hasAtkMp || hasBean || canTtnl || GameOps.HpPercent <= 25)
                {
                    emptyKiSinceMs = 0;
                    return false;
                }
                if (emptyKiSinceMs == 0) emptyKiSinceMs = nowMs;
                if (!ShouldRecoverEmptyKiAtHomePure(tid, TileMap.mapID, homeMap, inBossOrTrain, hasAtkMp, hasBean, canTtnl,
                    GameOps.HpPercent, nowMs - emptyKiSinceMs, nowMs, homeRecoveryCooldownUntilMs))
                    return false;
                needHomeRecovery = true;
                homeRecoveryStartedAtMs = nowMs;
            }

            if (TileMap.mapID == homeMap)
            {
                FinishHomeRecovery(nowMs + 60_000L);
                return false; // Nhường ngay cho HandleHomeChores ăn Đùi gà + thu đậu + rút đậu rương
            }
            bool kiRefilled = me.cMPFull > 0 && me.cMP >= System.Math.Max(20L, me.cMPFull * 35L / 100L);
            if (hasBean || kiRefilled || nowMs - homeRecoveryStartedAtMs > 55_000L)
            {
                if (MapRouter.Instance.IsBusy && MapRouter.Instance.TargetMapId == homeMap)
                    MapRouter.Instance.Cancel();
                FinishHomeRecovery(nowMs + 45_000L);
                return false;
            }
            if (!MapRouter.Instance.IsBusy || MapRouter.Instance.TargetMapId != homeMap)
                MapRouter.Instance.GoTo(homeMap);
            setStatus?.Invoke("BUFF", "Hết KI không còn đậu -> về nhà ăn Đùi gà & thu đậu...");
            return true;
        }

        private void FinishHomeRecovery(long cooldownUntilMs = 0)
        {
            needHomeRecovery = false;
            emptyKiSinceMs = 0;
            homeRecoveryStartedAtMs = 0;
            if (cooldownUntilMs > 0) homeRecoveryCooldownUntilMs = cooldownUntilMs;
            ControlLease.Release(LeaseName);
        }

        public bool RecordZoneDeathAndCheckBlacklist(int mapId, int zoneId, int homeMap, long nowMs)
        {
            if (zoneId < 0 || mapId == homeMap || mapId == 45 || mapId == 46 || mapId == 47
                || (mapId >= 39 && mapId <= 41) || UpSmCombatHelper.IsSafeTownOrNpcMap(mapId))
                return false;
            int key = mapId * 1000 + zoneId;
            if (lastZoneDeathKey == key && nowMs - lastZoneDeathAtMs <= 120_000L) zoneDeathStreak++;
            else { lastZoneDeathKey = key; zoneDeathStreak = 1; }
            lastZoneDeathAtMs = nowMs;
            if (zoneDeathStreak >= 2)
            {
                zoneDeathStreak = 0;
                MarkBossZone(mapId, zoneId, nowMs + 300_000L);
                return true;
            }
            return false;
        }

        public bool HandleWildBossDodge(Char me, long nowMs, Action<string, string> setStatus, Action<string> logEvent, Action requestSwitchZone, bool holdPinnedZone = false)
        {
            if (me == null || MapRouter.Instance.IsBusy) return false;
            Char boss = FindDangerousWildBoss(me);
            if (boss == null) return false;

            if (me.charFocus == boss) me.charFocus = null;
            if (me.isCharge) me.stopUseChargeSkill();

            int dist = System.Math.Abs(me.cx - boss.cx);
            if (dist <= 320)
            {
                int mapW = TileMap.pxw > 120 ? TileMap.pxw : 1200;
                int safeX = boss.cx > mapW / 2 ? 96 : mapW - 96;
                GameOps.MoveToward(safeX, GameOps.FindFloorY(safeX, me.cy), 180, snapFloor: true);
            }
            if (UpSmQuest.GetCurrentTaskId(me) >= 2)
            {
                MarkBossZone(TileMap.mapID, TileMap.zoneID, nowMs + 600000L);
                if (nowMs - lastBossLogMs >= 25000L)
                {
                    lastBossLogMs = nowMs;
                    logEvent?.Invoke($"Phát hiện {boss.cName} tại K{TileMap.zoneID} -> đổi khu (khóa 10p)");
                }
                if (nowMs - lastBossSwitchMs >= 6000L)
                {
                    lastBossSwitchMs = nowMs;
                    requestSwitchZone?.Invoke();
                }
                setStatus?.Invoke("ZONE", $"Né {boss.cName} -> đổi khu");
                return true;
            }
            if (dist <= 320) { setStatus?.Invoke("BUFF", $"Tránh {boss.cName}"); return true; }
            return false;
        }

        public static Char FindDangerousWildBoss(Char me)
        {
            if (me == null || GameScr.vCharInMap == null) return null;
            int m = TileMap.mapID;
            if (UpSmCombatHelper.IsSafeTownOrNpcMap(m) || TileMap.isTrainingMap()) return null;

            for (int i = 0; i < GameScr.vCharInMap.size(); i++)
            {
                Char ch = GameScr.vCharInMap.elementAt(i) as Char;
                if (ch == null || ch == me || ch.charID >= 0 || ch.charID == -me.charID) continue;
                if (ch.cHP <= 0 || ch.statusMe == 14 || ch.statusMe == 15 || ch.isInvisiblez) continue;
                string raw = (ch.cName ?? "").Trim();
                if (raw.Length == 0 || UpSmQuest.IsCurrentQuestTargetBoss(ch, me)) continue;

                string fn = ModConfig.Fold(raw);
                if (raw.StartsWith("$") || raw.StartsWith("#") || fn.Contains("detu") || fn.Contains("trongtai")
                    || fn.Contains("karin") || fn.Contains("thanmeo") || fn.Contains("pay") || fn.Contains("bomong")
                    || fn.Contains("svirus"))
                    continue;

                if (ch.cTypePk == 5 || ch.cTypePk == 3 || fn.Contains("antrom") || fn.Contains("trom")
                    || fn.Contains("odo") || fn.Contains("virut") || fn.Contains("virus")
                    || fn.Contains("broly") || fn.Contains("kuku") || fn.Contains("rambo")
                    || fn.Contains("fide") || fn.Contains("xen") || fn.Contains("android") || fn.Contains("cooler"))
                {
                    return ch;
                }
            }
            return null;
        }

        private static ItemMap FindHomeChickenLeg()
        {
            if (GameScr.vItemMap == null) return null;
            for (int i = 0; i < GameScr.vItemMap.size(); i++)
            {
                ItemMap im = GameScr.vItemMap.elementAt(i) as ItemMap;
                int id = im?.template?.id ?? -1;
                if (id == 74 || id == 73 || id == 75) return im;
            }
            return null;
        }

        public static int FindPeaIndexInBox(Char me)
        {
            Item[] box = me?.arrItemBox;
            if (box == null) return -1;
            for (int i = 0; i < box.Length; i++)
                if (box[i]?.template != null && box[i].template.type == 6 && box[i].quantity > 0)
                    return box[i].indexUI;
            return -1;
        }
    }
}
