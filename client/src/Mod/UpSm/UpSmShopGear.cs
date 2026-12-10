using System;
using System.Collections.Generic;
using Mod.Core;
using ModKit;

namespace Mod.UpSm
{
    /// <summary>
    /// Tự chạy về NPC Cửa hàng làng (Bunma M0:7 / Dende M7:8 / Appule M14:9) tại các mốc SM người dùng đặt:
    /// 1) Bán rác trong hành trang gom thêm vàng + giải phóng ô túi (tuyệt đối bảo vệ SKH, đồ sao, đậu, TĐLT, vệ tinh, ngọc, thỏi vàng).
    /// 2) Quét toàn bộ đồ bán BẰNG VÀNG (buyCoin > 0 &amp;&amp; buyGold &lt;= 0 — tuyệt đối 0 tốn ngọc) có strRequire &lt;= SM nhân vật
    ///    và nằm trong khoảng [AutoShopGearMinPower .. AutoShopGearMaxPower], mạnh hơn đồ đang mặc/trong túi -> đủ vàng mua mặc luôn, thiếu thì nhịn!
    /// Khuyến nghị dùng với các server VIP + Super (rớt nhiều vàng).
    /// </summary>
    public sealed class UpSmShopGear
    {
        public readonly struct ShopGearCandidate
        {
            public readonly int TemplateId;
            public readonly string Name;
            public readonly int SlotType; // 0=Áo, 1=Quần, 2=Găng, 3=Giày, 4=Rada
            public readonly int Gender;
            public readonly long StrRequire;
            public readonly int BuyCoin;
            public readonly int BuyGold;
            public readonly int Score;

            public ShopGearCandidate(int templateId, string name, int slotType, int gender, long strRequire, int buyCoin, int buyGold, int score)
            {
                TemplateId = templateId;
                Name = name ?? "";
                SlotType = slotType;
                Gender = gender;
                StrRequire = strRequire;
                BuyCoin = buyCoin;
                BuyGold = buyGold;
                Score = score;
            }
        }

        private const long TravelTimeoutMs = 120_000L;
        private const long SessionTimeoutMs = 60_000L;
        private const long ShopPopulateWaitMs = 4_000L;
        private const long BuyMinGapMs = 1_800L;
        private const long BuyAckTimeoutMs = 2_800L;
        private static readonly int[] SlotPriority = { 2, 0, 1, 3, 4 }; // Găng -> Áo -> Quần -> Giày -> Rada
        private static readonly int[] SurvivalSlotPriority = { 1, 0, 2, 3, 4 }; // Quần (HP) -> Áo (Giáp) -> Găng -> Giày -> Rada
        private const long SurvivalRescueCooldownMs = 600_000L;

        private string lastProfileKey = "";
        private long highestCheckedMilestone;
        private long activeMilestone;
        private bool activeSession;
        private bool survivalRescueMode;
        private long survivalRescueCooldownUntilMs;
        private bool sellPhaseDone;
        private long travelStartedAtMs;
        private long sessionStartedAtMs;
        private long shopOpenedAtMs;
        private long lastActionAtMs;
        private int sellQuotedIndex = -1;
        private long sellQuotedAtMs;
        private int soldCount;
        private int boughtCount;
        private long backoffUntilMs;
        private long pendingEquipUntilMs;
        private long lastEquipActMs;
        private long xuBeforeBuy;
        private long buyAckWaitUntilMs;
        private int pendingBuySlot = -1;
        private int pendingBuyTpl = -1;
        private string pendingBuyName = "";
        private int pendingBuyCoin;
        private readonly HashSet<int> skippedSellSlots = new HashSet<int>();
        private readonly HashSet<int> attemptedBuyTpls = new HashSet<int>();
        private readonly HashSet<int> attemptedBuySlots = new HashSet<int>();
        private readonly Dictionary<int, int> slotRetryFails = new Dictionary<int, int>();

        public bool IsBusy => activeSession;

