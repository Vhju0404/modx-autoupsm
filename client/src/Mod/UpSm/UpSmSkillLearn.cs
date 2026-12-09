using System;
using System.Collections.Generic;
using Mod.Core;
using ModKit;

namespace Mod.UpSm
{
    /// <summary>
    /// Tự Học Kỹ Năng Tuần Tự tại Sư Phụ (Quy Lão Kamê M5:13 / Trưởng lão Guru M13:14 / Vua Vegeta M20:15)
    /// chuẩn 1-1 cơ chế thật server TeaMobi v250 (0 tốn ngọc — cấm tuyệt đối bấm "Học Cấp tốc"):
    /// 1) Đủ TN (và SM yêu cầu) -> chạy tới Sư Phụ gần nhất (3 hành tinh đều học được tại Quy Lão hoặc Sư Phụ hành tinh mình)
    /// 2) Mở "Học Kỹ năng" (cmd=-44 typeShop=1) -> tìm sách đúng tên+cấp -> gửi buyItem(3, tpl, 0)
    /// 3) Xác nhận cmd=32 "Đồng ý" (chặn tuyệt đối ngọc/cấp tốc) -> đọc đúng thời gian học (cmd=38) -> về bãi train
    /// 4) Hết giờ hẹn -> quay lại gặp Sư Phụ nhận skill ("Chúc mừng con đã học thành công...") -> học tiếp mốc kế!
    /// </summary>
    public sealed class UpSmSkillLearn
    {
        public readonly struct SkillMetaRow
        {
            public readonly int SkillId;
            public readonly int Gender; // 0=TD, 1=NM, 2=XD, 3=All
            public readonly long MinPower;
            public readonly long[] TnCosts;
            public readonly string[] BookHints;

            public SkillMetaRow(int skillId, int gender, long minPower, long[] tnCosts, params string[] hints)
            {
                SkillId = skillId;
                Gender = gender;
                MinPower = minPower;
                TnCosts = tnCosts;
                BookHints = hints;
            }
        }

        public readonly struct LearnTarget
        {
            public readonly int SkillId;
            public readonly int NextLevel;
            public readonly long RequiredTn;
            public readonly long MinPower;

            public LearnTarget(int skillId, int nextLevel, long requiredTn, long minPower)
            {
                SkillId = skillId;
                NextLevel = nextLevel;
                RequiredTn = requiredTn;
                MinPower = minPower;
            }
        }

        private static readonly long[] TnPunch = { 1000, 10000, 22000, 66000, 200000, 600000, 1800000 };
        private static readonly long[] TnBlast = { 10000, 20000, 60000, 180000, 540000, 1600000, 4800000 };
        private static readonly long[] TnSkill3 = { 60000, 120000, 360000, 1000000, 3200000, 10000000, 30000000 };
        private static readonly long[] TnMid150M = { 150000000, 200000000, 250000000, 300000000, 350000000, 400000000, 450000000 };
        private static readonly long[] TnMid250M = { 250000000, 300000000, 350000000, 400000000, 450000000, 500000000, 550000000 };
        private static readonly long[] TnMonkey = { 250000000, 350000000, 450000000, 550000000, 650000000, 750000000, 850000000 };
        private static readonly long[] TnMid500M = { 500000000, 600000000, 700000000, 800000000, 900000000, 1000000000, 1100000000 };
        private static readonly long[] TnLate10M = { 10000000, 25000000, 50000000, 125000000, 625000000, 3125000000, 15625000000 };

        public static readonly SkillMetaRow[] Catalog =
        {
            new SkillMetaRow(0, 0, 1, TnPunch, "damdragon"),
            new SkillMetaRow(1, 0, 0, TnBlast, "kamejoko"),
            new SkillMetaRow(6, 0, 0, TnSkill3, "thaiduonghasan"),
            new SkillMetaRow(9, 0, 10_000_000, TnMid150M, "kaioken"),
            new SkillMetaRow(10, 0, 10_000_000, TnMid500M, "quacaukenhkhi"),
            new SkillMetaRow(20, 0, 150_000_000, TnLate10M, "dichchuyen"),
            new SkillMetaRow(22, 0, 150_000_000, TnLate10M, "thoimien"),

            new SkillMetaRow(2, 1, 1, TnPunch, "damdemon"),
            new SkillMetaRow(3, 1, 0, TnBlast, "masenko"),
            new SkillMetaRow(7, 1, 0, TnSkill3, "trithuong"),
            new SkillMetaRow(11, 1, 10_000_000, TnMid150M, "makankosappo"),
            new SkillMetaRow(12, 1, 10_000_000, TnMid500M, "detrung"),
            new SkillMetaRow(17, 1, 150_000_000, TnLate10M, "lienhoan"),
            new SkillMetaRow(18, 1, 150_000_000, TnLate10M, "biensocola"),

            new SkillMetaRow(4, 2, 1, TnPunch, "damgalick"),
            new SkillMetaRow(5, 2, 0, TnBlast, "antomic"),
            new SkillMetaRow(8, 2, 0, TnSkill3, "taitaonangluong"),
            new SkillMetaRow(13, 2, 10_000_000, TnMonkey, "hoakhikhonglo", "bienhinh"),
            new SkillMetaRow(14, 2, 10_000_000, TnMid250M, "bomhisinh", "tuphatno"),
            new SkillMetaRow(21, 2, 150_000_000, TnLate10M, "huytsao"),
            new SkillMetaRow(23, 2, 150_000_000, TnLate10M, "sachtroi", "troi"),

            new SkillMetaRow(19, 3, 150_000_000, TnLate10M, "khiennangluong"),
        };

