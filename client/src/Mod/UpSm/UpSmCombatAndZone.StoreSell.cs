using System;
using System.Collections.Generic;
using Mod.Core;
using ModKit;

namespace Mod.UpSm
{
    public sealed partial class UpSmCombatAndZone
    {
        private const long UnsellableSlotTtlMs = 600_000L;
        private const long UnstorableSlotTtlMs = 600_000L;
        private const long BoxFullBackoffMs = 180_000L;
        private const int MaxStoreTriesPerSlot = 5;

        private readonly Dictionary<int, (int tpl, long untilMs)> unsellableSlots = new Dictionary<int, (int, long)>();
        private readonly Dictionary<int, (int tpl, long untilMs)> unstorableSlots = new Dictionary<int, (int, long)>();
        private int storeTrySlot = -1;
        private int storeTryTpl;
        private int storeTryCount;
        private long boxFullBackoffUntilMs;
        private bool storeSessionActive;
        private bool sellSessionActive;
        private int sellItemSlot = -1;
        private int sellItemTpl;
        private long sellItemStartedAtMs;

        public static int PickSafeBounceZonePure(int currentZone, int zoneCount, bool allowBounce, Func<int, bool> isBlacklisted)
        {
            if (!allowBounce || zoneCount < 2) return -1;
            int curZ = System.Math.Max(0, currentZone);
            for (int step = 1; step < zoneCount; step++)
            {
                int cand = (curZ + step) % zoneCount;
                if (isBlacklisted == null || !isBlacklisted(cand))
                    return cand;
            }
            return -1;
        }

        public static bool ShouldKeepLatchedSession(bool pendingForce, bool sessionActive, bool featureEnabled, bool startCondition, bool hasWork)
            => hasWork && (pendingForce || (featureEnabled && (sessionActive || startCondition)));

        internal void SyncZoneBounceGuards(UpSmSurvival surv, string zoneMode, bool groupFarmEnabled, long nowMs)
        {
            zoneBouncePinned = groupFarmEnabled || zoneMode == "fixed";
            blacklistedZonesMapId = TileMap.mapID;
            blacklistedZoneIds.Clear();
            if (surv == null) return;
            for (int z = 0; z < 30; z++)
            {
                if (surv.IsZoneBlacklisted(TileMap.mapID, z, nowMs))
                    blacklistedZoneIds.Add(z);
            }
        }

        internal int ResolveSafeBounceZone(UpSmProfile prof)
        {
            bool allowBounce = !zoneBouncePinned && !prof.GroupFarmEnabled && prof.ZoneStrategy != "fixed";
            int[] zs = GameScr.gI()?.zones;
            if (zs != null && zs.Length == 1) return -1;
            int zCnt = (zs != null && zs.Length >= 2) ? System.Math.Min(30, zs.Length) : 10;
            bool sameMap = blacklistedZonesMapId == TileMap.mapID;
            return PickSafeBounceZonePure(TileMap.zoneID, zCnt, allowBounce, z => sameMap && blacklistedZoneIds.Contains(z));
        }

        public void ResetStoreSellSession()
        {
            storeSessionActive = false;
            sellSessionActive = false;
            storeTrySlot = -1;
            storeTryCount = 0;
            sellStartedAtMs = 0;
            sellTravelStartedAtMs = 0;
            sellQuotedIndex = -1;
            sellQuotedAtMs = 0;
            sellItemSlot = -1;
            sellItemTpl = 0;
            sellItemStartedAtMs = 0;
        }

        internal bool IsUnsellableSlot(int slot, int tpl, long nowMs)
            => unsellableSlots.TryGetValue(slot, out var e) && e.tpl == tpl && nowMs < e.untilMs;

        internal void MarkUnsellableSlot(int slot, int tpl, long nowMs)
        {
            if (unsellableSlots.Count >= 32) PruneExpiredSlots(unsellableSlots, nowMs);
            unsellableSlots[slot] = (tpl, nowMs + UnsellableSlotTtlMs);
        }

        internal bool IsUnstorableSlot(int slot, int tpl, long nowMs)
            => unstorableSlots.TryGetValue(slot, out var e) && e.tpl == tpl && nowMs < e.untilMs;

        internal void MarkUnstorableSlot(int slot, int tpl, long nowMs)
        {
            if (unstorableSlots.Count >= 32) PruneExpiredSlots(unstorableSlots, nowMs);
            unstorableSlots[slot] = (tpl, nowMs + UnstorableSlotTtlMs);
        }

        internal bool RecordStoreAttempt(int slot, int tpl, long nowMs)
        {
            if (storeTrySlot == slot && storeTryTpl == tpl && storeTryCount > 0)
            {
                int next = storeTryCount + 1;
                if (next > MaxStoreTriesPerSlot)
                {
                    MarkUnstorableSlot(slot, tpl, nowMs);
                    storeTrySlot = -1;
                    storeTryCount = 0;
                    return true;
                }
                storeTryCount = next;
                return false;
            }
            storeTrySlot = slot;
            storeTryTpl = tpl;
            storeTryCount = 1;
            return false;
        }

