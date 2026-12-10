using System;
using System.Collections.Generic;
using Mod.Core;
using ModKit;

namespace Mod.UpSm
{
    /// <summary>
    /// Quản lý trọn vòng đời Skill 3 theo hành tinh chuẩn TeaMobi v250 (1-1 với Rust bot/skill3.rs):
    /// - TĐ (gender=0, Thái Dương Hạ San ID 6): BỎ QUA TUYỆT ĐỐI (không học, không xác nhận, không gắn, không dùng).
    /// - NM (gender=1, Trị thương ID 7): tự học sách + tự bấm Có + tự gắn Ô 3 + tự buff lên bản thân (2 pha selectSkill(7) -> 500ms -> 4 byte cmd -60 charID).
    /// - XD (gender=2, Tái tạo năng lượng ID 8): tự học sách + tự bấm Có + tự gắn Ô 3 + tự gồng (1->2->3) khi HP hoặc KI dưới ngưỡng (mặc định 30%).
    /// </summary>
    public sealed class UpSmSkill3
    {
        public const int SkillTdhs = 6;
        public const int SkillTriThuong = 7;
        public const int SkillTtnl = 8;

        public const long TtnlTickIntervalMs = 1000L;
        public const long TtnlMaxDurationMs = 11_500L;
        public const long NamekArmDelayMs = 500L;
        public const long NamekPostHealHoldMs = 200L;
        public const long NamekVerifyDelayMs = 1800L;

        private long lastBookScanAtMs;
        private long lastAttachAtMs;
        private int loggedAttachedSkillId = -1;
        private readonly Dictionary<int, long> bookCooldownUntilMs = new Dictionary<int, long>();
        private readonly Dictionary<int, int> bookAttempts = new Dictionary<int, int>();
        private int lastLearnedSkill3Lv;

        private bool chargingTtnl;
        private long chargeStartedAtMs;
        private long chargeStartHp;
        private long chargeStartMp;
        private long lastTtnlStopAtMs;
        private int chargeMapId = -1;
        private long ttnlKiteStartedAtMs;

        public readonly struct HealCandidate
        {
            public readonly int CharId;
            public readonly string Name;
            public readonly int ClanId;
            public readonly int CFlag;
            public readonly int TypePk;
            public readonly int X;
            public readonly int Y;
            public readonly long Hp;
            public readonly long HpFull;
            public readonly bool IsDie;

            public HealCandidate(int charId, string name, int clanId, int cFlag, int typePk, int x, int y, long hp, long hpFull, bool isDie)
            {
                CharId = charId; Name = name; ClanId = clanId; CFlag = cFlag; TypePk = typePk;
                X = x; Y = y; Hp = hp; HpFull = hpFull; IsDie = isDie;
            }
        }

        private Skill pendingSelfHealSkill;
        private int pendingHealTargetCharId = -1;
        private string pendingHealTargetName = "";
        private long pendingSelfHealFireAtMs;
        private int pendingHealMapId = -1;
        private long lastSelfHealAtMs;
        private long postHealHoldUntilMs;
        private Skill healVerifySkill;
        private int healVerifyTargetCharId = -1;
        private long healVerifyAtMs;
        private long healPreHp;
        private long healPreMp;
        private bool healRetryUsed;
        private readonly Dictionary<int, long> allyHealBackoffUntilMs = new Dictionary<int, long>();

        public bool IsChargingTtnl => chargingTtnl;
        public bool IsBusy => chargingTtnl || pendingSelfHealSkill != null;

        public void Reset()
        {
            lastBookScanAtMs = 0;
            lastAttachAtMs = 0;
            loggedAttachedSkillId = -1;
            bookCooldownUntilMs.Clear();
            bookAttempts.Clear();
            lastLearnedSkill3Lv = 0;
            allyHealBackoffUntilMs.Clear();
            ResetRuntimeCastState();
            lastSelfHealAtMs = 0;
            lastTtnlStopAtMs = 0;
            healRetryUsed = false;
        }

        public void OnDisconnected()
        {
            ResetRuntimeCastState();
            bookCooldownUntilMs.Clear();
            bookAttempts.Clear();
            loggedAttachedSkillId = -1;
        }

        private void ResetRuntimeCastState()
        {
            chargingTtnl = false;
            chargeStartedAtMs = 0;
            chargeStartHp = 0;
            chargeStartMp = 0;
            chargeMapId = -1;
            pendingSelfHealSkill = null;
            pendingHealTargetCharId = -1;
            pendingHealTargetName = "";
            pendingSelfHealFireAtMs = 0;
            pendingHealMapId = -1;
            postHealHoldUntilMs = 0;
            healVerifySkill = null;
            healVerifyTargetCharId = -1;
            healVerifyAtMs = 0;
        }

        public void AbortCharge(Char me)
        {
            if (chargingTtnl || (me != null && me.isCharge))
            {
                if (me != null) me.isCharge = false;
                if (me != null && !GameOps.IsDead && !Char.ischangingMap)
                    Service.gI().skill_not_focus(3);
                chargingTtnl = false;
                lastTtnlStopAtMs = Environment.TickCount64;
                chargeMapId = -1;
            }
            pendingSelfHealSkill = null;
            pendingSelfHealFireAtMs = 0;
            pendingHealMapId = -1;
            postHealHoldUntilMs = 0;
        }

