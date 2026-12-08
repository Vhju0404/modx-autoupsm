using System;
using System.Collections.Generic;
using Mod.Core;
using ModKit;

namespace Mod.UpSm
{
    /// <summary>
    /// Tự dùng / tự mua TĐLT (item 521/1523/1524 tại Cửa hàng làng hành tinh mình — tab Đặc biệt,
    /// hoặc Santa map 5 nếu đã xong NV#11 và gần hơn) bằng tổng ngọc (ngọc xanh + hồng ngọc),
    /// kèm tự bật cờ PK (+TNSM, cmd -103) và cầu chì tự tắt cờ 10p nếu bị hạ 5 lần trong 1p.
    /// </summary>
    public sealed class UpSmBuffAndFlag
    {
        public const int TDLTIconId = 4387;
        public const int SantaMapId = 5;
        public const int SantaNpcId = 39;

        public const long TravelTimeoutMs = 60000L;
        public const long ShopTimeoutMs = 22000L;
        public const long ShopPopulateWaitMs = 3000L;
        public const long FlagDeathWindowMs = 60000L;
        public const int FlagDeathLimit = 5;
        public const long FlagCooldownAfterDeathsMs = 600000L;

        private long lastTdltUseMs;
        private long lastFlagReqMs;
        private int manualFlagOverride = -1;
        private bool wasDeadFlagTrack;
        private long flagPauseUntilMs;
        private readonly Queue<long> recentFlagDeaths = new Queue<long>(8);

        private long travelStartedAtMs;
        private long arrivedShopAtMs;
        private long shopOpenedAtMs;
        private long lastBuyActionMs;
        private long lastShopNpcOpenMs;
        private int activeShopMapId = -1;
        private int activeShopNpcId = -1;
        private bool activeShopIsSanta;
        private int buyAttempts;
        private int gemsBeforeBuy = -1;
        private long tdltBuyBackoffUntilMs;

        public void Reset()
        {
            lastTdltUseMs = 0;
            lastFlagReqMs = 0;
            manualFlagOverride = -1;
            wasDeadFlagTrack = false;
            flagPauseUntilMs = 0;
            recentFlagDeaths.Clear();
            FinishBuySession();
            tdltBuyBackoffUntilMs = 0;
        }

        public void SetManualFlagOverride(int flagType)
        {
            manualFlagOverride = System.Math.Clamp(flagType, 0, 8);
            lastFlagReqMs = 0;
            flagPauseUntilMs = 0;
            recentFlagDeaths.Clear();
        }

        public static bool IsTDLTActive()
            => GameScr.canAutoPlay || ItemTime.isExistItem(TDLTIconId);

        public static bool IsTDLTTemplate(int templateId)
            => templateId == 521 || templateId == 1523 || templateId == 1524;

        public static int GetAvailableGems(Char me)
            => me == null ? 0 : System.Math.Max(0, me.luong) + System.Math.Max(0, me.luongKhoa);

        /// <summary>
        /// Khớp 1-1 điều kiện spawn NPC #7/#8/#9 (Bunma/Dende/Appule) tại Controller.cs:4934:
        /// cửa hàng làng chỉ hiện sau khi qua bước NV#7.1 (taskId > 7 hoặc taskId == 7 &amp;&amp; index > 1).
        /// </summary>
        public static bool IsVillageShopUnlocked(int taskId, int taskIndex)
            => taskId > 7 || (taskId == 7 && taskIndex > 1);

        public static bool ShouldBackoffTdltBuy(int bagTdltMinutes, int buyAttempts, bool shopExpired, bool travelExpired)
            => bagTdltMinutes <= 0 && (buyAttempts >= 2 || shopExpired || travelExpired);

        public bool AbortTimedOutTravelIfNeeded(long nowMs, Action<string> logEvent)
        {
            if (travelStartedAtMs <= 0 || arrivedShopAtMs > 0 || nowMs - travelStartedAtMs <= TravelTimeoutMs)
                return false;
            tdltBuyBackoffUntilMs = nowMs + 300000L;
            logEvent?.Invoke(activeShopIsSanta
                ? "Đi Santa mua TĐLT quá 60s -> tạm đánh thường 5p"
                : "Đi Cửa hàng làng mua TĐLT quá 60s -> tạm đánh thường 5p");
            FinishBuySession();
            return true;
        }