        private const long SessionTimeoutMs = 60_000L;
        private const long TravelTimeoutMs = 120_000L;
        private const sbyte LearnHudSlotId = -60;

        private long learnReadyUnixMs;
        private int learningSkillId = -1;
        private string learningSkillLabel = "";
        private int learningMasterMap = -1;
        private int learningMasterNpc = -1;
        private long sessionStartedAtMs;
        private long travelStartedAtMs;
        private long lastActionAtMs;
        private long buySentAtMs;
        private long confirmWaitUntilMs;
        private long backoffUntilMs;
        private long lastHudSyncMs;
        private bool activeSession;

        public bool IsBusy => activeSession;
        public long LearnReadyUnixMs => learnReadyUnixMs;
        public string LearningSkillLabel => learningSkillLabel;
        public int LearningMasterMap => learningMasterMap;
        public int LearningMasterNpc => learningMasterNpc;
        public bool HasPendingClaim(long nowUnixMs) => learnReadyUnixMs > 0 && nowUnixMs >= learnReadyUnixMs;

        public static string SkillShortName(int skillId) => skillId switch
        {
            0 => "Đấm Dragon",
            1 => "Kame",
            2 => "Đấm Demon",
            3 => "Masenko",
            4 => "Đấm Galick",
            5 => "Antomic",
            6 => "TDHS",
            7 => "Trị thương",
            8 => "TTNL",
            9 => "Kaioken",
            10 => "QCKK",
            11 => "Makanko",
            12 => "Đẻ trứng",
            13 => "Biến khỉ",
            14 => "Tự sát",
            17 => "Liên hoàn",
            18 => "Socola",
            19 => "Khiên NL",
            20 => "Dịch chuyển",
            21 => "Huýt sáo",
            22 => "Thôi miên",
            23 => "Trói",
            _ => skillId >= 0 ? $"Skill#{skillId}" : "Skill"
        };

        public static string BuildSkillLabel(int skillId, int level, string serverText = null)
        {
            if (skillId >= 0 && level > 0)
                return $"{SkillShortName(skillId)} Lv{level}";
            if (!string.IsNullOrWhiteSpace(serverText))
            {
                string f = ModConfig.Fold(serverText);
                for (int i = 0; i < Catalog.Length; i++)
                {
                    for (int h = 0; h < Catalog[i].BookHints.Length; h++)
                    {
                        if (f.Contains(Catalog[i].BookHints[h], StringComparison.Ordinal))
                        {
                            int lv = UpSmSkill3.ExtractBookLevel(serverText);
                            return lv > 0 ? $"{SkillShortName(Catalog[i].SkillId)} Lv{lv}" : SkillShortName(Catalog[i].SkillId);
                        }
                    }
                }
            }
            return "Kỹ năng";
        }

        public void ApplySyncedLearnState(long readyUnixMs, string label, int masterMap, int masterNpc)
        {
            if (readyUnixMs <= 0) return;
            if (learnReadyUnixMs <= 0 || readyUnixMs > learnReadyUnixMs)
            {
                learnReadyUnixMs = readyUnixMs;
                if (!string.IsNullOrWhiteSpace(label)) learningSkillLabel = label.Trim();
                if (masterMap >= 0) learningMasterMap = masterMap;
                if (masterNpc >= 0) learningMasterNpc = masterNpc;
            }
        }