        /// <summary>Trả ID skill 3 được phép học/dùng theo hành tinh (NM=7, XD=8, TĐ=-1 bỏ qua).</summary>
        public static int GetAllowedSkill3Id(int gender) => gender switch
        {
            1 => SkillTriThuong,
            2 => SkillTtnl,
            _ => -1
        };

        /// <summary>Phân loại tên sách Skill 3 (6=TĐHS, 7=Trị thương, 8=TTNL, -1=không phải sách Skill 3).</summary>
        public static int ClassifySkill3BookName(string itemName)
        {
            string f = ModConfig.Fold(itemName ?? "");
            if (f.Length == 0) return -1;
            if (f.Contains("thaiduonghasan", StringComparison.Ordinal)) return SkillTdhs;
            if (f.Contains("trithuong", StringComparison.Ordinal)) return SkillTriThuong;
            if (f.Contains("taitaonangluong", StringComparison.Ordinal)) return SkillTtnl;
            return -1;
        }

        /// <summary>Pure gate kiểm tra có được phép học sách kỹ năng này không (TĐHS luôn false).</summary>
        public static bool ShouldLearnSkillBook(bool autoEquipGear, bool autoSkill3, int charGender, string itemName)
        {
            int sk3 = ClassifySkill3BookName(itemName);
            if (sk3 == SkillTdhs) return false;
            if (sk3 == SkillTriThuong) return autoSkill3 && charGender == 1;
            if (sk3 == SkillTtnl) return autoSkill3 && charGender == 2;
            return autoEquipGear;
        }

        /// <summary>Pure matcher cho MsgDlg xác nhận học Skill 3 ("Bạn có chắc muốn dùng Tái tạo năng lượng lv1 ?").</summary>
        public static bool IsSkill3ConfirmText(string text, bool autoSkill3, int charGender)
        {
            string f = ModConfig.Fold(text ?? "");
            bool hasVerb = f.Contains("cochacmuondung", StringComparison.Ordinal)
                || f.Contains("muonhoc", StringComparison.Ordinal)
                || f.Contains("sudung", StringComparison.Ordinal);
            if (!hasVerb) return false;
            if (f.Contains("thaiduonghasan", StringComparison.Ordinal)) return false;
            if (!autoSkill3) return false;
            if (charGender == 1 && f.Contains("trithuong", StringComparison.Ordinal)) return true;
            if (charGender == 2 && f.Contains("taitaonangluong", StringComparison.Ordinal)) return true;
            return false;
        }

        public static long ComputeBookRetryCooldownMs(int attemptNum)
            => attemptNum <= 1 ? 25000L : (attemptNum == 2 ? 120000L : 300000L);

        public static bool IsForbiddenTdSkill3ConfirmText(string text)
        {
            string f = ModConfig.Fold(text ?? "");
            return f.Contains("cochacmuondung", StringComparison.Ordinal)
                && f.Contains("thaiduonghasan", StringComparison.Ordinal);
        }

        public static int ExtractBookLevel(string itemName)
        {
            string f = ModConfig.Fold(itemName ?? "");
            int idx = f.LastIndexOf("lv", StringComparison.Ordinal);
            if (idx >= 0 && idx + 2 < f.Length)
            {
                int val = 0;
                for (int i = idx + 2; i < f.Length && char.IsDigit(f[i]); i++)
                    val = val * 10 + (f[i] - '0');
                if (val > 0) return val;
            }
            return 1;
        }

        /// <summary>Chọn ô gắn Skill 3 trên thanh phím 0..9: ưu tiên Ô 3 (index 2), rồi ô trống đầu tiên; đã gắn trả -1.</summary>
        public static int PickHotbarSlotForSkill3(IReadOnlyList<int> currentSlotIds, int skill3Id)
        {
            if (currentSlotIds == null || skill3Id < 0) return -1;
            int n = System.Math.Min(10, currentSlotIds.Count);
            for (int i = 0; i < n; i++)
                if (currentSlotIds[i] == skill3Id) return -1;
            if (n > 2 && currentSlotIds[2] < 0) return 2;
            for (int i = 0; i < n; i++)
                if (currentSlotIds[i] < 0) return i;
            return -1;
        }

        public static int NormalizeThresholdPct(int rawPct)
            => System.Math.Clamp(rawPct > 0 ? rawPct : 30, 10, 95);

        /// <summary>Xayda (gender=2): tự dùng TTNL khi HP hoặc KI nhỏ hơn ngưỡng % (mặc định 30%).</summary>
        public static bool ShouldStartXaydaTtnl(bool autoSkill3, int gender, long hp, long hpFull, long mp, long mpFull, int thresholdPct)
        {
            if (!autoSkill3 || gender != 2 || hp <= 0 || hpFull <= 0 || mpFull <= 0) return false;
            int pct = NormalizeThresholdPct(thresholdPct);
            return hp * 100L < hpFull * pct || mp * 100L < mpFull * pct;
        }

