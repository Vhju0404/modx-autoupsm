using System;
using System.Collections.Generic;
using Mod.Core;
using ModKit;

namespace Mod.UpSm
{
    /// <summary>
    /// Bà Hạt Mít (NPC #21 tại Vách núi 42/43/44):
    /// 1) Tiện tay nhận Bùa 1 giờ miễn phí (1 lần/ngày) khi đi qua map 42/43/44 hoặc lúc mua bùa.
    /// 2) Theo dõi hạn từng loại Bùa bằng timestamp wall-clock (đọc chuẩn OPT[63/64/65/66] từ NRitem0 + đồng bộ Go QLTK):
    ///    - KHÔNG chạy về check lại khi bùa đang chọn vẫn còn > 3 phút hoặc ngọc không đủ giá bùa.
    ///    - KHÔNG reset timer khi lưu Setting khác của Profile hoặc khi tab khởi động lại.
    ///    - Hiện đếm ngược time bùa trực tiếp trên màn hình game (GameScr.textTime) và đẩy lên QLTK Web UI.
    /// </summary>
    public sealed partial class UpSmCharm
    {
        public const int BaHatMitNpcId = 21;
        public const long TravelTimeoutMs = 60_000L;
        public const long ShopTimeoutMs = 28_000L;
        public const long ShopPopulateWaitMs = 3_200L;
        public const long FreeClaimTimeoutMs = 15_000L;
        public const long RenewThresholdMs = 180_000L; // chỉ đi mua lại khi bùa còn <= 3 phút
        private const int HudBaseId = -50;
        private const int MaxHudSlots = 9;

        private string freeCharmDoneDay = "";
        private long freeSessionStartMs;
        private long freeLastActMs;
        private int freeMenuMisses;

        private bool buyActive;
        private long buyTravelStartMs;
        private long buyArrivedMs;
        private long buyShopOpenedMs;
        private long buyLastActMs;
        private int buyCursor;
        private int buyCount;
        private long nextBuyCheckAtMs;
        private int lastNoBuySpendable = -1;
        private long lastNoBuyMinActiveExpUnix;
        private string lastCharmProfileKey = "";
        private long lastHudSyncMs;

        // Hạn bùa theo Unix ms + giá ngọc thực tế đọc từ shop Bà Hạt Mít
        private readonly Dictionary<int, long> charmExpiryUnixMs = new Dictionary<int, long>(12);
        private readonly Dictionary<int, int> charmCostById = new Dictionary<int, int>(12);

        public bool IsBuySessionActive => buyActive;

        public static int BaHatMitMapForGender(int gender)
            => 42 + System.Math.Clamp(gender, 0, 2);

        public static string TodayKey()
            => DateTime.Now.ToString("yyyy-MM-dd");

        public static long NowUnixMs()
            => DateTimeOffset.UtcNow.ToUnixTimeMilliseconds();

        public bool IsFreeCharmDoneToday()
            => string.Equals(freeCharmDoneDay, TodayKey(), StringComparison.Ordinal);

        public static long DurationToMs(string duration)
        {
            string d = (duration ?? "1h").Trim().ToLowerInvariant();
            if (d == "1m") return 30L * 86_400_000L;
            if (d == "8h") return 8L * 3_600_000L;
            return 3_600_000L;
        }

        public static string CharmShortName(int id) => id switch
        {
            213 => "Trí tuệ",
            214 => "Mạnh mẽ",
            215 => "Da trâu",
            216 => "Oai hùng",
            217 => "Bất tử",
            218 => "Dẻo dai",
            219 => "Thu hút",
            671 => "TT x3",
            672 => "TT x4",
            _ => "#" + id
        };