        public void Reset()
        {
            highestCheckedMilestone = 0;
            activeMilestone = 0;
            activeSession = false;
            survivalRescueMode = false;
            survivalRescueCooldownUntilMs = 0;
            sellPhaseDone = false;
            travelStartedAtMs = 0;
            sessionStartedAtMs = 0;
            shopOpenedAtMs = 0;
            lastActionAtMs = 0;
            sellQuotedIndex = -1;
            sellQuotedAtMs = 0;
            soldCount = 0;
            boughtCount = 0;
            backoffUntilMs = 0;
            pendingEquipUntilMs = 0;
            lastEquipActMs = 0;
            xuBeforeBuy = 0;
            buyAckWaitUntilMs = 0;
            pendingBuySlot = -1;
            pendingBuyTpl = -1;
            pendingBuyName = "";
            pendingBuyCoin = 0;
            skippedSellSlots.Clear();
            attemptedBuyTpls.Clear();
            attemptedBuySlots.Clear();
            slotRetryFails.Clear();
        }

        public void OnDisconnected()
        {
            EndSession(closeUi: false, markChecked: false);
        }

        public static string BuildProfileKey(UpSmProfile prof)
        {
            if (prof == null || !prof.AutoShopGearEnabled || prof.AutoShopGearMilestones == null || prof.AutoShopGearMilestones.Count == 0)
                return "off";
            string slots = prof.AutoShopGearSlotOrder != null ? string.Join(",", prof.AutoShopGearSlotOrder) : "";
            return $"{prof.AutoShopGearMinPower}|{prof.AutoShopGearMaxPower}|{slots}|{string.Join(",", prof.AutoShopGearMilestones)}";
        }

        public void OnProfileChanged(UpSmProfile prof)
        {
            if (prof == null) return;
            string key = BuildProfileKey(prof);
            if (string.Equals(key, lastProfileKey, StringComparison.Ordinal)) return;
            lastProfileKey = key;
            highestCheckedMilestone = 0;
            backoffUntilMs = 0;
            EndSession(closeUi: false, markChecked: false);
        }

        public void OnServerFeedback(string text, long nowMs)
        {
            if (!activeSession || string.IsNullOrWhiteSpace(text)) return;
            string f = ModConfig.Fold(text);
            if (f.Contains("khongduvang", StringComparison.Ordinal) || f.Contains("thieuvang", StringComparison.Ordinal))
            {
                // Món vừa bấm thiếu vàng -> chốt bỏ slot đó, nhả cờ chờ để thử món rẻ hơn kế tiếp trong danh sách ưu tiên
                if (pendingBuySlot >= 0) attemptedBuySlots.Add(pendingBuySlot);
                pendingBuySlot = -1;
                pendingBuyTpl = -1;
                buyAckWaitUntilMs = 0;
            }
            else if ((f.Contains("khongtheban", StringComparison.Ordinal) || f.Contains("khongbanduoc", StringComparison.Ordinal)) && sellQuotedIndex >= 0)
            {
                skippedSellSlots.Add(sellQuotedIndex);
                sellQuotedIndex = -1;
                sellQuotedAtMs = 0;
            }
        }

        public void AbortTimedOutTravelIfNeeded(long nowMs, Action<string> logEvent)
        {
            if (activeSession && travelStartedAtMs > 0 && nowMs - travelStartedAtMs > TravelTimeoutMs)
            {
                MapRouter.Instance.Cancel();
                backoffUntilMs = nowMs + 90_000L;
                EndSession(closeUi: true, markChecked: false);
                logEvent?.Invoke("Về làng xem mua đồ quá hạn -> thử lại sau 90s");
            }
        }

        public static bool ShouldTriggerSurvivalGearRescuePure(bool enabled, int taskId, long hpFull, long spendableXu, int mapTierPenalty, long nowMs, long cooldownUntilMs)
            => enabled && taskId >= 14 && hpFull > 0L && hpFull < 1_500L && spendableXu >= 5_000L && mapTierPenalty > 0 && nowMs >= cooldownUntilMs;

        /// <summary>Pass 27: Bỏ chuyến chạy xuyên hành tinh về shop làng nếu ví rỗng (&lt; 3,000 vàng) và hành trang 0 rác bán được.</summary>
        public static bool ShouldSkipEmptyShopTripPure(bool rescue, long spendableXu, bool hasSellableTrash)
            => !rescue && spendableXu < 3_000L && !hasSellableTrash;