        public static bool ShouldStopXaydaTtnl(long hp, long hpFull, long mp, long mpFull, long elapsedMs)
        {
            if (elapsedMs >= TtnlMaxDurationMs) return true;
            return hpFull > 0 && mpFull > 0 && hp * 100L >= hpFull * 95L && mp * 100L >= mpFull * 95L;
        }

        /// <summary>Namek (gender=1): tự buff Trị thương lên bản thân khi HP hoặc KI thấp (chủ động <= max(ngưỡng, 65)% để luôn còn KI cast).</summary>
        public static bool ShouldCastNamekSelfHeal(bool autoSkill3, int gender, long hp, long hpFull, long mp, long mpFull, int thresholdPct)
        {
            if (!autoSkill3 || gender != 1 || hp <= 0 || hpFull <= 0 || mpFull <= 0) return false;
            int effPct = System.Math.Max(NormalizeThresholdPct(thresholdPct), 65);
            return hp * 100L <= hpFull * effPct || mp * 100L <= mpFull * effPct;
        }

        /// <summary>Kiểm tra cờ PK &amp; tư cách đồng đội hợp lệ cho Namek Trị thương (khớp canHsPlayer + test sống sv7).</summary>
        public static bool IsFriendlyHealCandidatePure(int meCharId, int meClanId, int meFlag, bool groupFarmEnabled, HealCandidate c)
        {
            if (c.CharId <= 0 || c.CharId == meCharId || string.IsNullOrWhiteSpace(c.Name)) return false;
            if (c.Name[0] == '$' || c.Name[0] == '#') return false;
            if (c.TypePk == 5 || c.TypePk == 3) return false;
            if (meFlag == 0) { if (c.CFlag != 0) return false; }
            else if (c.CFlag != 0 && c.CFlag != meFlag) return false;
            bool sameClan = meClanId > 0 && c.ClanId == meClanId;
            if (meClanId > 0) return sameClan;
            return groupFarmEnabled && meFlag != 8 && c.CFlag != 8 && meFlag == c.CFlag;
        }

        /// <summary>
        /// Chọn mục tiêu Namek Trị thương tốt nhất:
        /// - Ưu tiên 1: Hồi sinh đồng đội chết (isDie || hp &lt;= 0)
        /// - Ưu tiên 2: Buff đồng đội yếu máu (&lt;= teamPct%). Nếu Trị thương Lv2+ (AOE), ưu tiên mục tiêu có nhiều đồng đội cần buff đứng gần trong bán kính dx!
        /// - Ưu tiên 3: Tự buff bản thân (hoặc đồng thời tự hồi vì Trị thương cast vào đồng đội cũng tự hồi bản thân).
        /// </summary>
        public static int PickNamekHealTargetPure(
            int meCharId, int meClanId, int meFlag, int meX, int meY,
            long meHp, long meHpFull, long meMp, long meMpFull,
            int skillLevel, int skillDx,
            bool autoSkill3, bool nmHealTeam, bool groupFarmEnabled,
            int selfPct, int teamPct,
            IReadOnlyList<HealCandidate> candidates,
            IReadOnlyDictionary<int, long> backoffUntilMs,
            long nowMs)
        {
            if (!autoSkill3 || meHp <= 0 || meHpFull <= 0 || meMpFull <= 0) return -1;
            int effTeamPct = System.Math.Clamp(teamPct > 0 ? teamPct : 55, 15, 95);
            int aoeRadius = System.Math.Max(120, skillDx);
            bool hasAoe = skillLevel >= 2;

            if (nmHealTeam && candidates != null && candidates.Count > 0)
            {
                var needy = new List<HealCandidate>(candidates.Count);
                for (int i = 0; i < candidates.Count; i++)
                {
                    HealCandidate c = candidates[i];
                    if (!IsFriendlyHealCandidatePure(meCharId, meClanId, meFlag, groupFarmEnabled, c)) continue;
                    if (backoffUntilMs != null && backoffUntilMs.TryGetValue(c.CharId, out long until) && nowMs < until) continue;
                    bool dead = c.IsDie || c.Hp <= 0;
                    bool lowHp = c.HpFull > 0 && c.Hp * 100L <= c.HpFull * effTeamPct;
                    if (dead || lowHp) needy.Add(c);
                }

                int bestId = -1;
                int bestScore = int.MinValue;
                for (int i = 0; i < needy.Count; i++)
                {
                    HealCandidate c = needy[i];
                    bool dead = c.IsDie || c.Hp <= 0;
                    int hpPct = c.HpFull > 0 ? (int)System.Math.Clamp(c.Hp * 100L / c.HpFull, 0L, 100L) : 0;
                    int score = dead ? 1000 : (500 + (100 - hpPct));
                    if (hasAoe)
                    {
                        int cluster = 0;
                        for (int j = 0; j < needy.Count; j++)
                        {
                            if (i == j) continue;
                            if (System.Math.Abs(c.X - needy[j].X) <= aoeRadius && System.Math.Abs(c.Y - needy[j].Y) <= aoeRadius)
                                cluster++;
                        }
                        score += cluster * 45;
                    }
                    int distPen = (System.Math.Abs(meX - c.X) + System.Math.Abs(meY - c.Y)) / 40;
                    score -= distPen;
                    if (score > bestScore) { bestScore = score; bestId = c.CharId; }
                }
                if (bestId > 0) return bestId;
            }

            if (ShouldCastNamekSelfHeal(autoSkill3, 1, meHp, meHpFull, meMp, meMpFull, selfPct))
                return meCharId;
            return -1;
        }