        public static string FormatRemainShort(long remMs)
        {
            if (remMs <= 0L) return "0s";
            long sec = remMs / 1000L;
            if (sec < 60L) return sec + "s";
            long min = sec / 60L;
            if (min < 60L) return min + "p";
            long hr = min / 60L;
            long rMin = min % 60L;
            if (hr < 24L) return rMin > 0 ? $"{hr}h{rMin:00}p" : $"{hr}h";
            long day = hr / 24L;
            long rHr = hr % 24L;
            return rHr > 0 ? $"{day}n{rHr}h" : $"{day}n";
        }

        public static string BuildCharmProfileKey(UpSmProfile prof)
        {
            if (prof == null || !prof.AutoBuyCharm || prof.CharmIDs == null || prof.CharmIDs.Count == 0)
                return "off";
            var ids = new List<int>(prof.CharmIDs);
            ids.Sort();
            return $"{(prof.CharmDuration ?? "1h").Trim().ToLowerInvariant()}|{string.Join(",", ids)}";
        }

        public void OnDisconnected()
        {
            freeSessionStartMs = 0;
            freeLastActMs = 0;
            freeMenuMisses = 0;
            FinishBuySession(clearShopPanel: false);
        }

        private bool TryDismissBlockingPopup(long nowMs, ref long lastActMs)
        {
            if (GameCanvas.menu != null && GameCanvas.menu.showMenu) return false;
            ChatPopup cp = ChatPopup.serverChatPopUp ?? ChatPopup.currChatPopup;
            if (cp == null) return false;
            if (cp.says != null && cp.says.Length > 0)
                OnServerFeedback(string.Join(" ", cp.says));
            if (nowMs - lastActMs >= 450L)
            {
                lastActMs = nowMs;
                ChatPopup.performDelay = 0;
                if (cp.cmdNextLine != null) cp.cmdNextLine.performAction();
                else if (cp.cmdMsg2 != null) cp.cmdMsg2.performAction();
                else if (cp.cmdMsg1 != null && cp.cmdMsg1.idAction != 1000) cp.cmdMsg1.performAction();
                else { ChatPopup.currChatPopup = null; ChatPopup.serverChatPopUp = null; Char.isLockKey = false; }
            }
            return true;
        }

        public void Reset()
        {
            freeSessionStartMs = 0;
            freeLastActMs = 0;
            freeMenuMisses = 0;
            FinishBuySession(clearShopPanel: false);
            nextBuyCheckAtMs = 0;
            lastNoBuySpendable = -1;
            lastNoBuyMinActiveExpUnix = 0;
        }

        /// <summary>Chỉ reset lịch kiểm tra khi cấu hình Bùa thực sự thay đổi (lưu setting khác KHÔNG gây chạy lại).</summary>
        public void OnProfileChanged(UpSmProfile prof = null)
        {
            if (prof == null) return;
            string key = BuildCharmProfileKey(prof);
            if (string.Equals(key, lastCharmProfileKey, StringComparison.Ordinal))
                return;
            lastCharmProfileKey = key;
            FinishBuySession(clearShopPanel: false);
            nextBuyCheckAtMs = 0;
            lastNoBuySpendable = -1;
            lastNoBuyMinActiveExpUnix = 0;
        }

        public void ApplySyncedExpiries(Dictionary<int, long> synced, long nowUnixMs)
        {
            if (synced == null || synced.Count == 0) return;
            foreach (var kv in synced)
            {
                if (kv.Value <= nowUnixMs + 30_000L) continue;
                if (!charmExpiryUnixMs.TryGetValue(kv.Key, out long cur) || kv.Value > cur)
                    charmExpiryUnixMs[kv.Key] = kv.Value;
            }
        }

        public bool IsCharmActive(int charmId, long nowUnixMs)
            => charmExpiryUnixMs.TryGetValue(charmId, out long exp) && exp > nowUnixMs + 1_000L;

        public Dictionary<int, long> GetActiveExpiriesCopy(long nowUnixMs)
        {
            var res = new Dictionary<int, long>();
            foreach (var kv in charmExpiryUnixMs)
                if (kv.Value > nowUnixMs + 1_000L)
                    res[kv.Key] = kv.Value;
            return res;
        }

