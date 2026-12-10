using System;
using System.Collections.Generic;
using Mod.Core;
using ModKit;

namespace Mod.UpSm
{
    /// <summary>
    /// Điều phối Up cùng nhau (Map + Khu chung), cắm Vệ tinh luân phiên theo lượt từ Go QLTK,
    /// và Auto vứt đồ rác theo ID với tốc độ tùy chỉnh (ms) chống lag &amp; bảo vệ vật phẩm quý.
    /// </summary>
    public sealed class UpSmGroupAndDrop
    {
        public const int SatTriLuc = 342;
        public const int SatTriTue = 343;
        public const int SatPhongThu = 344;
        public const int SatSinhLuc = 345;

        public bool GroupEnabled { get; private set; }
        public int GroupMapId { get; private set; } = -1;
        public int GroupZoneId { get; private set; } = -1;
        public bool GroupZonePinned { get; private set; }
        public bool SatTurn { get; private set; }
        public int SyncedSatItemId { get; private set; } = SatTriTue;
        public int SyncedSatTarget { get; private set; } = 3;
        public bool HoldQuest { get; private set; }

        private long lastSatUseAtMs;
        private long satBackoffUntilMs;
        private int satLastAttemptBagCnt = -1;
        private int satNoDecreaseStreak;
        private int pendingSatSlot = -1;
        private long pendingSatSentMs;
        private int lastSatLocMap = -1;
        private int lastSatLocZone = -1;
        private long satLocEnteredAtMs;

        private long lastDropDoneAtMs;
        private int pendingDropSlot = -1;
        private long pendingDropSentMs;

        public void ApplyGroupFarmSync(bool enabled, int mapId, int zoneId, bool satTurn, int satItemId, int satTarget, bool holdQuest = false, bool zonePinned = false)
        {
            GroupEnabled = enabled;
            GroupMapId = mapId;
            GroupZoneId = zoneId;
            GroupZonePinned = enabled && zonePinned;
            SatTurn = satTurn;
            SyncedSatItemId = satItemId > 0 ? satItemId : SatTriTue;
            SyncedSatTarget = System.Math.Clamp(satTarget, 1, 3);
            HoldQuest = enabled && holdQuest;
        }

        public bool IsGroupZonePinned(UpSmProfile prof)
            => GroupEnabled ? GroupZonePinned : (prof != null && prof.FarmZoneID >= 0);

        public bool ShouldHoldQuestForGroup(int currentTaskId)
            => GroupEnabled && HoldQuest && currentTaskId >= 3;

        public static int ResolvePowerHoldMinTask(int effMapId, int currentTaskId, bool allowStepDown)
        {
            if (effMapId < 0) return 14;
            int req = UpSmDailyDb.MinTaskForMap(effMapId);
            if (currentTaskId < req && allowStepDown)
            {
                int sd = UpSmDailyDb.StepDownUnlockedGroupMap(effMapId, currentTaskId, null);
                if (sd >= 0) req = UpSmDailyDb.MinTaskForMap(sd);
            }
            return System.Math.Max(3, req);
        }

        public bool ShouldHoldQuestForGroup(UpSmProfile prof, int currentTaskId, long currentPower, bool hasClan,
            int taskIndex = 0, int hpGoc = 0, int mpGoc = 0, int sdGoc = 0)
        {
            if (GroupEnabled)
            {
                // QLTK đã đồng bộ group_farm_sync (kể cả Clan Co-op Quest Sync map 27/32/36/30/34/38):
                // cờ HoldQuest từ Go là SSOT duy nhất — cấm local fallback dùng GroupMapId ghi đè
                // HoldQuest=false thành FARM cướp lái NV#13/NV#15!
                return HoldQuest && currentTaskId >= 3;
            }
            if (prof != null && prof.IsMap12kPipeline)
            {
                // Mốc 3 chạy solo: chạy 1 mạch NV#0..14; tới NV#15 (trước Bulon) giữ up tới mốc SM hoặc HP 10k / KI 1k / SĐ 300.
                return currentTaskId == 15 && taskIndex <= 1 && !prof.IsReadyForBulon(currentPower, hpGoc, mpGoc, sdGoc);
            }
            if (prof != null && prof.GroupFarmTargetPowerEnabled && prof.GroupFarmTargetPower > 0L && currentPower < prof.GroupFarmTargetPower)
            {
                if (prof.GroupFarmEnabled && prof.GroupByClan && !hasClan)
                    return false;
                bool allowStepDown = prof.GroupFarmEnabled && !(prof.GroupByClan && !hasClan);
                int minTask = ResolvePowerHoldMinTask(prof.FarmMapID, currentTaskId, allowStepDown);
                if (currentTaskId >= minTask)
                    return true;
            }
            return false;
        }

