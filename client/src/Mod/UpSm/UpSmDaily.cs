using System;
using System.Collections.Generic;
using Mod.Core;
using ModKit;

namespace Mod.UpSm
{
    /// <summary>
    /// Nhiệm vụ Hằng Ngày Bò Mộng (NPC 17, Rừng Karin map 47) + chế độ Bạn Đấu Cờ Đen cho dàn acc:
    /// - Map chưa mở -> tự quay lại Bò Mộng bấm "Hủy nhiệm vụ" lấy cái khác (cầu chì cancelBurst=5 tránh đốt lượt).
    /// - Đánh người: Go Supervisor gom 1-3 acc cùng server về 1 khu vắng bật Cờ Đen đứng im cho acc làm NV đấm chết.
    /// </summary>
    public sealed class UpSmDaily
    {
        public const int BoMongMapId = 47;
        public const int BoMongNpcId = 17;
        public const int MaxCancelBurst = 5;

        private const int G_TAKE = 0;
        private const int G_REWARD = 1;
        private const int G_CANCEL = 2;
        private const int G_DETAIL = 3;

        // Trạng thái nhiệm vụ Bò Mộng
        private int questType = UpSmDailyDb.T_NONE;
        private int questMap = -1;
        private int questMobTpl = -1;
        private string questMobName = "";
        private int npcGoal = G_TAKE;
        private int cancelBurst;
        private long backoffUntilMs;
        private string doneDate = "";
        private long lastNpcActMs;
        private long lastAttackMs;
        private long lastMoveMs;
        private long lastFlagMs;
        private long lastZoneSwitchMs;
        private long noMobSinceMs;
        private long killNeedSentMs;
        private long lastProgressAtMs;
        private long pvpEnteredAtMs;
        private int pvpZeroProgressStrikes;
        private string lastPolledTextSig = "";
        private string lastPolledPopupSig = "";
        private long lastUnknownMenuLogMs;
        private long npcLoopSinceMs;
        private string lastMenuDiag = "";
        private string pendingFailedReason = "";
        private readonly MyVector emptyVec = new MyVector();
        private readonly MyVector targetVec = new MyVector();

        // Trạng thái Bạn Đấu / Đánh Người Cờ Đen (Go Supervisor phân bổ)
        public string PvpRole { get; private set; } = ""; // "" | "hunter" | "target"
        private int pvpMapId = -1;
        private int pvpZoneId = -1;
        private readonly HashSet<string> pvpTargetChars = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        private long pvpDeadAtMs;
        private int lastPvpSkillId = -1;
        private int pvpWhiffStreak;
        private int lastPvpWhiffCharId = -1;
        private long lastPvpWhiffHp = -1;
        private int pvpObsMapId = -1;
        private long pvpMapEnteredMs, pvpEmptySinceMs;
        private bool pvpGhostResync;

        private void TrackPvpMap(long nowMs) { if (TileMap.mapID != pvpObsMapId) { pvpObsMapId = TileMap.mapID; pvpMapEnteredMs = nowMs; pvpEmptySinceMs = 0; pvpGhostResync = false; } }

        public bool IsSparringTarget => PvpRole == "target";
        public bool IsPvpActive => PvpRole == "hunter" || PvpRole == "target";

        public void ApplyPvpSparring(string role, int mapId, int zoneId, IEnumerable<string> targetChars)
        {
            PvpRole = (role ?? "").Trim().ToLowerInvariant();
            pvpMapId = mapId;
            pvpZoneId = zoneId;
            pvpTargetChars.Clear();
            if (targetChars != null)
            {
                foreach (string c in targetChars)
                {
                    string cl = UpSmChallenge.CleanCharName(c);
                    if (!string.IsNullOrEmpty(cl)) pvpTargetChars.Add(cl);
                }
            }
            pvpDeadAtMs = 0;
            pvpEnteredAtMs = 0;
            pvpEmptySinceMs = 0; pvpGhostResync = false;
        }

        public void ClearPvpSparring()
        {
            PvpRole = "";
            pvpMapId = -1;
            pvpZoneId = -1;
            pvpTargetChars.Clear();
            pvpDeadAtMs = 0;
            pvpEnteredAtMs = 0;
            pvpEmptySinceMs = 0; pvpGhostResync = false;
        }

