using System;
using System.Collections.Generic;
using Mod.Core;
using ModKit;

namespace Mod.UpSm
{
    /// <summary>
    /// Máy thực thi Nhiệm Vụ Chính viết mới hoàn toàn trên nền Mod.Core (MapRouter + GameOps + ActionGate).
    /// Điều phối chuỗi NV #0 -> Giftcode "tan thu nro" -> Tháp Karin / Tàu Pảy Pảy -> Bái Sư -> NV #12 Vào Bang.
    /// </summary>
    public sealed partial class UpSmQuest
    {
        public const string StarterGiftcode = "TAN THU NRO";

        public string PreferredMobKeyword { get; private set; } = "";
        public int[] PreferredMobTemplateIds { get; private set; }
        public bool StrictPreferredMob { get; private set; }
        public bool WasFightingQuestBoss { get; private set; }
        public bool HoldArmorOffForPayPay { get; private set; }
        public bool IsForceGiftcodeActive => forceGiftcodeMode;
        public long StepEnteredAtMs => stepEnteredAtMs;

        public static bool ShouldRestartStalledQuestStep(long stepElapsedMs, int noExpSec, int resetPointCount, bool isFightingBoss)
        {
            if (isFightingBoss) return false;
            if (resetPointCount >= 20 && stepElapsedMs >= 20000L && noExpSec >= 20) return true;
            if (noExpSec < 90) return false;
            return (resetPointCount >= 4 && stepElapsedMs >= 90000L) || stepElapsedMs >= 240000L;
        }

        private bool giftcodeDone;
        private bool giftcodeAutoFilled;
        private bool forceGiftcodeMode;
        private long forceGiftcodeStartMs;
        private string pendingGiftcode;
        private long giftcodeStartMs;
        private long giftcodeSubmittedMs;
        private int giftcodeTries;
        private long capsuleOpenStartMs;
        private int capsuleOpenTries;
        private long capsuleLastUseMs;
        private readonly HashSet<int> capsuleBlockedTids = new HashSet<int>();
        public HashSet<int> CapsuleBlockedTids => capsuleBlockedTids;

        private long lastActionMs;
        private long lastNpcOpenMs;
        private long lastMenuClickMs;
        private long lastClanJoinMs;
        private int clanJoinAttempts;
        private long lastFriendSwitchMs;
        private bool saoBangSweepRight = true;
        private long saoBangFlipMs;
        private string lastStepSig = "";
        private long stepEnteredAtMs;
        private readonly Dictionary<int, long> friendTriedUntil = new Dictionary<int, long>();

        /// <summary>
        /// Phân tầng ưu tiên cứng (Luật 14): trả true khi đang ở bước NV chính tuyến cần làm ngay
        /// (không phải bước chờ cày SM / chờ tạo bang), để tính năng phụ không cướp lái giữa bước NV.
        /// </summary>
        public bool IsActiveMainQuestStep(Char me, UpSmProfile prof, UpSmSurvival surv, int taskOverride, bool holdQuestForGroup)
        {
            if (me == null || prof == null || holdQuestForGroup) return false;
            int curTask = GetCurrentTaskId(me);
            if (TileMap.isTrainingMap() || curTask <= 2 || WasFightingQuestBoss) return true;
            string subLow = UpSmQuestCatalog.GetCurrentSubNameLower(me);
            string subFold = ModConfig.Fold(subLow);
            int curIdx = GetCurrentTaskIndex(me);
            if (UpSmChallenge.IsChallengeQuestStepPure(curTask, curIdx, subFold)) return true;
            if (!ShouldRunQuestNow(me, prof, taskOverride)) return false;
            if (surv != null && surv.BossPowerGate > 0 && me.cPower < surv.BossPowerGate) return false;
            int taskMapId = GameScr.getTaskMapId();
            sbyte taskNpcId = GameScr.getTaskNpcId();
            bool isReport = taskNpcId >= 0
                || UpSmI18n.ContainsAny(subFold, "xinphep", "baocao", "noichuyen", "report", "talk", "askpermission", "mengobrol", "lapor", "bicara");
            bool isClanStep = !isReport && UpSmI18n.IsClanQuestText(subFold, "");
            if (isClanStep && me.clan == null)
                return false;
            long reqPow = UpSmQuestCatalog.ExtractPowerRequirement(subLow);
            if ((reqPow > 0 && me.cPower < reqPow) || (taskMapId == -3 && reqPow <= 0))
                return false;
            bool isBossBattle = (taskMapId == 46 || UpSmI18n.ContainsAny(subFold, "thanmeo", "karin", "korin", "pay", "taopaipai"))
                && UpSmI18n.ContainsAny(subFold, "thachdau", "tapluyen", "danhbai", "tieudiet", "challenge", "practice", "defeat", "kill", "train", "tantang", "latihan", "kalahkan", "habisi");
            if (isBossBattle && me.cPower < 95000L && curTask >= 8) return false;
            return true;
        }