        public int EffectiveSatItemId(UpSmProfile prof)
        {
            if (SyncedSatItemId > 0 && (GroupEnabled || SatTurn)) return SyncedSatItemId;
            return (prof != null && prof.SatelliteItemID > 0) ? prof.SatelliteItemID : SatTriTue;
        }

        public int EffectiveSatTarget(UpSmProfile prof)
        {
            int raw = (GroupEnabled || SatTurn) ? SyncedSatTarget : (prof?.SatelliteTargetCount ?? 3);
            return System.Math.Clamp(raw, 1, 3);
        }

        public bool IsSatelliteTurnActive(UpSmProfile prof)
        {
            if (prof == null || !prof.AutoSatellite) return false;
            if (GroupEnabled || prof.GroupFarmEnabled) return SatTurn;
            return true;
        }

        public static int CountSatellitesInBag(Char me, int satItemId)
        {
            Item[] bag = me?.arrItemBag;
            if (bag == null || satItemId <= 0) return 0;
            int total = 0;
            for (int i = 0; i < bag.Length; i++)
            {
                Item it = bag[i];
                if (it?.template != null && it.template.id == satItemId && it.quantity > 0)
                    total += it.quantity;
            }
            return total;
        }

        public static int CountPlantedSatellitesInMap()
        {
            if (GameScr.vItemMap == null) return 0;
            int count = 0;
            for (int i = 0; i < GameScr.vItemMap.size(); i++)
            {
                ItemMap im = GameScr.vItemMap.elementAt(i) as ItemMap;
                if (im?.template != null && im.template.type == 22)
                    count++;
            }
            return count;
        }

        public static bool ShouldPlantSatellitePure(bool autoSat, bool hasTurn, int plantedCount, int targetCount, int bagCount, long nowMs, long lastUseMs, long backoffUntilMs)
        {
            if (!autoSat || !hasTurn || bagCount <= 0) return false;
            int goal = System.Math.Clamp(targetCount, 1, 3);
            if (plantedCount >= goal) return false;
            if (nowMs < backoffUntilMs) return false;
            return nowMs - lastUseMs >= 3500L;
        }

        public static bool IsProtectedFromDrop(int templateId, int itemType, bool keepForBox, int activeSatId)
        {
            if (keepForBox) return true;
            if (itemType == 6) return true; // Đậu thần
            if (templateId >= 14 && templateId <= 20) return true; // Ngọc Rồng 1-7 sao
            if (activeSatId > 0 && templateId == activeSatId) return true;
            return templateId == 454 || templateId == 921 || templateId == 1884 // Porata
                || templateId == 457 // Thỏi vàng
                || templateId == 521 || templateId == 1523 || templateId == 1524 // TĐLT
                || templateId == 211 || templateId == 212 // Nho
                || templateId == 193 || templateId == 194 // Capsule
                || templateId == 77 || templateId == 861 // Ngọc
                || templateId == 1823 || templateId == 1825 // Vé map riêng
                || templateId == 1635; // Cỏ 4 lá
        }

        public static bool ShouldDropItemPure(bool autoDropEnabled, IList<int> dropIds, int templateId, int itemType, bool keepForBox, int activeSatId)
        {
            if (!autoDropEnabled || dropIds == null || dropIds.Count == 0) return false;
            if (IsProtectedFromDrop(templateId, itemType, keepForBox, activeSatId)) return false;
            for (int i = 0; i < dropIds.Count; i++)
                if (dropIds[i] == templateId) return true;
            return false;
        }

        public static long ClampDropDelayMs(int configuredMs)
            => System.Math.Clamp(configuredMs <= 0 ? 1000 : configuredMs, 300, 60000);

        public void OnServerFeedback(string text, long nowMs)
        {
            if (string.IsNullOrWhiteSpace(text)) return;
            string f = ModConfig.Fold(text);
            bool satCtx = f.Contains("vetinh", StringComparison.Ordinal)
                || (lastSatUseAtMs > 0 && nowMs - lastSatUseAtMs <= 4000L);
            if (satCtx && (f.Contains("toida", StringComparison.Ordinal) || f.Contains("khongthe", StringComparison.Ordinal)
                || f.Contains("nhieuqua", StringComparison.Ordinal) || f.Contains("day", StringComparison.Ordinal)
                || f.Contains("chiduoc", StringComparison.Ordinal) || f.Contains("moikhu", StringComparison.Ordinal)
                || f.Contains("dadu", StringComparison.Ordinal) || f.Contains("quagan", StringComparison.Ordinal)))
            {
                satBackoffUntilMs = System.Math.Max(satBackoffUntilMs, nowMs + 30_000L);
                satLastAttemptBagCnt = -1;
                satNoDecreaseStreak = 0;
            }
        }