        public bool WantsSurvivalGearRescue(Char me, UpSmProfile prof, int mapTierPenalty, long nowMs)
        {
            if (activeSession && survivalRescueMode) return true;
            if (me == null || prof == null) return false;
            long reserve = (me.clan == null && UpSmQuest.IsAutoCreateClanProfile(prof)) ? 10_000L : 0L;
            long spendable = System.Math.Max(0L, me.xu - reserve);
            return ShouldTriggerSurvivalGearRescuePure(prof.AutoShopGearEnabled, UpSmQuest.GetCurrentTaskId(me), me.cHPFull, spendable, mapTierPenalty, nowMs, survivalRescueCooldownUntilMs);
        }

        /// <summary>Tìm mốc SM lớn nhất đã đạt (&lt;= currentPower) mà lớn hơn highestChecked; trả 0 nếu chưa qua mốc mới.</summary>
        public static long PickPendingMilestonePure(bool enabled, IReadOnlyList<long> milestones, long currentPower, long highestChecked)
        {
            if (!enabled || milestones == null || milestones.Count == 0 || currentPower <= 0) return 0L;
            long best = 0L;
            for (int i = 0; i < milestones.Count; i++)
            {
                long m = milestones[i];
                if (m > 0 && m <= currentPower && m > highestChecked && m > best)
                    best = m;
            }
            return best;
        }

        /// <summary>
        /// Chuẩn hóa khoảng SM đồ muốn mua:
        /// - Nếu người dùng đặt Từ == Đến (vd 3.2M..3.2M — mốc Găng bậc 7) thì mở sàn xuống 40% (1.28M..3.2M)
        ///   để mua trọn bộ bậc đó (Giày 1.4M · Quần 1.8M · Áo 2.2M · Rada 2.3M · Găng 3.2M) mà không dính đồ bậc dưới.
        /// - Nếu đặt ngược (Từ &gt; Đến &gt; 0) thì tự đảo lại.
        /// </summary>
        public static (long effMin, long effMax) ResolveEffectiveGearPowerBoundsPure(long minGearPower, long maxGearPower)
        {
            long minP = System.Math.Max(0L, minGearPower);
            long maxP = System.Math.Max(0L, maxGearPower);
            if (minP > 0 && maxP > 0 && minP == maxP)
                return (minP * 40L / 100L, maxP);
            if (minP > 0 && maxP > 0 && minP > maxP)
                return (maxP, minP);
            return (minP, maxP);
        }

        /// <summary>
        /// Chọn 1 món đồ nâng cấp tốt nhất trong shop vàng (CHỈ buyCoin &gt; 0 &amp;&amp; buyGold &lt;= 0 — 0 tốn ngọc):
        /// - Đúng hành tinh, strRequire &lt;= charPower, nằm trong [effMin..effMax]
        /// - Đủ vàng (buyCoin &lt;= spendableXu), chưa thử mua template/slot này trong lượt hiện tại
        /// - Mạnh hơn hẳn đồ tốt nhất đang sở hữu ở slot đó (score &gt; ownedScore + 2 hoặc slot trống)
        /// - Ưu tiên thứ tự slot: Găng (2) → Áo (0) → Quần (1) → Giày (3) → Rada (4), chọn bản điểm cao nhất đủ vàng trong mỗi slot.
        /// </summary>
        public static int PickBestAffordableShopGearPure(
            IReadOnlyList<ShopGearCandidate> shopItems,
            int charGender,
            long charPower,
            long spendableXu,
            long minGearPower,
            long maxGearPower,
            bool holdArmorOff,
            IReadOnlyList<int> ownedSlotScores,
            IReadOnlyList<bool> ownedSlotHasItem,
            ISet<int> attemptedTpls,
            IReadOnlyList<int> slotOrder = null,
            ISet<int> attemptedSlots = null)
        {
            if (shopItems == null || shopItems.Count == 0 || spendableXu <= 0) return -1;
            var (effMin, effMax) = ResolveEffectiveGearPowerBoundsPure(minGearPower, maxGearPower);
            IReadOnlyList<int> order = (slotOrder != null && slotOrder.Count > 0) ? slotOrder : SlotPriority;
            for (int p = 0; p < order.Count; p++)
            {
                int slot = order[p];
                if (slot < 0 || slot > 4) continue;
                if (slot == 0 && holdArmorOff) continue;
                if (attemptedSlots != null && attemptedSlots.Contains(slot)) continue;
                int ownedScore = (ownedSlotScores != null && slot < ownedSlotScores.Count) ? ownedSlotScores[slot] : 0;
                bool hasOwned = ownedSlotHasItem != null && slot < ownedSlotHasItem.Count && ownedSlotHasItem[slot];

                int bestIdx = -1;
                int bestScore = int.MinValue;
                int bestCoin = int.MaxValue;
                for (int i = 0; i < shopItems.Count; i++)
                {
                    ShopGearCandidate c = shopItems[i];
                    if (c.SlotType != slot) continue;
                    if (c.BuyCoin <= 0 || c.BuyGold > 0) continue; // Tuyệt đối 0 tốn ngọc!
                    if (c.BuyCoin > spendableXu) continue;
                    if (c.SlotType != 4 && c.Gender != 3 && c.Gender != charGender) continue;
                    if (c.StrRequire > charPower) continue;
                    if (effMin > 0 && c.StrRequire < effMin) continue;
                    if (effMax > 0 && c.StrRequire > effMax) continue;
                    if (attemptedTpls != null && attemptedTpls.Contains(c.TemplateId)) continue;
                    bool upgrade = !hasOwned || c.Score > ownedScore + 2;
                    if (!upgrade) continue;
                    if (c.Score > bestScore || (c.Score == bestScore && c.BuyCoin < bestCoin))
                    {
                        bestScore = c.Score;
                        bestCoin = c.BuyCoin;
                        bestIdx = i;
                    }
                }
                if (bestIdx >= 0) return bestIdx;
            }
            return -1;
        }