        public static int GetEffectiveClanMembers(Char me)
        {
            if (me?.clan == null) return 0;
            int c = me.clan.currMember;
            int pm = GameCanvas.panel?.myMember?.size() ?? 0;
            return pm > c ? pm : c;
        }

        public static int GetCurrentTaskId(Char me) => UpSmQuestCatalog.GetCurrentTaskId(me);
        public static int GetCurrentTaskIndex(Char me) => UpSmQuestCatalog.GetCurrentTaskIndex(me);
        public static string GetCurrentTaskTitle(Char me) => UpSmQuestCatalog.GetCurrentTaskTitle(me);
        public static bool IsCurrentQuestTargetBoss(Char ch, Char me) => UpSmQuestCatalog.IsCurrentQuestTargetBoss(ch, me);

        public void ResetForProfile()
        {
            ClearMobFilter();
            WasFightingQuestBoss = false; HoldArmorOffForPayPay = false;
            needReequipArmorAtKarin = false; payPayReequipLogged = false; payPayRemovedArmorId = -1;
            payPaySeenAtMs = 0; clanJoinAttempts = 0;
            capsuleOpenStartMs = 0; capsuleOpenTries = 0; capsuleLastUseMs = 0; capsuleBlockedTids.Clear();
            lastStepSig = ""; stepEnteredAtMs = 0;
        }

        public void ClearMobFilter() { PreferredMobKeyword = ""; PreferredMobTemplateIds = null; StrictPreferredMob = false; }

        public bool MatchesPreferredMob(Mob mob)
        {
            if (mob == null) return false;
            bool hasIds = PreferredMobTemplateIds != null && PreferredMobTemplateIds.Length > 0;
            bool hasKw = !string.IsNullOrEmpty(PreferredMobKeyword);
            if (!hasIds && !hasKw) return true;
            if (hasIds)
            {
                for (int i = 0; i < PreferredMobTemplateIds.Length; i++)
                    if (mob.templateId == PreferredMobTemplateIds[i]) return true;
            }
            if (hasKw)
            {
                string mName = ModConfig.Fold(mob.getTemplate()?.name ?? "");
                if (mName.Length > 0 && mName.Contains(ModConfig.Fold(PreferredMobKeyword), StringComparison.Ordinal))
                    return true;
            }
            return false;
        }

        public bool HasAnyPreferredMobInMap()
        {
            if (GameScr.vMob == null || (PreferredMobTemplateIds == null && string.IsNullOrEmpty(PreferredMobKeyword))) return false;
            for (int i = 0; i < GameScr.vMob.size(); i++)
            {
                Mob m = GameScr.vMob.elementAt(i) as Mob;
                if (m != null && !m.isMobMe && MatchesPreferredMob(m)) return true;
            }
            return false;
        }

        public void ToggleForceGiftcode(long nowMs, Action<string> logEvent)
        {
            if (forceGiftcodeMode)
            {
                forceGiftcodeMode = false;
                pendingGiftcode = null;
                logEvent?.Invoke("Đã hủy lệnh về nhà nhập mã tân thủ");
                return;
            }
            forceGiftcodeMode = true;
            forceGiftcodeStartMs = nowMs;
            giftcodeDone = false;
            giftcodeAutoFilled = false;
            pendingGiftcode = null;
            giftcodeStartMs = 0;
            giftcodeSubmittedMs = 0;
            giftcodeTries = 0;
            capsuleOpenStartMs = 0; capsuleOpenTries = 0; capsuleLastUseMs = 0; capsuleBlockedTids.Clear();
            logEvent?.Invoke($"Kích hoạt về nhà nhập mã tân thủ ({StarterGiftcode})");
        }

        public bool TryResolveClientInputGiftcode(string title, string firstFieldName, long nowMs, out string code)
        {
            if (TryConsumePendingGiftcode(nowMs, out code)) { giftcodeAutoFilled = true; return true; }
            if (!giftcodeAutoFilled && UpSmQuestCatalog.IsGiftcodeClientInputTitle(title, firstFieldName))
            {
                giftcodeAutoFilled = true;
                giftcodeDone = true;
                giftcodeSubmittedMs = nowMs;
                code = StarterGiftcode;
                return true;
            }
            code = null;
            return false;
        }