        public static (int mapId, int npcId) GetVillageShop(int gender) => gender switch
        {
            1 => (7, 8),   // Làng Mori -> Dende
            2 => (14, 9),  // Làng Kakarot -> Appule
            _ => (0, 7)    // Làng Aru -> Bunma
        };

        /// <summary>
        /// Pure resolver cho DST: mặc định mua TĐLT ở Cửa hàng làng hành tinh mình;
        /// chỉ chọn Santa Đảo Kamê (map 5) khi đã xong NV#11 (taskId &gt; 11) VÀ Đảo Kamê ít chặng hơn làng.
        /// </summary>
        public static (int mapId, int npcId, bool isSanta) ResolveTDLTShopTargetPure(
            int gender, int currentMapId, int taskId, int hopsToVillage, int hopsToKame)
        {
            var (vilMap, vilNpc) = GetVillageShop(gender);
            if (taskId > 11)
            {
                if (currentMapId == SantaMapId) return (SantaMapId, SantaNpcId, true);
                if (currentMapId != vilMap && hopsToKame >= 0 && (hopsToVillage < 0 || hopsToKame < hopsToVillage))
                    return (SantaMapId, SantaNpcId, true);
            }
            return (vilMap, vilNpc, false);
        }

        public static (int mapId, int npcId, bool isSanta) ResolveTDLTShopTarget(Char me, int taskId, long nowMs)
        {
            int gender = me?.cgender ?? 0;
            int cur = TileMap.mapID;
            var (vilMap, vilNpc) = GetVillageShop(gender);
            if (taskId <= 11 || cur == vilMap) return (vilMap, vilNpc, false);
            if (cur == SantaMapId) return (SantaMapId, SantaNpcId, true);
            var toVil = MapRouter.Instance.Graph.FindPath(cur, vilMap, nowMs, allowCapsule: false, planet: gender);
            var toKame = MapRouter.Instance.Graph.FindPath(cur, SantaMapId, nowMs, allowCapsule: false, planet: gender);
            int hVil = toVil != null ? toVil.Count : -1;
            int hKame = toKame != null ? toKame.Count : -1;
            return ResolveTDLTShopTargetPure(gender, cur, taskId, hVil, hKame);
        }

        public static int ExtractTDLTItemMinutes(Item item)
        {
            if (item?.template == null || !IsTDLTTemplate(item.template.id)) return 0;
            if (item.itemOption != null)
            {
                for (int i = 0; i < item.itemOption.Length; i++)
                {
                    ItemOption opt = item.itemOption[i];
                    if (opt?.optionTemplate != null && opt.optionTemplate.id == 9 && opt.param > 0)
                        return opt.param;
                }
                for (int i = 0; i < item.itemOption.Length; i++)
                {
                    ItemOption opt = item.itemOption[i];
                    if (opt != null && opt.param > 0)
                        return opt.param;
                }
            }
            return item.quantity > 0 ? item.quantity : 1;
        }

        public static int GetBagTDLTMinutes(Char me)
        {
            if (me?.arrItemBag == null) return 0;
            int total = 0;
            for (int i = 0; i < me.arrItemBag.Length; i++)
            {
                Item it = me.arrItemBag[i];
                if (it?.template != null && IsTDLTTemplate(it.template.id))
                    total += ExtractTDLTItemMinutes(it);
            }
            return total;
        }

        public static int GetTotalTDLTMinutes(Char me)
        {
            int total = GetBagTDLTMinutes(me);
            ItemTime active = ItemTime.getItemById(TDLTIconId);
            if (active != null && (active.minute > 0 || active.second > 0))
                total += active.minute + (active.second > 0 ? 1 : 0);
            return total;
        }

        public static int FindUsableTDLTBagIndex(Char me, int preferredId)
        {
            if (me?.arrItemBag == null) return -1;
            int fallback = -1;
            for (int i = 0; i < me.arrItemBag.Length; i++)
            {
                Item it = me.arrItemBag[i];
                if (it?.template == null || !IsTDLTTemplate(it.template.id)) continue;
                if (ExtractTDLTItemMinutes(it) <= 0) continue;
                if (it.template.id == preferredId) return i;
                if (fallback < 0) fallback = i;
            }
            return fallback;
        }