        /// <summary>Trang bị ngay đồ vừa mua ở shop sau khi đóng bảng Shop (kể cả khi tắt AutoEquipGear).</summary>
        public void TickPostPurchaseEquip(Char me, bool holdArmorOff, long nowMs)
        {
            if (me == null || pendingEquipUntilMs <= 0) return;
            if (nowMs > pendingEquipUntilMs) { pendingEquipUntilMs = 0; return; }
            if (GameOps.IsDead || Char.ischangingMap || (GameCanvas.panel != null && GameCanvas.panel.isShow)) return;
            if (nowMs - lastEquipActMs < 550L) return;

            Item[] bag = me.arrItemBag;
            Item[] body = me.arrItemBody;
            if (bag == null || body == null) return;
            for (int i = 0; i < bag.Length; i++)
            {
                Item it = bag[i];
                if (it?.template == null) continue;
                int slot = it.template.type;
                if (slot < 0 || slot > 4) continue;
                if (slot == 0 && holdArmorOff) continue;
                if (slot != 4 && it.template.gender != 3 && it.template.gender != me.cgender) continue;
                if (UpSmPotentialAndGear.GetEffectiveStrRequire(it) > me.cPower) continue;
                Item cur = slot < body.Length ? body[slot] : null;
                if ((cur == null || UpSmPotentialAndGear.GetGearScore(it) > UpSmPotentialAndGear.GetGearScore(cur) + 2)
                    && ActionGate.TryPass(ActionChannel.Item, nowMs))
                {
                    lastEquipActMs = nowMs;
                    Service.gI().getItem(4, (sbyte)it.indexUI);
                    return;
                }
            }
            pendingEquipUntilMs = 0;
        }