        public bool TryConsumePendingGiftcode(long nowMs, out string code)
        {
            if (!string.IsNullOrEmpty(pendingGiftcode))
            {
                code = pendingGiftcode;
                pendingGiftcode = null;
                giftcodeSubmittedMs = nowMs;
                giftcodeDone = true;
                return true;
            }
            code = null;
            return false;
        }

        public void OnServerInfo(string text, Char me, Action<string> logEvent)
        {
            if (string.IsNullOrWhiteSpace(text)) return;
            bool inHome = me != null && TileMap.mapID == me.cgender + 21;
            if (giftcodeSubmittedMs <= 0 && !inHome) return;
            string f = ModConfig.Fold(text);
            if (UpSmI18n.ContainsAny(f, "maqua", "giftcode", "danhanqua", "hethan", "expired", "alreadyused", "alreadyreceived", "invalid", "kode", "kadaluarsa", "sudahdigunakan", "tidakvalid")
                || (giftcodeSubmittedMs > 0 && UpSmI18n.IsReceivedGiftText(f)))
            {
                giftcodeDone = true;
                pendingGiftcode = null;
                logEvent?.Invoke("Phản hồi mã tân thủ: " + text);
            }
        }

        public static bool IsAutoCreateClanProfile(UpSmProfile prof)
            => prof != null && (prof.ProfileClanMode ?? "").StartsWith("auto_create_", StringComparison.Ordinal);

        public bool ShouldRunQuestNow(Char me, UpSmProfile prof, int taskOverride)
        {
            if (taskOverride <= 0) return ShouldRunQuestNow(me, prof);
            if (me == null || prof == null) return false;
            if (TileMap.isTrainingMap()) return true;
            int curTask = GetCurrentTaskId(me);
            if (curTask <= 2) return true;
            string sub = UpSmQuestCatalog.GetCurrentSubNameLower(me);
            string main = UpSmQuestCatalog.GetCurrentMainNameLower(me);
            // Chế độ Đội hình tự tạo Bang (auto_create_*): ở NV #12 chưa có Bang thì KHÔNG vào RunAutoJoinClan bang lạ -> đi farm SM/vàng chờ Chủ Bang kéo vào!
            if (IsAutoCreateClanProfile(prof) && me.clan == null && UpSmTelemetry.IsClanQuestReached(curTask, 12, sub, main))
                return false;
            if (taskOverride == 10) return !UpSmTelemetry.IsKarinQuestReached(curTask, 10, sub, main);
            if (taskOverride == 12) return !UpSmTelemetry.IsClanQuestReached(curTask, 12, sub, main);
            return !UpSmTelemetry.IsMilestoneTaskReached(curTask, taskOverride, sub, main);
        }

        public bool ShouldRunQuestNow(Char me, UpSmProfile prof)
        {
            if (me == null || prof == null) return false;
            if (TileMap.isTrainingMap()) return true;
            int curTask = GetCurrentTaskId(me);
            if (curTask <= 2) return true;

            string sub = UpSmQuestCatalog.GetCurrentSubNameLower(me);
            string main = UpSmQuestCatalog.GetCurrentMainNameLower(me);
            if (IsAutoCreateClanProfile(prof) && me.clan == null && UpSmTelemetry.IsClanQuestReached(curTask, 12, sub, main))
                return false;
            if (prof.MilestoneMode == "moc_1_karin")
                return !UpSmTelemetry.IsKarinQuestReached(curTask, prof.GetEffectiveTargetTaskId(), sub, main);
            if (prof.MilestoneMode == "moc_2_clan")
                return !UpSmTelemetry.IsClanQuestReached(curTask, prof.GetEffectiveTargetTaskId(), sub, main);
            if (!prof.DoMainQuest) return false;
            int effTask = prof.GetEffectiveTargetTaskId();
            return effTask > 0 && !UpSmTelemetry.IsMilestoneTaskReached(curTask, effTask, sub, main);
        }

        public bool RunForcedGiftcodeIfRequested(Char me, UpSmProfile prof, long nowMs, Action<string, string> setStatus, Action<string> logEvent)
        {
            if (!forceGiftcodeMode || me == null) return false;
            if (forceGiftcodeStartMs == 0) forceGiftcodeStartMs = nowMs;
            if (nowMs - forceGiftcodeStartMs > 180000L)
            {
                forceGiftcodeMode = false;
                pendingGiftcode = null;
                logEvent?.Invoke("Quá hạn nhập mã tân thủ (3p) -> quay lại cày");
                return false;
            }
            if (RunGiftcodeStep(me, prof, nowMs, true, setStatus, logEvent)) return true;
            forceGiftcodeMode = false;
            logEvent?.Invoke($"Hoàn tất nhập mã {StarterGiftcode} -> quay lại cày");
            return false;
        }