        public static (int itemId, int gemCost) ResolveAffordableTDLTItem(int preferredId, int availableGems, int minGemKeep)
        {
            int spendable = availableGems - System.Math.Max(0, minGemKeep);
            if (spendable < 1) return (0, 0);
            int pref = (preferredId == 1523 || preferredId == 1524) ? preferredId : 521;
            int prefCost = pref == 1524 ? 22 : (pref == 1523 ? 9 : 1);
            if (spendable >= prefCost) return (pref, prefCost);
            if (pref == 1524 && spendable >= 9) return (1523, 9);
            return (521, 1);
        }

        private static bool HasShopItem(Char me, int templateId)
        {
            Item[][] shop = me?.arrItemShop;
            if (shop == null) return false;
            for (int t = 0; t < shop.Length; t++)
            {
                Item[] tab = shop[t];
                if (tab == null) continue;
                for (int i = 0; i < tab.Length; i++)
                    if (tab[i]?.template != null && tab[i].template.id == templateId) return true;
            }
            return false;
        }

        public bool TryAutoUseTDLT(Char me, UpSmProfile prof, long nowMs, Action<string> logEvent)
        {
            if (me == null || prof == null || GameOps.IsDead || Char.ischangingMap) return false;
            if (!prof.IsTDLTMode && !prof.AutoBuyTDLT) return false;
            int homeMap = me.cgender + 21;
            if (TileMap.mapID == homeMap || TileMap.isTrainingMap() || TileMap.mapID == SantaMapId) return false;
            if (travelStartedAtMs > 0) return false;
            if (UpSmQuest.GetCurrentTaskId(me) < 1) return false;
            if (IsTDLTActive()) return false;
            if (nowMs - lastTdltUseMs < 4000L) return false;

            int idx = FindUsableTDLTBagIndex(me, prof.TDLTItemID);
            if (idx < 0) return false;
            if (!ActionGate.TryPass(ActionChannel.Item, nowMs)) return false;

            lastTdltUseMs = nowMs;
            int tplId = me.arrItemBag[idx]?.template?.id ?? 521;
            Service.gI().useItem(0, 1, (sbyte)idx, -1);
            logEvent?.Invoke($"Tự bật TĐLT (item #{tplId})");
            return true;
        }