        public void OnServerFeedback(string text, long nowMs, Action<string> logEvent)
        {
            if (string.IsNullOrWhiteSpace(text)) return;
            string f = ModConfig.Fold(text);

            if (f.Contains("haygiuptatieudiethan", StringComparison.Ordinal)
                || (f.Contains("giupta", StringComparison.Ordinal) && f.Contains("tieudiethan", StringComparison.Ordinal)))
            {
                backoffUntilMs = nowMs + 120_000L;
                questType = UpSmDailyDb.T_NONE;
                return;
            }

            if (f.Contains("hetnhiemvu", StringComparison.Ordinal) || f.Contains("dahetluot", StringComparison.Ordinal)
                || f.Contains("sonhiemvuconlai0", StringComparison.Ordinal)
                || (f.Contains("conlai0", StringComparison.Ordinal) && f.Contains("nhiemvu", StringComparison.Ordinal))
                || (f.Contains("quaylai", StringComparison.Ordinal) && f.Contains("ngaymai", StringComparison.Ordinal))
                || (f.Contains("homnay", StringComparison.Ordinal) && f.Contains("het", StringComparison.Ordinal) && f.Contains("nhiemvu", StringComparison.Ordinal)))
            {
                doneDate = DateTime.Now.ToString("yyyy-MM-dd");
                questType = UpSmDailyDb.T_NONE;
                pendingFailedReason = "exhausted";
                logEvent?.Invoke("Bò Mộng: đã hết lượt nhiệm vụ hôm nay");
                return;
            }

            if (f.Contains("hoanthanhnhiemvu", StringComparison.Ordinal)
                || (f.Contains("bomong", StringComparison.Ordinal) && f.Contains("nhanthuong", StringComparison.Ordinal))
                || (f.Contains("nhiemvuhangngay", StringComparison.Ordinal) && f.Contains("hoanthanh", StringComparison.Ordinal)))
            {
                npcGoal = G_REWARD;
                return;
            }

            bool rewardByCongrats = (questType != UpSmDailyDb.T_NONE || npcGoal == G_REWARD || TileMap.mapID == BoMongMapId)
                && f.Contains("chucmung", StringComparison.Ordinal)
                && !f.Contains("trithuong", StringComparison.Ordinal)
                && !f.Contains("dahoc", StringComparison.Ordinal)
                && (f.Contains("vang", StringComparison.Ordinal) || f.Contains("thuong", StringComparison.Ordinal)
                    || f.Contains("ngoc", StringComparison.Ordinal) || f.Contains("hoanthanh", StringComparison.Ordinal));
            bool rewardAtBoMong = (TileMap.mapID == BoMongMapId || npcGoal == G_REWARD)
                && (f.Contains("nhanduoc", StringComparison.Ordinal) || f.Contains("bandanhan", StringComparison.Ordinal))
                && (f.Contains("vang", StringComparison.Ordinal) || f.Contains("ngoc", StringComparison.Ordinal)
                    || f.Contains("hongngoc", StringComparison.Ordinal) || f.Contains("thuong", StringComparison.Ordinal))
                && !f.Contains("tudongluyentap", StringComparison.Ordinal)
                && !f.Contains("ngocrong", StringComparison.Ordinal)
                && !f.Contains("bua", StringComparison.Ordinal);
            if (rewardByCongrats || rewardAtBoMong)
            {
                questType = UpSmDailyDb.T_NONE;
                npcGoal = G_TAKE;
                cancelBurst = 0;
                pvpZeroProgressStrikes = 0;
                logEvent?.Invoke("Bò Mộng nhận thưởng: " + text);
                return;
            }

            if (f.Contains("khongconhiemvu", StringComparison.Ordinal) || f.Contains("chuaconhiemvu", StringComparison.Ordinal))
            {
                questType = UpSmDailyDb.T_NONE;
                npcGoal = G_TAKE;
                pvpZeroProgressStrikes = 0;
                return;
            }

            if (f.Contains("dahuy", StringComparison.Ordinal) && f.Contains("nhiemvu", StringComparison.Ordinal))
            {
                questType = UpSmDailyDb.T_NONE;
                npcGoal = G_TAKE;
                pvpZeroProgressStrikes = 0;
                if (++cancelBurst >= MaxCancelBurst)
                {
                    backoffUntilMs = nowMs + 600_000L;
                    cancelBurst = 0;
                    pendingFailedReason = "backoff";
                    logEvent?.Invoke("Bò Mộng: hủy 5 NV liên tiếp (map khóa/loại tắt) -> tạm nghỉ 10p để cày mở map");
                }
                return;
            }

            if (questType == UpSmDailyDb.T_MOB && (f.Contains("chuatheden", StringComparison.Ordinal) || f.Contains("khongthevao", StringComparison.Ordinal)))
            {
                npcGoal = G_CANCEL;
                logEvent?.Invoke($"Bò Mộng: Map {questMap} chưa mở -> quay lại hủy NV");
                return;
            }

            // Đọc tiến độ a/b từ cmd 65 / server info (chỉ khớp thông báo liên quan Bò Mộng, chặn tuyệt đối ngày tháng 2027/01/13!)
            bool dailyRelevant = UpSmDailyDb.IsDailyQuestMessage(f)
                || (questType != UpSmDailyDb.T_NONE && (f.Contains("nhiemvu", StringComparison.Ordinal)
                    || f.Contains("tieudiet", StringComparison.Ordinal) || f.Contains("nhat", StringComparison.Ordinal)
                    || f.Contains("vang", StringComparison.Ordinal) || f.Contains("nguoichoi", StringComparison.Ordinal)
                    || (!string.IsNullOrEmpty(questMobName) && f.Contains(questMobName, StringComparison.Ordinal))));
            if (dailyRelevant && TryExtractFraction(text, out int doneCnt, out int totalCnt) && totalCnt > 0)
            {
                if (doneCnt > 0) lastProgressAtMs = nowMs;
                if (doneCnt >= totalCnt)
                {
                    npcGoal = G_REWARD;
                    return;
                }
            }

            // Chỉ phân loại nhiệm vụ khi text thực sự là hộp thoại / tiến độ Bò Mộng (chặn tuyệt đối lời chào "Ngươi...")
            if (TileMap.mapID == BoMongMapId || UpSmDailyDb.IsDailyQuestMessage(f))
            {
                if (f.Contains("bandanglamnhiemvu", StringComparison.Ordinal) && questType == UpSmDailyDb.T_NONE)
                {
                    npcGoal = G_DETAIL;
                }
                if (UpSmDailyDb.IsDailyQuestMessage(f))
                {
                    int cls = UpSmDailyDb.ClassifyQuestText(text);
                    if (cls != UpSmDailyDb.T_NONE)
                    {
                        bool changed = cls != questType;
                        questType = cls;
                        questMap = -1;
                        questMobTpl = -1;
                        questMobName = "";
                        if (cls == UpSmDailyDb.T_MOB && UpSmDailyDb.TryResolveMobQuest(text, out int m, out int tpl, out string mn))
                        {
                            questMap = m;
                            questMobTpl = tpl;
                            questMobName = mn;
                        }
                        if (changed)
                        {
                            lastProgressAtMs = nowMs;
                            pvpZeroProgressStrikes = 0;
                            logEvent?.Invoke(cls == UpSmDailyDb.T_MOB
                                ? $"Bò Mộng giao NV đánh {questMobName} (Map {questMap})"
                                : cls == UpSmDailyDb.T_KILL ? "Bò Mộng giao NV Đánh người"
                                : cls == UpSmDailyDb.T_GOLD ? "Bò Mộng giao NV Nhặt vàng" : "Bò Mộng giao NV mới");
                        }
                        if (npcGoal == G_DETAIL) npcGoal = G_TAKE;
                    }
                }
            }
        }