        public string FormatCharmSummary(long nowUnixMs)
        {
            var items = new List<KeyValuePair<int, long>>();
            foreach (var kv in charmExpiryUnixMs)
                if (kv.Value > nowUnixMs + 1_000L)
                    items.Add(kv);
            if (items.Count == 0) return "";
            items.Sort((a, b) => a.Key.CompareTo(b.Key));
            var parts = new List<string>(items.Count);
            for (int i = 0; i < items.Count; i++)
                parts.Add($"{CharmShortName(items[i].Key)} {FormatRemainShort(items[i].Value - nowUnixMs)}");
            return string.Join(" · ", parts);
        }

        /// <summary>Hiển thị trực tiếp đếm ngược thời gian Bùa trên màn hình game bằng GameScr.textTime chuẩn NRO.</summary>
        public void SyncInGameCharmHud(long nowMs, long nowUnixMs)
        {
            if (nowMs - lastHudSyncMs < 1_000L || GameScr.textTime == null) return;
            lastHudSyncMs = nowMs;
            var active = new List<KeyValuePair<int, long>>();
            foreach (var kv in charmExpiryUnixMs)
                if (kv.Value > nowUnixMs + 1_000L)
                    active.Add(kv);
            active.Sort((a, b) => a.Key.CompareTo(b.Key));

            int count = System.Math.Min(active.Count, MaxHudSlots);
            for (int i = 0; i < MaxHudSlots; i++)
            {
                sbyte slotId = (sbyte)(HudBaseId - i);
                ItemTime existing = ItemTime.getMessageById(slotId);
                if (i < count)
                {
                    string label = $"Bùa {CharmShortName(active[i].Key)}: {FormatRemainShort(active[i].Value - nowUnixMs)}";
                    if (existing != null) existing.initTimeText(slotId, label, -1);
                    else
                    {
                        var it = new ItemTime();
                        it.initTimeText(slotId, label, -1);
                        GameScr.textTime.addElement(it);
                    }
                }
                else if (existing != null)
                {
                    GameScr.textTime.removeElement(existing);
                }
            }
        }

        public void OnServerFeedback(string text)
        {
            if (string.IsNullOrWhiteSpace(text)) return;
            string f = ModConfig.Fold(text);
            if ((f.Contains("bua", StringComparison.Ordinal) && (f.Contains("danhan", StringComparison.Ordinal)
                    || f.Contains("ngaunhien", StringComparison.Ordinal) || f.Contains("thuong", StringComparison.Ordinal)))
                || (f.Contains("nhanduoc", StringComparison.Ordinal) && f.Contains("bua", StringComparison.Ordinal)))
            {
                freeCharmDoneDay = TodayKey();
                freeSessionStartMs = 0;
                int freeId = DetectCharmIdFromText(f);
                if (freeId > 0) AddCharmDuration(freeId, 3_600_000L, NowUnixMs());
            }
        }

        public static int DetectCharmIdFromText(string folded)
        {
            if (string.IsNullOrEmpty(folded) || !folded.Contains("bua", StringComparison.Ordinal)) return 0;
            if (folded.Contains("trituex4", StringComparison.Ordinal)) return 672;
            if (folded.Contains("trituex3", StringComparison.Ordinal)) return 671;
            if (folded.Contains("tritue", StringComparison.Ordinal)) return 213;
            if (folded.Contains("manhme", StringComparison.Ordinal)) return 214;
            if (folded.Contains("datrau", StringComparison.Ordinal)) return 215;
            if (folded.Contains("oaihung", StringComparison.Ordinal)) return 216;
            if (folded.Contains("battu", StringComparison.Ordinal)) return 217;
            if (folded.Contains("deodai", StringComparison.Ordinal)) return 218;
            if (folded.Contains("thuhut", StringComparison.Ordinal)) return 219;
            return 0;
        }