        public void SyncInGameLearnHud(long nowMs, long nowUnixMs)
        {
            if (nowMs - lastHudSyncMs < 1_000L || GameScr.textTime == null) return;
            lastHudSyncMs = nowMs;
            ItemTime existing = ItemTime.getMessageById(LearnHudSlotId);
            if (learnReadyUnixMs > 0)
            {
                string lbl = string.IsNullOrWhiteSpace(learningSkillLabel) ? "Kỹ năng" : learningSkillLabel;
                long rem = learnReadyUnixMs - nowUnixMs;
                string text = rem > 1_000L
                    ? $"Học {lbl}: {UpSmCharm.FormatRemainShort(rem)}"
                    : $"Nhận {lbl} tại Sư Phụ!";
                if (existing != null) existing.initTimeText(LearnHudSlotId, text, -1);
                else
                {
                    var it = new ItemTime();
                    it.initTimeText(LearnHudSlotId, text, -1);
                    GameScr.textTime.addElement(it);
                }
            }
            else if (existing != null)
            {
                GameScr.textTime.removeElement(existing);
            }
        }

        public void Reset()
        {
            learnReadyUnixMs = 0;
            learningSkillId = -1;
            learningSkillLabel = "";
            learningMasterMap = -1;
            learningMasterNpc = -1;
            sessionStartedAtMs = 0;
            travelStartedAtMs = 0;
            lastActionAtMs = 0;
            buySentAtMs = 0;
            confirmWaitUntilMs = 0;
            backoffUntilMs = 0;
            lastHudSyncMs = 0;
            activeSession = false;
        }

        public void OnDisconnected()
        {
            sessionStartedAtMs = 0;
            travelStartedAtMs = 0;
            buySentAtMs = 0;
            confirmWaitUntilMs = 0;
            activeSession = false;
        }

        public void AbortTimedOutTravelIfNeeded(long nowMs, Action<string> logEvent)
        {
            if (activeSession && travelStartedAtMs > 0 && nowMs - travelStartedAtMs > TravelTimeoutMs)
            {
                MapRouter.Instance.Cancel();
                backoffUntilMs = nowMs + 60_000L;
                EndSession(closeUi: true);
                logEvent?.Invoke("Di chuyển gặp Sư Phụ quá hạn -> thử lại sau 60s");
            }
        }

        public void OnServerFeedback(string text, long nowMs, Action<string> logEvent = null)
        {
            if (string.IsNullOrWhiteSpace(text)) return;
            string f = ModConfig.Fold(text);
            if (f.Contains("khongdutiemnang", StringComparison.Ordinal) || f.Contains("chuadutiemnang", StringComparison.Ordinal))
            {
                backoffUntilMs = System.Math.Max(backoffUntilMs, nowMs + 45_000L);
                EndSession(closeUi: true);
            }
            else if (f.Contains("danghockynang", StringComparison.Ordinal))
            {
                long remMs = ParseVietnameseDurationMsPure(text, truncatedMinutes: true);
                learnReadyUnixMs = UpSmCharm.NowUnixMs() + (remMs > 0 ? remMs : 120_000L);
                if (string.IsNullOrWhiteSpace(learningSkillLabel))
                    learningSkillLabel = BuildSkillLabel(learningSkillId, 0, text);
                EndSession(closeUi: true);
            }
            else if (f.Contains("chucmung", StringComparison.Ordinal) && f.Contains("hocthanhcong", StringComparison.Ordinal))
            {
                learnReadyUnixMs = 0;
                learningSkillId = -1;
                learningSkillLabel = "";
                logEvent?.Invoke("Đã nhận thành công kỹ năng tại Sư Phụ!");
            }
        }

        public static bool TryGetMeta(int skillId, out SkillMetaRow row)
        {
            for (int i = 0; i < Catalog.Length; i++)
            {
                if (Catalog[i].SkillId == skillId) { row = Catalog[i]; return true; }
            }
            row = default;
            return false;
        }

        public static List<SkillLearnRule> BuildEffectivePlanPure(UpSmProfile prof, int gender)
        {
            var res = new List<SkillLearnRule>();
            if (prof == null || gender < 0 || gender > 2) return res;
            var seen = new HashSet<int>();
            if (prof.AutoLearnSkills && prof.LearnSkillPlan != null)
            {
                for (int i = 0; i < prof.LearnSkillPlan.Count; i++)
                {
                    SkillLearnRule r = prof.LearnSkillPlan[i];
                    if (r == null || r.TargetLevel <= 0 || seen.Contains(r.SkillId)) continue;
                    if (!TryGetMeta(r.SkillId, out SkillMetaRow meta)) continue;
                    if (meta.Gender != 3 && meta.Gender != gender) continue;
                    seen.Add(r.SkillId);
                    res.Add(new SkillLearnRule { SkillId = r.SkillId, TargetLevel = System.Math.Clamp(r.TargetLevel, 1, 7) });
                }
            }
            if (prof.AutoUpgradePunchLv2)
            {
                int punchId = gender == 1 ? 2 : (gender == 2 ? 4 : 0);
                int idx = res.FindIndex(x => x.SkillId == punchId);
                if (idx >= 0)
                {
                    if (res[idx].TargetLevel < 2) res[idx].TargetLevel = 2;
                }
                else
                {
                    res.Add(new SkillLearnRule { SkillId = punchId, TargetLevel = 2 });
                }
            }
            return res;
        }