        private void PollTextTimeAndPopup(long nowMs, Action<string> logEvent)
        {
            if (GameScr.textTime != null)
            {
                for (int i = 0; i < GameScr.textTime.size(); i++)
                {
                    ItemTime it = GameScr.textTime.elementAt(i) as ItemTime;
                    if (it == null || it.idIcon < 0 || string.IsNullOrWhiteSpace(it.Text)) continue;
                    string sig = it.idIcon + "|" + it.Text;
                    if (sig == lastPolledTextSig) continue;
                    string f = ModConfig.Fold(it.Text);
                    if (UpSmDailyDb.IsDailyQuestMessage(f) || TryExtractFraction(it.Text, out _, out _))
                    {
                        lastPolledTextSig = sig;
                        OnServerFeedback(it.Text, nowMs, logEvent);
                    }
                }
            }
            if (TileMap.mapID == BoMongMapId)
            {
                ChatPopup pop = ChatPopup.serverChatPopUp ?? ChatPopup.currChatPopup ?? Char.chatPopup;
                if (pop?.says != null && pop.says.Length > 0)
                {
                    string joined = string.Join(" ", pop.says);
                    if (!string.IsNullOrWhiteSpace(joined) && joined != lastPolledPopupSig)
                    {
                        lastPolledPopupSig = joined;
                        logEvent?.Invoke("Bò Mộng nói: " + (joined.Length > 140 ? joined.Substring(0, 140) : joined));
                        OnServerFeedback(joined, nowMs, logEvent);
                    }
                }
            }
        }

        public static bool TryExtractFraction(string text, out int done, out int total)
        {
            done = 0;
            total = 0;
            if (string.IsNullOrEmpty(text)) return false;
            for (int i = 0; i < text.Length; i++)
            {
                if (text[i] != '/') continue;
                int l = i - 1;
                while (l >= 0 && char.IsDigit(text[l])) l--;
                int r = i + 1;
                while (r < text.Length && char.IsDigit(text[r])) r++;
                // Chặn ngày tháng YYYY/MM/DD hoặc DD/MM/YYYY và thời gian
                if ((l >= 0 && (text[l] == '/' || text[l] == ':')) || (r < text.Length && (text[r] == '/' || text[r] == ':')))
                    continue;
                int leftLen = i - (l + 1);
                int rightLen = r - (i + 1);
                if (leftLen <= 0 || leftLen > 7 || rightLen <= 0 || rightLen > 7) continue;
                if (int.TryParse(text.Substring(l + 1, leftLen), out int a)
                    && int.TryParse(text.Substring(i + 1, rightLen), out int b)
                    && a >= 0 && b > 0 && a <= b && b <= 1_000_000)
                {
                    done = a;
                    total = b;
                    return true;
                }
            }
            return false;
        }

        /// <summary>Chạy vai Bạn Đấu Cờ Đen đứng im cho đồng đội làm NV Đánh Người. Trả true nếu đang chiếm tick.</summary>
        public bool TickSparringTarget(Char me, long nowMs, Action<string, string> setState)
        {
            if (PvpRole != "target" || me == null) return false;
            TrackPvpMap(nowMs);
            if (GameOps.IsDead)
            {
                if (pvpDeadAtMs == 0) pvpDeadAtMs = nowMs;
                if (nowMs - pvpDeadAtMs >= 1200L)
                {
                    pvpDeadAtMs = nowMs;
                    Service.gI().returnTownFromDead();
                }
                setState?.Invoke("PVP", "Bạn đấu cờ đen: đã bị hạ -> về nhà chạy ra lại...");
                return true;
            }
            pvpDeadAtMs = 0;

            if (pvpMapId >= 0 && TileMap.mapID != pvpMapId)
            {
                if (!MapRouter.Instance.IsBusy || MapRouter.Instance.TargetMapId != pvpMapId)
                    MapRouter.Instance.GoTo(pvpMapId);
                setState?.Invoke("PVP", $"Bạn đấu cờ đen: chạy tới Map {pvpMapId}...");
                return true;
            }
            if (pvpZoneId >= 0 && TileMap.zoneID != pvpZoneId)
            {
                if (!UpSmChallenge.ShouldWaitChallengeZoneSettle(nowMs, pvpMapEnteredMs) && nowMs - lastZoneSwitchMs >= 3000L)
                {
                    lastZoneSwitchMs = nowMs;
                    Service.gI().requestChangeZone(pvpZoneId, -1);
                }
                setState?.Invoke("PVP", $"Bạn đấu cờ đen: sang khu K{pvpZoneId}...");
                return true;
            }
            if (me.cFlag != 8 && nowMs - lastFlagMs >= 3000L)
            {
                lastFlagMs = nowMs;
                Service.gI().getFlag(1, 8);
            }
            int standX = UpSmDailyDb.ComputeDailyPvpStandX(TileMap.pxw);
            if (System.Math.Abs(me.cx - standX) > 24 && nowMs - lastMoveMs >= 180L) { lastMoveMs = nowMs; GameOps.MoveToward(standX, GameOps.FindFloorY(standX, me.cy), 96, snapFloor: true); }
            setState?.Invoke("PVP", $"Bạn đấu cờ đen: đứng im tại K{TileMap.zoneID} cho đồng đội đấm...");
            return true;
        }