        private void AddCharmDuration(int charmId, long addMs, long nowUnixMs)
        {
            long baseExp = charmExpiryUnixMs.TryGetValue(charmId, out long cur) && cur > nowUnixMs ? cur : nowUnixMs;
            charmExpiryUnixMs[charmId] = baseExp + addMs;
        }

        /// <summary>Bảng giá ngọc chuẩn TeaMobi cho shop Bùa Bà Hạt Mít (1h / 8h / 1m) để KHÔNG bao giờ chạy về shop khi chưa đủ ngọc.</summary>
        public static int DefaultCharmGemCost(int charmId, string duration)
        {
            int cost1h = charmId switch
            {
                213 => 5,  // Trí Tuệ
                214 => 5,  // Mạnh Mẽ
                215 => 3,  // Da Trâu
                216 => 7,  // Oai Hùng
                217 => 7,  // Bất Tử
                218 => 1,  // Dẻo Dai
                219 => 5,  // Thu Hút
                671 => 10, // Trí Tuệ x3
                672 => 15, // Trí Tuệ x4
                _ => 5
            };
            string d = (duration ?? "1h").Trim().ToLowerInvariant();
            if (d == "1m") return cost1h * 20;
            if (d == "8h") return cost1h * 5;
            return cost1h;
        }

        /// <summary>Kiểm tra có thực sự cần chạy sang Bà Hạt Mít hay mọi bùa chọn đều đang còn hạn / thiếu ngọc.</summary>
        public bool NeedsShopVisitNow(UpSmProfile prof, int spendable, long nowUnixMs)
        {
            if (prof == null || !prof.AutoBuyCharm || prof.CharmIDs == null || prof.CharmIDs.Count == 0 || spendable < 1)
                return false;
            // Nếu lần gần nhất ghé shop không mua được bùa nào (hết ngọc / không đủ mua):
            // KHÔNG BAO GIỜ chạy về check lại cho tới khi ngọc tăng thêm HOẶC có bùa đang hoạt động mới hết hạn!
            if (lastNoBuySpendable >= 0 && spendable <= lastNoBuySpendable)
            {
                if (lastNoBuyMinActiveExpUnix <= 0 || nowUnixMs < lastNoBuyMinActiveExpUnix - RenewThresholdMs)
                    return false;
            }
            for (int i = 0; i < prof.CharmIDs.Count; i++)
            {
                int cid = prof.CharmIDs[i];
                if (charmExpiryUnixMs.TryGetValue(cid, out long exp) && exp - nowUnixMs > RenewThresholdMs)
                    continue;
                int needCost = charmCostById.TryGetValue(cid, out int knownCost) && knownCost > 0
                    ? knownCost
                    : DefaultCharmGemCost(cid, prof.CharmDuration);
                if (spendable < needCost)
                    continue;
                return true;
            }
            return false;
        }

        private void RecordNoBuyLock(UpSmProfile prof, int spendable, long nowUnixMs)
        {
            lastNoBuySpendable = System.Math.Max(0, spendable);
            long minActiveExp = 0L;
            if (prof?.CharmIDs != null)
            {
                for (int i = 0; i < prof.CharmIDs.Count; i++)
                {
                    if (charmExpiryUnixMs.TryGetValue(prof.CharmIDs[i], out long exp) && exp - nowUnixMs > RenewThresholdMs)
                    {
                        if (minActiveExp == 0L || exp < minActiveExp) minActiveExp = exp;
                    }
                }
            }
            lastNoBuyMinActiveExpUnix = minActiveExp;
        }