        public bool RunQuestStep(Char me, UpSmProfile prof, UpSmSurvival surv, UpSmLootPick sharedLoot, long nowMs, long mapEnteredAtMs,
            Action<string, string> setStatus, Action<string> logEvent, Action requestSwitchZone, out bool wantQuestCombat)
        {
            wantQuestCombat = false;
            ClearMobFilter();

            if (TileMap.isTrainingMap())
            {
                if (ChatPopup.currChatPopup != null || ChatPopup.serverChatPopUp != null) { AdvanceChatPopup(nowMs); return true; }
                NavigateTo(me.cgender + 21, setStatus, "Vào Nhà nhận nhiệm vụ đầu");
                return true;
            }
            if (HandlePayPayArmorReequip(me, nowMs, mapEnteredAtMs, setStatus, logEvent)) return true;
            if (TryAttackQuestBoss(me, nowMs, setStatus)) return true;
            if (surv.BossPowerGate > 0 && me.cPower < surv.BossPowerGate) return false;

            Task t = me.taskMaint;
            if (t == null && me.ctaskId == 9 && (me.nClass == null || me.nClass.classId == 0))
            {
                int mMap = me.cgender == 1 ? 13 : (me.cgender == 2 ? 20 : 5);
                sbyte mNpc = (sbyte)(me.cgender == 1 ? 14 : (me.cgender == 2 ? 15 : 13));
                if (TileMap.mapID != mMap) { NavigateTo(mMap, setStatus, "Đi bái sư học nghề"); return true; }
                InteractNpc(me, mNpc, nowMs, setStatus);
                return true;
            }
            if (t == null) return false;

            string sig = $"{t.taskId}:{t.index}:{TileMap.mapID}:{t.count}";
            if (sig != lastStepSig) { lastStepSig = sig; stepEnteredAtMs = nowMs; }

            if (t.taskId == 0) { RunTutorialTaskZero(me, t.index, nowMs, setStatus); return true; }
            if (RunGiftcodeStep(me, prof, nowMs, false, setStatus, logEvent)) return true;

            if (t.taskId == 2 && t.index == 0) Hint.isViewMap = true;
            if (t.taskId == 3 && t.index == 0) Hint.isViewPotential = true;

            string subLow = UpSmQuestCatalog.GetCurrentSubNameLower(me);
            string subFold = ModConfig.Fold(subLow);
            int taskMapId = GameScr.getTaskMapId();
            sbyte taskNpcId = GameScr.getTaskNpcId();

            bool isReport = taskNpcId >= 0 || UpSmI18n.ContainsAny(subFold, "xinphep", "baocao", "noichuyen", "report", "talk", "askpermission", "mengobrol", "lapor", "bicara");
            bool isClanStep = !isReport && UpSmI18n.IsClanQuestText(subFold, "");
            if (isClanStep || (prof.MilestoneMode == "moc_2_clan" && t.taskId > 12 && prof.AutoJoinClan && !string.IsNullOrEmpty(prof.TargetClanName) && me.clan == null))
            {
                if (me.clan != null)
                {
                    int mMap = me.cgender == 1 ? 13 : (me.cgender == 2 ? 20 : 5);
                    sbyte mNpc = (sbyte)(me.cgender == 1 ? 14 : (me.cgender == 2 ? 15 : 13));
                    if (TileMap.mapID != mMap) { NavigateTo(mMap, setStatus, "Về gặp Sư phụ trả NV Bang hội"); return true; }
                    InteractNpc(me, mNpc, nowMs, setStatus);
                    return true;
                }
                if (IsAutoCreateClanProfile(prof)) return false;
                if (prof.AutoJoinClan || prof.GetEffectiveTargetTaskId() > 12)
                {
                    string q = !string.IsNullOrEmpty(prof.TargetClanName) ? prof.TargetClanName : new[] { "a", "n", "t", "h" }[(clanJoinAttempts / 2) % 4];
                    RunAutoJoinClan(q, nowMs, setStatus);
                    return true;
                }
                return false;
            }

            long reqPow = UpSmQuestCatalog.ExtractPowerRequirement(subLow);
            if ((reqPow > 0 && me.cPower < reqPow) || (taskMapId == -3 && reqPow <= 0)) return false;

            if (taskNpcId < 0 && UpSmI18n.ContainsAny(subFold, "ketban", "makefriend", "addfriend", "friend", "berteman", "teman"))
            {
                RunMakeFriend(me, subFold, nowMs, setStatus, requestSwitchZone);
                return true;
            }

            if (TileMap.mapID != 47) payPaySeenAtMs = 0;
            if (UpSmQuestCatalog.IsPayPayEncounterStep(t, subFold))
            {
                if (TileMap.mapID != 47 && TileMap.mapID != 46) { NavigateTo(47, setStatus, "Tới Rừng Karin gặp Bò Mộng"); return true; }
                if (TileMap.mapID == 47)
                {
                    bool tauVisible = FindTauPayPay(me) != null;
                    if (tauVisible) payPaySeenAtMs = nowMs;
                    if (!tauVisible && (payPaySeenAtMs == 0 || nowMs - payPaySeenAtMs >= 12000L))
                    { InteractNpc(me, 17, nowMs, setStatus); return true; }
                    NavigateTo(46, setStatus, "Leo Tháp Karin tránh Tàu 77");
                    return true;
                }
                InteractNpc(me, 18, nowMs, setStatus);
                return true;
            }

            bool isBossBattle = (taskMapId == 46 || UpSmI18n.ContainsAny(subFold, "thanmeo", "karin", "korin", "pay", "taopaipai"))
                && UpSmI18n.ContainsAny(subFold, "thachdau", "tapluyen", "danhbai", "tieudiet", "challenge", "practice", "defeat", "kill", "train", "tantang", "latihan", "kalahkan", "habisi");
            if (isBossBattle && me.cPower < 95000L && t.taskId >= 8) { surv.SetBossPowerGate(140000L); return false; }

            int dstMap = UpSmQuestCatalog.ResolveEffectiveMapId(me, t, taskMapId, taskNpcId, subLow, subFold, nowMs, stepEnteredAtMs, surv);
            if (dstMap < 0) return false;

            if (TileMap.mapID != dstMap)
            {
                if ((TileMap.mapID == 46 || TileMap.mapID == 1) && dstMap == 47 && (UpSmI18n.ContainsAny(subFold, "pay", "taopaipai") || (t.taskId >= 8 && t.taskId <= 11 && !UpSmI18n.ContainsAny(subFold, "thanmeo", "karin", "korin"))))
                    if (TryUnequipArmorAtKarin(me, nowMs, setStatus, logEvent)) return true;
                NavigateTo(dstMap, setStatus, $"Đi map {dstMap} làm NV");
                return true;
            }

            MapRouter.Instance.Cancel();

            ItemMap qItem = FindQuestGroundItem(me, sharedLoot, subFold, t.taskId, taskNpcId, nowMs);
            if (qItem != null)
            {
                bool tdltActive = UpSmBuffAndFlag.IsTDLTActive();
                sharedLoot.StepPickItem(me, qItem, nowMs, tdltActive, hasThuHut: false,
                    hopPx: 96, pickGapMs: 420L, holdMs: 500L, maxTries: 6, blacklistMs: 20_000L);
                setStatus?.Invoke("QUEST", "Nhặt vật phẩm NV: " + qItem.template.name);
                return true;
            }

            if (taskNpcId >= 0)
            {
                sbyte effNpc = taskNpcId;
                if (t.taskId >= 11 && (TileMap.mapID == 5 || TileMap.mapID == 13 || TileMap.mapID == 20) && taskNpcId <= 2)
                    effNpc = (sbyte)(TileMap.mapID == 13 ? 14 : (TileMap.mapID == 20 ? 15 : 13));
                InteractNpc(me, effNpc, nowMs, setStatus);
                return true;
            }

            if (UpSmQuestCatalog.ShouldUseCombat(t, dstMap, subFold))
            {
                ConfigureMobFilter(t, dstMap, subLow, subFold);
                if (StrictPreferredMob && GameScr.vMob != null && GameScr.vMob.size() > 0 && !HasAnyPreferredMobInMap())
                {
                    long onMap = nowMs - mapEnteredAtMs;
                    int hintMap = UpSmQuestCatalog.GetHintMapForMob(PreferredMobKeyword, me.cgender);
                    if (onMap >= 3800L && hintMap >= 0 && hintMap != TileMap.mapID && !surv.IsMapLocked(hintMap, t.taskId))
                    { NavigateTo(hintMap, setStatus, $"Chuyển sang map {hintMap} tìm {PreferredMobKeyword}"); return true; }
                    // Luật 14: Cấm tự tắt StrictPreferredMob trên NV đánh quái chỉ định; hết quái thì chờ hồi sinh hoặc đổi khu!
                }
                wantQuestCombat = true;
                return true;
            }

            RunExploreAtMap(me, subFold, nowMs, setStatus);
            return true;
        }

