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
        public const long FlagDeathWindowMs = 180000L;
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
        private int lastFailedBuyGems = -1;
        private long tdltBuyBackoffUntilMs;

        public bool IsBuySessionActive => travelStartedAtMs > 0;

        public void Reset()
        {
            lastTdltUseMs = 0;
            lastFlagReqMs = 0;
            manualFlagOverride = -1;
            wasDeadFlagTrack = false;
            flagPauseUntilMs = 0;
            recentFlagDeaths.Clear();
            FinishBuySession();
            lastFailedBuyGems = -1;
            tdltBuyBackoffUntilMs = 0;
        }

        public void OnDisconnected()
        {
            lastFlagReqMs = 0;
            FinishBuySession();
        }

        public void OnServerFeedback(string text, Char me)
        {
            if (travelStartedAtMs <= 0 || string.IsNullOrWhiteSpace(text)) return;
            string f = ModConfig.Fold(text);
            if (f.Contains("khongdungoc", StringComparison.Ordinal)
                || f.Contains("thieungoc", StringComparison.Ordinal)
                || f.Contains("khongduhongngoc", StringComparison.Ordinal)
                || f.Contains("khongduluong", StringComparison.Ordinal)
                || f.Contains("khongthemua", StringComparison.Ordinal))
            {
                lastFailedBuyGems = GetAvailableGems(me);
                tdltBuyBackoffUntilMs = Environment.TickCount64 + 300000L;
                if (MapRouter.Instance.IsBusy && MapRouter.Instance.TargetMapId == activeShopMapId)
                    MapRouter.Instance.Cancel();
                FinishBuySession();
            }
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
                // TeaMobi dùng OPT 1 ("Thời gian sử dụng # phút") hoặc OPT 9 ("Hiệu lực trong # phút") — 0 phút trả 0 (không rơi xuống HSD ngày / quantity!)
                for (int i = 0; i < item.itemOption.Length; i++)
                {
                    ItemOption opt = item.itemOption[i];
                    if (opt?.optionTemplate == null) continue;
                    int oid = opt.optionTemplate.id;
                    if (oid == 1 || oid == 9 || ModConfig.Fold(opt.optionTemplate.name ?? "").Contains("phut", StringComparison.Ordinal))
                        return System.Math.Max(0, opt.param);
                }
            }
            return 0;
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

        private static Item FindShopItem(Char me, int templateId)
        {
            Item[][] shop = me?.arrItemShop;
            if (shop == null) return null;
            for (int t = 0; t < shop.Length; t++)
            {
                Item[] tab = shop[t];
                if (tab == null) continue;
                for (int i = 0; i < tab.Length; i++)
                    if (tab[i]?.template != null && tab[i].template.id == templateId) return tab[i];
            }
            return null;
        }

        private static bool HasShopItem(Char me, int templateId)
            => FindShopItem(me, templateId) != null;

        public static int PickAffordableShopTdltPure(int preferredBuyId, bool hasBagOrActiveTdlt,
            bool has521, int cost521, bool has1523, int cost1523, bool has1524, int cost1524, int spendableGems)
        {
            if (spendableGems < 1) return 0;
            int c521 = cost521 > 0 ? cost521 : 1;
            int c1523 = cost1523 > 0 ? cost1523 : 9;
            int c1524 = cost1524 > 0 ? cost1524 : 22;
            if (!hasBagOrActiveTdlt && has521 && spendableGems >= c521) return 521;
            if (preferredBuyId == 1524 && has1524 && spendableGems >= c1524) return 1524;
            if (preferredBuyId == 1523 && has1523 && spendableGems >= c1523) return 1523;
            if (preferredBuyId == 521 && has521 && spendableGems >= c521) return 521;
            if (has521 && spendableGems >= c521) return 521;
            if (has1523 && spendableGems >= c1523) return 1523;
            if (has1524 && spendableGems >= c1524) return 1524;
            return 0;
        }

        public bool TryAutoUseTDLT(Char me, UpSmProfile prof, long nowMs, Action<string> logEvent)
        {
            if (me == null || prof == null || GameOps.IsDead || Char.ischangingMap) return false;
            if (!prof.IsTDLTMode && !prof.AutoBuyTDLT) return false;
            int homeMap = me.cgender + 21;
            if (TileMap.mapID == homeMap || TileMap.isTrainingMap() || UpSmCombatHelper.IsSafeTownOrNpcMap(TileMap.mapID)) return false;
            if (travelStartedAtMs > 0) return false;
            if (UpSmQuest.GetCurrentTaskId(me) < 1) return false;
            if (IsTDLTActive()) return false;
            if (nowMs - lastTdltUseMs < 4000L) return false;

            int idx = FindUsableTDLTBagIndex(me, prof.TDLTItemID);
            if (idx < 0) return false;
            if (!ActionGate.TryPass(ActionChannel.Item, nowMs)) return false;

            lastTdltUseMs = nowMs;
            Item tdltItem = me.arrItemBag[idx];
            int tplId = tdltItem?.template?.id ?? 521;
            sbyte slotUi = tdltItem != null ? (sbyte)tdltItem.indexUI : (sbyte)idx;
            Service.gI().useItem(0, 1, slotUi, -1);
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
            if (lastFailedBuyGems >= 0 && availGems > lastFailedBuyGems)
                lastFailedBuyGems = -1;
            (int buyId, _) = ResolveAffordableTDLTItem(prof.TDLTItemID, availGems, prof.MinGemKeep);

            bool activeSession = travelStartedAtMs > 0;
            if (activeSession && buyId <= 0)
            {
                if (MapRouter.Instance.IsBusy && MapRouter.Instance.TargetMapId == activeShopMapId)
                    MapRouter.Instance.Cancel();
                FinishBuySession();
                return false;
            }
            bool lockedNoGems = lastFailedBuyGems >= 0 && availGems <= lastFailedBuyGems;
            bool needStart = !activeSession && !lockedNoGems && IsVillageShopUnlocked(tid, tIdx) && !IsTDLTActive() && totalMin <= 0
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

            bool shopOpen = GameCanvas.panel != null && GameCanvas.panel.isShow
                && GameCanvas.panel.type == Panel.TYPE_SHOP && GameCanvas.panel.typeShop == 0;
            bool menuOpen = GameCanvas.menu != null && GameCanvas.menu.showMenu;
            if (shopOpen)
            {
                if (shopOpenedAtMs == 0) shopOpenedAtMs = nowMs;
                Item it521 = FindShopItem(me, 521), it1523 = FindShopItem(me, 1523), it1524 = FindShopItem(me, 1524);
                bool has521 = it521 != null, has1523 = it1523 != null, has1524 = it1524 != null;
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

                // Kiểm tra giá ngọc thực tế trong shop để KHÔNG bao giờ vi phạm MinGemKeep khi fallback 521 -> 1523/1524
                int spendable = availGems - System.Math.Max(0, prof.MinGemKeep);
                int c521 = it521 != null ? (it521.buyGold > 0 ? it521.buyGold : it521.buyGoldLock) : 1;
                int c1523 = it1523 != null ? (it1523.buyGold > 0 ? it1523.buyGold : it1523.buyGoldLock) : 9;
                int c1524 = it1524 != null ? (it1524.buyGold > 0 ? it1524.buyGold : it1524.buyGoldLock) : 22;
                int actualBuyId = PickAffordableShopTdltPure(buyId, GetBagTDLTMinutes(me) > 0 || IsTDLTActive(),
                    has521, c521, has1523, c1523, has1524, c1524, spendable);
                if (actualBuyId <= 0)
                {
                    lastFailedBuyGems = availGems;
                    tdltBuyBackoffUntilMs = nowMs + 300000L;
                    logEvent?.Invoke($"{shopLabel}: không đủ ngọc dư cho thẻ TĐLT đang bán -> giữ ngọc, tạm đánh thường");
                    FinishBuySession();
                    return false;
                }

                if (buyAttempts >= 2 && availGems == gemsBeforeBuy && GetBagTDLTMinutes(me) <= 0)
                {
                    lastFailedBuyGems = availGems;
                    tdltBuyBackoffUntilMs = nowMs + 300000L;
                    logEvent?.Invoke($"{shopLabel} từ chối mua TĐLT (thiếu ngọc/gián đoạn) -> khóa tới khi có thêm ngọc");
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
            bool alreadyPaused = flagPauseUntilMs > 0 && nowMs < flagPauseUntilMs;
            if (isDeadNow && !wasDeadFlagTrack && !wasFightingQuestBoss && !alreadyPaused && me != null && me.cFlag > 0)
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
            if (pausedByDeaths && lastFlagReqMs > 0 && nowMs - lastFlagReqMs < 12_000L) return false;
            if (!ShouldRequestFlagChange(me.cFlag, desired, tid, inHomeOrTraining, GameOps.IsDead, Char.ischangingMap, nowMs, lastFlagReqMs))
                return false;
            if (!ActionGate.TryPass(ActionChannel.Item, nowMs)) return false;

            bool firstPauseReq = pausedByDeaths && lastFlagReqMs == 0;
            lastFlagReqMs = nowMs;
            Service.gI().getFlag(1, (sbyte)desired);
            if (desired == 8) logEvent?.Invoke("Tự bật Cờ Đen (+10% TNSM)");
            else if (desired > 0) logEvent?.Invoke($"Tự bật Cờ #{desired} (+5% TNSM)");
            else if (pausedByDeaths) { if (firstPauseReq) logEvent?.Invoke("Tạm tắt cờ PK 10 phút (chống bị săn)"); }
            else logEvent?.Invoke("Tắt cờ PK");
            return true;
        }
    }
}