        private void RecordShopSnapshot(Char me, long nowUnixMs)
        {
            Item[][] shop = me?.arrItemShop;
            if (shop == null) return;
            for (int t = 0; t < shop.Length; t++)
            {
                Item[] tab = shop[t];
                if (tab == null) continue;
                for (int i = 0; i < tab.Length; i++)
                {
                    Item it = tab[i];
                    if (it?.template == null) continue;
                    int cid = it.template.id;
                    if (!IsCharmTemplateId(cid)) continue;
                    int cost = it.buyGold > 0 ? it.buyGold : (it.buyGoldLock > 0 ? it.buyGoldLock : (it.isBuySpec ? it.buySpec : 0));
                    if (cost > 0) charmCostById[cid] = cost;
                    long rem = GetItemCharmRemainMs(it);
                    if (rem > 0L) charmExpiryUnixMs[cid] = nowUnixMs + rem;
                    else charmExpiryUnixMs.Remove(cid);
                }
            }
        }

        private static bool IsCharmTemplateId(int id)
            => (id >= 213 && id <= 219) || id == 671 || id == 672;

        private static List<string> ReadCurrentMenuOptions()
        {
            var list = new List<string>();
            if (GameCanvas.menu == null || !GameCanvas.menu.showMenu || GameCanvas.menu.menuItems == null)
                return list;
            for (int i = 0; i < GameCanvas.menu.menuItems.size(); i++)
                list.Add(GameOps.GetCommandText(GameCanvas.menu.menuItems.elementAt(i) as Command) ?? "");
            return list;
        }

        private static Npc FindBaHatMit()
        {
            Npc n = GameOps.FindNpc(BaHatMitNpcId);
            if (n != null) return n;
            if (GameScr.vNpc == null) return null;
            for (int i = 0; i < GameScr.vNpc.size(); i++)
            {
                Npc cand = GameScr.vNpc.elementAt(i) as Npc;
                if (cand?.template?.name != null && ModConfig.Fold(cand.template.name).Contains("hatmit", StringComparison.Ordinal))
                    return cand;
            }
            return null;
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
                    if (tab[i]?.template != null && tab[i].template.id == templateId)
                        return tab[i];
            }
            return null;
        }

        private static bool HasAnyShopItem(Char me)
        {
            Item[][] shop = me?.arrItemShop;
            if (shop == null) return false;
            for (int t = 0; t < shop.Length; t++)
                if (shop[t] != null && shop[t].Length > 0) return true;
            return false;
        }

        public bool TryOpportunisticFreeCharm(Char me, long nowMs, Action<string, string> setStatus, Action<string> logEvent)
        {
            if (me == null || GameOps.IsDead || Char.ischangingMap || buyActive) return false;
            if (IsFreeCharmDoneToday()) return false;
            if (TileMap.mapID != BaHatMitMapForGender(me.cgender))
            {
                freeSessionStartMs = 0;
                return false;
            }
            Npc npc = FindBaHatMit();
            if (npc == null) return false;

            if (freeSessionStartMs == 0) { freeSessionStartMs = nowMs; freeMenuMisses = 0; }
            if (nowMs - freeSessionStartMs > FreeClaimTimeoutMs)
            {
                freeCharmDoneDay = TodayKey();
                freeSessionStartMs = 0;
                return false;
            }

            if (TryDismissBlockingPopup(nowMs, ref freeLastActMs))
            {
                setStatus?.Invoke("BUFF", "Đóng thoại Bà Hạt Mít...");
                return true;
            }

            if (GameCanvas.menu != null && GameCanvas.menu.showMenu)
            {
                if (nowMs - freeLastActMs < 550L)
                {
                    setStatus?.Invoke("BUFF", "Tiện tay nhận Bùa 1h miễn phí...");
                    return true;
                }
                freeLastActMs = nowMs;
                var opts = ReadCurrentMenuOptions();
                int idx = PickFreeCharmMenuOption(opts);
                if (idx >= 0)
                {
                    GameOps.SelectMenuIndex(idx);
                    freeCharmDoneDay = TodayKey();
                    freeSessionStartMs = 0;
                    logEvent?.Invoke("Tiện tay nhận Bùa 1 giờ miễn phí tại Bà Hạt Mít");
                    setStatus?.Invoke("BUFF", "Đã nhận Bùa 1h miễn phí!");
                    return true;
                }
                freeMenuMisses++;
                GameCanvas.menu.doCloseMenu();
                if (freeMenuMisses >= 2) { freeCharmDoneDay = TodayKey(); freeSessionStartMs = 0; return false; }
                return true;
            }

            if (nowMs - freeLastActMs >= 1000L && GameOps.ApproachAndOpenNpc(npc))
                freeLastActMs = nowMs;
            setStatus?.Invoke("BUFF", "Ghé Bà Hạt Mít nhận Bùa 1h miễn phí...");
            return true;
        }