        private static void PruneExpiredSlots(Dictionary<int, (int tpl, long untilMs)> map, long nowMs)
        {
            var expired = new List<int>();
            foreach (var kv in map) if (nowMs >= kv.Value.untilMs) expired.Add(kv.Key);
            foreach (int k in expired) map.Remove(k);
        }

        public bool HandleStoreAndSell(Char me, UpSmProfile prof, long nowMs, Action<string, string> setStatus, UpSmBridge bridge)
        {
            if (me == null || prof == null) return false;

            // 1. Cất đồ SKH / >= MinKeepStars về rương nhà
            int keepIdx = UpSmCombatHelper.FindStorableLootBagIndex(me, prof, (slot, tpl) => IsUnstorableSlot(slot, tpl, nowMs));
            bool wantStore = ShouldKeepLatchedSession(
                pendingForceStore, storeSessionActive, prof.AutoStoreHouse && nowMs >= boxFullBackoffUntilMs,
                GameOps.FreeBagSlots() <= 2, keepIdx >= 0);
            if (wantStore)
            {
                storeSessionActive = true;
                int homeMap = me.cgender + 21;
                if (TileMap.mapID != homeMap)
                {
                    if (!MapRouter.Instance.IsBusy || MapRouter.Instance.TargetMapId != homeMap)
                        MapRouter.Instance.GoTo(homeMap);
                    setStatus?.Invoke("STORE", "Về nhà cất đồ SKH/Sao vào rương");
                    return true;
                }
                if (UpSmCombatHelper.IsBoxFull(me))
                {
                    pendingForceStore = false;
                    storeSessionActive = false;
                    storeTrySlot = -1;
                    storeTryCount = 0;
                    if (boxFullSentAtMs == 0 || nowMs - boxFullSentAtMs >= 30000L)
                    {
                        boxFullSentAtMs = nowMs;
                        bridge?.SendEvent("box_full", "Rương nhà đã đầy, không thể cất thêm đồ");
                    }
                    if (prof.OnBoxFull == "stop_at_home" || prof.OnBoxFull == "mark_done_rotate")
                    {
                        setStatus?.Invoke("DONE", "Rương nhà đã đầy — đứng nghỉ tại nhà");
                        return true;
                    }
                    boxFullBackoffUntilMs = nowMs + BoxFullBackoffMs;
                    return false;
                }
                if (nowMs - lastStoreActionMs >= 650L && ActionGate.TryPass(ActionChannel.Item, nowMs))
                {
                    Item keepItem = me.arrItemBag[keepIdx];
                    if (RecordStoreAttempt(keepItem.indexUI, keepItem.template.id, nowMs))
                    {
                        storeSessionActive = false;
                        return false;
                    }
                    lastStoreActionMs = nowMs;
                    Service.gI().getItem(1, (sbyte)keepItem.indexUI); // BAG_BOX = 1
                }
                setStatus?.Invoke("STORE", "Đang cất đồ SKH/Sao vào rương nhà");
                return true;
            }
            pendingForceStore = false;
            storeSessionActive = false;
            storeTrySlot = -1;
            storeTryCount = 0;

            // 2. Bán rác khi đầy hành trang (đúng luồng callee Panel.cs: mở NPC -> chọn Cửa hàng -> saleItem(0) hỏi giá -> confirm 3003/saleItem(1))
            bool wantSell = ShouldKeepLatchedSession(
                pendingForceSell, sellSessionActive, prof.AutoSellTrash && nowMs >= sellBackoffUntilMs,
                GameOps.IsBagFull(), UpSmQuest.GetCurrentTaskId(me) >= 8);
            if (wantSell)
            {
                int trashIdx = UpSmCombatHelper.FindTrashBagIndex(me, prof, (slot, tpl) => IsUnsellableSlot(slot, tpl, nowMs));
                if (trashIdx < 0) { FinishSellSession(); return false; }
                sellSessionActive = true;

                int shopMap = me.cgender == 1 ? 7 : (me.cgender == 2 ? 14 : 0);
                int shopNpc = me.cgender == 1 ? 8 : (me.cgender == 2 ? 9 : 7); // Bunma(7)/Dende(8)/Appule(9)
                if (TileMap.mapID != shopMap)
                {
                    sellStartedAtMs = 0;
                    sellQuotedIndex = -1;
                    if (sellTravelStartedAtMs == 0) sellTravelStartedAtMs = nowMs;
                    if (nowMs - sellTravelStartedAtMs > 55_000L)
                    {
                        if (MapRouter.Instance.IsBusy && MapRouter.Instance.TargetMapId == shopMap) MapRouter.Instance.Cancel();
                        sellBackoffUntilMs = nowMs + 120_000L;
                        FinishSellSession();
                        return false;
                    }
                    if (!MapRouter.Instance.IsBusy || MapRouter.Instance.TargetMapId != shopMap)
                        MapRouter.Instance.GoTo(shopMap);
                    setStatus?.Invoke("SELL", "Về làng bán đồ rác giải phóng hành trang");
                    return true;
                }
                sellTravelStartedAtMs = 0;

                if (sellStartedAtMs == 0) sellStartedAtMs = nowMs;
                if (nowMs - sellStartedAtMs >= 120_000L)
                {
                    sellBackoffUntilMs = nowMs + 30_000L;
                    FinishSellSession();
                    return false;
                }
                Item trash = me.arrItemBag[trashIdx];
                int trashTpl = trash.template != null ? trash.template.id : 0;
                if (sellItemSlot != trash.indexUI || sellItemTpl != trashTpl || sellItemStartedAtMs == 0)
                {
                    sellItemSlot = trash.indexUI;
                    sellItemTpl = trashTpl;
                    sellItemStartedAtMs = nowMs;
                }
                bool shopOpen = GameCanvas.panel != null && GameCanvas.panel.isShow && GameCanvas.panel.type == Panel.TYPE_SHOP && GameCanvas.panel.typeShop == 0;
                bool menuOpen = GameCanvas.menu != null && GameCanvas.menu.showMenu;
                bool yesNoOpen = GameCanvas.currentDialog == GameCanvas.msgdlg
                    && GameCanvas.msgdlg?.left != null && GameCanvas.msgdlg.left.idAction == 3003;

                SellTrashAction act = EvaluateSellStep(shopOpen, menuOpen, yesNoOpen, trash.indexUI, sellQuotedIndex, nowMs, sellItemStartedAtMs, sellQuotedAtMs);
                if (act == SellTrashAction.TimeoutAbort)
                {
                    MarkUnsellableSlot(trash.indexUI, trash.template.id, nowMs);
                    sellBackoffUntilMs = nowMs + 30_000L;
                    FinishSellSession();
                    return false;
                }
                if (act == SellTrashAction.ConfirmSaleDialog)
                {
                    if (nowMs - lastSellActionMs >= 300L && ActionGate.TryPass(ActionChannel.Item, nowMs))
                    { lastSellActionMs = nowMs; sellQuotedIndex = -1; sellQuotedAtMs = 0; GameCanvas.msgdlg.left.performAction(); }
                }
                else if (act == SellTrashAction.SelectShopMenu)
                {
                    if (nowMs - lastShopNpcOpenMs >= 500L)
                    { lastShopNpcOpenMs = nowMs; if (!GameOps.SelectMenuContains("cuahang", "shop", "store", "muaban", "ban", "buy", "sell", "toko", "beli", "jual")) GameOps.SelectMenuIndex(0); }
                }
                else if (act == SellTrashAction.OpenShopNpc)
                {
                    Npc npc = GameOps.FindNpc(shopNpc);
                    if (npc != null && nowMs - lastShopNpcOpenMs >= 1000L && GameOps.ApproachAndOpenNpc(npc)) lastShopNpcOpenMs = nowMs;
                }
                else if (act == SellTrashAction.FallbackConfirm)
                {
                    if (nowMs - lastSellActionMs >= 500L && ActionGate.TryPass(ActionChannel.Item, nowMs))
                    { lastSellActionMs = nowMs; sellQuotedIndex = -1; sellQuotedAtMs = 0; Service.gI().saleItem(1, 1, (short)trash.indexUI); }
                }
                else if (act == SellTrashAction.RequestQuote)
                {
                    if (nowMs - lastSellActionMs >= 750L && ActionGate.TryPass(ActionChannel.Item, nowMs))
                    { lastSellActionMs = nowMs; sellQuotedIndex = trash.indexUI; sellQuotedAtMs = nowMs; Service.gI().saleItem(0, 1, (short)trash.indexUI); }
                }
                setStatus?.Invoke("SELL", shopOpen ? $"Đang bán rác: {trash.template?.name ?? ""}" : "Đang mở Cửa hàng bán rác...");
                return true;
            }
            if (pendingForceSell || sellStartedAtMs > 0 || sellTravelStartedAtMs > 0 || sellSessionActive) FinishSellSession();
            return false;
        }

        public void AbortTimedOutSellTravelIfNeeded(long nowMs)
        {
            if (sellTravelStartedAtMs > 0 && nowMs - sellTravelStartedAtMs > 55_000L)
            {
                MapRouter.Instance.Cancel();
                sellBackoffUntilMs = nowMs + 120_000L;
                FinishSellSession();
            }
        }

        private void FinishSellSession()
        {
            pendingForceSell = false;
            sellSessionActive = false;
            sellStartedAtMs = 0;
            sellTravelStartedAtMs = 0;
            sellQuotedIndex = -1;
            sellQuotedAtMs = 0;
            sellItemSlot = -1;
            sellItemTpl = 0;
            sellItemStartedAtMs = 0;
            if (GameCanvas.panel != null && GameCanvas.panel.isShow && GameCanvas.panel.type == Panel.TYPE_SHOP)
                GameCanvas.panel.hide();
        }
    }
}