        public static bool PickNextLearnTargetPure(
            IReadOnlyList<SkillLearnRule> plan,
            IReadOnlyDictionary<int, int> currentLevels,
            long charPower,
            out LearnTarget target)
        {
            target = default;
            if (plan == null || plan.Count == 0) return false;
            for (int i = 0; i < plan.Count; i++)
            {
                SkillLearnRule r = plan[i];
                if (!TryGetMeta(r.SkillId, out SkillMetaRow meta)) continue;
                int curLv = currentLevels != null && currentLevels.TryGetValue(r.SkillId, out int lv) ? lv : 0;
                if (curLv >= r.TargetLevel) continue;
                int nextLv = System.Math.Clamp(curLv + 1, 1, 7);
                if (charPower < meta.MinPower) continue;
                long tn = meta.TnCosts[nextLv - 1];
                target = new LearnTarget(r.SkillId, nextLv, tn, meta.MinPower);
                return true;
            }
            return false;
        }

        public static bool MatchSkillBookItemPure(string itemName, int skillId, int level)
        {
            if (string.IsNullOrWhiteSpace(itemName) || level < 1 || level > 7) return false;
            if (!TryGetMeta(skillId, out SkillMetaRow meta)) return false;
            string f = ModConfig.Fold(itemName);
            bool nameHit = false;
            for (int i = 0; i < meta.BookHints.Length; i++)
            {
                if (f.Contains(meta.BookHints[i], StringComparison.Ordinal)) { nameHit = true; break; }
            }
            if (!nameHit) return false;
            return UpSmSkill3.ExtractBookLevel(itemName) == level;
        }

        /// <summary>Kiểm tra thoại xác nhận cmd=32 khi đặt học skill: chặn tuyệt đối ngọc / lượng / cấp tốc (không nhầm "năng lượng" trong Tái tạo năng lượng / Khiên năng lượng).</summary>
        public static bool IsSafeLearnConfirmChatPure(string chat)
        {
            if (string.IsNullOrWhiteSpace(chat)) return false;
            string f = ModConfig.Fold(chat);
            string currencyCheck = f.Replace("nangluong", "", StringComparison.Ordinal);
            if (currencyCheck.Contains("ngoc", StringComparison.Ordinal) || currencyCheck.Contains("luong", StringComparison.Ordinal)
                || currencyCheck.Contains("captoc", StringComparison.Ordinal) || currencyCheck.Contains("nhanh", StringComparison.Ordinal))
                return false;
            return f.Contains("tiemnang", StringComparison.Ordinal) || f.Contains("muonhockynang", StringComparison.Ordinal);
        }

        /// <summary>Giải mã thời gian học tiếng Việt chuẩn TeaMobi ("5 phút", "1 ngày 2 giờ 30 phút", "45 giây").</summary>
        public static long ParseVietnameseDurationMsPure(string text, bool truncatedMinutes)
        {
            if (string.IsNullOrWhiteSpace(text)) return 0;
            string s = ModConfig.FoldWithSpaces(text);
            long totalSec = 0;
            bool sawMinuteOnly = false;
            bool sawSecond = false;
            string[] toks = s.Split(' ', StringSplitOptions.RemoveEmptyEntries);
            for (int i = 0; i < toks.Length - 1; i++)
            {
                if (!long.TryParse(toks[i], out long val) || val < 0) continue;
                string unit = toks[i + 1];
                if (unit.StartsWith("ngay", StringComparison.Ordinal)) { totalSec += val * 86400L; sawMinuteOnly = true; }
                else if (unit.StartsWith("gio", StringComparison.Ordinal)) { totalSec += val * 3600L; sawMinuteOnly = true; }
                else if (unit.StartsWith("phut", StringComparison.Ordinal)) { totalSec += val * 60L; sawMinuteOnly = true; }
                else if (unit.StartsWith("giay", StringComparison.Ordinal)) { totalSec += val; sawSecond = true; }
            }
            if (totalSec <= 0) return 0;
            // Server cắt phần giây khi báo "Thời gian còn lại N phút" (vd còn 1p45s vẫn hiện "1 phút") -> cộng bù 65s!
            long padSec = (truncatedMinutes && sawMinuteOnly && !sawSecond) ? 65L : 12L;
            return (totalSec + padSec) * 1000L;
        }