        public static Skill FindLearnedSkill(Char me, int templateId)
        {
            if (me?.vSkill == null || templateId < 0) return null;
            for (int i = 0; i < me.vSkill.size(); i++)
            {
                if (me.vSkill.elementAt(i) is Skill s && s.template != null && s.template.id == templateId)
                {
                    if (s.template.maxPoint == 0 || s.point >= 1) return s;
                }
            }
            return null;
        }

        private static bool IsSupportSkillReady(Char me, Skill s, long gameNowMs)
        {
            if (me == null || s?.template == null || s.paintCanNotUseSkill) return false;
            if (!UpSmCombatHelper.HasEnoughMp(me, s)) return false;
            long effCd = System.Math.Max(1500L, s.coolDown + 400L);
            return gameNowMs - s.lastTimeUseThisSkill >= effCd;
        }

        /// <summary>Trì hoãn ăn đậu khi Skill 3 sẵn sàng tự hồi (nhưng HP <= 15% vẫn luôn ăn đậu khẩn cấp).</summary>
        public bool ShouldDeferBean(Char me, UpSmProfile prof, long nowMs)
        {
            if (me == null || prof == null || !prof.AutoSkill3 || GameOps.IsDead || TileMap.isOfflineMap()) return false;
            int skId = GetAllowedSkill3Id(me.cgender);
            if (skId < 0) return false;
            if (me.cHPFull > 0 && me.cHP * 100L <= me.cHPFull * 15L) return false;
            if (chargingTtnl || pendingSelfHealSkill != null) return true;
            Skill s = FindLearnedSkill(me, skId);
            if (s == null) return false;
            if (skId == SkillTtnl && (nowMs < lastTtnlStopAtMs
                || (me.cMPFull > 0 && me.cMP * 100L <= me.cMPFull * 8L && nowMs - lastTtnlStopAtMs < 5000L))) return false;
            if (skId == SkillTriThuong && lastSelfHealAtMs > 0 && nowMs - lastSelfHealAtMs < System.Math.Max(1500L, s.coolDown + 500L))
                return false;
            return IsSupportSkillReady(me, s, mSystem.currentTimeMillis());
        }

        public void TickLearnAndAttach(Char me, UpSmProfile prof, long nowMs, long mapEnteredAtMs, Action<string> logEvent)
        {
            if (me == null || prof == null || Char.ischangingMap) return;

            // 1. Luôn xử lý hộp thoại xác nhận dùng sách Skill 3 ngay lập tức (không bị kẹt popup giữa màn)
            if (TryHandleSkill3ConfirmDialog(me, prof)) return;

            int skId = GetAllowedSkill3Id(me.cgender);
            if (!prof.AutoSkill3 || skId < 0) return;

            // 2. Tự học sách Skill 3 trong hành trang (bỏ qua nếu đã học cấp >= sách)
            if (nowMs - lastBookScanAtMs >= 1500L && (GameCanvas.panel == null || !GameCanvas.panel.isShow))
            {
                lastBookScanAtMs = nowMs;
                Item[] bag = me.arrItemBag;
                if (bag != null)
                {
                    Skill learned = FindLearnedSkill(me, skId);
                    int learnedLv = learned != null ? System.Math.Max(1, learned.point) : 0;
                    if (learnedLv > lastLearnedSkill3Lv)
                    {
                        lastLearnedSkill3Lv = learnedLv;
                        bookAttempts.Clear();
                        bookCooldownUntilMs.Clear();
                    }
                    for (int i = 0; i < bag.Length; i++)
                    {
                        Item book = bag[i];
                        if (book?.template == null || book.template.type != 7) continue;
                        if (ClassifySkill3BookName(book.template.name) != skId) continue;
                        if (book.template.gender != 3 && book.template.gender != me.cgender) continue;
                        if (book.template.strRequire > me.cPower) continue;
                        if (ExtractBookLevel(book.template.name) != learnedLv + 1) continue;
                        if (bookCooldownUntilMs.TryGetValue(book.template.id, out long cdUntil) && nowMs < cdUntil) continue;
                        if (!ActionGate.TryPass(ActionChannel.Item, nowMs)) break;

                        int attemptNum = (bookAttempts.TryGetValue(book.template.id, out int prev) ? prev : 0) + 1;
                        bookAttempts[book.template.id] = attemptNum;
                        bookCooldownUntilMs[book.template.id] = nowMs + ComputeBookRetryCooldownMs(attemptNum);
                        if (attemptNum == 1)
                            logEvent?.Invoke($"Tự học Skill 3: {book.template.name}");
                        Service.gI().useItem(0, 1, (sbyte)book.indexUI, -1);
                        return;
                    }
                }
            }

            // 3. Tự gắn Skill 3 đã học vào thanh phím & đồng bộ lên server (cmd -113)
            TryAttachSkill3ToHotbar(me, skId, nowMs, mapEnteredAtMs, logEvent);
        }