        public bool Tick(Char me, UpSmProfile prof, bool holdArmorOff, long nowMs, Action<string, string> setStatus, Action<string> logEvent, int mapTierPenalty = 0)
        {
            if (me == null || prof == null || GameOps.IsDead || Char.ischangingMap) return false;
            if (!prof.AutoShopGearEnabled)
            {
                if (activeSession) EndSession(closeUi: true, markChecked: false);
                return false;
            }
            int tid = UpSmQuest.GetCurrentTaskId(me);
            int tIdx = UpSmQuest.GetCurrentTaskIndex(me);
            if (!UpSmBuffAndFlag.IsVillageShopUnlocked(tid, tIdx)) return false;

            if (!activeSession)
            {
                if (nowMs < backoffUntilMs) return false;
                bool rescue = WantsSurvivalGearRescue(me, prof, mapTierPenalty, nowMs);
                long nextMilestone = rescue
                    ? System.Math.Max(1L, me.cPower)
                    : PickPendingMilestonePure(true, prof.AutoShopGearMilestones, me.cPower, highestCheckedMilestone);
                if (nextMilestone <= 0) return false;
                long preReserve = (me.clan == null && UpSmQuest.IsAutoCreateClanProfile(prof)) ? 10_000L : 0L;
                long preSpendableXu = System.Math.Max(0L, me.xu - preReserve);
                if (ShouldSkipEmptyShopTripPure(rescue, preSpendableXu, FindSafeSellableTrashIndex(me, prof) >= 0))
                {
                    if (nextMilestone > highestCheckedMilestone) highestCheckedMilestone = nextMilestone;
                    return false;
                }
                activeSession = true;
                survivalRescueMode = rescue;
                activeMilestone = nextMilestone;
                sellPhaseDone = false;
                travelStartedAtMs = 0;
                sessionStartedAtMs = 0;
                shopOpenedAtMs = 0;
                sellQuotedIndex = -1;
                sellQuotedAtMs = 0;
                soldCount = 0;
                boughtCount = 0;
                xuBeforeBuy = 0;
                buyAckWaitUntilMs = 0;
                pendingBuySlot = -1;
                pendingBuyTpl = -1;
                pendingBuyName = "";
                pendingBuyCoin = 0;
                skippedSellSlots.Clear();
                attemptedBuyTpls.Clear();
                attemptedBuySlots.Clear();
                slotRetryFails.Clear();
            }

            var (shopMap, shopNpc) = UpSmBuffAndFlag.GetVillageShop(me.cgender);
            if (TileMap.mapID != shopMap)
            {
                if (travelStartedAtMs == 0) travelStartedAtMs = nowMs;
                if (nowMs - travelStartedAtMs > TravelTimeoutMs)
                {
                    MapRouter.Instance.Cancel();
                    backoffUntilMs = nowMs + 90_000L;
                    EndSession(closeUi: true, markChecked: false);
                    return false;
                }
                if (!MapRouter.Instance.IsBusy || MapRouter.Instance.TargetMapId != shopMap)
                    MapRouter.Instance.GoTo(shopMap);
                setStatus?.Invoke("SELL", $"Mốc {UpSmProfile.FormatNumber(activeMilestone)} SM → về làng bán rác & xem mua đồ...");
                return true;
            }

            travelStartedAtMs = 0;
            if (sessionStartedAtMs == 0) sessionStartedAtMs = nowMs;
            if (nowMs - sessionStartedAtMs > SessionTimeoutMs)
            {
                if (shopOpenedAtMs == 0)
                {
                    backoffUntilMs = nowMs + 60_000L;
                    EndSession(closeUi: true, markChecked: false);
                    logEvent?.Invoke("Mở Cửa hàng làng quá hạn -> thử lại sau 60s");
                    return false;
                }
                FinishWithSummary(nowMs, logEvent);
                return false;
            }

            // Bước 1: Mở NPC cửa hàng làng
            bool shopOpen = GameCanvas.panel != null && GameCanvas.panel.isShow
                && GameCanvas.panel.type == Panel.TYPE_SHOP && GameCanvas.panel.typeShop == 0;
            bool menuOpen = GameCanvas.menu != null && GameCanvas.menu.showMenu;
            bool saleYesNo = GameCanvas.currentDialog == GameCanvas.msgdlg
                && GameCanvas.msgdlg?.left != null && GameCanvas.msgdlg.left.idAction == 3003;

            if (saleYesNo)
            {
                if (nowMs - lastActionAtMs >= 300L && ActionGate.TryPass(ActionChannel.Item, nowMs))
                {
                    lastActionAtMs = nowMs;
                    sellQuotedIndex = -1;
                    sellQuotedAtMs = 0;
                    soldCount++;
                    GameCanvas.msgdlg.left.performAction();
                }
                setStatus?.Invoke("SELL", "Xác nhận bán đồ rác gom vàng...");
                return true;
            }

            if (!shopOpen)
            {
                shopOpenedAtMs = 0;
                if (menuOpen)
                {
                    if (nowMs - lastActionAtMs >= 500L)
                    {
                        int openIdx = GameOps.FindMenuIndexContains("cuahang", "shop", "muaban", "ban");
                        if (openIdx < 0) openIdx = 0;
                        if (GameOps.SelectMenuIndex(openIdx))
                            lastActionAtMs = nowMs;
                    }
                    setStatus?.Invoke("SELL", "Mở Cửa hàng làng...");
                    return true;
                }
                Npc npc = GameOps.FindNpc(shopNpc);
                if (npc == null)
                {
                    if (nowMs - sessionStartedAtMs < 5_000L)
                    {
                        setStatus?.Invoke("SELL", "Chờ tải NPC Cửa hàng làng...");
                        return true;
                    }
                    backoffUntilMs = nowMs + 60_000L;
                    EndSession(closeUi: true, markChecked: false);
                    return false;
                }
                if (nowMs - lastActionAtMs >= 1000L && GameOps.ApproachAndOpenNpc(npc))
                    lastActionAtMs = nowMs;
                setStatus?.Invoke("SELL", "Gặp NPC Cửa hàng làng...");
                return true;
            }

            if (shopOpenedAtMs == 0) shopOpenedAtMs = nowMs;

            // Bước 2: Bán rác trước để gom vàng + mở chỗ trống túi
            if (!sellPhaseDone)
            {
                int trashIdx = FindSafeSellableTrashIndex(me, prof);
                if (trashIdx >= 0 && soldCount < 16 && nowMs - sessionStartedAtMs < 18_000L)
                {
                    Item trash = me.arrItemBag[trashIdx];
                    if (sellQuotedIndex == trash.indexUI && sellQuotedAtMs > 0 && nowMs - sellQuotedAtMs >= 1000L)
                    {
                        if (nowMs - lastActionAtMs >= 500L && ActionGate.TryPass(ActionChannel.Item, nowMs))
                        {
                            lastActionAtMs = nowMs;
                            skippedSellSlots.Add(trash.indexUI);
                            sellQuotedIndex = -1;
                            sellQuotedAtMs = 0;
                            soldCount++;
                            Service.gI().saleItem(1, 1, (short)trash.indexUI);
                        }
                    }
                    else if (sellQuotedIndex != trash.indexUI && nowMs - lastActionAtMs >= 700L && ActionGate.TryPass(ActionChannel.Item, nowMs))
                    {
                        lastActionAtMs = nowMs;
                        sellQuotedIndex = trash.indexUI;
                        sellQuotedAtMs = nowMs;
                        Service.gI().saleItem(0, 1, (short)trash.indexUI);
                    }
                    setStatus?.Invoke("SELL", $"Bán rác gom vàng: {trash.template?.name ?? ""}");
                    return true;
                }
                sellPhaseDone = true;
            }

            // Bước 3: Quét shop làng mua đồ mặc được mạnh hơn bằng Vàng (0 tốn ngọc)
            var shopList = CollectGoldGearCandidates(me);
            if (shopList.Count == 0)
            {
                if (nowMs - shopOpenedAtMs < ShopPopulateWaitMs)
                {
                    setStatus?.Invoke("SELL", "Chờ tải danh sách đồ Cửa hàng làng...");
                    return true;
                }
                backoffUntilMs = nowMs + 60_000L;
                EndSession(closeUi: true, markChecked: false);
                return false;
            }

            // Xác nhận món vừa bấm mua đã thực sự trừ vàng hay bị server nuốt do nhịp mua nhanh (tự retry 1 lần!)
            if (pendingBuySlot >= 0)
            {
                if (me.xu < xuBeforeBuy)
                {
                    attemptedBuySlots.Add(pendingBuySlot);
                    attemptedBuyTpls.Add(pendingBuyTpl);
                    boughtCount++;
                    pendingEquipUntilMs = nowMs + 15_000L;
                    logEvent?.Invoke($"Đã mua [{pendingBuyTpl}] {pendingBuyName} ({UpSmProfile.FormatNumber(pendingBuyCoin)} vàng)");
                    pendingBuySlot = -1;
                    pendingBuyTpl = -1;
                    buyAckWaitUntilMs = 0;
                }
                else if (nowMs >= buyAckWaitUntilMs)
                {
                    int fails = (slotRetryFails.TryGetValue(pendingBuySlot, out int prev) ? prev : 0) + 1;
                    slotRetryFails[pendingBuySlot] = fails;
                    if (fails >= 2) attemptedBuySlots.Add(pendingBuySlot);
                    pendingBuySlot = -1;
                    pendingBuyTpl = -1;
                    buyAckWaitUntilMs = 0;
                }
                else
                {
                    setStatus?.Invoke("SELL", $"Chờ server xác nhận mua {pendingBuyName}...");
                    return true;
                }
            }

            if (boughtCount >= 6 || GameOps.FreeBagSlots() < 1)
            {
                FinishWithSummary(nowMs, logEvent);
                return false;
            }
            if (nowMs - lastActionAtMs < BuyMinGapMs)
            {
                setStatus?.Invoke("SELL", "Chờ nhịp mua kế tiếp tại Cửa hàng làng...");
                return true;
            }

            long reserveGold = (me.clan == null && UpSmQuest.IsAutoCreateClanProfile(prof)) ? 10_000L : 0L;
            long spendableXu = System.Math.Max(0L, me.xu - reserveGold);
            ComputeOwnedGearScores(me, out int[] ownedScores, out bool[] ownedHas);
            IReadOnlyList<int> slotOrder = survivalRescueMode ? (IReadOnlyList<int>)SurvivalSlotPriority : prof.AutoShopGearSlotOrder;
            int pickIdx = PickBestAffordableShopGearPure(
                shopList, me.cgender, me.cPower, spendableXu,
                prof.AutoShopGearMinPower, prof.AutoShopGearMaxPower,
                holdArmorOff, ownedScores, ownedHas, attemptedBuyTpls, slotOrder, attemptedBuySlots);

            if (pickIdx < 0)
            {
                FinishWithSummary(nowMs, logEvent);
                return false;
            }

            ShopGearCandidate best = shopList[pickIdx];
            if (!ActionGate.TryPass(ActionChannel.Item, nowMs)) return true;
            lastActionAtMs = nowMs;
            xuBeforeBuy = me.xu;
            buyAckWaitUntilMs = nowMs + BuyAckTimeoutMs;
            pendingBuySlot = best.SlotType;
            pendingBuyTpl = best.TemplateId;
            pendingBuyName = best.Name;
            pendingBuyCoin = best.BuyCoin;
            Service.gI().buyItem(0, best.TemplateId, 0); // type=0: MUA BẰNG VÀNG (Panel.cs:9450)
            setStatus?.Invoke("SELL", $"Đang mua {best.Name} ({UpSmProfile.FormatNumber(best.BuyCoin)} vàng)...");
            return true;
        }