        /// <summary>Vòng chạy NV Hằng Ngày Bò Mộng. Trả true nếu đang xử lý NV hằng ngày.</summary>
        public bool TickDaily(Char me, UpSmProfile prof, UpSmSurvival survival, UpSmClanCreate clanCreate,
            UpSmCombatAndZone combat, bool sllPipelineActive, long nowMs, UpSmBridge bridge, Action<string, string> setState, bool mainQuestPending = false)
        {
            if (me == null || prof == null || GameOps.IsDead) return false;
            if (PvpRole == "target") return TickSparringTarget(me, nowMs, setState);

            int tid = UpSmQuest.GetCurrentTaskId(me);
            string subLow = UpSmQuestCatalog.GetCurrentSubNameLower(me);
            string mainLow = UpSmQuestCatalog.GetCurrentMainNameLower(me);
            // Ground-truth TeaMobi: Bò Mộng chỉ mở menu NV hằng ngày từ NV #12 (Vào 1 Bang hội) trở đi!
            if (!UpSmTelemetry.IsClanQuestReached(tid, 12, subLow, mainLow)
                || (survival != null && survival.IsMapLocked(BoMongMapId, tid)))
                return false;
            // Báo Go chuyển gậy gom vàng sang acc kế tiếp nếu Founder hết lượt Bò Mộng mà vẫn chưa đủ 10k vàng!
            if (!string.IsNullOrEmpty(pendingFailedReason))
            {
                string rsn = pendingFailedReason;
                pendingFailedReason = "";
                if (clanCreate != null && clanCreate.AutoCreateActive && me.xu < clanCreate.CreateGoldNeed)
                    bridge?.SendEvent("daily_gold_failed", $"{rsn}|{me.xu}");
            }

            if (string.Equals(doneDate, DateTime.Now.ToString("yyyy-MM-dd"), StringComparison.Ordinal)) return false;
            if (nowMs < backoffUntilMs) return false;

            bool forGold = clanCreate != null && clanCreate.WantsDailyQuestForGold(me, prof, sllPipelineActive);
            // Chế độ Đội hình 10 acc (auto_create_daily): khi chưa có Bang, CHỈ 1 acc Founder được bầu mới đi Bò Mộng!
            // Khi đã vào Bang và còn chuỗi NV chính mục tiêu (VD NV #12 -> #13) -> ưu tiên chạy NV chính trước!
            bool waitSquadClan = !sllPipelineActive && me.clan == null && prof.ProfileClanMode == "auto_create_daily";
            bool byProf = !waitSquadClan && (!mainQuestPending || IsPvpActive) && prof.AutoDailyQuest && (prof.DailyGoldTarget <= 0 || me.xu < prof.DailyGoldTarget);
            if (!forGold && !byProf) return false;
            PollTextTimeAndPopup(nowMs, msg => bridge?.SendEvent("quest_info", msg));

            int level = (forGold && clanCreate.CreateDailyOverride) ? clanCreate.CreateDailyLevel : prof.DailyLevel;
            bool doMob = (forGold && clanCreate.CreateDailyOverride) ? clanCreate.CreateDailyMob : prof.DailyDoMob;
            bool doGold = (forGold && clanCreate.CreateDailyOverride) ? clanCreate.CreateDailyGold : prof.DailyDoGold;
            bool doKill = (forGold && clanCreate.CreateDailyOverride) ? clanCreate.CreateDailyKill : prof.DailyDoKill;
            bool doThief = (forGold && clanCreate.CreateDailyOverride) ? clanCreate.CreateDailyThief : prof.DailyDoThief;

            // Kiểm tra loại tắt hoặc map chưa mở -> hủy NV ngay
            if (questType != UpSmDailyDb.T_NONE && npcGoal == G_TAKE)
            {
                bool allowed = (questType == UpSmDailyDb.T_MOB && doMob)
                    || (questType == UpSmDailyDb.T_GOLD && doGold)
                    || (questType == UpSmDailyDb.T_KILL && doKill)
                    || (questType == UpSmDailyDb.T_THIEF && doThief);
                bool mapBlocked = questType == UpSmDailyDb.T_MOB
                    && (questMap < 0 || !UpSmDailyDb.IsMapAccessibleForTask(questMap, tid)
                        || (survival != null && survival.IsMapLocked(questMap, tid)));
                if (!allowed || mapBlocked)
                {
                    npcGoal = G_CANCEL;
                    bridge?.SendEvent("quest_info", mapBlocked
                        ? $"Bò Mộng: Map {questMap} chưa mở (NV #{tid}) -> tự hủy nhận NV khác"
                        : "Bò Mộng: loại NV đã tắt -> tự hủy nhận NV khác");
                }
            }

            if (npcGoal == G_REWARD || npcGoal == G_CANCEL || npcGoal == G_DETAIL || questType == UpSmDailyDb.T_NONE)
            {
                if (PvpRole == "hunter" && (npcGoal == G_REWARD || npcGoal == G_CANCEL))
                {
                    bridge?.SendEvent("daily_kill_done", "ok");
                    ClearPvpSparring();
                }
                return TickBoMongNpc(me, level, nowMs, msg => bridge?.SendEvent("quest_info", msg), setState);
            }

            npcLoopSinceMs = 0;
            if (questType == UpSmDailyDb.T_MOB) return TickMobQuest(me, prof, survival, combat, nowMs, setState);
            if (questType == UpSmDailyDb.T_KILL) return TickKillQuest(me, nowMs, bridge, setState);
            if (questType == UpSmDailyDb.T_GOLD) return TickGoldQuest(me, prof, combat, nowMs, setState);

            npcGoal = G_CANCEL;
            return TickBoMongNpc(me, level, nowMs, msg => bridge?.SendEvent("quest_info", msg), setState);
        }