        private static bool TryHandleSkill3ConfirmDialog(Char me, UpSmProfile prof)
        {
            if (GameCanvas.currentDialog != GameCanvas.msgdlg || GameCanvas.msgdlg?.info == null) return false;
            string joined = string.Join(" ", GameCanvas.msgdlg.info);
            if (IsForbiddenTdSkill3ConfirmText(joined))
            {
                GameCanvas.msgdlg.right?.performAction();
                return true;
            }
            if (!IsSkill3ConfirmText(joined, prof.AutoSkill3, me.cgender)) return false;
            Command yes = GameCanvas.msgdlg.left ?? GameCanvas.msgdlg.center;
            yes?.performAction();
            return true;
        }

        private void TryAttachSkill3ToHotbar(Char me, int skId, long nowMs, long mapEnteredAtMs, Action<string> logEvent)
        {
            Skill s = FindLearnedSkill(me, skId);
            if (s == null || GameScr.keySkill == null || GameScr.onScreenSkill == null) return;

            bool keyLoaded = HasAnySlot(GameScr.keySkill);
            bool scrLoaded = HasAnySlot(GameScr.onScreenSkill);
            if (!keyLoaded && !scrLoaded && nowMs - mapEnteredAtMs < 3000L) return;

            // Đồng bộ 2 mảng trước khi sửa để không làm mất skill Đấm/Chưởng đang gắn
            if (!keyLoaded && scrLoaded)
                for (int i = 0; i < System.Math.Min(GameScr.keySkill.Length, GameScr.onScreenSkill.Length); i++)
                    GameScr.keySkill[i] = GameScr.onScreenSkill[i];
            else if (!scrLoaded && keyLoaded)
                for (int i = 0; i < System.Math.Min(GameScr.keySkill.Length, GameScr.onScreenSkill.Length); i++)
                    GameScr.onScreenSkill[i] = GameScr.keySkill[i];

            int kIdx = FindSlotIndex(GameScr.keySkill, skId);
            int oIdx = FindSlotIndex(GameScr.onScreenSkill, skId);
            if (kIdx >= 0 && oIdx >= 0) return;

            if (nowMs - lastAttachAtMs < 3500L) return;
            if (!ActionGate.TryPass(ActionChannel.Item, nowMs)) return;

            int slot = kIdx >= 0 ? kIdx : oIdx;
            if (slot < 0)
            {
                int[] ids = new int[10];
                for (int i = 0; i < 10; i++)
                {
                    Skill ks = i < GameScr.keySkill.Length ? GameScr.keySkill[i] : null;
                    Skill os = i < GameScr.onScreenSkill.Length ? GameScr.onScreenSkill[i] : null;
                    ids[i] = ks?.template != null ? ks.template.id : (os?.template != null ? os.template.id : -1);
                }
                slot = PickHotbarSlotForSkill3(ids, skId);
            }
            if (slot < 0 || slot >= GameScr.keySkill.Length || slot >= GameScr.onScreenSkill.Length) return;

            for (int i = 0; i < GameScr.keySkill.Length; i++)
                if (GameScr.keySkill[i]?.template?.id == skId) GameScr.keySkill[i] = null;
            for (int i = 0; i < GameScr.onScreenSkill.Length; i++)
                if (GameScr.onScreenSkill[i]?.template?.id == skId) GameScr.onScreenSkill[i] = null;

            GameScr.keySkill[slot] = s;
            GameScr.onScreenSkill[slot] = s;
            GameScr.gI().saveKeySkillToRMS();
            lastAttachAtMs = nowMs;

            if (loggedAttachedSkillId != skId)
            {
                loggedAttachedSkillId = skId;
                logEvent?.Invoke($"Tự gắn Skill 3 ({s.template.name}) vào Ô {slot + 1}");
            }
        }

        private static bool HasAnySlot(Skill[] arr)
        {
            if (arr == null) return false;
            for (int i = 0; i < arr.Length; i++)
                if (arr[i]?.template != null) return true;
            return false;
        }

        private static int FindSlotIndex(Skill[] arr, int tplId)
        {
            if (arr == null) return -1;
            for (int i = 0; i < arr.Length; i++)
                if (arr[i]?.template != null && arr[i].template.id == tplId) return i;
            return -1;
        }