        public bool AbortTimedOutTravelIfNeeded(long nowMs, Action<string> logEvent)
        {
            if (!buyActive || buyArrivedMs > 0 || nowMs - buyTravelStartMs <= TravelTimeoutMs)
                return false;
            nextBuyCheckAtMs = nowMs + 900_000L;
            logEvent?.Invoke("Đi Bà Hạt Mít mua bùa quá 60s -> thử lại sau 15p");
            FinishBuySession(clearShopPanel: true);
            return true;
        }

        public void AbortOnLockedMap(long nowMs)
        {
            if (!buyActive) return;
            nextBuyCheckAtMs = nowMs + 180_000L;
            FinishBuySession(clearShopPanel: true);
        }

        public bool HandleAutoBuyCharm(Char me, UpSmProfile prof, long nowMs, Action<string, string> setStatus, Action<string> logEvent, UpSmSurvival survival = null)
        {
            if (me == null || prof == null || GameOps.IsDead) return false;
            if (!prof.AutoBuyCharm || prof.CharmIDs == null || prof.CharmIDs.Count == 0)
            {
                if (buyActive) FinishBuySession(clearShopPanel: true);
                return false;
            }
            if (string.IsNullOrEmpty(lastCharmProfileKey))
                lastCharmProfileKey = BuildCharmProfileKey(prof);

            long nowUnix = NowUnixMs();
            int availGems = UpSmBuffAndFlag.GetAvailableGems(me);
            int spendable = availGems - System.Math.Max(0, prof.MinGemKeep);
            int tid = UpSmQuest.GetCurrentTaskId(me);
            int targetMap = BaHatMitMapForGender(me.cgender);
            bool mapReady = UpSmDailyDb.IsMapAccessibleForTask(targetMap, tid)
                && (survival == null || !survival.IsMapLocked(targetMap, tid));
            if (!mapReady)
            {
                if (buyActive) FinishBuySession(clearShopPanel: true);
                return false;
            }

            if (!buyActive)
            {
                if (nowMs < nextBuyCheckAtMs || !NeedsShopVisitNow(prof, spendable, nowUnix))
                    return false;
                buyActive = true;
                buyTravelStartMs = nowMs;
                buyArrivedMs = 0;
                buyShopOpenedMs = 0;
                buyLastActMs = 0;
                buyCursor = 0;
                buyCount = 0;
                me.arrItemShop = null;
            }

            bool travelExpired = buyArrivedMs == 0 && nowMs - buyTravelStartMs > TravelTimeoutMs;
            bool shopExpired = buyArrivedMs > 0 && nowMs - buyArrivedMs > ShopTimeoutMs;
            if (travelExpired || shopExpired || spendable < 1)
            {
                nextBuyCheckAtMs = nowMs + 900_000L;
                if (travelExpired || shopExpired)
                    logEvent?.Invoke("Mua bùa Bà Hạt Mít hết thời gian -> thử lại sau 15p");
                FinishBuySession(clearShopPanel: true);
                return false;
            }

            if (TileMap.mapID != targetMap)
            {
                buyArrivedMs = 0;
                buyShopOpenedMs = 0;
                if (!MapRouter.Instance.IsBusy || MapRouter.Instance.TargetMapId != targetMap)
                    MapRouter.Instance.GoTo(targetMap);
                setStatus?.Invoke("BUFF", $"Đi Bà Hạt Mít mua Bùa ({prof.CharmDuration})...");
                return true;
            }

            if (buyArrivedMs == 0) buyArrivedMs = nowMs;

            bool shopOpen = GameCanvas.panel != null && GameCanvas.panel.isShow
                && GameCanvas.panel.type == Panel.TYPE_SHOP && GameCanvas.panel.typeShop == 0;
            if (shopOpen)
            {
                if (buyShopOpenedMs == 0) buyShopOpenedMs = nowMs;
                if (!HasAnyShopItem(me))
                {
                    if (nowMs - buyShopOpenedMs < ShopPopulateWaitMs)
                    {
                        setStatus?.Invoke("BUFF", "Chờ tải Cửa hàng Bùa...");
                        return true;
                    }
                    nextBuyCheckAtMs = nowMs + 900_000L;
                    FinishBuySession(clearShopPanel: true);
                    return false;
                }

                // Xác minh đúng shop thời hạn (1h/8h/1m) trước khi ghi giá & mua (chặn mua nhầm Bùa 8h làm nhiễm độc charmCostById)
                if (buyCursor == 0)
                {
                    Item i218 = FindShopItem(me, 218), i214 = FindShopItem(me, 214);
                    int c218 = i218 != null ? (i218.buyGold > 0 ? i218.buyGold : i218.buyGoldLock) : 0;
                    int c214 = i214 != null ? (i214.buyGold > 0 ? i214.buyGold : i214.buyGoldLock) : 0;
                    string tabTxt = GameCanvas.panel?.shopTabName != null && GameCanvas.panel.shopTabName.Length > 0 && GameCanvas.panel.shopTabName[0] != null
                        ? string.Join(" ", GameCanvas.panel.shopTabName[0]) : "";
                    if (!IsCharmShopMatchingDurationPure(prof.CharmDuration, tabTxt, c218, c214))
                    {
                        GameCanvas.panel.hide(); me.arrItemShop = null; buyShopOpenedMs = 0; buyLastActMs = nowMs;
                        setStatus?.Invoke("BUFF", $"Đóng nhầm shop Bùa, mở lại {prof.CharmDuration}...");
                        return true;
                    }
                    RecordShopSnapshot(me, nowUnix);
                }

                if (nowMs - buyLastActMs < 1100L)
                {
                    setStatus?.Invoke("BUFF", $"Đang mua Bùa ({buyCursor}/{prof.CharmIDs.Count})...");
                    return true;
                }

                long durMs = DurationToMs(prof.CharmDuration);
                while (buyCursor < prof.CharmIDs.Count)
                {
                    int cid = prof.CharmIDs[buyCursor];
                    Item it = FindShopItem(me, cid);
                    if (it == null) { buyCursor++; continue; }
                    long rem = GetItemCharmRemainMs(it);
                    if (rem > RenewThresholdMs)
                    {
                        charmExpiryUnixMs[cid] = nowUnix + rem;
                        buyCursor++;
                        continue;
                    }
                    int cost = it.buyGold > 0 ? it.buyGold : (it.buyGoldLock > 0 ? it.buyGoldLock : (it.isBuySpec ? it.buySpec : 1));
                    if (cost > 0) charmCostById[cid] = cost;
                    if (spendable < cost) { buyCursor++; continue; }
                    if (!ActionGate.TryPass(ActionChannel.Item, nowMs))
                    {
                        setStatus?.Invoke("BUFF", $"Đang mua Bùa {CharmShortName(cid)}...");
                        return true;
                    }
                    buyLastActMs = nowMs;
                    buyCursor++;
                    buyCount++;
                    sbyte buyType = it.isBuySpec ? (sbyte)3 : (sbyte)1;
                    Service.gI().buyItem(buyType, cid, 0);
                    AddCharmDuration(cid, durMs, nowUnix);
                    logEvent?.Invoke($"Mua Bùa {CharmShortName(cid)} ({prof.CharmDuration}, {cost} ngọc) tại Bà Hạt Mít");
                    setStatus?.Invoke("BUFF", $"Đã mua Bùa {CharmShortName(cid)}!");
                    return true;
                }

                // Đã mua xong -> mở khóa bình thường; không mua được bùa nào -> khóa tuyệt đối theo mức ngọc hiện tại (không quay lại check lặp!)
                if (buyCount > 0)
                {
                    lastNoBuySpendable = -1;
                    lastNoBuyMinActiveExpUnix = 0;
                    nextBuyCheckAtMs = nowMs + 60_000L;
                }
                else
                {
                    RecordNoBuyLock(prof, spendable, nowUnix);
                    nextBuyCheckAtMs = nowMs + 300_000L;
                }
                FinishBuySession(clearShopPanel: true);
                return false;
            }

            if (TryDismissBlockingPopup(nowMs, ref buyLastActMs))
            {
                setStatus?.Invoke("BUFF", "Đóng thoại Bà Hạt Mít...");
                return true;
            }

            if (GameCanvas.menu != null && GameCanvas.menu.showMenu)
            {
                if (nowMs - buyLastActMs < 550L)
                {
                    setStatus?.Invoke("BUFF", "Mở Cửa hàng Bùa...");
                    return true;
                }
                buyLastActMs = nowMs;
                var opts = ReadCurrentMenuOptions();
                bool isDurationSubmenu = PickCharmBuyMenuOption(opts, "8h") >= 0 || PickCharmBuyMenuOption(opts, "1m") >= 0;
                if (!isDurationSubmenu && !IsFreeCharmDoneToday())
                {
                    int freeIdx = PickFreeCharmMenuOption(opts);
                    if (freeIdx >= 0)
                    {
                        GameOps.SelectMenuIndex(freeIdx);
                        freeCharmDoneDay = TodayKey();
                        logEvent?.Invoke("Tiện tay nhận Bùa 1 giờ miễn phí trước khi mua bùa");
                        setStatus?.Invoke("BUFF", "Nhận Bùa 1h miễn phí...");
                        return true;
                    }
                    freeCharmDoneDay = TodayKey();
                }
                int buyIdx = PickCharmBuyMenuOption(opts, prof.CharmDuration);
                if (buyIdx >= 0)
                {
                    if (ModConfig.Fold(opts[buyIdx]).Contains("gio", StringComparison.Ordinal)
                        || ModConfig.Fold(opts[buyIdx]).Contains("thang", StringComparison.Ordinal))
                        me.arrItemShop = null;
                    GameOps.SelectMenuIndex(buyIdx);
                }
                else GameCanvas.menu.doCloseMenu();
                setStatus?.Invoke("BUFF", $"Chọn mục Bùa {prof.CharmDuration}...");
                return true;
            }

            Npc npc = FindBaHatMit();
            if (npc != null && nowMs - buyLastActMs >= 1000L && GameOps.ApproachAndOpenNpc(npc))
                buyLastActMs = nowMs;
            setStatus?.Invoke("BUFF", "Gặp Bà Hạt Mít mua Bùa...");
            return true;
        }

        private void FinishBuySession(bool clearShopPanel)
        {
            if (buyActive && MapRouter.Instance.IsBusy)
            {
                int map = TileMap.mapID;
                if (MapRouter.Instance.TargetMapId >= 42 && MapRouter.Instance.TargetMapId <= 44 && map != MapRouter.Instance.TargetMapId)
                    MapRouter.Instance.Cancel();
            }
            buyActive = false;
            buyTravelStartMs = 0;
            buyArrivedMs = 0;
            buyShopOpenedMs = 0;
            buyLastActMs = 0;
            buyCursor = 0;
            buyCount = 0;
            if (clearShopPanel && GameCanvas.panel != null && GameCanvas.panel.isShow && GameCanvas.panel.type == Panel.TYPE_SHOP)
                GameCanvas.panel.hide();
        }
    }
}