        public bool HandleAutoBuyTDLT(Char me, UpSmProfile prof, long nowMs, Action<string, string> setStatus, Action<string> logEvent)
        {
            if (me == null || prof == null || GameOps.IsDead) return false;
            if (!prof.IsTDLTMode || !prof.AutoBuyTDLT)
            {
                if (travelStartedAtMs > 0) FinishBuySession();
                return false;
            }

            int tid = UpSmQuest.GetCurrentTaskId(me);
            int tIdx = UpSmQuest.GetCurrentTaskIndex(me);
            int totalMin = GetTotalTDLTMinutes(me);
            int wantMin = System.Math.Max(10, prof.TDLTMinMinutes);
            int availGems = GetAvailableGems(me);
            (int buyId, _) = ResolveAffordableTDLTItem(prof.TDLTItemID, availGems, prof.MinGemKeep);

            bool activeSession = travelStartedAtMs > 0;
            bool needStart = !activeSession && IsVillageShopUnlocked(tid, tIdx) && !IsTDLTActive() && totalMin <= 0
                && nowMs >= tdltBuyBackoffUntilMs && buyId > 0
                && (GameOps.FreeBagSlots() > 0 || FindUsableTDLTBagIndex(me, buyId) >= 0);

            if (!activeSession && !needStart) return false;

            if (!activeSession)
            {
                var (sMap, sNpc, isSanta) = ResolveTDLTShopTarget(me, tid, nowMs);
                travelStartedAtMs = nowMs;
                arrivedShopAtMs = 0;
                shopOpenedAtMs = 0;
                activeShopMapId = sMap;
                activeShopNpcId = sNpc;
                activeShopIsSanta = isSanta;
                gemsBeforeBuy = availGems;
                buyAttempts = 0;
            }

            bool travelExpired = arrivedShopAtMs == 0 && nowMs - travelStartedAtMs > TravelTimeoutMs;
            bool shopExpired = arrivedShopAtMs > 0 && nowMs - arrivedShopAtMs > ShopTimeoutMs;
            if (totalMin >= wantMin || buyId <= 0 || buyAttempts >= 8 || travelExpired || shopExpired)
            {
                if (ShouldBackoffTdltBuy(GetBagTDLTMinutes(me), buyAttempts, shopExpired, travelExpired))
                {
                    tdltBuyBackoffUntilMs = nowMs + 300000L;
                    string reason = travelExpired
                        ? (activeShopIsSanta ? "Đi Santa mua TĐLT quá 60s -> tạm đánh thường 5p" : "Đi Cửa hàng làng mua TĐLT quá 60s -> tạm đánh thường 5p")
                        : (activeShopIsSanta ? "Santa không mua được TĐLT -> tạm đánh thường 5p" : "Cửa hàng làng không mua được TĐLT -> tạm đánh thường 5p");
                    logEvent?.Invoke(reason);
                }
                FinishBuySession();
                return false;
            }

            string shopLabel = activeShopIsSanta ? "Santa (Đảo Kamê)" : "Cửa hàng làng";
            if (TileMap.mapID != activeShopMapId)
            {
                arrivedShopAtMs = 0;
                shopOpenedAtMs = 0;
                if (!MapRouter.Instance.IsBusy || MapRouter.Instance.TargetMapId != activeShopMapId)
                    MapRouter.Instance.GoTo(activeShopMapId);
                setStatus?.Invoke("BUFF", $"Đi {shopLabel} mua TĐLT...");
                return true;
            }

            if (arrivedShopAtMs == 0) arrivedShopAtMs = nowMs;

            bool shopOpen = GameCanvas.panel != null && GameCanvas.panel.isShow && GameCanvas.panel.type == Panel.TYPE_SHOP;
            bool menuOpen = GameCanvas.menu != null && GameCanvas.menu.showMenu;
            if (shopOpen)
            {
                if (shopOpenedAtMs == 0) shopOpenedAtMs = nowMs;
                bool has521 = HasShopItem(me, 521);
                bool has1523 = HasShopItem(me, 1523);
                bool has1524 = HasShopItem(me, 1524);
                bool hasAnyTdltInShop = has521 || has1523 || has1524;

                if (!hasAnyTdltInShop)
                {
                    if (nowMs - shopOpenedAtMs < ShopPopulateWaitMs)
                    {
                        setStatus?.Invoke("BUFF", $"Chờ tải gian hàng {shopLabel}...");
                        return true;
                    }
                    tdltBuyBackoffUntilMs = nowMs + 300000L;
                    logEvent?.Invoke($"{shopLabel} không thấy thẻ TĐLT trong tab Đặc biệt -> tạm đánh thường 5p");
                    FinishBuySession();
                    return false;
                }

                // Server yêu cầu mua thẻ TĐLT 1 (521) trước nếu túi chưa có thẻ TĐLT nào
                int actualBuyId = buyId;
                if (GetBagTDLTMinutes(me) <= 0 && !IsTDLTActive() && actualBuyId != 521 && has521)
                    actualBuyId = 521;
                else if (!HasShopItem(me, actualBuyId))
                    actualBuyId = has521 ? 521 : (has1523 ? 1523 : 1524);

                if (buyAttempts >= 2 && availGems == gemsBeforeBuy && GetBagTDLTMinutes(me) <= 0)
                {
                    tdltBuyBackoffUntilMs = nowMs + 300000L;
                    logEvent?.Invoke($"{shopLabel} từ chối mua TĐLT (thiếu ngọc/gián đoạn) -> tạm đánh thường 5p");
                    FinishBuySession();
                    return false;
                }
                if (nowMs - lastBuyActionMs >= 950L && ActionGate.TryPass(ActionChannel.Item, nowMs))
                {
                    lastBuyActionMs = nowMs;
                    buyAttempts++;
                    Service.gI().buyItem(1, actualBuyId, 0);
                }
                setStatus?.Invoke("BUFF", $"Đang mua TĐLT #{actualBuyId} tại {shopLabel} ({totalMin}/{wantMin}p)...");
                return true;
            }
            shopOpenedAtMs = 0;

            if (menuOpen)
            {
                if (nowMs - lastShopNpcOpenMs >= 500L)
                {
                    lastShopNpcOpenMs = nowMs;
                    if (!GameOps.SelectMenuContains("cuahang", "shop", "mua"))
                        GameOps.SelectMenuIndex(0);
                }
                setStatus?.Invoke("BUFF", $"Mở {shopLabel} mua TĐLT...");
                return true;
            }

            Npc npc = GameOps.FindNpc(activeShopNpcId);
            if (npc != null && nowMs - lastShopNpcOpenMs >= 1000L && GameOps.ApproachAndOpenNpc(npc))
                lastShopNpcOpenMs = nowMs;
            setStatus?.Invoke("BUFF", $"Gặp {shopLabel} mua TĐLT...");
            return true;
        }