        /// <summary>Chọn Sư Phụ gần nhất (3 hành tinh đều học được tại Quy Lão M5:13 hoặc Sư Phụ hành tinh mình).</summary>
        public static (int mapId, int npcId) PickNearestMasterNpcPure(int currentMapId, int gender)
        {
            int ownMap = gender == 1 ? 13 : (gender == 2 ? 20 : 5);
            int ownNpc = gender == 1 ? 14 : (gender == 2 ? 15 : 13);
            if (gender == 0 || currentMapId == ownMap) return (ownMap, ownNpc);
            if (currentMapId == 5) return (5, 13);

            int dOwn = ComputeMapHops(currentMapId, ownMap, gender);
            int dQuyLao = ComputeMapHops(currentMapId, 5, gender);
            if (dQuyLao >= 0 && (dOwn < 0 || dQuyLao + 1 < dOwn))
                return (5, 13);
            return (ownMap, ownNpc);
        }

        private static int ComputeMapHops(int fromMap, int toMap, int gender)
        {
            if (fromMap == toMap) return 0;
            var path = MapRouter.Instance.Graph.FindPath(fromMap, toMap, 0L, allowCapsule: false, planet: gender);
            return path != null && path.Count > 0 ? path.Count : -1;
        }

        private static Dictionary<int, int> ReadCurrentSkillLevels(Char me)
        {
            var dict = new Dictionary<int, int>(16);
            if (me?.vSkill == null) return dict;
            for (int i = 0; i < me.vSkill.size(); i++)
            {
                if (me.vSkill.elementAt(i) is Skill s && s.template != null)
                {
                    int lv = System.Math.Max(0, s.point);
                    if (!dict.TryGetValue(s.template.id, out int prev) || lv > prev)
                        dict[s.template.id] = lv;
                }
            }
            return dict;
        }

        public bool ShouldReservePotential(Char me, UpSmProfile prof, long nowMs)
        {
            if (me == null || prof == null) return false;
            if (UpSmQuest.GetCurrentTaskId(me) < 11) return false;
            bool wantPrioritize = (prof.AutoLearnSkills && prof.LearnSkillMode == "prioritize_skill")
                || (!prof.AutoLearnSkills && prof.AutoUpgradePunchLv2);
            if (!wantPrioritize) return false;
            long nowUnixMs = UpSmCharm.NowUnixMs();
            if (learnReadyUnixMs > 0 && nowUnixMs < learnReadyUnixMs) return false;
            var plan = BuildEffectivePlanPure(prof, me.cgender);
            if (plan.Count == 0) return false;
            var levels = ReadCurrentSkillLevels(me);
            return PickNextLearnTargetPure(plan, levels, me.cPower, out _);
        }