        public static bool IsUnsafeBoMongOption(string folded)
            => !string.IsNullOrEmpty(folded) && (folded.Contains("hoanthanhnhanh", StringComparison.Ordinal)
                || folded.Contains("nhanh", StringComparison.Ordinal) || folded.Contains("ngoc", StringComparison.Ordinal)
                || folded.Contains("thanhtich", StringComparison.Ordinal) || folded.Contains("nhiemvuthanh", StringComparison.Ordinal)
                || folded.Contains("cuahang", StringComparison.Ordinal) || folded.Contains("shop", StringComparison.Ordinal));

        public static bool IsUnsafeBoMongPrompt(string foldedPrompt)
            => !string.IsNullOrEmpty(foldedPrompt) && (foldedPrompt.Contains("hoanthanhnhanh", StringComparison.Ordinal)
                || foldedPrompt.Contains("200ngoc", StringComparison.Ordinal) || foldedPrompt.Contains("giangoc", StringComparison.Ordinal)
                || (foldedPrompt.Contains("ngocxanh", StringComparison.Ordinal) && foldedPrompt.Contains("buocnhiemvu", StringComparison.Ordinal)));

        public static int SelectBoMongMenuOption(string[] folded, int level, ref int npcGoal, ref int questType, ref int cancelBurst, ref int pvpStrikes, string foldedPrompt = "")
        {
            if (folded == null || folded.Length == 0) return -1;
            if (IsUnsafeBoMongPrompt(foldedPrompt)) return FindKeyRaw(folded, "tuchoi", "khong", "dong");
            // Tầng 1 Bò Mộng: LUÔN đi qua "Nhiệm vụ hằng ngày" trước mọi mục tiêu, tuyệt đối không bấm nhầm "Hoàn thành nhanh (200 ngọc)" hay "Nhiệm vụ thành tích"!
            int dailyTier1 = FindKey(folded, "nhiemvuhangngay", "nhiemvubomong");
            if (dailyTier1 >= 0) return dailyTier1;
            int idx = -1;
            if (npcGoal == G_REWARD)
            {
                idx = FindKey(folded, "nhanthuong", "tranhiemvu", "hoanthanh", "dongy");
                if (idx < 0)
                {
                    int lvlIdx = UpSmDailyDb.PickLevelMenuOption(folded, level);
                    if (lvlIdx >= 0) { questType = UpSmDailyDb.T_NONE; npcGoal = G_TAKE; cancelBurst = 0; pvpStrikes = 0; return lvlIdx; }
                    int detIdx = FindKey(folded, "chitiet");
                    if (detIdx >= 0) { npcGoal = G_DETAIL; return detIdx; }
                }
            }
            else if (npcGoal == G_CANCEL)
            {
                idx = FindKey(folded, "dongy", "huynhiemvu", "huy");
                if (idx < 0)
                {
                    int lvlIdx = UpSmDailyDb.PickLevelMenuOption(folded, level);
                    if (lvlIdx >= 0) { questType = UpSmDailyDb.T_NONE; npcGoal = G_TAKE; return lvlIdx; }
                }
            }
            else if (npcGoal == G_DETAIL)
            {
                idx = FindKey(folded, "chitiet");
                if (idx < 0)
                {
                    int rewIdx = FindKey(folded, "nhanthuong", "tranhiemvu", "hoanthanh");
                    if (rewIdx >= 0) { npcGoal = G_REWARD; return rewIdx; }
                    int lvlIdx = UpSmDailyDb.PickLevelMenuOption(folded, level);
                    if (lvlIdx >= 0) { questType = UpSmDailyDb.T_NONE; npcGoal = G_TAKE; return lvlIdx; }
                }
            }
            else
            {
                idx = FindKey(folded, "nhannhiemvu");
                if (idx < 0) idx = UpSmDailyDb.PickLevelMenuOption(folded, level);
                if (idx < 0)
                {
                    int rewIdx = FindKey(folded, "nhanthuong", "tranhiemvu", "hoanthanh", "dongy");
                    if (rewIdx >= 0) { npcGoal = G_REWARD; return rewIdx; }
                    int detIdx = FindKey(folded, "chitiet");
                    if (detIdx >= 0) { npcGoal = G_DETAIL; return detIdx; }
                }
            }
            return idx;
        }