        private void FinishBuySession()
        {
            if (activeShopMapId >= 0 && MapRouter.Instance.IsBusy && MapRouter.Instance.TargetMapId == activeShopMapId)
                MapRouter.Instance.Cancel();
            travelStartedAtMs = 0;
            arrivedShopAtMs = 0;
            shopOpenedAtMs = 0;
            lastBuyActionMs = 0;
            lastShopNpcOpenMs = 0;
            activeShopMapId = -1;
            activeShopNpcId = -1;
            activeShopIsSanta = false;
            buyAttempts = 0;
            gemsBeforeBuy = -1;
            if (GameCanvas.panel != null && GameCanvas.panel.isShow && GameCanvas.panel.type == Panel.TYPE_SHOP)
                GameCanvas.panel.hide();
        }

        /// <summary>Cầu chì an toàn cờ PK: bị hạ 5 lần trong 60s khi đang bật cờ -> tự tắt cờ 10 phút rồi bật lại.</summary>
        public static bool RecordFlagDeathAndCheckTrip(Queue<long> ring, long nowMs)
        {
            if (ring == null) return false;
            ring.Enqueue(nowMs);
            while (ring.Count > 0 && nowMs - ring.Peek() > FlagDeathWindowMs)
                ring.Dequeue();
            return ring.Count >= FlagDeathLimit;
        }

        public void TrackFlagDeath(Char me, bool isDeadNow, bool wasFightingQuestBoss, long nowMs, Action<string> logEvent)
        {
            if (isDeadNow && !wasDeadFlagTrack && !wasFightingQuestBoss && me != null && me.cFlag > 0)
            {
                if (RecordFlagDeathAndCheckTrip(recentFlagDeaths, nowMs))
                {
                    recentFlagDeaths.Clear();
                    flagPauseUntilMs = nowMs + FlagCooldownAfterDeathsMs;
                    manualFlagOverride = -1;
                    lastFlagReqMs = 0;
                    logEvent?.Invoke("Bị hạ 5 lần/1p khi đang bật cờ -> tự tắt cờ 10 phút");
                }
            }
            wasDeadFlagTrack = isDeadNow;
        }

        public static bool ShouldRequestFlagChange(int currentFlag, int desiredFlag, int taskId, bool inHomeOrTraining, bool isDead, bool isChangingMap, long nowMs, long lastReqMs)
        {
            if (isDead || isChangingMap || desiredFlag < 0 || desiredFlag > 8) return false;
            if (currentFlag == desiredFlag) return false;
            if (desiredFlag > 0 && (taskId < 2 || inHomeOrTraining)) return false;
            return lastReqMs <= 0 || nowMs - lastReqMs >= 8000L;
        }

        public bool TryAutoEnableFlag(Char me, UpSmProfile prof, long nowMs, Action<string> logEvent)
        {
            if (me == null || prof == null) return false;
            bool pausedByDeaths = manualFlagOverride < 0 && flagPauseUntilMs > 0 && nowMs < flagPauseUntilMs;
            int desired = pausedByDeaths ? 0 : (manualFlagOverride >= 0 ? manualFlagOverride : prof.AutoFlagType);
            if (manualFlagOverride == 0 && me.cFlag == 0)
            {
                manualFlagOverride = -1;
                return false;
            }
            if (desired <= 0 && manualFlagOverride < 0 && !pausedByDeaths) return false;

            bool inHomeOrTraining = TileMap.mapID == me.cgender + 21 || TileMap.isTrainingMap();
            int tid = UpSmQuest.GetCurrentTaskId(me);
            if (!ShouldRequestFlagChange(me.cFlag, desired, tid, inHomeOrTraining, GameOps.IsDead, Char.ischangingMap, nowMs, lastFlagReqMs))
                return false;
            if (!ActionGate.TryPass(ActionChannel.Item, nowMs)) return false;

            lastFlagReqMs = nowMs;
            Service.gI().getFlag(1, (sbyte)desired);
            if (desired == 8) logEvent?.Invoke("Tự bật Cờ Đen (+10% TNSM)");
            else if (desired > 0) logEvent?.Invoke($"Tự bật Cờ #{desired} (+5% TNSM)");
            else if (pausedByDeaths) logEvent?.Invoke("Tạm tắt cờ PK 10 phút (chống bị săn)");
            else logEvent?.Invoke("Tắt cờ PK");
            return true;
        }
    }
}