        public bool TickSupportSkill(Char me, UpSmProfile prof, long nowMs, Action<string, string> setStatus, Action<string> logEvent, bool hasBatTu = false)
        {
            if (me == null || prof == null) return false;
            long gameNowMs = mSystem.currentTimeMillis();
            MaybeVerifyLastHeal(me, nowMs);

            // Pha 2 của Namek tự buff Trị thương (500ms sau selectSkill(7) -> bắn 4 byte cmd -60 charID)
            if (pendingSelfHealSkill != null)
            {
                if (!prof.AutoSkill3 || GameOps.IsDead || Char.ischangingMap || TileMap.isOfflineMap() || TileMap.mapID != pendingHealMapId)
                {
                    pendingSelfHealSkill = null;
                    pendingSelfHealFireAtMs = 0;
                    return false;
                }
                if (nowMs < pendingSelfHealFireAtMs)
                {
                    string lbl = pendingHealTargetCharId == me.charID || string.IsNullOrEmpty(pendingHealTargetName)
                        ? $"Namek tự buff Trị thương (HP {GameOps.HpPercent}% · KI {GameOps.MpPercent}%)"
                        : $"Namek Trị thương đồng đội {pendingHealTargetName}...";
                    setStatus?.Invoke("BUFF", lbl);
                    return true;
                }
                Skill armed = pendingSelfHealSkill;
                int targetCid = pendingHealTargetCharId > 0 ? pendingHealTargetCharId : me.charID;
                string tName = pendingHealTargetName;
                pendingSelfHealSkill = null;
                pendingHealTargetCharId = -1;
                pendingHealTargetName = "";
                pendingSelfHealFireAtMs = 0;
                if (SendNamekHealPacket(me, armed, targetCid, nowMs, gameNowMs))
                {
                    string lbl = targetCid == me.charID || string.IsNullOrEmpty(tName)
                        ? $"Namek tự buff Trị thương (HP {GameOps.HpPercent}% · KI {GameOps.MpPercent}%)"
                        : $"Namek buff Trị thương cho {tName}!";
                    setStatus?.Invoke("BUFF", lbl);
                    return true;
                }
                return false;
            }

            if (nowMs < postHealHoldUntilMs) return true;

            // Đang gồng Tái tạo năng lượng (Xayda ID 8) — đồng bộ chuẩn Char.isCharge để GameScr.autoPlay không phá gồng & Char.update() tự gửi skill_not_focus(2) đúng nhịp 1000ms
            if (chargingTtnl)
            {
                long elapsed = nowMs - chargeStartedAtMs;
                bool wrongSkill = me.myskill?.template?.id != SkillTtnl;
                if (!prof.AutoSkill3 || GameOps.IsDead || Char.ischangingMap || TileMap.isOfflineMap() || TileMap.mapID != chargeMapId || wrongSkill)
                {
                    me.isCharge = false;
                    if (!GameOps.IsDead && !Char.ischangingMap) Service.gI().skill_not_focus(3);
                    chargingTtnl = false;
                    chargeMapId = -1;
                    lastTtnlStopAtMs = nowMs;
                    return false;
                }
                bool serverStopped = !me.isCharge && elapsed >= 350L;
                bool stalled = elapsed >= 2600L && me.cHP <= chargeStartHp && me.cMP <= chargeStartMp;
                if (serverStopped || stalled || ShouldStopXaydaTtnl(me.cHP, me.cHPFull, me.cMP, me.cMPFull, elapsed))
                {
                    bool sendStop = me.isCharge || !serverStopped;
                    me.isCharge = false;
                    if (sendStop) Service.gI().skill_not_focus(3);
                    chargingTtnl = false;
                    chargeMapId = -1;
                    lastTtnlStopAtMs = stalled ? nowMs + 4000L : nowMs;
                    return !stalled && !serverStopped;
                }
                setStatus?.Invoke("BUFF", $"Gồng Tái tạo NL (HP {GameOps.HpPercent}% · KI {GameOps.MpPercent}%)");
                return true;
            }

            if (!prof.AutoSkill3 || GameOps.IsDead || Char.ischangingMap || TileMap.isOfflineMap()) return false;
            if ((GameCanvas.menu != null && GameCanvas.menu.showMenu)
                || (GameCanvas.panel != null && GameCanvas.panel.isShow && GameCanvas.panel.type == Panel.TYPE_SHOP))
                return false;
            if (me.isFreez || me.stone || me.holdEffID != 0) return false;
            int thresholdPct = NormalizeThresholdPct(prof.Skill3HpKiPct);

            // Xayda (gender == 2): Tái tạo năng lượng (ID 8) khi HP hoặc KI < ngưỡng % (cho phép gồng luôn ở làng an toàn 0/7/14 sau khi hồi sinh từ nhà)
            if (me.cgender == 2)
            {
                bool inSafeVillage = TileMap.mapID == 0 || TileMap.mapID == 7 || TileMap.mapID == 14;
                if (MapRouter.Instance.IsBusy && !inSafeVillage) return false;
                if (nowMs < lastTtnlStopAtMs || nowMs - lastTtnlStopAtMs < 1200L) return false;
                int effHpPct = hasBatTu ? 5 : UpSmCombatHelper.EffectiveLowHpThresholdPct(thresholdPct, me.cHPFull);
                bool lowHp = me.cHP <= 1 || (me.cHPFull > 0 && me.cHP * 100L <= me.cHPFull * effHpPct);
                bool lowMp = me.cMPFull > 0 && me.cMP * 100L < me.cMPFull * thresholdPct;
                bool lowStam = me.cMaxStamina > 0 && me.cStamina <= 20;
                if (!lowHp && !lowMp && !lowStam) return false;
                Skill s = FindLearnedSkill(me, SkillTtnl);
                if (!IsSupportSkillReady(me, s, gameNowMs)) { ttnlKiteStartedAtMs = 0; return false; }
                if (!inSafeVillage && GameScr.vMob != null)
                {
                    var mobXs = new List<int>(16);
                    for (int i = 0; i < GameScr.vMob.size(); i++)
                        if (GameScr.vMob.elementAt(i) is Mob m && UpSmCombatHelper.IsMobAliveForCombat(m))
                            mobXs.Add(m.xFirst > 0 ? m.xFirst : m.x);
                    int safeX = UpSmCombatHelper.PickSafeTtnlSpotPure(me.cx, TileMap.pxw > 120 ? TileMap.pxw : 1200, mobXs);
                    if (safeX >= 0)
                    {
                        if (ttnlKiteStartedAtMs == 0) ttnlKiteStartedAtMs = nowMs;
                        if (nowMs - ttnlKiteStartedAtMs < 2_400L)
                        {
                            GameOps.MoveToward(safeX, GameOps.FindFloorY(safeX, me.cy), 120, snapFloor: true);
                            setStatus?.Invoke("BUFF", "Lùi né quái gồng Tái tạo NL...");
                            return true;
                        }
                    }
                }
                ttnlKiteStartedAtMs = 0;
                if (!ActionGate.TryPass(ActionChannel.Combat, nowMs)) return false;

                if (MapRouter.Instance.IsBusy) MapRouter.Instance.Cancel();
                me.cvx = 0;
                me.cvy = 0;
                me.currentMovePoint = null;
                me.statusMe = 1;
                if (me.myskill?.template?.id != SkillTtnl)
                {
                    me.myskill = s;
                    Service.gI().selectSkill(SkillTtnl);
                }
                Service.gI().skill_not_focus(1);
                me.isCharge = true;
                me.last = gameNowMs;
                me.cur = gameNowMs;
                s.lastTimeUseThisSkill = gameNowMs;
                chargingTtnl = true;
                chargeStartedAtMs = nowMs;
                chargeStartHp = me.cHP;
                chargeStartMp = me.cMP;
                chargeMapId = TileMap.mapID;
                setStatus?.Invoke("BUFF", $"Gồng Tái tạo NL (HP {GameOps.HpPercent}% · KI {GameOps.MpPercent}%)");
                return true;
            }

            // Namek (gender == 1): Trị thương (ID 7) — tự buff bản thân & hồi sinh/buff đồng đội cùng khu
            if (me.cgender == 1)
            {
                bool emergency = me.cHPFull > 0 && me.cHP * 100L <= me.cHPFull * 45L;
                if (MapRouter.Instance.IsBusy && !emergency) return false;
                Skill s = FindLearnedSkill(me, SkillTriThuong);
                if (!IsSupportSkillReady(me, s, gameNowMs)) return false;
                long effCd = System.Math.Max(1500L, s.coolDown + 500L);
                if (lastSelfHealAtMs > 0 && nowMs - lastSelfHealAtMs < effCd) return false;

                var cands = CollectMapHealCandidates(me);
                int targetCid = PickNamekHealTargetPure(
                    me.charID, me.clanID, me.cFlag, me.cx, me.cy,
                    me.cHP, me.cHPFull, me.cMP, me.cMPFull,
                    System.Math.Max(1, s.point), s.dx > 0 ? s.dx : 100,
                    true, prof.NmHealTeam && !MapRouter.Instance.IsBusy && !UpSmCombatHelper.IsSafeTownOrNpcMap(TileMap.mapID), prof.GroupFarmEnabled,
                    thresholdPct, prof.NmHealTeamPct, cands, allyHealBackoffUntilMs, nowMs);
                if (targetCid <= 0) return false;

                Char allyChar = targetCid != me.charID ? FindCharInMapById(targetCid) : null;
                if (targetCid != me.charID && allyChar == null) return false;

                if (allyChar != null)
                {
                    int rangeX = System.Math.Max(60, (s.dx > 0 ? s.dx : 100) - 15);
                    int rangeY = System.Math.Max(55, (s.dy > 0 ? s.dy : 100) - 15);
                    if (System.Math.Abs(me.cx - allyChar.cx) > rangeX || System.Math.Abs(me.cy - allyChar.cy) > rangeY)
                    {
                        int fy = GameOps.FindFloorY(allyChar.cx, allyChar.cy);
                        GameOps.MoveToward(allyChar.cx, fy, 160, snapFloor: true);
                        setStatus?.Invoke("BUFF", $"Namek lại gần buff Trị thương cho {allyChar.cName}...");
                        return true;
                    }
                    if (me.cx != me.cxSend || me.cy != me.cySend) Service.gI().charMove();
                }

                if (!ActionGate.TryPass(ActionChannel.Combat, nowMs)) return false;
                string targetLabel = allyChar != null ? allyChar.cName : "";

                if (me.myskill?.template?.id != SkillTriThuong)
                {
                    me.myskill = s;
                    Service.gI().selectSkill(SkillTriThuong);
                    pendingSelfHealSkill = s;
                    pendingHealTargetCharId = targetCid;
                    pendingHealTargetName = targetLabel;
                    pendingSelfHealFireAtMs = nowMs + NamekArmDelayMs;
                    pendingHealMapId = TileMap.mapID;
                    setStatus?.Invoke("BUFF", allyChar != null
                        ? $"Namek Trị thương đồng đội {targetLabel}..."
                        : $"Namek tự buff Trị thương (HP {GameOps.HpPercent}% · KI {GameOps.MpPercent}%)");
                    return true;
                }
                if (SendNamekHealPacket(me, s, targetCid, nowMs, gameNowMs))
                {
                    setStatus?.Invoke("BUFF", allyChar != null
                        ? $"Namek buff Trị thương cho {targetLabel}!"
                        : $"Namek tự buff Trị thương (HP {GameOps.HpPercent}% · KI {GameOps.MpPercent}%)");
                    return true;
                }
            }
            return false;
        }