        private bool TickBoMongNpc(Char me, int level, long nowMs, Action<string> logEvent, Action<string, string> setState)
        {
            if (TileMap.mapID != BoMongMapId) { npcLoopSinceMs = 0; if (!MapRouter.Instance.IsBusy || MapRouter.Instance.TargetMapId != BoMongMapId) MapRouter.Instance.GoTo(BoMongMapId); setState?.Invoke("DAILY", "Bay tới Rừng Karin gặp Bò Mộng..."); return true; }
            if (npcLoopSinceMs == 0) npcLoopSinceMs = nowMs;
            if (nowMs - npcLoopSinceMs >= 40_000L) { npcLoopSinceMs = 0; backoffUntilMs = nowMs + 600_000L; questType = UpSmDailyDb.T_NONE; npcGoal = G_TAKE; GameCanvas.menu?.doCloseMenu(); logEvent?.Invoke($"Bò Mộng: treo thoại 40s tại Map 47 ({(string.IsNullOrEmpty(lastMenuDiag) ? "no-menu" : lastMenuDiag)}) -> tạm nghỉ 10p để cày SM"); return false; }
            if (GameCanvas.panel != null && GameCanvas.panel.isShow) GameCanvas.panel.hide();

            // Ground-truth Controller.cs case 32: confirmMenu mở CẢ showMenu LẪN ChatPopup cùng lúc -> PHẢI xử lý showMenu TRƯỚC!
            if (GameCanvas.menu != null && GameCanvas.menu.showMenu && GameCanvas.menu.menuItems != null)
            {
                if (nowMs - lastNpcActMs < 550L) { setState?.Invoke("DAILY", "Đối thoại Bò Mộng..."); return true; }
                lastNpcActMs = nowMs;
                int n = GameCanvas.menu.menuItems.size();
                string[] raw = new string[n];
                string[] folded = new string[n];
                for (int i = 0; i < n; i++)
                {
                    raw[i] = GameOps.GetCommandText(GameCanvas.menu.menuItems.elementAt(i) as Command) ?? "";
                    folded[i] = ModConfig.Fold(raw[i]);
                }

                ChatPopup popCtx = ChatPopup.serverChatPopUp ?? ChatPopup.currChatPopup ?? Char.chatPopup;
                string promptText = popCtx?.says != null ? string.Join(" ", popCtx.says) : "";
                lastMenuDiag = $"chat='{promptText.Trim()}' opts=[{string.Join("|", raw)}]";
                if (!string.IsNullOrWhiteSpace(promptText)) OnServerFeedback(promptText, nowMs, logEvent);
                if (string.Equals(doneDate, DateTime.Now.ToString("yyyy-MM-dd"), StringComparison.Ordinal) || nowMs < backoffUntilMs) { GameCanvas.menu.doCloseMenu(); npcLoopSinceMs = 0; setState?.Invoke("DAILY", "Bò Mộng: đã hết lượt / tạm nghỉ..."); return true; }
                string promptFold = ModConfig.Fold(promptText);
                int idx = SelectBoMongMenuOption(folded, level, ref npcGoal, ref questType, ref cancelBurst, ref pvpZeroProgressStrikes, promptFold);
                if (idx >= 0) GameOps.SelectMenuIndex(idx);
                else
                {
                    if (nowMs - lastUnknownMenuLogMs >= 10_000L)
                    {
                        lastUnknownMenuLogMs = nowMs;
                        logEvent?.Invoke($"Bò Mộng menu lạ (goal={npcGoal}): [{string.Join(" | ", raw)}]");
                    }
                    GameCanvas.menu.doCloseMenu();
                }
                setState?.Invoke("DAILY", npcGoal == G_CANCEL ? "Bò Mộng: hủy nhiệm vụ..." : npcGoal == G_REWARD ? "Bò Mộng: nhận thưởng..." : "Bò Mộng: nhận nhiệm vụ hằng ngày...");
                return true;
            }

            ChatPopup cp = ChatPopup.serverChatPopUp ?? ChatPopup.currChatPopup;
            if (cp != null)
            {
                if (nowMs - lastNpcActMs >= 550L)
                {
                    lastNpcActMs = nowMs;
                    ChatPopup.performDelay = 0;
                    if (cp.cmdNextLine != null) cp.cmdNextLine.performAction();
                    else if (cp.cmdMsg2 != null) cp.cmdMsg2.performAction();
                    else if (cp.cmdMsg1 != null && cp.cmdMsg1.idAction != 1000) cp.cmdMsg1.performAction();
                    else { ChatPopup.currChatPopup = null; ChatPopup.serverChatPopUp = null; Char.isLockKey = false; }
                }
                setState?.Invoke("DAILY", "Đóng thoại Bò Mộng...");
                return true;
            }

            Npc npc = GameOps.FindNpc(BoMongNpcId);
            if (npc != null && nowMs - lastNpcActMs >= 1000L && GameOps.ApproachAndOpenNpc(npc))
                lastNpcActMs = nowMs;
            setState?.Invoke("DAILY", "Gặp Bò Mộng (Rừng Karin)...");
            return true;
        }

        private bool TickMobQuest(Char me, UpSmProfile prof, UpSmSurvival survival, UpSmCombatAndZone combat, long nowMs, Action<string, string> setState)
        {
            if (TileMap.mapID != questMap)
            {
                noMobSinceMs = 0;
                if (!MapRouter.Instance.IsBusy || MapRouter.Instance.TargetMapId != questMap)
                    MapRouter.Instance.GoTo(questMap);
                setState?.Invoke("DAILY", $"Bò Mộng: đi Map {questMap} đánh {questMobName}...");
                return true;
            }

            bool hasMob = false;
            if (GameScr.vMob != null)
            {
                for (int i = 0; i < GameScr.vMob.size(); i++)
                {
                    Mob m = GameScr.vMob.elementAt(i) as Mob;
                    if (!UpSmCombatHelper.IsMobAliveForCombat(m)) continue;
                    if (questMobTpl >= 0 && m.templateId != questMobTpl) continue;
                    hasMob = true;
                    break;
                }
            }
            if (!hasMob)
            {
                if (noMobSinceMs == 0) noMobSinceMs = nowMs;
                if (nowMs - noMobSinceMs >= 15_000L && nowMs - lastZoneSwitchMs >= 5000L)
                {
                    lastZoneSwitchMs = nowMs;
                    noMobSinceMs = nowMs;
                    int nextZ = PickAlternateDailyZone(survival, nowMs);
                    if (nextZ >= 0) Service.gI().requestChangeZone(nextZ, -1);
                    else Service.gI().openUIZone();
                }
                setState?.Invoke("DAILY", $"Bò Mộng: chờ quái {questMobName} (Map {questMap})...");
                return true;
            }
            noMobSinceMs = 0;
            combat.TickCombat(me, prof, null, nowMs, setState, $"Bò Mộng: đánh {questMobName} (M{questMap} K{TileMap.zoneID})", forcedMobTemplateId: questMobTpl);
            return true;
        }