        private void FinishWithSummary(long nowMs, Action<string> logEvent)
        {
            long doneMile = activeMilestone;
            bool wasRescue = survivalRescueMode;
            int sCnt = soldCount;
            int bCnt = boughtCount;
            if (wasRescue) survivalRescueCooldownUntilMs = nowMs + SurvivalRescueCooldownMs;
            EndSession(closeUi: true, markChecked: !wasRescue);
            if (bCnt > 0)
            {
                pendingEquipUntilMs = nowMs + 15_000L;
                logEvent?.Invoke($"Shop làng mốc {UpSmProfile.FormatNumber(doneMile)} SM: bán {sCnt} rác, mua {bCnt} món nâng cấp -> mặc & quay lại bãi");
            }
            else
            {
                logEvent?.Invoke($"Shop làng mốc {UpSmProfile.FormatNumber(doneMile)} SM: bán {sCnt} rác, chưa có đồ mới đủ vàng -> nhịn, quay lại bãi");
            }
        }

        private void EndSession(bool closeUi, bool markChecked)
        {
            if (markChecked && activeMilestone > highestCheckedMilestone)
                highestCheckedMilestone = activeMilestone;
            activeSession = false;
            survivalRescueMode = false;
            activeMilestone = 0;
            sellPhaseDone = false;
            travelStartedAtMs = 0;
            sessionStartedAtMs = 0;
            shopOpenedAtMs = 0;
            sellQuotedIndex = -1;
            sellQuotedAtMs = 0;
            xuBeforeBuy = 0;
            buyAckWaitUntilMs = 0;
            pendingBuySlot = -1;
            pendingBuyTpl = -1;
            pendingBuyName = "";
            pendingBuyCoin = 0;
            if (closeUi && GameCanvas.panel != null && GameCanvas.panel.isShow && GameCanvas.panel.type == Panel.TYPE_SHOP)
                GameCanvas.panel.hide();
        }