        private void NavigateTo(int dstMap, Action<string, string> setStatus, string label)
        {
            if (!MapRouter.Instance.IsBusy || MapRouter.Instance.TargetMapId != dstMap)
                MapRouter.Instance.GoTo(dstMap);
            setStatus?.Invoke("TRAVEL", label);
        }

        private void ConfigureMobFilter(Task t, int dstMap, string subLow, string subFold)
        {
            ClearMobFilter();
            string kw = UpSmI18n.ExtractMobKeyword(subLow, t?.taskId ?? 0);
            if (kw.Length > 0)
            {
                PreferredMobKeyword = kw;
                StrictPreferredMob = true;
                PreferredMobTemplateIds = UpSmQuestCatalog.GetMobTemplateIds(kw);
                return;
            }
            if (UpSmI18n.ContainsAny(subFold, "7sao", "ngocrong", "7star", "dragonball", "bintang7", "bolanaga") || (t.taskId == 8 && t.index == 1))
            {
                PreferredMobTemplateIds = new[] { 10, 11, 12 };
                PreferredMobKeyword = dstMap == 12 ? "phi long mẹ" : (dstMap == 18 ? "quỷ bay mẹ" : "thằn lằn mẹ");
                StrictPreferredMob = true;
            }
        }

        private void RunTutorialTaskZero(Char me, int index, long nowMs, Action<string, string> setStatus)
        {
            int homeMap = me.cgender + 21;
            if (ChatPopup.currChatPopup != null || ChatPopup.serverChatPopUp != null) AdvanceChatPopup(nowMs);
            if (index != 3 && GameCanvas.panel != null && GameCanvas.panel.isShow) GameCanvas.panel.hide();
            if (index == 0 && TileMap.mapID == homeMap) { NavigateTo(me.cgender * 7, setStatus, "NV [0.0]: Ra làng"); return; }
            if (index == 0) { setStatus?.Invoke("QUEST", "NV [0.0]: Chạy tới cửa nhà"); GameOps.MoveToward(TileMap.pxw / 2, GameOps.FindFloorY(TileMap.pxw / 2, me.cy), 180, true); return; }
            if (TileMap.mapID != homeMap) { NavigateTo(homeMap, setStatus, "NV [0.1]: Vào Nhà gặp Ông"); return; }

            sbyte elder = GameScr.getTaskNpcId();
            if (elder < 0) elder = UpSmQuestCatalog.GetHomeElderNpcId(me.cgender);
            if (index == 3)
            {
                int boxIdx = UpSmQuestCatalog.FindTutorialBoxItemIndex(me);
                if (boxIdx >= 0)
                {
                    if (GameCanvas.panel == null || !GameCanvas.panel.isShow) { InteractNpc(me, 3, nowMs, setStatus); return; }
                    if (nowMs - lastActionMs >= 750L && ActionGate.TryPass(ActionChannel.Item, nowMs))
                    { lastActionMs = nowMs; Service.gI().getItem(0, (sbyte)boxIdx); setStatus?.Invoke("QUEST", "NV [0.3]: Lấy Rađa từ rương đồ"); }
                    return;
                }
                if (GameCanvas.panel != null && GameCanvas.panel.isShow) GameCanvas.panel.hide();
                int bagRadar = UpSmQuestCatalog.FindRadarIndexInBag(me);
                if (bagRadar >= 0 && nowMs - lastActionMs >= 750L && ActionGate.TryPass(ActionChannel.Item, nowMs))
                { lastActionMs = nowMs; Service.gI().getItem(4, (sbyte)bagRadar); setStatus?.Invoke("QUEST", "NV [0.3]: Mang Rađa"); return; }
                InteractNpc(me, elder, nowMs, setStatus);
                return;
            }
            if (index == 4 && (GameCanvas.menu == null || !GameCanvas.menu.showMenu) && GameScr.instance?.magicTree?.currPeas > 0 && nowMs - lastActionMs >= 1000L && ActionGate.TryPass(ActionChannel.Item, nowMs))
            { lastActionMs = nowMs; Service.gI().magicTree(1); return; }
            InteractNpc(me, elder, nowMs, setStatus);
        }