        private static List<HealCandidate> CollectMapHealCandidates(Char me)
        {
            var list = new List<HealCandidate>();
            if (GameScr.vCharInMap == null) return list;
            for (int i = 0; i < GameScr.vCharInMap.size(); i++)
            {
                if (GameScr.vCharInMap.elementAt(i) is Char ch && ch != me && ch.charID > 0)
                {
                    list.Add(new HealCandidate(ch.charID, ch.cName ?? "", ch.clanID, ch.cFlag, ch.cTypePk,
                        ch.cx, ch.cy, ch.cHP, ch.cHPFull, ch.isDie || ch.statusMe == 14 || ch.cHP <= 0));
                }
            }
            return list;
        }

        private static Char FindCharInMapById(int cid)
        {
            if (GameScr.vCharInMap == null) return null;
            for (int i = 0; i < GameScr.vCharInMap.size(); i++)
                if (GameScr.vCharInMap.elementAt(i) is Char ch && ch.charID == cid) return ch;
            return null;
        }

        private bool SendNamekHealPacket(Char me, Skill s, int targetCharId, long nowMs, long gameNowMs)
        {
            // Ground-truth TeaMobi v250: cmd -60 đọc lặp readInt() — gửi đúng 4 byte targetCharId (bản thân hoặc đồng đội, KHÔNG kèm byte cdir).
            Message msg = null;
            try
            {
                msg = new Message((sbyte)(-60));
                msg.writer().writeInt(targetCharId);
                Session_ME.gI().sendMessage(msg);
            }
            catch
            {
                return false;
            }
            finally
            {
                msg?.cleanup();
            }
            Char tChar = targetCharId == me.charID ? me : FindCharInMapById(targetCharId);
            healPreHp = tChar != null ? tChar.cHP : me.cHP;
            healPreMp = me.cMP;
            healVerifySkill = s;
            healVerifyTargetCharId = targetCharId;
            healVerifyAtMs = nowMs + NamekVerifyDelayMs;
            s.lastTimeUseThisSkill = gameNowMs;
            lastSelfHealAtMs = nowMs;
            postHealHoldUntilMs = nowMs + NamekPostHealHoldMs;
            return true;
        }