        private int FindSafeSellableTrashIndex(Char me, UpSmProfile prof)
        {
            Item[] bag = me?.arrItemBag;
            if (bag == null) return -1;
            Item[] body = me.arrItemBody;
            for (int i = 0; i < bag.Length; i++)
            {
                Item it = bag[i];
                if (it?.template == null || skippedSellSlots.Contains(it.indexUI)) continue;
                if (UpSmPotentialAndGear.ShouldKeepForBox(it, prof)) continue;
                if (UpSmGroupAndDrop.IsProtectedFromDrop(it.template.id, it.template.type, false, prof.SatelliteItemID)) continue;
                int tp = it.template.type;
                if (tp >= 0 && tp <= 4)
                {
                    if (attemptedBuyTpls.Contains(it.template.id)) continue;
                    // Không bán món đồ mạnh hơn đồ đang mặc (để mặc lên người!)
                    bool canWear = (tp == 4 || it.template.gender == 3 || it.template.gender == me.cgender)
                        && UpSmPotentialAndGear.GetEffectiveStrRequire(it) <= me.cPower;
                    Item eq = (body != null && tp < body.Length) ? body[tp] : null;
                    if (canWear && (eq == null || UpSmPotentialAndGear.GetGearScore(it) > UpSmPotentialAndGear.GetGearScore(eq) + 2))
                        continue;
                    return i;
                }
                if (prof.SellItemIDs != null && prof.SellItemIDs.Contains(it.template.id)) return i;
            }
            return -1;
        }