        private bool TickKillQuest(Char me, long nowMs, UpSmBridge bridge, Action<string, string> setState)
        {
            TrackPvpMap(nowMs);
            if (PvpRole != "hunter" || pvpMapId < 0)
            {
                if (pvpEnteredAtMs == 0) pvpEnteredAtMs = nowMs;
                if (nowMs - pvpEnteredAtMs >= 35_000L)
                {
                    pvpEnteredAtMs = 0; npcGoal = G_CANCEL;
                    bridge?.SendEvent("quest_info", "Bò Mộng Đánh người: 35s không có bạn đấu -> tự hủy nhận NV khác");
                    setState?.Invoke("DAILY", "Bò Mộng Đánh người: không có bạn đấu -> tự hủy...");
                    return true;
                }
                if (nowMs - killNeedSentMs >= 6000L)
                {
                    killNeedSentMs = nowMs;
                    bridge?.SendEvent("daily_kill_need", $"1|{me.cgender}|{(me.cName ?? "").Trim()}");
                }
                setState?.Invoke("DAILY", "Bò Mộng Đánh người: chờ QLTK gom đồng đội cờ đen...");
                return true;
            }

            if (TileMap.mapID != pvpMapId)
            {
                if (!MapRouter.Instance.IsBusy || MapRouter.Instance.TargetMapId != pvpMapId)
                    MapRouter.Instance.GoTo(pvpMapId);
                setState?.Invoke("DAILY", $"Bò Mộng Đánh người: tới Map {pvpMapId}...");
                return true;
            }
            if (pvpZoneId >= 0 && TileMap.zoneID != pvpZoneId)
            {
                if (!UpSmChallenge.ShouldWaitChallengeZoneSettle(nowMs, pvpMapEnteredMs) && nowMs - lastZoneSwitchMs >= 3000L)
                {
                    lastZoneSwitchMs = nowMs;
                    Service.gI().requestChangeZone(pvpZoneId, -1);
                }
                setState?.Invoke("DAILY", $"Bò Mộng Đánh người: vào khu K{pvpZoneId}...");
                return true;
            }
            if (me.cFlag != 8 && nowMs - lastFlagMs >= 3000L)
            {
                lastFlagMs = nowMs;
                Service.gI().getFlag(1, 8);
                setState?.Invoke("DAILY", "Bò Mộng Đánh người: bật Cờ Đen...");
                return true;
            }

            if (pvpEnteredAtMs == 0) pvpEnteredAtMs = nowMs;
            long refMs = System.Math.Max(pvpEnteredAtMs, lastProgressAtMs);
            if (nowMs - refMs >= 95_000L)
            {
                bridge?.SendEvent("daily_kill_done", "timeout");
                ClearPvpSparring();
                pvpZeroProgressStrikes++;
                npcGoal = pvpZeroProgressStrikes >= 2 ? G_CANCEL : G_DETAIL;
                bridge?.SendEvent("quest_info", "Bò Mộng Đánh người: 95s không tăng tiến độ -> về gặp Bò Mộng kiểm tra/hủy");
                return true;
            }

            Char victim = FindSparringVictim(me);
            if (victim != null)
            {
                pvpEmptySinceMs = 0; pvpGhostResync = false;
                int safeX = UpSmDailyDb.ClampDailyPvpAttackX(victim.cx, TileMap.pxw);
                int floorY = GameOps.FindFloorY(safeX, victim.cy);
            if (System.Math.Abs(me.cx - safeX) > 24 || System.Math.Abs(me.cy - floorY) > 28)
                { if (nowMs - lastMoveMs >= 180L) { lastMoveMs = nowMs; GameOps.MoveToward(safeX, floorY, 96, snapFloor: true, exact: true); } }
                else
                {
                    Skill sk = PickAttackSkill(me);
                    long attackGap = System.Math.Max(450L, (sk != null && sk.coolDown > 0 ? sk.coolDown : 500) + 120L);
                    if (sk != null && nowMs - lastAttackMs >= attackGap)
                    {
                        if (victim.charID == lastPvpWhiffCharId && victim.cHP == lastPvpWhiffHp)
                        {
                            if (++pvpWhiffStreak >= 2)
                            {
                                pvpWhiffStreak = 0;
                                lastPvpSkillId = -1;
                                if (nowMs - lastFlagMs >= 2500L) { lastFlagMs = nowMs; Service.gI().getFlag(1, 8); }
                                GameOps.MoveToward(victim.cx, floorY, 120, snapFloor: true, exact: true);
                            }
                        }
                        else { lastPvpWhiffCharId = victim.charID; lastPvpWhiffHp = victim.cHP; pvpWhiffStreak = 0; }
                        if (me.cx != me.cxSend || me.cy != me.cySend) Service.gI().charMove();
                        me.cdir = victim.cx >= me.cx ? 1 : -1;
                        me.charFocus = victim;
                        me.mobFocus = null;
                        if (me.myskill != sk || lastPvpSkillId != sk.template.id) { me.myskill = sk; lastPvpSkillId = sk.template.id; lastAttackMs = nowMs - attackGap + 240L; Service.gI().selectSkill(sk.template.id); }
                        else
                        {
                            lastAttackMs = nowMs;
                            sk.lastTimeUseThisSkill = mSystem.currentTimeMillis();
                            emptyVec.removeAllElements();
                            targetVec.removeAllElements();
                            targetVec.addElement(victim);
                            Service.gI().sendPlayerAttack(emptyVec, targetVec, 2);
                        }
                    }
                }
                setState?.Invoke("DAILY", $"Bò Mộng: đấm {victim.cName} (K{TileMap.zoneID})...");
                return true;
            }
            pvpWhiffStreak = 0;
            int waitX = UpSmDailyDb.ComputeDailyPvpStandX(TileMap.pxw);
            if (System.Math.Abs(me.cx - waitX) > 36 && nowMs - lastMoveMs >= 220L) { lastMoveMs = nowMs; GameOps.MoveToward(waitX, GameOps.FindFloorY(waitX, me.cy), 96, snapFloor: true); }
            if (GameScr.vCharInMap == null || GameScr.vCharInMap.size() == 0)
            {
                if (pvpEmptySinceMs == 0) { pvpEmptySinceMs = nowMs; pvpGhostResync = false; }
                int gAct = UpSmChallenge.ClassifyChallengeGhostRecovery(pvpEmptySinceMs, pvpGhostResync, nowMs);
                if (gAct == 1) { pvpGhostResync = true; Service.gI().finishLoadMap(); }
                else if (gAct == 2) { pvpEmptySinceMs = 0; pvpGhostResync = false; lastZoneSwitchMs = nowMs; Service.gI().requestChangeZone(pvpZoneId == 0 ? 1 : 0, -1); }
            }
            else { pvpEmptySinceMs = 0; pvpGhostResync = false; }

            setState?.Invoke("DAILY", $"Bò Mộng Đánh người: chờ bạn đấu cờ đen tại K{TileMap.zoneID}...");
            return true;
        }