        public bool TickLearnSkills(
            Char me,
            UpSmProfile prof,
            UpSmSurvival surv,
            long nowMs,
            Action<string, string> setStatus,
            Action<string> logEvent)
        {
            if (me == null || prof == null || GameOps.IsDead || Char.ischangingMap) return false;
            if (UpSmQuest.GetCurrentTaskId(me) < 11) return false;
            if (nowMs < backoffUntilMs && !activeSession) return false;

            long nowUnixMs = UpSmCharm.NowUnixMs();
            bool needClaim = HasPendingClaim(nowUnixMs);
            LearnTarget target = default;
            bool hasTarget = false;
            if (!needClaim)
            {
                if (learnReadyUnixMs > 0 && nowUnixMs < learnReadyUnixMs)
                {
                    if (activeSession) EndSession(closeUi: false);
                    return false;
                }
                var plan = BuildEffectivePlanPure(prof, me.cgender);
                if (plan.Count == 0)
                {
                    if (activeSession) EndSession(closeUi: false);
                    return false;
                }
                var levels = ReadCurrentSkillLevels(me);
                if (!PickNextLearnTargetPure(plan, levels, me.cPower, out target))
                {
                    if (activeSession) EndSession(closeUi: false);
                    return false;
                }
                // Chỉ đi gặp Sư Phụ khi đã đủ TN (trừ khi đã lỡ đang ở phiên tại map Sư Phụ)
                if (me.cTiemNang < target.RequiredTn && !activeSession) return false;
                hasTarget = true;
            }

            (int masterMap, int masterNpc) = (needClaim && learningMasterMap >= 0 && learningMasterNpc >= 0)
                ? (learningMasterMap, learningMasterNpc)
                : PickNearestMasterNpcPure(TileMap.mapID, me.cgender);

            if (surv != null && surv.IsMapLocked(masterMap, UpSmQuest.GetCurrentTaskId(me)))
            {
                backoffUntilMs = nowMs + 60_000L;
                EndSession(closeUi: false);
                return false;
            }

            activeSession = true;
            if (TileMap.mapID != masterMap)
            {
                if (travelStartedAtMs == 0) travelStartedAtMs = nowMs;
                if (nowMs - travelStartedAtMs > TravelTimeoutMs)
                {
                    MapRouter.Instance.Cancel();
                    backoffUntilMs = nowMs + 60_000L;
                    EndSession(closeUi: true);
                    return false;
                }
                if (!MapRouter.Instance.IsBusy || MapRouter.Instance.TargetMapId != masterMap)
                    MapRouter.Instance.GoTo(masterMap);
                setStatus?.Invoke("BUFF", needClaim
                    ? $"Về Sư Phụ (M{masterMap}) nhận kỹ năng học xong..."
                    : $"Qua Sư Phụ (M{masterMap}) học Skill #{target.SkillId} Lv{target.NextLevel}...");
                return true;
            }

            travelStartedAtMs = 0;
            if (sessionStartedAtMs == 0) sessionStartedAtMs = nowMs;
            if (nowMs - sessionStartedAtMs > SessionTimeoutMs)
            {
                backoffUntilMs = nowMs + 60_000L;
                EndSession(closeUi: true);
                return false;
            }

            // 1. Đọc thoại NPC (cmd=38): nhận xong skill HOẶC xác nhận bắt đầu đếm giờ học
            ChatPopup pop = ChatPopup.currChatPopup ?? ChatPopup.serverChatPopUp ?? Char.chatPopup;
            if (pop?.says != null && (GameCanvas.menu == null || !GameCanvas.menu.showMenu))
            {
                string raw = string.Join(" ", pop.says);
                string f = ModConfig.Fold(raw);
                if (f.Contains("chucmung", StringComparison.Ordinal) && f.Contains("hocthanhcong", StringComparison.Ordinal))
                {
                    DismissPopup(pop);
                    learnReadyUnixMs = 0;
                    learningSkillId = -1;
                    learningSkillLabel = "";
                    buySentAtMs = 0;
                    confirmWaitUntilMs = 0;
                    sessionStartedAtMs = nowMs;
                    logEvent?.Invoke($"Đã nhận xong kỹ năng: {raw.Trim()}");
                    return true;
                }
                if (f.Contains("tasedaycon", StringComparison.Ordinal) || f.Contains("trongvong", StringComparison.Ordinal))
                {
                    long durMs = ParseVietnameseDurationMsPure(raw, truncatedMinutes: false);
                    long effMs = durMs > 0 ? durMs : 312_000L;
                    learnReadyUnixMs = nowUnixMs + effMs;
                    learningSkillId = hasTarget ? target.SkillId : learningSkillId;
                    learningSkillLabel = BuildSkillLabel(hasTarget ? target.SkillId : learningSkillId, hasTarget ? target.NextLevel : 0, raw);
                    learningMasterMap = masterMap;
                    learningMasterNpc = masterNpc;
                    DismissPopup(pop);
                    logEvent?.Invoke($"Đặt học {learningSkillLabel} thành công ({UpSmCharm.FormatRemainShort(effMs)}) — quay lại bãi train chờ nhận");
                    EndSession(closeUi: true);
                    return false;
                }
                if (f.Contains("danghockynang", StringComparison.Ordinal))
                {
                    long remMs = ParseVietnameseDurationMsPure(raw, truncatedMinutes: true);
                    long effMs = remMs > 0 ? remMs : 120_000L;
                    learnReadyUnixMs = nowUnixMs + effMs;
                    learningSkillLabel = BuildSkillLabel(-1, 0, raw);
                    learningMasterMap = masterMap;
                    learningMasterNpc = masterNpc;
                    DismissPopup(pop);
                    logEvent?.Invoke($"Sư Phụ đang dạy {learningSkillLabel} — hẹn quay lại nhận sau {UpSmCharm.FormatRemainShort(effMs)}");
                    EndSession(closeUi: true);
                    return false;
                }
                if (nowMs - lastActionAtMs >= 400L)
                {
                    lastActionAtMs = nowMs;
                    DismissPopup(pop);
                }
                return true;
            }

            // 2. Xử lý menu NPC (cmd=32): xác nhận học bằng TN / phát hiện đang học (CẤM bấm Cấp tốc ngọc) / mở Học Kỹ năng
            // Lưu ý TeaMobi v250: cmd=32 gọi ChatPopup.addChatPopup -> lưu vào Char.chatPopup (KHÔNG phải currChatPopup)!
            if (GameCanvas.menu != null && GameCanvas.menu.showMenu && GameCanvas.menu.menuItems != null)
            {
                ChatPopup menuPop = Char.chatPopup ?? ChatPopup.currChatPopup ?? ChatPopup.serverChatPopUp;
                string menuChat = menuPop?.says != null ? string.Join(" ", menuPop.says) : "";
                string chatFold = ModConfig.Fold(menuChat);

                if (chatFold.Contains("danghockynang", StringComparison.Ordinal)
                    || GameOps.FindMenuIndexContains("captoc") >= 0)
                {
                    long remMs = ParseVietnameseDurationMsPure(menuChat, truncatedMinutes: true);
                    long effMs = remMs > 0 ? remMs : 120_000L;
                    learnReadyUnixMs = nowUnixMs + effMs;
                    learningSkillLabel = BuildSkillLabel(-1, 0, menuChat);
                    learningMasterMap = masterMap;
                    learningMasterNpc = masterNpc;
                    logEvent?.Invoke($"Sư Phụ đang dạy {learningSkillLabel} — hẹn quay lại nhận sau {UpSmCharm.FormatRemainShort(effMs)}");
                    EndSession(closeUi: true);
                    return false;
                }

                if (buySentAtMs > 0 && nowMs - buySentAtMs <= 8000L && IsSafeLearnConfirmChatPure(menuChat))
                {
                    int yesIdx = FindSafeConfirmIndex();
                    if (yesIdx >= 0 && nowMs - lastActionAtMs >= 350L && GameOps.SelectMenuIndex(yesIdx))
                    {
                        lastActionAtMs = nowMs;
                        buySentAtMs = 0;
                        confirmWaitUntilMs = nowMs + 3500L;
                        learningMasterMap = masterMap;
                        learningMasterNpc = masterNpc;
                        Char.chatPopup = null;
                        if (GameCanvas.panel != null && GameCanvas.panel.isShow && GameCanvas.panel.type == Panel.TYPE_SHOP)
                            GameCanvas.panel.hide();
                        setStatus?.Invoke("BUFF", $"Xác nhận học {BuildSkillLabel(target.SkillId, target.NextLevel)} bằng TN...");
                    }
                    // Chờ nhịp cooldown/ActionGate — tuyệt đối không rơi xuống mở menu khác hoặc EndSession!
                    return true;
                }

                if (needClaim)
                {
                    // Quy Lão (M5:13) bước 0 luôn mở menu sự kiện ("Nói chuyện", "Đổi điểm sự kiện"...) -> phải bấm "Nói chuyện" trước khi kiểm tra nhận skill!
                    int talkIdx = GameOps.FindMenuIndexContains("noichuyen");
                    if (talkIdx >= 0)
                    {
                        if (nowMs - lastActionAtMs >= 450L && GameOps.SelectMenuIndex(talkIdx))
                            lastActionAtMs = nowMs;
                        return true;
                    }
                    // Đã vào menu gốc Sư Phụ mà không còn trạng thái "đang học" -> coi như đã nhận xong!
                    learnReadyUnixMs = 0;
                    learningSkillId = -1;
                    learningSkillLabel = "";
                    GameOps.CloseMenu();
                    return true;
                }

                if (nowMs - lastActionAtMs >= 450L)
                {
                    int idx = GameOps.FindMenuIndexContains("hockynang");
                    if (idx < 0) idx = GameOps.FindMenuIndexContains("noichuyen");
                    if (idx >= 0 && GameOps.SelectMenuIndex(idx))
                    {
                        lastActionAtMs = nowMs;
                        return true;
                    }
                    backoffUntilMs = nowMs + 60_000L;
                    EndSession(closeUi: true);
                    return false;
                }
                return true;
            }

            // Đang chờ thoại xác nhận cmd=38 ("Ta sẽ dạy con...") sau khi vừa bấm Đồng ý -> không mở lại NPC / đặt mua lần 2
            if (nowMs < confirmWaitUntilMs)
            {
                setStatus?.Invoke("BUFF", "Chờ Sư Phụ xác nhận thời gian học kỹ năng...");
                return true;
            }

            // 3. Shop Học Kỹ năng (cmd=-44 typeShop=1) đang mở -> tìm đúng sách mục tiêu và gửi buyItem(3, id, 0)
            if (!needClaim && hasTarget && GameCanvas.panel != null && GameCanvas.panel.isShow
                && GameCanvas.panel.type == Panel.TYPE_SHOP && GameCanvas.panel.typeShop == 1
                && me.arrItemShop != null)
            {
                if (buySentAtMs > 0 && nowMs - buySentAtMs < 2500L)
                {
                    setStatus?.Invoke("BUFF", $"Chờ Sư Phụ xác nhận học Skill #{target.SkillId} Lv{target.NextLevel}...");
                    return true;
                }
                Item book = FindSkillBookInShop(me.arrItemShop, target.SkillId, target.NextLevel);
                if (book == null || book.powerRequire <= 0 || me.cTiemNang < book.powerRequire || me.cPower < (book.template?.strRequire ?? 0))
                {
                    backoffUntilMs = nowMs + 60_000L;
                    EndSession(closeUi: true);
                    return false;
                }
                if (nowMs - lastActionAtMs >= 500L && ActionGate.TryPass(ActionChannel.Npc, nowMs))
                {
                    lastActionAtMs = nowMs;
                    buySentAtMs = nowMs;
                    Service.gI().buyItem(3, book.template.id, 0);
                    setStatus?.Invoke("BUFF", $"Đặt học {book.template.name} ({UpSmProfile.FormatNumber(book.powerRequire)} TN)...");
                }
                return true;
            }

            // 4. Mở thoại Sư Phụ (chờ tối đa 5s nếu vừa vào map chưa kịp nạp vNpc)
            Npc npc = GameOps.FindNpc(masterNpc);
            if (npc == null)
            {
                if (nowMs - sessionStartedAtMs < 5_000L)
                {
                    setStatus?.Invoke("BUFF", "Chờ tải NPC Sư Phụ...");
                    return true;
                }
                backoffUntilMs = nowMs + 60_000L;
                EndSession(closeUi: true);
                return false;
            }
            if (nowMs - lastActionAtMs >= 1000L && GameOps.ApproachAndOpenNpc(npc))
                lastActionAtMs = nowMs;
            setStatus?.Invoke("BUFF", needClaim
                ? "Gặp Sư Phụ nhận kỹ năng học xong..."
                : $"Gặp Sư Phụ học Skill #{target.SkillId} Lv{target.NextLevel}...");
            return true;
        }