        private static List<ShopGearCandidate> CollectGoldGearCandidates(Char me)
        {
            var list = new List<ShopGearCandidate>(24);
            Item[][] tabs = me?.arrItemShop;
            if (tabs == null) return list;
            for (int t = 0; t < tabs.Length; t++)
            {
                Item[] tab = tabs[t];
                if (tab == null) continue;
                for (int i = 0; i < tab.Length; i++)
                {
                    Item it = tab[i];
                    if (it?.template == null) continue;
                    int tp = it.template.type;
                    if (tp < 0 || tp > 4) continue;
                    if (it.buyCoin <= 0 || it.buyGold > 0) continue;
                    int score = UpSmPotentialAndGear.GetGearScore(it);
                    long effReq = UpSmPotentialAndGear.GetEffectiveStrRequire(it);
                    list.Add(new ShopGearCandidate(
                        it.template.id, it.template.name ?? "", tp, it.template.gender,
                        effReq, it.buyCoin, it.buyGold, score));
                }
            }
            return list;
        }

        private static void ComputeOwnedGearScores(Char me, out int[] scores, out bool[] hasItem)
        {
            scores = new int[5];
            hasItem = new bool[5];
            Item[] body = me?.arrItemBody;
            if (body != null)
            {
                for (int s = 0; s < 5 && s < body.Length; s++)
                {
                    if (body[s]?.template != null)
                    {
                        hasItem[s] = true;
                        scores[s] = UpSmPotentialAndGear.GetGearScore(body[s]);
                    }
                }
            }
            Item[] bag = me?.arrItemBag;
            if (bag != null)
            {
                for (int i = 0; i < bag.Length; i++)
                {
                    Item it = bag[i];
                    if (it?.template == null) continue;
                    int tp = it.template.type;
                    if (tp < 0 || tp > 4) continue;
                    if (tp != 4 && it.template.gender != 3 && it.template.gender != me.cgender) continue;
                    if (UpSmPotentialAndGear.GetEffectiveStrRequire(it) > me.cPower) continue;
                    int sc = UpSmPotentialAndGear.GetGearScore(it);
                    if (!hasItem[tp] || sc > scores[tp])
                    {
                        hasItem[tp] = true;
                        scores[tp] = sc;
                    }
                }
            }
        }
    }
}