        private bool TickGoldQuest(Char me, UpSmProfile prof, UpSmCombatAndZone combat, long nowMs, Action<string, string> setState)
        {
            int farmMap = me.cgender == 1 ? 9 : (me.cgender == 2 ? 16 : 2);
            if (TileMap.mapID != farmMap)
            {
                if (!MapRouter.Instance.IsBusy || MapRouter.Instance.TargetMapId != farmMap)
                    MapRouter.Instance.GoTo(farmMap);
                setState?.Invoke("DAILY", $"Bò Mộng Nhặt vàng: sang Map {farmMap}...");
                return true;
            }
            if (GameScr.vItemMap != null)
            {
                for (int i = 0; i < GameScr.vItemMap.size(); i++)
                {
                    ItemMap it = GameScr.vItemMap.elementAt(i) as ItemMap;
                    if (it == null || !UpSmClanCreate.IsGoldTemplate(it)) continue;
                    if (it.playerId != -1 && it.playerId != 0 && it.playerId != me.charID && it.playerId != -me.charID) continue;
                    bool tdltActive = UpSmBuffAndFlag.IsTDLTActive();
                    combat.SharedLoot.StepPickItem(me, it, nowMs, tdltActive, hasThuHut: false,
                        hopPx: 120, pickGapMs: 450L, holdMs: 450L, maxTries: 4, blacklistMs: 12_000L);
                    setState?.Invoke("DAILY", "Bò Mộng: nhặt vàng...");
                    return true;
                }
            }
            combat.TickCombat(me, prof, null, nowMs, setState, $"Bò Mộng Nhặt vàng (M{farmMap} K{TileMap.zoneID})", forcedMobTemplateId: -1);
            return true;
        }

        private Char FindSparringVictim(Char me)
        {
            if (GameScr.vCharInMap == null) return null;
            for (int i = 0; i < GameScr.vCharInMap.size(); i++)
            {
                Char c = GameScr.vCharInMap.elementAt(i) as Char;
                if (c == null || c == me || c.charID <= 0 || c.cHP <= 0 || c.statusMe == 14) continue;
                if (pvpTargetChars.Count == 0) { if (c.cFlag != 0) return c; continue; }
                if (pvpTargetChars.Contains(UpSmChallenge.CleanCharName(c.cName))) return c;
            }
            return null;
        }

        private static Skill PickAttackSkill(Char me)
        {
            if (me?.vSkill == null) return me?.myskill;
            for (int i = 0; i < me.vSkill.size(); i++)
            {
                Skill s = me.vSkill.elementAt(i) as Skill;
                if (s?.template != null && s.template.type == 1) return s;
            }
            return me.myskill;
        }

        private static int PickAlternateDailyZone(UpSmSurvival surv, long nowMs)
            => UpSmDailyDb.PickAlternateDailyZonePure(TileMap.zoneID, GameScr.gI()?.zones, GameScr.gI()?.numPlayer, GameScr.gI()?.maxPlayer,
                z => surv != null && surv.IsZoneBlacklisted(TileMap.mapID, z, nowMs));

        private static int FindKey(string[] folded, params string[] keys)
        {
            for (int k = 0; k < keys.Length; k++)
                for (int i = 0; i < folded.Length; i++)
                    if (!IsUnsafeBoMongOption(folded[i]) && folded[i].Contains(keys[k], StringComparison.Ordinal)) return i;
            return -1;
        }

        private static int FindKeyRaw(string[] folded, params string[] keys)
        {
            for (int k = 0; k < keys.Length; k++)
                for (int i = 0; i < folded.Length; i++)
                    if (folded[i].Contains(keys[k], StringComparison.Ordinal)) return i;
            return -1;
        }
    }
}