        private bool RunGiftcodeStep(Char me, UpSmProfile prof, long nowMs, bool forceManual, Action<string, string> setStatus, Action<string> logEvent)
        {
            Item cap = GameOps.FreeBagSlots() >= 1 ? UpSmPotentialAndGear.FindGiftCapsuleInBag(me, capsuleBlockedTids) : null;
            if (cap != null)
            {
                if (capsuleOpenStartMs == 0) capsuleOpenStartMs = nowMs;
                if (capsuleOpenTries >= 5 || nowMs - capsuleOpenStartMs >= 10_000L)
                {
                    capsuleBlockedTids.Add(cap.template.id);
                    capsuleOpenStartMs = 0; capsuleOpenTries = 0;
                    logEvent?.Invoke($"Bỏ qua [{cap.template.id}] {cap.template.name} sau 5 lần mở không mất — tiếp tục làm NV");
                }
                else
                {
                    if (GameCanvas.panel != null && GameCanvas.panel.isShow) GameCanvas.panel.hideNow();
                    if ((capsuleLastUseMs == 0 || nowMs - capsuleLastUseMs >= 1500L) && ActionGate.TryPass(ActionChannel.Item, nowMs))
                    {
                        capsuleLastUseMs = nowMs; capsuleOpenTries++;
                        logEvent?.Invoke($"Tự mở [{cap.template.id}] {cap.template.name} lấy Cải trang (lần {capsuleOpenTries}/5)");
                        Service.gI().useItem(0, 1, (sbyte)cap.indexUI, -1);
                    }
                    setStatus?.Invoke("QUEST", "Đang mở Cap thời trang lấy Cải trang...");
                    return true;
                }
            }
            else { capsuleOpenStartMs = 0; capsuleOpenTries = 0; }
            if (giftcodeSubmittedMs > 0 && nowMs - giftcodeSubmittedMs < 3500L)
            {
                UpSmPotentialAndGear.TickAutoEquip(me, prof, nowMs, HoldArmorOffForPayPay, 0, logEvent, forceStarter: true);
                setStatus?.Invoke("QUEST", "Chờ nhận và mặc quà mã tân thủ...");
                return true;
            }
            if (giftcodeDone) return false;
            if (!forceManual)
            {
                int tid = GetCurrentTaskId(me);
                if (tid < 1 || tid > 8 || me.cPower > 150000L || (me.arrItemBody?.Length > 5 && me.arrItemBody[5] != null)) { giftcodeDone = true; return false; }
            }

            int homeMap = me.cgender + 21;
            if (TileMap.mapID != homeMap) { NavigateTo(homeMap, setStatus, $"Về nhà nhập code {StarterGiftcode}"); return true; }
            if (giftcodeStartMs == 0) giftcodeStartMs = nowMs;
            if (nowMs - giftcodeStartMs > 35000L || giftcodeTries >= 6) { giftcodeDone = true; return false; }

            if (UpSmQuestCatalog.IsGiftcodeInputOpen(GameCanvas.currentDialog, GameCanvas.inputDlg, GameCanvas.currentScreen))
            { pendingGiftcode ??= StarterGiftcode; setStatus?.Invoke("QUEST", $"Đang điền mã: {StarterGiftcode}"); return true; }

            sbyte elderId = UpSmQuestCatalog.GetHomeElderNpcId(me.cgender);
            if (GameCanvas.menu != null && GameCanvas.menu.showMenu && GameCanvas.menu.menuItems != null)
            {
                if (nowMs - lastMenuClickMs < 650L) return true;
                if (UpSmQuestCatalog.IsPromoMenu(GameCanvas.menu.menuItems))
                { if (GameOps.SelectMenuContains("tuchoi", "khong", "dong", "boqua", "no", "close", "cancel", "decline", "tidak", "tutup", "batal")) { lastMenuClickMs = nowMs; lastNpcOpenMs = nowMs + 800L; } return true; }
                int giftIdx = GameOps.FindMenuIndexContains("nhanqua", "nhapmatanthu", "matanthu", "gift", "code", "maqua", "quatang", "nhapma", "tanthu", "hadiah", "kode", "redeem");
                if (giftIdx >= 0)
                { if (GameOps.SelectMenuIndex(giftIdx)) { lastMenuClickMs = nowMs; pendingGiftcode = StarterGiftcode; lastNpcOpenMs = nowMs + 3000L; } return true; }
                if (GameCanvas.menu.menuItems.size() == 1 && GameOps.SelectMenuContains("ok", "dong", "close", "tutup")) { lastMenuClickMs = nowMs; return true; }
                int subIdx = giftcodeTries < 3 ? GameOps.FindMenuIndexContains("noichuyen", "chucnang", "sukien", "khac", "chat", "talk", "event", "other", "mengobrol", "bicara", "acara", "lainnya") : -1;
                if (subIdx >= 0) { if (GameOps.SelectMenuIndex(subIdx)) { lastMenuClickMs = nowMs; giftcodeTries++; } return true; }
                if (GameOps.SelectMenuContains("tuchoi", "dong", "khong", "no", "close", "cancel", "tidak", "tutup", "batal")) { lastMenuClickMs = nowMs; lastNpcOpenMs = nowMs + 800L; giftcodeTries++; return true; }
                GameOps.CloseMenu(); lastMenuClickMs = nowMs; giftcodeTries += 2;
                if (giftcodeTries >= 5) giftcodeDone = true;
                return true;
            }
            if (ChatPopup.currChatPopup != null || ChatPopup.serverChatPopUp != null) { AdvanceChatPopup(nowMs); return true; }
            InteractNpc(me, elderId, nowMs, setStatus);
            return true;
        }