        public void TickSatellite(Char me, UpSmProfile prof, long nowMs, Action<string> logEvent, bool hasPendingZoneSwitch = false)
        {
            if (me == null || prof == null || GameOps.IsDead || MapRouter.Instance.IsBusy || hasPendingZoneSwitch) return;

            int m = TileMap.mapID;
            int z = TileMap.zoneID;
            if (m != lastSatLocMap || z != lastSatLocZone)
            {
                lastSatLocMap = m;
                lastSatLocZone = z;
                satLocEnteredAtMs = nowMs;
                satLastAttemptBagCnt = -1;
                satNoDecreaseStreak = 0;
            }

            // Xác nhận hộp thoại dùng Vệ tinh nếu server mở confirm cmd -43 (type == 0)
            if (pendingSatSlot >= 0 && nowMs - pendingSatSentMs <= 5000L
                && GameCanvas.currentDialog == GameCanvas.msgdlg
                && GameCanvas.msgdlg?.left != null
                && GameCanvas.msgdlg.left.idAction == 2004
                && GameCanvas.msgdlg.left.p is ItemObject satIo
                && satIo.type == 0 && satIo.where == 1 && satIo.id == pendingSatSlot)
            {
                if (ActionGate.TryPass(ActionChannel.Item, nowMs))
                {
                    pendingSatSlot = -1;
                    lastSatUseAtMs = nowMs;
                    GameCanvas.msgdlg.left.performAction();
                }
                return;
            }
            if (pendingSatSlot >= 0)
            {
                if (nowMs - pendingSatSentMs < 3500L) return;
                pendingSatSlot = -1;
            }

            if (m == me.cgender + 21 || TileMap.isTrainingMap() || m == 45 || m == 46 || m == 47) return;
            // CHỈ cắm sau khi đã vào ĐÚNG map + khu mục tiêu / khu chung và ổn định >= 3.5s để server tải đủ Vệ tinh đang cắm
            if (prof.GroupFarmEnabled)
            {
                if (!GroupEnabled || GroupMapId < 0 || GroupZoneId < 0 || m != GroupMapId || z != GroupZoneId)
                    return;
            }
            else
            {
                int effSoloMap = (prof.IsMap12kPipeline && UpSmQuest.GetCurrentTaskId(me) >= 17)
                    ? prof.GetEffectivePostQuestMapId()
                    : prof.FarmMapID;
                if (effSoloMap >= 0 && m != effSoloMap) return;
                if (prof.FarmZoneID >= 0 && z != prof.FarmZoneID) return;
            }
            if (nowMs - satLocEnteredAtMs < 3500L) return;
            if (GameCanvas.currentDialog != null || (GameCanvas.menu != null && GameCanvas.menu.showMenu)) return;

            int satId = EffectiveSatItemId(prof);
            int target = EffectiveSatTarget(prof);
            int planted = CountPlantedSatellitesInMap();
            int bagCnt = CountSatellitesInBag(me, satId);
            if (!ShouldPlantSatellitePure(prof.AutoSatellite, IsSatelliteTurnActive(prof), planted, target, bagCnt, nowMs, lastSatUseAtMs, satBackoffUntilMs))
                return;

            // Nếu 2 lần cắm liên tiếp không trừ số lượng Vệ tinh trong túi (khu đã kín / đứng quá gần vệ tinh khác) -> lùi 30s tránh spam!
            if (satLastAttemptBagCnt > 0 && lastSatUseAtMs > 0)
            {
                if (bagCnt < satLastAttemptBagCnt)
                {
                    satNoDecreaseStreak = 0;
                    satLastAttemptBagCnt = -1;
                }
                else
                {
                    satNoDecreaseStreak++;
                    if (satNoDecreaseStreak >= 2)
                    {
                        satBackoffUntilMs = nowMs + 30_000L;
                        satNoDecreaseStreak = 0;
                        satLastAttemptBagCnt = -1;
                        return;
                    }
                }
            }

            int bagIdx = GameOps.FindBagIndexByTemplate(satId);
            if (bagIdx < 0 || me.arrItemBag == null || bagIdx >= me.arrItemBag.Length || me.arrItemBag[bagIdx] == null)
                return;
            if (TryStepAwayFromNearbySatellite(me, nowMs)) return;
            if (!ActionGate.TryPass(ActionChannel.Item, nowMs)) return;

            sbyte slot = (sbyte)me.arrItemBag[bagIdx].indexUI;
            lastSatUseAtMs = nowMs;
            satLastAttemptBagCnt = bagCnt;
            pendingSatSlot = slot;
            pendingSatSentMs = nowMs;
            Service.gI().useItem(0, 1, slot, -1);
            logEvent?.Invoke($"Cắm Vệ tinh #{satId} ({planted + 1}/{target}) tại map {m} K{TileMap.zoneID} (còn {bagCnt - 1})");
        }