        private static Item FindSkillBookInShop(Item[][] tabs, int skillId, int level)
        {
            for (int t = 0; t < tabs.Length; t++)
            {
                Item[] tab = tabs[t];
                if (tab == null) continue;
                for (int i = 0; i < tab.Length; i++)
                {
                    Item it = tab[i];
                    if (it?.template == null) continue;
                    if (MatchSkillBookItemPure(it.template.name, skillId, level)) return it;
                }
            }
            return null;
        }

        private static int FindSafeConfirmIndex()
        {
            Menu m = GameCanvas.menu;
            if (m == null || !m.showMenu || m.menuItems == null) return -1;
            for (int i = 0; i < m.menuItems.size(); i++)
            {
                string f = ModConfig.Fold(GameOps.GetCommandText(m.menuItems.elementAt(i) as Command));
                if (f.Length == 0 || f.Contains("ngoc", StringComparison.Ordinal) || f.Contains("luong", StringComparison.Ordinal)
                    || f.Contains("captoc", StringComparison.Ordinal) || f.Contains("nhanh", StringComparison.Ordinal))
                    continue;
                if (f == "tuchoi" || f == "khong" || f == "huy" || f == "dong") continue;
                if (f.Contains("dongy", StringComparison.Ordinal) || f == "ok" || f == "co" || f.Contains("xacnhan", StringComparison.Ordinal))
                    return i;
            }
            return -1;
        }

        private static void DismissPopup(ChatPopup pop)
        {
            ChatPopup.performDelay = 0;
            if (pop?.cmdNextLine != null) pop.cmdNextLine.performAction();
            else { ChatPopup.currChatPopup = null; ChatPopup.serverChatPopUp = null; Char.chatPopup = null; Char.isLockKey = false; }
        }

        private void EndSession(bool closeUi)
        {
            activeSession = false;
            sessionStartedAtMs = 0;
            travelStartedAtMs = 0;
            buySentAtMs = 0;
            confirmWaitUntilMs = 0;
            if (closeUi)
            {
                GameOps.CloseMenu();
                if (GameCanvas.panel != null && GameCanvas.panel.isShow && GameCanvas.panel.type == Panel.TYPE_SHOP)
                    GameCanvas.panel.hide();
            }
        }
    }
}