        private void InteractNpc(Char me, sbyte npcId, long nowMs, Action<string, string> setStatus)
        {
            Npc npc = GameOps.FindNpc(npcId) ?? GameScr.getNpcTask();
            if (npc == null) { setStatus?.Invoke("QUEST", $"Chờ NPC #{npcId}..."); return; }

            if (GameCanvas.menu != null && GameCanvas.menu.showMenu && GameCanvas.menu.menuItems != null && GameCanvas.menu.menuItems.size() > 0)
            {
                if (nowMs - lastMenuClickMs < 850L) return;
                lastMenuClickMs = nowMs;
                lastNpcOpenMs = nowMs + 800L;
                GameOps.SelectMenuIndex(UpSmQuestCatalog.ChooseQuestMenuIndex(GameCanvas.menu.menuItems));
                return;
            }
            if (ChatPopup.currChatPopup != null || ChatPopup.serverChatPopUp != null) { AdvanceChatPopup(nowMs); return; }
            if (TileMap.mapID == 46 && (npc.statusMe == 15 || npc.isHide)) { setStatus?.Invoke("QUEST", "Chờ Thần Mèo vào thế..."); return; }
            if (nowMs - lastNpcOpenMs >= 1300L && GameOps.ApproachAndOpenNpc(npc)) lastNpcOpenMs = nowMs;
            setStatus?.Invoke("QUEST", $"Đối thoại {npc.template?.name ?? $"NPC#{npcId}"}");
        }

        public void TryDismissBlockingPopup(long nowMs)
        {
            if (ChatPopup.currChatPopup != null || ChatPopup.serverChatPopUp != null)
                AdvanceChatPopup(nowMs);
        }

        private void AdvanceChatPopup(long nowMs)
        {
            if (nowMs - lastMenuClickMs < 650L) return;
            lastMenuClickMs = nowMs;
            ChatPopup cp = ChatPopup.currChatPopup ?? ChatPopup.serverChatPopUp;
            if (cp == null) return;
            ChatPopup.performDelay = 0;
            if (cp.cmdNextLine != null) cp.cmdNextLine.performAction();
            else if (cp.cmdMsg2 != null) cp.cmdMsg2.performAction();
            else if (cp.cmdMsg1 != null && cp.cmdMsg1.idAction != 1000) cp.cmdMsg1.performAction();
            else { ChatPopup.currChatPopup = null; ChatPopup.serverChatPopUp = null; Char.isLockKey = false; }
        }

        private void RunExploreAtMap(Char me, string subFold, long nowMs, Action<string, string> setStatus)
        {
            if (TileMap.mapID == 46 && nowMs - stepEnteredAtMs >= 1200L) { InteractNpc(me, 18, nowMs, setStatus); return; }
            if ((TileMap.mapID == 42 || TileMap.mapID == 43 || TileMap.mapID == 44) && (UpSmI18n.ContainsAny(subFold, "saobang", "duabe", "meteor", "star", "child", "baby", "bintangjatuh", "bocah", "bayi") || GetCurrentTaskId(me) == 3))
            {
                int leftX = System.Math.Min(120, System.Math.Max(48, TileMap.pxw / 6));
                int rightX = System.Math.Max(leftX + 120, TileMap.pxw - 110);
                int dstX = saoBangSweepRight ? rightX : leftX;
                if (System.Math.Abs(me.cx - dstX) <= 56 || (saoBangFlipMs > 0 && nowMs - saoBangFlipMs >= 7000L))
                { saoBangSweepRight = !saoBangSweepRight; saoBangFlipMs = nowMs; dstX = saoBangSweepRight ? rightX : leftX; }
                else if (saoBangFlipMs == 0) saoBangFlipMs = nowMs;
                GameOps.MoveToward(dstX, GameOps.FindFloorY(dstX, me.cy), 180, snapFloor: true);
                setStatus?.Invoke("QUEST", "Quét vách núi tìm Đứa bé / Sao băng...");
                return;
            }
            int tx = me.x_hint > 0 ? me.x_hint : System.Math.Max(60, TileMap.pxw / 2);
            int ty = me.y_hint > 0 ? GameOps.FindFloorY(tx, me.y_hint) : GameOps.FindFloorY(tx, me.cy);
            GameOps.MoveToward(tx, ty, 180, snapFloor: true);
            setStatus?.Invoke("QUEST", "Hoàn tất bước " + GetCurrentTaskTitle(me));
        }
    }
}