        private static bool TryStepAwayFromNearbySatellite(Char me, long nowMs)
        {
            if (me == null || GameScr.vItemMap == null) return false;
            int nearX = -1;
            for (int i = 0; i < GameScr.vItemMap.size(); i++)
            {
                ItemMap im = GameScr.vItemMap.elementAt(i) as ItemMap;
                if (im?.template == null || im.template.type != 22) continue;
                int ix = im.xEnd != 0 ? im.xEnd : im.x;
                if (System.Math.Abs(me.cx - ix) <= 56) { nearX = ix; break; }
            }
            if (nearX < 0) return false;
            int maxW = System.Math.Max(220, TileMap.pxw - 100);
            int dstX = (nearX + 84 <= maxW) ? nearX + 84 : System.Math.Max(100, nearX - 84);
            GameOps.MoveToward(dstX, GameOps.FindFloorY(dstX, me.cy), 96, snapFloor: true, exact: true);
            return true;
        }

        public void TickAutoDrop(Char me, UpSmProfile prof, long nowMs)
        {
            if (me == null || prof == null || !prof.AutoDropItems || prof.DropItemIDs == null || prof.DropItemIDs.Count == 0)
                return;
            if (GameOps.IsDead || MapRouter.Instance.IsBusy) return;

            // Bước 2: Xác nhận hộp thoại vứt đồ (Panel.cs:9198 -> idAction == 2004, ItemObject.type != 0 -> useItem(2, 1, slot, -1))
            if (pendingDropSlot >= 0 && nowMs - pendingDropSentMs <= 5000L
                && GameCanvas.currentDialog == GameCanvas.msgdlg
                && GameCanvas.msgdlg?.left != null
                && GameCanvas.msgdlg.left.idAction == 2004
                && GameCanvas.msgdlg.left.p is ItemObject dropIo
                && dropIo.type != 0 && dropIo.where == 1 && dropIo.id == pendingDropSlot)
            {
                if (ActionGate.TryPass(ActionChannel.Item, nowMs))
                {
                    pendingDropSlot = -1;
                    lastDropDoneAtMs = nowMs;
                    GameCanvas.msgdlg.left.performAction();
                }
                return;
            }
            if (pendingDropSlot >= 0)
            {
                if (nowMs - pendingDropSentMs < 1800L) return;
                pendingDropSlot = -1;
                lastDropDoneAtMs = nowMs;
            }

            if (GameCanvas.currentDialog != null || (GameCanvas.menu != null && GameCanvas.menu.showMenu))
                return;

            long delayMs = ClampDropDelayMs(prof.DropSpeedMs);
            if (nowMs - lastDropDoneAtMs < delayMs) return;

            Item[] bag = me.arrItemBag;
            if (bag == null) return;
            int activeSatId = prof.AutoSatellite ? EffectiveSatItemId(prof) : -1;
            for (int i = 0; i < bag.Length; i++)
            {
                Item it = bag[i];
                if (it?.template == null) continue;
                bool keepBox = UpSmPotentialAndGear.ShouldKeepForBox(it, prof);
                if (!ShouldDropItemPure(prof.AutoDropItems, prof.DropItemIDs, it.template.id, it.template.type, keepBox, activeSatId))
                    continue;
                if (!ActionGate.TryPass(ActionChannel.Item, nowMs)) return;

                sbyte slot = (sbyte)it.indexUI;
                pendingDropSlot = slot;
                pendingDropSentMs = nowMs;
                Service.gI().useItem(1, 1, slot, -1); // Bước 1: xin vứt vật phẩm khỏi hành trang
                return;
            }
        }
    }
}