        private void MaybeVerifyLastHeal(Char me, long nowMs)
        {
            if (healVerifySkill == null) return;
            bool isSelf = healVerifyTargetCharId <= 0 || healVerifyTargetCharId == me.charID;
            if (isSelf)
            {
                bool hpGained = me.cHP > healPreHp + System.Math.Max(1L, me.cHPFull / 20L);
                bool mpGained = me.cMP > healPreMp + System.Math.Max(1L, me.cMPFull / 20L);
                if (hpGained || mpGained)
                {
                    healVerifySkill = null; healVerifyTargetCharId = -1; healVerifyAtMs = 0; healRetryUsed = false;
                    return;
                }
            }
            else
            {
                Char ally = FindCharInMapById(healVerifyTargetCharId);
                bool mpSpent = me.cMP < healPreMp - System.Math.Max(1L, me.cMPFull / 20L);
                bool allyHealed = ally == null || (!ally.isDie && ally.cHP > healPreHp);
                if (mpSpent || allyHealed)
                {
                    healVerifySkill = null; healVerifyTargetCharId = -1; healVerifyAtMs = 0; healRetryUsed = false;
                    return;
                }
            }
            if (nowMs < healVerifyAtMs) return;
            Skill sk = healVerifySkill;
            int failedTid = healVerifyTargetCharId;
            healVerifySkill = null;
            healVerifyTargetCharId = -1;
            healVerifyAtMs = 0;
            if (!isSelf && failedTid > 0)
            {
                if (allyHealBackoffUntilMs.Count > 32) allyHealBackoffUntilMs.Clear();
                allyHealBackoffUntilMs[failedTid] = nowMs + 10_000L;
                lastSelfHealAtMs = 0;
                sk.lastTimeUseThisSkill = 0;
            }
            else if (!healRetryUsed)
            {
                healRetryUsed = true;
                lastSelfHealAtMs = 0;
                sk.lastTimeUseThisSkill = 0;
            }
        }
    }
}
