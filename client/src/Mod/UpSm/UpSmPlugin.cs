using System;
using System.Collections.Generic;
using Mod.Core;
using ModKit;

namespace Mod.UpSm
{
    /// <summary>
    /// Plugin chính Auto Up Sức Mạnh &amp; Nhiệm Vụ Theo 3 Mốc trên nền clean-room NRO v250.
    /// Điều phối: UpSmBridge (Go QLTK NDJSON) + UpSmCreateChar + UpSmSurvival + UpSmQuest + UpSmCombatAndZone + UpSmTelemetry.
    /// </summary>
    public sealed partial class UpSmPlugin : ModPluginBase
    {
        public static readonly UpSmPlugin Instance = new UpSmPlugin();

        private readonly UpSmBridge bridge = new UpSmBridge();
        private readonly UpSmAutoReg autoReg = new UpSmAutoReg();
        private readonly UpSmClanCoordinator clanCoord = new UpSmClanCoordinator();
        private readonly UpSmClanCreate clanCreate = new UpSmClanCreate();
        private readonly UpSmDaily daily = new UpSmDaily();
        private readonly UpSmChallenge challenge = new UpSmChallenge();
        private readonly UpSmCreateChar createChar = new UpSmCreateChar();
        private readonly UpSmSurvival survival = new UpSmSurvival();
        private readonly UpSmBuffAndFlag buffFlag = new UpSmBuffAndFlag();
        private readonly UpSmCharm charm = new UpSmCharm();
        private readonly UpSmSkill3 skill3 = new UpSmSkill3();
        private readonly UpSmSkillLearn skillLearn = new UpSmSkillLearn();
        private readonly UpSmShopGear shopGear = new UpSmShopGear();
        private readonly UpSmGroupAndDrop groupDrop = new UpSmGroupAndDrop();
        private readonly UpSmClanBean clanBean = new UpSmClanBean();
        private readonly UpSmQuest quest = new UpSmQuest();
        private readonly UpSmCombatAndZone combat = new UpSmCombatAndZone();

        private Win32Host hostRef;
        private UpSmProfile profile = new UpSmProfile();
        private bool active;
        private int overrideMapId = -1;
        private string overrideZoneMode = "empty";
        private int overrideZoneId;
        private int overrideGender = -1;
        private int targetTaskOverride;
        private long targetPowerOverride;

        private string fsmState = "LOGIN";
        private string statusText = "Khởi động v250...";
        private long mapEnteredAtMs;
        private long lastTelemetryAtMs;
        private long lastHeartbeatAtMs;
        private long clientInputOpenedAtMs;
        private string lastTaskRouteSig = "";
        private long sessionStartPower = -1;
        private long sessionStartAtMs;
        private long cachedPowerPerMin;
        private bool milestoneSent;
        private long pendingExitAtMs;
        private bool blackScreenActive;
        private readonly Dictionary<string, int> knownSkhCounts = new Dictionary<string, int>(8);
        private bool skhTrackerInit;
        private bool fatalForwarded;
        private long lastUnreachableSentMs;
        private SessionPhase lastLoggedSessionPhase = SessionPhase.Standby;

        public override string Name => "UpSm.Engine";

        public static bool EvaluateMilestoneReached(UpSmProfile prof, long power, int curTask, bool hasClan, string subLow, string mainLow)
            => UpSmTelemetry.EvaluateMilestoneReached(prof, power, curTask, hasClan, subLow, mainLow);

        public static void OnAutoUserRegistered(string realUser)
            => Instance.autoReg.OnReceived(realUser, Instance.bridge);

        public override void OnInit(Win32Host host)
        {
            hostRef = host;
            active = ModConfig.GetExtraBool("upsmProtocol", false);
            if (!active) return;

            profile = UpSmProfile.LoadFromFile(ModConfig.GetExtra("profileFile", ""));
            overrideMapId = ModConfig.GetExtraInt("mapId", -1);
            overrideZoneMode = ModConfig.GetExtra("zoneMode", profile.ZoneStrategy);
            overrideZoneId = ModConfig.GetExtraInt("zoneId", profile.FixedZoneID);
            overrideGender = ModConfig.GetExtraInt("gender", -1);
            targetTaskOverride = System.Math.Max(0, ModConfig.GetExtraInt("targetTaskOverride", 0));
            targetPowerOverride = long.TryParse(ModConfig.GetExtra("targetPowerOverride", "0"), out long tpOv) && tpOv > 0 ? tpOv : 0L;
            string accRole = ModConfig.GetExtra("accountRole", "");
            clanCoord.Configure(
                accRole,
                ModConfig.GetExtraInt("assignedClanId", 0),
                ModConfig.GetExtra("assignedClanName", ""),
                ModConfig.GetExtra("clanJoinMode", ""));
            clanCreate.ConfigureRole(accRole);

            ApplyProfileSettings();
            charm.OnProfileChanged(profile);
            shopGear.OnProfileChanged(profile);
            if (ModConfig.IpcPort > 0)
                bridge.Start(ModConfig.IpcPort, ModConfig.AccountId, ModConfig.Username);
        }

        public override void OnShutdown() => bridge.Stop();
        public override void OnMapLoaded(int mapId, int zoneId)
        {
            mapEnteredAtMs = Environment.TickCount64;
            combat.ClearStaleAutoZoneOnMapChange(mapEnteredAtMs);
        }

        public override void OnDialog(string text)
        {
            if (!active || string.IsNullOrWhiteSpace(text)) return;
            if (GameOps.InGame) HandleInGameNotice(text);
            else createChar.HandleDialog(text, Environment.TickCount64, bridge, SetState);
        }

        public override void OnServerInfo(string text)
        {
            if (!active || string.IsNullOrWhiteSpace(text)) return;
            if (!GameOps.InGame) { createChar.HandleServerInfo(text, Environment.TickCount64, bridge, SetState); return; }
            HandleInGameNotice(text);
        }

        private void HandleInGameNotice(string text)
        {
            string f = ModConfig.Fold(text);
            MaintenanceNoticeKind maint = SessionGuard.ClassifyMaintenanceNotice(text);
            if (maint == MaintenanceNoticeKind.AdvanceWarning) { bridge.SendEvent("maint_notice", text); return; }
            if (maint == MaintenanceNoticeKind.Imminent) { bridge.SendEvent("server_maintenance", "imminent|" + text); return; }
            if (maint == MaintenanceNoticeKind.Active) { bridge.SendEvent("server_maintenance", text); return; }
            if (IsGuestProtectWallNotice(text) && (GameOps.Me?.cPower ?? 0) >= 1_450_000L)
            { MapRouter.Instance.Cancel(); bridge.SendEvent("fatal_error", "Acc Guest (-101) đạt mốc 1.5M SM bị TeaMobi khóa chuyển map — cần đăng ký bảo vệ tài khoản hoặc dùng acc email/MK"); hostRef?.RequestQuit(); return; }
            long infoNow = Environment.TickCount64;
            if (UpSmI18n.IsNeedPotentialNotice(f)) UpSmPotentialAndGear.BackoffPotential(infoNow, 10_000L);
            if (UpSmI18n.IsLockedMapNotice(f)) HandleLockedMapFeedback(infoNow);
            quest.OnServerInfo(text, GameOps.Me, msg => bridge.SendEvent("quest_info", msg));
            clanCoord.OnServerFeedback(text);
            charm.OnServerFeedback(text);
            buffFlag.OnServerFeedback(text, GameOps.Me);
            clanCreate.OnServerFeedback(text);
            survival.OnServerFeedback(text, infoNow);
            groupDrop.OnServerFeedback(text, infoNow);
            clanBean.OnServerFeedback(text, infoNow);
            skillLearn.OnServerFeedback(text, infoNow, msg => bridge.SendEvent("quest_info", msg));
            shopGear.OnServerFeedback(text, infoNow);
            daily.OnServerFeedback(text, infoNow, msg => bridge.SendEvent("quest_info", msg));
        }

        public override void OnDisconnected(bool isMainSession)
        {
            if (!active) return;
            if (isMainSession)
            {
                Char discMe = GameOps.Me;
                if (discMe != null) { discMe.cFlag = 0; discMe.cTypePk = 0; }
                ResetCaptchaTracking(); combat.ResetNoExpTimer(0L); combat.ResetStoreSellSession(); clanCoord.OnReconnect(); clanCreate.OnDisconnected(); buffFlag.OnDisconnected(); challenge.OnDisconnected(); charm.OnDisconnected(); skill3.OnDisconnected(); skillLearn.OnDisconnected(); shopGear.OnDisconnected(); UpSmPotentialAndGear.ResetPending();
            }
            if (GameOps.InGame) return;
            string scr = GameCanvas.currentScreen?.GetType().Name ?? "null";
            CrashDiagnostics.Mark($"preworld-disc main={isMainSession} screen={scr} phase={SessionGuard.Instance.Phase}");
        }

        public override void OnClientInput(string title, TField[] fields)
        {
            if (!active || fields == null || fields.Length == 0) return;
            long nowMs = Environment.TickCount64;
            clientInputOpenedAtMs = nowMs;
            if (quest.TryResolveClientInputGiftcode(title, fields[0]?.name ?? "", nowMs, out string code))
            {
                fields[0]?.setText(code);
                Assets.src.g.ClientInput.instance?.perform(2, null);
                bridge.SendEvent("quest_info", $"Tự điền mã tân thủ: {code}");
                clientInputOpenedAtMs = 0;
            }
        }

        public override void OnCaptchaImage(byte[] pngBytes, string challenge)
            => HandleCaptchaImageReceived(pngBytes, challenge, Environment.TickCount64);

        public override void OnCaptchaExploded()
            => HandleCaptchaExploded(Environment.TickCount64);

        public override bool OnChatCommand(string text)
        {
            string low = text.Trim().ToLowerInvariant();
            if (low == "/giftcode")
            {
                quest.ToggleForceGiftcode(Environment.TickCount64, msg => bridge.SendEvent("quest_info", msg));
                ModHost.Notify("Giftcode: " + (quest.IsForceGiftcodeActive ? "BẬT" : "TẮT"));
                return true;
            }
            if (low.StartsWith("/co", StringComparison.Ordinal))
            {
                string arg = low.Length > 3 ? low.Substring(3).Trim() : "8";
                int fl = int.TryParse(arg, out int parsed) ? System.Math.Clamp(parsed, 0, 8) : 8;
                buffFlag.SetManualFlagOverride(fl);
                ModHost.Notify(fl == 0 ? "Tắt cờ PK" : $"Bật cờ #{fl}");
                return true;
            }
            if (low == "/ht" || low == "/bag")
            {
                BagViewMod.ToggleLayout();
                return true;
            }
            if (low == "/upsm")
            {
                ModHost.Notify($"UpSM [{fsmState}] {profile.GetMilestoneShortLabel()} | {statusText}");
                return true;
            }
            return false;
        }

        public override void OnTick(int frameTick, long nowMs)
        {
            if (!active) return;
            bridge.PumpInbound(cmd => HandleServerCmd(cmd, nowMs));
            autoReg.TickAckRetry(nowMs, bridge);

            if (GameCanvas.currentDialog == GameCanvas.inputDlg && GameCanvas.inputDlg != null
                && quest.TryConsumePendingGiftcode(nowMs, out string code))
            {
                GameCanvas.inputDlg.tfInput?.setText(code);
                GameCanvas.inputDlg.center?.performAction();
            }
            if (GameCanvas.currentScreen is Assets.src.g.ClientInput ci)
            {
                if (ci.tf != null && ci.tf.Length > 0
                    && quest.TryResolveClientInputGiftcode("", ci.tf[0]?.name ?? "", nowMs, out string ciCode))
                {
                    ci.tf[0]?.setText(ciCode);
                    ci.perform(2, null);
                    bridge.SendEvent("quest_info", $"Tự điền mã tân thủ: {ciCode}");
                    clientInputOpenedAtMs = 0;
                }
                else
                {
                    if (clientInputOpenedAtMs == 0) clientInputOpenedAtMs = nowMs;
                    else if (nowMs - clientInputOpenedAtMs >= 1600L)
                    { ci.perform(1, null); clientInputOpenedAtMs = 0; }
                }
            }
            else clientInputOpenedAtMs = 0;

            if (ModConfig.Paused) { SetState("PAUSED", "Đã tạm dừng"); MaybeSendTelemetry(nowMs); return; }

            if (!GameOps.InGame)
            {
                if (SessionGuard.Instance.Phase == SessionPhase.InGame && (Char.isLoadingMap || GameCanvas.currentScreen is TransportScr))
                {
                    SetState("TRAVEL", GameCanvas.currentScreen is TransportScr ? "Đang bay tàu vũ trụ..." : "Đang chuyển map...");
                    MaybeSendTelemetry(nowMs);
                    return;
                }
                bool handledPreWorld = createChar.TickPreWorldScreens(nowMs, profile, overrideGender, bridge, hostRef, SetState);
                SyncPreWorldSessionStatus(nowMs, handledPreWorld);
                ForwardSessionGuardAlerts(nowMs);
                if (nowMs - lastHeartbeatAtMs >= 2000L)
                { lastHeartbeatAtMs = nowMs; bridge.SendEvent("login_heartbeat", statusText); }
                return;
            }

            Char me = GameOps.Me;
            fatalForwarded = false;
            createChar.OnEnteredWorld();
            long hudNowUnix = UpSmCharm.NowUnixMs(); charm.SyncInGameCharmHud(nowMs, hudNowUnix); skillLearn.SyncInGameLearnHud(nowMs, hudNowUnix);
            if (me != null && !Char.ischangingMap && !TileMap.isInAirMap())
            {
                int wantSpeed = System.Math.Clamp(profile.CharSpeed, 4, 9);
                if (me.cspeed != wantSpeed) me.cspeed = wantSpeed;
            }

            // Leader & Gold Mule Isolation Invariants
            if (clanCoord.IsClanLeader)
            {
                combat.ResetNoExpTimer(nowMs);
                clanCoord.TickLeader(me, nowMs, bridge, SetState);
                MaybeSendTelemetry(nowMs);
                return;
            }
            if (clanCreate.IsGoldMule)
            {
                ModConfig.SetExtra("autoBean", "0"); combat.ResetNoExpTimer(nowMs);
                if (MapRouter.Instance.IsBusy) { SetState("TRAVEL", MapRouter.Instance.StateLabel); MaybeSendTelemetry(nowMs); return; }
                clanCreate.TickGoldMule(me, nowMs, bridge, SetState);
                MaybeSendTelemetry(nowMs);
                return;
            }
            if (daily.IsSparringTarget || challenge.IsTargetRole)
            {
                ModConfig.SetExtra("autoBean", "0"); combat.ResetNoExpTimer(nowMs);
                if (MapRouter.Instance.IsBusy) { SetState("TRAVEL", MapRouter.Instance.StateLabel); MaybeSendTelemetry(nowMs); return; }
                if (challenge.IsTargetRole) challenge.TickTarget(me, nowMs, bridge, SetState); else daily.TickSparringTarget(me, nowMs, SetState);
                MaybeSendTelemetry(nowMs); return;
            }
            bool hasBatTu = charm.IsCharmActive(217, hudNowUnix);
            bool suppressHomeBean = challenge.NoHomeBeanActive && (TileMap.mapID == me.cgender + 21 || challenge.IsActive);
            ModConfig.SetExtra("beanHpSkip", hasBatTu ? "1" : "0");
            ModConfig.SetExtra("autoBean", (suppressHomeBean || skill3.ShouldDeferBean(me, profile, nowMs)) ? "0" : "1");

            SamplePowerRate(me, nowMs);
            combat.TrackExpProgress(me, nowMs);
            if (quest.WasFightingQuestBoss || daily.IsPvpActive || challenge.IsActive) combat.ResetNoExpTimer(nowMs);
            if (survival.TrackDeathAndPenalty(me, nowMs, quest.WasFightingQuestBoss || daily.IsPvpActive || challenge.IsActive, msg => bridge.SendEvent("quest_info", msg)))
                bridge.SendEvent("boss_zone", $"{TileMap.mapID}:{TileMap.zoneID}");
            buffFlag.TrackFlagDeath(me, GameOps.IsDead, quest.WasFightingQuestBoss || daily.IsPvpActive || challenge.IsActive, nowMs, msg => bridge.SendEvent("quest_info", msg));

            if (GameOps.IsDead) { skill3.AbortCharge(me); SetState("DEAD", "Đang hồi sinh về nhà..."); MaybeSendTelemetry(nowMs); return; }
            if (HandleMilestoneCompletion(me, nowMs)) { MaybeSendTelemetry(nowMs); return; }
            if (!clanCreate.AutoCreateActive && clanCoord.IsClonePipelineActive)
            {
                string subLow = UpSmQuestCatalog.GetCurrentSubNameLower(me);
                string mainLow = UpSmQuestCatalog.GetCurrentMainNameLower(me);
                if (UpSmTelemetry.IsClanQuestReached(UpSmQuest.GetCurrentTaskId(me), 12, subLow, mainLow))
                {
                    if (clanCoord.TickClone(me, nowMs, bridge, SetState))
                    {
                        combat.ResetNoExpTimer(nowMs);
                        MaybeSendTelemetry(nowMs);
                        return;
                    }
                }
            }
            if (TickCaptchaGuard(me, nowMs)) { MaybeSendTelemetry(nowMs); return; }
            int homeNoExpSec = combat.GetLastExpSec(nowMs);
            if (UpSmCombatAndZone.ShouldRestartHomeStuckPure(UpSmQuest.GetCurrentTaskId(me), TileMap.mapID, me.cgender + 21, homeNoExpSec, profile.NoExpRestartSec))
            {
                bridge?.SendEvent("stuck", $"Kẹt ở nhà {homeNoExpSec}s tại map {TileMap.mapID} ({me.cx},{me.cy}) -> thoát tab mở lại");
                hostRef?.RequestQuit();
                return;
            }

            survival.TryEatGrapeIfLowStamina(me, profile, nowMs);
            buffFlag.TryAutoUseTDLT(me, profile, nowMs, msg => bridge.SendEvent("quest_info", msg));
            if (!challenge.IsActive) buffFlag.TryAutoEnableFlag(me, profile, nowMs, msg => bridge.SendEvent("quest_info", msg));
            clanBean.Tick(me, profile, nowMs, msg => bridge.SendEvent("quest_info", msg));
            skill3.TickLearnAndAttach(me, profile, nowMs, mapEnteredAtMs, msg => bridge.SendEvent("quest_info", msg));
            ResolveEffectiveZoneConfig(me, out string effZoneMode, out int effZoneId, out bool isGroupFarm);
            bool groupZonePinned = groupDrop.IsGroupZonePinned(profile);
            bool pvpZoneOwn = daily.IsPvpActive || challenge.IsActive;
            if (!pvpZoneOwn && !MapRouter.Instance.IsBusy && combat.ProcessPendingZoneSwitch(me, profile, survival, nowMs, SetState, effZoneMode, effZoneId, isGroupFarm, groupZonePinned)) { skill3.AbortCharge(me); MaybeSendTelemetry(nowMs); return; }
            if (!pvpZoneOwn && survival.HandleWildBossDodge(me, nowMs, SetState, msg => bridge.SendEvent("quest_info", msg), () =>
            {
                if (isGroupFarm)
                {
                    if (effZoneId >= 0 && TileMap.zoneID != effZoneId) combat.RequestZoneSwitch(effZoneId);
                    else bridge.SendEvent("boss_zone", $"{TileMap.mapID}:{TileMap.zoneID}");
                }
                else combat.RequestZoneSwitch(-1);
            }))
            {
                skill3.AbortCharge(me);
                combat.ProcessPendingZoneSwitch(me, profile, survival, nowMs, SetState, effZoneMode, effZoneId, isGroupFarm, groupZonePinned);
                MaybeSendTelemetry(nowMs);
                return;
            }
            if (skill3.TickSupportSkill(me, profile, nowMs, SetState, msg => bridge.SendEvent("quest_info", msg), hasBatTu))
            {
                MaybeSendTelemetry(nowMs);
                return;
            }
            if (!challenge.NoHomeBeanActive && survival.HandleZeroGemHomeRecovery(me, profile, nowMs, SetState)) { MaybeSendTelemetry(nowMs); return; }
            if (!challenge.NoHomeBeanActive && survival.HandleHomeChores(me, profile, nowMs, SetState, msg => bridge.SendEvent("quest_info", msg)))
            {
                clanBean.NotifyHomeBeanActivity();
                MaybeSendTelemetry(nowMs);
                return;
            }

            UpSmPotentialAndGear.TickSmartPotential(me, profile, nowMs, reserveForPunchLv2: skillLearn.ShouldReservePotential(me, profile, nowMs));
            UpSmPotentialAndGear.TickAutoEquip(me, profile, nowMs, quest.HoldArmorOffForPayPay, mapEnteredAtMs, msg => bridge.SendEvent("quest_info", msg), blockedCapsuleTids: quest.CapsuleBlockedTids);
            shopGear.TickPostPurchaseEquip(me, quest.HoldArmorOffForPayPay, nowMs);

            if (GameCanvas.menu != null && GameCanvas.menu.showMenu && GameCanvas.menu.menuItems != null
                && GameCanvas.menu.menuItems.size() == 1
                && ModConfig.Fold(GameOps.GetCommandText(GameCanvas.menu.menuItems.elementAt(0) as Command)) == "ok")
                GameOps.SelectMenuIndex(0);

            ChatPopup nagPop = ChatPopup.serverChatPopUp ?? ChatPopup.currChatPopup;
            if (nagPop?.says != null)
            {
                string popFold = ModConfig.Fold(string.Join(" ", nagPop.says));
                if (popFold.Contains("xacthuc", StringComparison.Ordinal)
                    || popFold.Contains("sodienthoai", StringComparison.Ordinal)
                    || popFold.Contains("thongbaokhan", StringComparison.Ordinal)
                    || popFold.Contains("ngocrongonline", StringComparison.Ordinal)
                    || popFold.Contains("matmatkhau", StringComparison.Ordinal)
                    || popFold.Contains("phienbanhack", StringComparison.Ordinal)
                    || popFold.Contains("verify", StringComparison.Ordinal)
                    || popFold.Contains("phonenumber", StringComparison.Ordinal)
                    || popFold.Contains("urgentnotice", StringComparison.Ordinal)
                    || popFold.Contains("dragonballonline", StringComparison.Ordinal)
                    || popFold.Contains("lostpassword", StringComparison.Ordinal)
                    || popFold.Contains("hackversion", StringComparison.Ordinal)
                    || popFold.Contains("verifikasi", StringComparison.Ordinal)
                    || popFold.Contains("nomortelepon", StringComparison.Ordinal)
                    || popFold.Contains("pengumumanpenting", StringComparison.Ordinal)
                    || popFold.Contains("versihack", StringComparison.Ordinal))
                {
                    if (nagPop.cmdMsg2 != null) nagPop.cmdMsg2.performAction();
                    else if (nagPop.cmdMsg1 != null && nagPop.cmdMsg1.idAction != 1000) nagPop.cmdMsg1.performAction();
                    else { ChatPopup.currChatPopup = null; ChatPopup.serverChatPopUp = null; Char.isLockKey = false; }
                }
            }
            if (GameCanvas.currentDialog == GameCanvas.msgdlg && GameCanvas.msgdlg?.info != null
                && UpSmCombatHelper.ShouldAutoDismissInGameOkDialogPure(
                    GameCanvas.msgdlg.left != null, GameCanvas.msgdlg.right != null,
                    GameCanvas.msgdlg.center != null && GameCanvas.msgdlg.center.idAction == 8882,
                    GameCanvas.msgdlg.isWait, string.Join(" ", GameCanvas.msgdlg.info)))
                GameCanvas.msgdlg.center.performAction();
            if (!combat.HasPendingZoneSwitch && combat.ConsumeBotZonePanelClose(nowMs) && GameCanvas.panel != null && GameCanvas.panel.isShow && GameCanvas.panel.type == 3)
                GameCanvas.panel.hide();

            if (quest.RunForcedGiftcodeIfRequested(me, profile, nowMs, SetState, msg => bridge.SendEvent("quest_info", msg)))
            { MaybeSendTelemetry(nowMs); return; }

            string curTaskSig = $"{UpSmQuest.GetCurrentTaskId(me)}:{UpSmQuest.GetCurrentTaskIndex(me)}";
            if (curTaskSig != lastTaskRouteSig)
            {
                lastTaskRouteSig = curTaskSig;
                if (MapRouter.Instance.IsBusy) MapRouter.Instance.Cancel();
            }
            buffFlag.AbortTimedOutTravelIfNeeded(nowMs, msg => bridge.SendEvent("quest_info", msg));
            charm.AbortTimedOutTravelIfNeeded(nowMs, msg => bridge.SendEvent("quest_info", msg));
            skillLearn.AbortTimedOutTravelIfNeeded(nowMs, msg => bridge.SendEvent("quest_info", msg));
            shopGear.AbortTimedOutTravelIfNeeded(nowMs, msg => bridge.SendEvent("quest_info", msg));
            combat.AbortTimedOutSellTravelIfNeeded(nowMs);
            if (MapRouter.Instance.IsBusy)
            {
                if (challenge.IsActive) combat.ResetNoExpTimer(nowMs);
                if (!MapRouter.Instance.IsCurrentStepNpcMenu && GameCanvas.menu != null && GameCanvas.menu.showMenu)
                    GameOps.CloseMenu();
                if (GameCanvas.menu == null || !GameCanvas.menu.showMenu) quest.TryDismissBlockingPopup(nowMs);
                int stuckNavSec = MapRouter.Instance.GetStuckTravelSec(nowMs);
                if (UpSmCombatHelper.ShouldRestartTravelStuckPure(TileMap.isTrainingMap(), GameScr.instance?.mobCapcha != null, stuckNavSec, combat.GetLastExpSec(nowMs), profile.NoExpRestartSec))
                {
                    bridge?.SendEvent("stuck", $"Kẹt di chuyển {stuckNavSec}s tại map {TileMap.mapID} -> {MapRouter.Instance.TargetMapId} ({me.cx},{me.cy}) -> thoát tab mở lại");
                    hostRef?.RequestQuit();
                    return;
                }
                SetState("TRAVEL", MapRouter.Instance.StateLabel);
                MaybeSendTelemetry(nowMs);
                return;
            }
            bool holdQuestForGroup = groupDrop.ShouldHoldQuestForGroup(profile, UpSmQuest.GetCurrentTaskId(me), me.cPower, me.clan != null, UpSmQuest.GetCurrentTaskIndex(me), me.cHPGoc, me.cMPGoc, me.cDamGoc);
            bool activeMainQuest = quest.IsActiveMainQuestStep(me, profile, survival, targetTaskOverride, holdQuestForGroup);
            bool eventBusy = quest.WasFightingQuestBoss || clanCreate.AutoCreateActive || daily.IsPvpActive || challenge.IsActive;
            bool sideBlocked = eventBusy || activeMainQuest;
            bool bagEmergency = GameOps.IsBagFull() || combat.HasPendingForceStoreOrSell;
            if ((!sideBlocked || (!eventBusy && bagEmergency)) && !buffFlag.IsBuySessionActive && !charm.IsBuySessionActive && !skillLearn.IsBusy && !shopGear.IsBusy
                && combat.HandleStoreAndSell(me, profile, nowMs, SetState, bridge))
            { MaybeSendTelemetry(nowMs); return; }
            if (!sideBlocked && !skillLearn.IsBusy && !charm.IsBuySessionActive && !shopGear.IsBusy && buffFlag.HandleAutoBuyTDLT(me, profile, nowMs, SetState, msg => bridge.SendEvent("quest_info", msg)))
            { MaybeSendTelemetry(nowMs); return; }
            if (!sideBlocked && !skillLearn.IsBusy && !buffFlag.IsBuySessionActive && !shopGear.IsBusy && charm.TryOpportunisticFreeCharm(me, nowMs, SetState, msg => bridge.SendEvent("quest_info", msg)))
            { MaybeSendTelemetry(nowMs); return; }
            if (!sideBlocked && !skillLearn.IsBusy && !buffFlag.IsBuySessionActive && !shopGear.IsBusy && charm.HandleAutoBuyCharm(me, profile, nowMs, SetState, msg => bridge.SendEvent("quest_info", msg), survival))
            { MaybeSendTelemetry(nowMs); return; }
            if (!sideBlocked && !buffFlag.IsBuySessionActive && !charm.IsBuySessionActive && !shopGear.IsBusy
                && skillLearn.TickLearnSkills(me, profile, survival, nowMs, SetState, msg => bridge.SendEvent("quest_info", msg)))
            { combat.ResetNoExpTimer(nowMs); MaybeSendTelemetry(nowMs); return; }
            bool survGearRescue = !eventBusy && shopGear.WantsSurvivalGearRescue(me, profile, survival.MapTierPenalty, nowMs);
            if ((!sideBlocked || survGearRescue) && !buffFlag.IsBuySessionActive && !charm.IsBuySessionActive && !skillLearn.IsBusy
                && shopGear.Tick(me, profile, quest.HoldArmorOffForPayPay, nowMs, SetState, msg => bridge.SendEvent("quest_info", msg), survival.MapTierPenalty))
            { combat.ResetNoExpTimer(nowMs); MaybeSendTelemetry(nowMs); return; }

            if (clanCreate.TickFounder(me, profile, clanCoord.IsClonePipelineActive, nowMs, bridge, clanCoord, SetState))
            { MaybeSendTelemetry(nowMs); return; }
            if (activeMainQuest && daily.PvpRole == "hunter") { bridge?.SendEvent("daily_kill_done", "preempt"); daily.ClearPvpSparring(); }
            bool dailyGoldNeed = clanCreate.WantsDailyQuestForGold(me, profile, clanCoord.IsClonePipelineActive);
            if (!quest.WasFightingQuestBoss && !challenge.IsActive && (!activeMainQuest || dailyGoldNeed) && daily.TickDaily(me, profile, survival, clanCreate, combat, clanCoord.IsClonePipelineActive, nowMs, bridge, SetState, activeMainQuest, hasThuHut: charm.IsCharmActive(219, UpSmCharm.NowUnixMs())))
            { MaybeSendTelemetry(nowMs); return; }

            if (!holdQuestForGroup && !quest.WasFightingQuestBoss && challenge.TickHunter(me, profile, nowMs, bridge, SetState))
            { combat.ResetNoExpTimer(nowMs); MaybeSendTelemetry(nowMs); return; }
            if (!holdQuestForGroup && quest.ShouldRunQuestNow(me, profile, targetTaskOverride))
            {
                if (quest.RunQuestStep(me, profile, survival, combat.SharedLoot, nowMs, mapEnteredAtMs, SetState,
                    msg => bridge.SendEvent("quest_info", msg), () => combat.RequestZoneSwitch(-1), out bool wantCombat))
                {
                    if (wantCombat)
                    {
                        if (combat.HandleZoneManagement(me, profile, survival, effZoneMode, effZoneId, nowMs, SetState, hostRef, bridge, isGroupFarm, groupZonePinned, mapEnteredAtMs, inQuestCombat: true))
                        { MaybeSendTelemetry(nowMs); return; }
                        groupDrop.TickAutoDrop(me, profile, nowMs);
                        groupDrop.TickSatellite(me, profile, nowMs, msg => bridge.SendEvent("quest_info", msg), combat.HasPendingZoneSwitch);
                        combat.TickCombat(me, profile, quest, nowMs, SetState, "Làm " + UpSmQuest.GetCurrentTaskTitle(me), hasThuHut: charm.IsCharmActive(219, UpSmCharm.NowUnixMs()));
                    }
                    else if (!MapRouter.Instance.IsBusy && quest.StepEnteredAtMs > 0
                        && GameScr.instance?.mobCapcha == null
                        && UpSmQuest.ShouldRestartStalledQuestStep(nowMs - quest.StepEnteredAtMs, combat.GetLastExpSec(nowMs), GameOps.ResetPointCountOnMap, quest.WasFightingQuestBoss))
                    {
                        long stuckSec = System.Math.Max(0, (nowMs - quest.StepEnteredAtMs) / 1000L);
                        bridge?.SendEvent("stuck", $"Kẹt bước NV {stuckSec}s tại map {TileMap.mapID} (RP={GameOps.ResetPointCountOnMap}: {statusText})");
                        hostRef?.RequestQuit();
                    }
                    MaybeSendTelemetry(nowMs);
                    return;
                }
            }

            int grindMap = ResolveTargetGrindMap(me);
            if (TileMap.mapID != grindMap)
            { MapRouter.Instance.GoTo(grindMap); SetState("TRAVEL", $"Đi bãi train map {grindMap}"); MaybeSendTelemetry(nowMs); return; }

            if (combat.HandleZoneManagement(me, profile, survival, effZoneMode, effZoneId, nowMs, SetState, hostRef, bridge, isGroupFarm, groupZonePinned, mapEnteredAtMs))
            { MaybeSendTelemetry(nowMs); return; }

            groupDrop.TickAutoDrop(me, profile, nowMs);
            groupDrop.TickSatellite(me, profile, nowMs, msg => bridge.SendEvent("quest_info", msg), combat.HasPendingZoneSwitch);
            quest.ClearMobFilter();
            combat.TickCombat(me, profile, quest, nowMs, SetState, hasThuHut: charm.IsCharmActive(219, UpSmCharm.NowUnixMs()));
            MaybeSendTelemetry(nowMs);
        }

        public static bool IsGuestProtectWallNotice(string text)
        { string f = ModConfig.Fold(text ?? ""); return f.Contains("dangkydebaovetaikhoan", StringComparison.Ordinal) || (f.Contains("dangky", StringComparison.Ordinal) && f.Contains("baovetaikhoan", StringComparison.Ordinal)) || (f.Contains("register", StringComparison.Ordinal) && f.Contains("protect", StringComparison.Ordinal) && f.Contains("account", StringComparison.Ordinal)) || (f.Contains("daftar", StringComparison.Ordinal) && f.Contains("melindungi", StringComparison.Ordinal) && f.Contains("akun", StringComparison.Ordinal)); }

        private void HandleServerCmd(UpSmInboundCmd cmd, long nowMs)
        {
            switch (cmd.Cmd)
            {
                case "profile_update":
                    if (!string.IsNullOrWhiteSpace(cmd.RawDataJson))
                    {
                        Char curMe = GameOps.Me;
                        bool prevHold = curMe != null && groupDrop.ShouldHoldQuestForGroup(profile, UpSmQuest.GetCurrentTaskId(curMe), curMe.cPower, curMe.clan != null, UpSmQuest.GetCurrentTaskIndex(curMe), curMe.cHPGoc, curMe.cMPGoc, curMe.cDamGoc);
                        profile = UpSmProfile.ParseFromJson(cmd.RawDataJson);
                        ApplyProfileSettings();
                        quest.ResetForProfile();
                        combat.SharedLoot.Clear();
                        charm.OnProfileChanged(profile);
                        shopGear.OnProfileChanged(profile);
                        if (!profile.AutoSkill3) skill3.AbortCharge(curMe);
                        CancelQuestTravelIfHoldActivated(prevHold, curMe);
                        milestoneSent = false;
                        pendingExitAtMs = 0;
                    }
                    break;
                case "account_update":
                    if (!string.IsNullOrWhiteSpace(cmd.RawDataJson))
                    {
                        overrideMapId = ReadIntField(cmd.RawDataJson, "map_id", overrideMapId);
                        overrideZoneMode = ReadStringField(cmd.RawDataJson, "zone_mode", overrideZoneMode);
                        overrideZoneId = ReadIntField(cmd.RawDataJson, "zone_id", overrideZoneId);
                        overrideGender = ReadIntField(cmd.RawDataJson, "preferred_gender", overrideGender);
                        bool curGuest = ModConfig.GetExtraBool("isGuestUser", false);
                        bool newGuest = ReadBoolField(cmd.RawDataJson, "is_guest_user", curGuest);
                        if (newGuest != curGuest) ModConfig.SetExtra("isGuestUser", newGuest ? "1" : "0");
                        int newTaskOv = ReadIntField(cmd.RawDataJson, "target_task_override", -1);
                        if (newTaskOv >= 0) { targetTaskOverride = newTaskOv; milestoneSent = false; pendingExitAtMs = 0; }
                        long newPowOv = ReadLongField(cmd.RawDataJson, "target_power_override", -1L);
                        if (newPowOv >= 0) { targetPowerOverride = newPowOv; milestoneSent = false; pendingExitAtMs = 0; }
                    }
                    break;
                case "user_registered_ack":
                    autoReg.OnAck(ReadStringField(cmd.RawDataJson, "username"));
                    break;
                case "clan_assign":
                    clanCoord.ApplyAssign(
                        ReadIntField(cmd.RawDataJson, "clan_id", 0),
                        ReadStringField(cmd.RawDataJson, "clan_name"),
                        ReadStringField(cmd.RawDataJson, "mode"));
                    MapRouter.Instance.Cancel(); milestoneSent = false;
                    pendingExitAtMs = 0;
                    break;
                case "clan_pipeline_sync":
                    clanCoord.ApplyPipelineSync(
                        ReadIntField(cmd.RawDataJson, "clan_id", 0),
                        ReadStringField(cmd.RawDataJson, "clan_name"),
                        ReadStringField(cmd.RawDataJson, "mode"));
                    milestoneSent = false;
                    pendingExitAtMs = 0;
                    break;
                case "clan_leader_config":
                    clanCoord.ApplyLeaderConfig(
                        ReadBoolField(cmd.RawDataJson, "accept_all", false),
                        ReadStringArrayField(cmd.RawDataJson, "allowed_chars"),
                        ReadBoolField(cmd.RawDataJson, "promote", false));
                    break;
                case "clan_create_assign":
                    clanCreate.ApplyCreateAssign(
                        ReadStringField(cmd.RawDataJson, "method", "gold_mule"),
                        ReadLongField(cmd.RawDataJson, "gold_need", 10_000L),
                        ReadStringField(cmd.RawDataJson, "name_prefix", ""),
                        ReadBoolField(cmd.RawDataJson, "sll_pipeline", true),
                        ReadIntField(cmd.RawDataJson, "daily_level", 0),
                        ReadBoolField(cmd.RawDataJson, "daily_do_mob", true),
                        ReadBoolField(cmd.RawDataJson, "daily_do_gold", false),
                        ReadBoolField(cmd.RawDataJson, "daily_do_kill", true),
                        ReadBoolField(cmd.RawDataJson, "daily_do_thief", false),
                        ReadBoolField(cmd.RawDataJson, "squad_leader", false));
                    MapRouter.Instance.Cancel(); milestoneSent = false;
                    break;
                case "clan_create_clear": clanCreate.ClearCreateAssign(); break;
                case "clan_leader_release": clanCoord.ReleaseAutoLeader(); combat.ResetNoExpTimer(nowMs); milestoneSent = false; break;
                case "gold_pump_assign":
                    MapRouter.Instance.Cancel();
                    if (ReadStringField(cmd.RawDataJson, "role") == "mule")
                        clanCreate.ApplyGoldPumpAssignMule(
                            ReadStringField(cmd.RawDataJson, "receiver_id"),
                            ReadStringField(cmd.RawDataJson, "receiver_char"),
                            ReadIntField(cmd.RawDataJson, "spot_map", -1),
                            ReadIntField(cmd.RawDataJson, "spot_zone", -1),
                            ReadStringArrayField(cmd.RawDataJson, "allowed_chars"));
                    else
                        clanCreate.ApplyGoldPumpAssignReceiver(
                            ReadIntField(cmd.RawDataJson, "spot_map", -1),
                            ReadIntField(cmd.RawDataJson, "spot_zone", -1),
                            ReadLongField(cmd.RawDataJson, "gold_need", 10_000L));
                    break;
                case "gold_receiver_ready":
                    clanCreate.ApplyGoldReceiverReady(
                        ReadStringField(cmd.RawDataJson, "receiver_id"),
                        ReadStringField(cmd.RawDataJson, "receiver_char"));
                    break;
                case "gold_pump_dropped":
                    clanCreate.ApplyGoldPumpDropped(
                        ReadIntField(cmd.RawDataJson, "spot_map", -1),
                        ReadIntField(cmd.RawDataJson, "spot_zone", -1),
                        ReadIntField(cmd.RawDataJson, "drop_x", 0),
                        ReadIntField(cmd.RawDataJson, "drop_y", 0));
                    break;
                case "gold_pump_ack":
                    clanCreate.ApplyGoldPumpAck();
                    break;
                case "gold_pump_cancel":
                    clanCreate.ApplyGoldPumpCancel();
                    MapRouter.Instance.Cancel();
                    break;
                case "pvp_sparring_assign":
                    MapRouter.Instance.Cancel();
                    daily.ApplyPvpSparring(
                        ReadStringField(cmd.RawDataJson, "role"),
                        ReadIntField(cmd.RawDataJson, "map_id", -1),
                        ReadIntField(cmd.RawDataJson, "zone_id", -1),
                        ReadStringArrayField(cmd.RawDataJson, "target_chars"));
                    break;
                case "pvp_sparring_clear":
                    daily.ClearPvpSparring();
                    break;
                case "charm_sync":
                    charm.ApplySyncedExpiries(ReadIntLongMapField(cmd.RawDataJson, "expiries"), UpSmCharm.NowUnixMs());
                    break;
                case "skill_learn_sync":
                    skillLearn.ApplySyncedLearnState(ReadLongField(cmd.RawDataJson, "ready_at", 0L), ReadStringField(cmd.RawDataJson, "label"), ReadIntField(cmd.RawDataJson, "master_map", -1), ReadIntField(cmd.RawDataJson, "master_npc", -1));
                    break;
                case "group_farm_sync":
                {
                    bool prevHold = groupDrop.HoldQuest;
                    groupDrop.ApplyGroupFarmSync(
                        ReadBoolField(cmd.RawDataJson, "enabled", false),
                        ReadIntField(cmd.RawDataJson, "map_id", -1),
                        ReadIntField(cmd.RawDataJson, "zone_id", -1),
                        ReadBoolField(cmd.RawDataJson, "sat_turn", false),
                        ReadIntField(cmd.RawDataJson, "sat_item_id", UpSmGroupAndDrop.SatTriTue),
                        ReadIntField(cmd.RawDataJson, "sat_target", 3),
                        ReadBoolField(cmd.RawDataJson, "hold_quest", false),
                        ReadBoolField(cmd.RawDataJson, "zone_pinned", false));
                    CancelQuestTravelIfHoldActivated(prevHold, GameOps.Me);
                    break;
                }
                case "challenge_assign":
                case "challenge_clear": challenge.HandleServerCommand(cmd.Cmd, cmd.RawDataJson); break;
                case "pause": ModHost.SetPaused(true); break;
                case "resume": ModHost.SetPaused(false); break;
                case "set_black_screen":
                    blackScreenActive = ReadBoolField(cmd.RawDataJson, "enabled", blackScreenActive);
                    EcoRender.Apply(blackScreenActive ? EcoMode.Blackout : (ModConfig.ManagedMode ? EcoMode.Lite : EcoMode.Full));
                    if (!profile.HeadlessMode) hostRef?.ToggleWindowVisible(!blackScreenActive);
                    break;
                case "toggle_mob_graphics":
                    EcoRender.ShowMobsOverride = !EcoRender.ShowMobsOverride;
                    break;
                case "toggle_char_graphics":
                    EcoRender.ShowCharsOverride = !EcoRender.ShowCharsOverride;
                    break;
                case "set_eco_mode":
                    EcoMode nextEco = EcoRender.Parse(ReadStringField(cmd.RawDataJson, "mode", "lite"), EcoMode.Lite);
                    EcoRender.Apply(nextEco);
                    if (nextEco >= EcoMode.Grid)
                    {
                        SmallImage.CleanUnusedIcons();
                        ImgByName.PurgeUnused();
                        HiddenMemoryCleanup.CompactAndTrimWorkingSet();
                    }
                    break;
                case "set_flag":
                    buffFlag.SetManualFlagOverride(ReadIntField(cmd.RawDataJson, "flag", 8));
                    break;
                case "set_privacy":
                    EcoRender.MaskCredentials = ReadBoolField(cmd.RawDataJson, "enabled", EcoRender.MaskCredentials);
                    break;
                case "resize_window":
                    hostRef?.ResizeWindow(ReadIntField(cmd.RawDataJson, "width", 480), ReadIntField(cmd.RawDataJson, "height", 320));
                    break;
                case "switch_zone": combat.RequestZoneSwitch(ReadIntField(cmd.RawDataJson, "zone_id", -1)); break;
                case "force_store": combat.RequestForceStore(); break;
                case "force_sell": combat.RequestForceSell(); break;
                case "force_giftcode": quest.ToggleForceGiftcode(nowMs, msg => bridge.SendEvent("quest_info", msg)); break;
                case "reset_milestone": milestoneSent = false; pendingExitAtMs = 0; break;
                case "trim_memory": GC.Collect(GC.MaxGeneration, GCCollectionMode.Optimized, false); break;
                case "captcha_answer":
                    HandleCaptchaAnswerCmd(cmd.RawDataJson, nowMs);
                    break;
                case "exit": hostRef?.RequestQuit(); break;
            }
        }

        internal static void ApplyBlackScreenMode(bool enabled) => EcoRender.Apply(enabled ? EcoMode.Blackout : EcoMode.Full);

        private void ApplyProfileSettings()
        {
            ModConfig.GameSpeed = System.Math.Clamp(profile.GameSpeed, 1.0, 4.0);
            ModConfig.TargetFps = System.Math.Clamp(profile.TargetFPS, 6, 60);
            ModConfig.SetExtra("autoBean", "1");
            ModConfig.SetExtra("beanHp", profile.AutoBeanHP.ToString());
            ModConfig.SetExtra("beanMp", profile.AutoBeanMP.ToString());
            ModConfig.SetExtra("autoRevive", "1");
            EcoRender.ShowMobsOverride = profile.ShowMobGraphics;
            EcoRender.ShowCharsOverride = profile.ShowCharGraphics;
            blackScreenActive = profile.HeadlessMode || profile.BlackScreenVPS;
            if (blackScreenActive) ApplyBlackScreenMode(true);
            else if (ModConfig.InitialEcoMode != EcoMode.Full) EcoRender.Apply(ModConfig.InitialEcoMode);
            else if (ModConfig.ManagedMode) EcoRender.Apply(EcoMode.Lite);
            else ApplyBlackScreenMode(false);
        }

        private void SyncPreWorldSessionStatus(long nowMs, bool onCreateOrRegisterScreen)
        {
            SessionGuard sg = SessionGuard.Instance;
            long remainSec = sg.NextActionAtMs > nowMs ? System.Math.Max(1L, (sg.NextActionAtMs - nowMs + 999L) / 1000L) : 0L;
            if (sg.Phase != lastLoggedSessionPhase)
            {
                lastLoggedSessionPhase = sg.Phase;
                CrashDiagnostics.Mark($"preworld-phase phase={sg.Phase} remain={remainSec}s screen={GameCanvas.currentScreen?.GetType().Name ?? "null"} reason={sg.LastReason}");
                if (!onCreateOrRegisterScreen && sg.Phase is SessionPhase.Cooldown or SessionPhase.Backoff or SessionPhase.Maintenance)
                    bridge.SendEvent("login_status", FormatPreWorldSessionStatus(sg.Phase, remainSec, sg.LastReason));
            }
            if (!onCreateOrRegisterScreen)
            {
                string stMsg = (GameCanvas.currentScreen is ServerListScreen && (ServerListScreen.isGetData || !ServerListScreen.loadScreen))
                    ? $"Đang tải dữ liệu game lần đầu ({ServerListScreen.percent}%)..."
                    : FormatPreWorldSessionStatus(sg.Phase, remainSec, sg.LastReason);
                SetState("LOGIN", stMsg);
            }
        }

        private void ForwardSessionGuardAlerts(long nowMs)
        {
            SessionGuard sg = SessionGuard.Instance;
            if (sg.Phase == SessionPhase.Fatal && !fatalForwarded)
            {
                fatalForwarded = true;
                bridge.SendEvent("fatal_error", string.IsNullOrEmpty(sg.LastReason) ? "Lỗi đăng nhập nghiêm trọng" : sg.LastReason);
                return;
            }
            if (sg.ConsecutiveFailures >= 4 && nowMs - lastUnreachableSentMs >= 60000L)
            {
                lastUnreachableSentMs = nowMs;
                bridge.SendEvent("server_unreachable", $"Mất kết nối liên tiếp {sg.ConsecutiveFailures} lần ({sg.LastReason})");
            }
        }

        private bool HandleMilestoneCompletion(Char me, long nowMs)
        {
            if (clanCreate.AutoCreateActive || clanCreate.ShouldActivateProfileAutoCreate(me, profile, clanCoord.IsClonePipelineActive))
                return false;
            if (clanCoord.IsClonePipelineActive && !clanCoord.IsClonePipelineDone(me))
                return false;
            string sub = UpSmQuestCatalog.GetCurrentSubNameLower(me);
            string main = UpSmQuestCatalog.GetCurrentMainNameLower(me);
            bool effectiveHasClan = me.clan != null || (clanCoord.IsClonePipelineActive && clanCoord.IsClonePipelineDone(me));
            if (!UpSmTelemetry.EvaluateMilestoneWithOverrides(profile, targetTaskOverride, targetPowerOverride,
                me.cPower, UpSmQuest.GetCurrentTaskId(me), effectiveHasClan, sub, main))
                return false;

            if (!milestoneSent)
            {
                milestoneSent = true;
                bridge.SendEvent("milestone_done", $"Đạt {profile.GetMilestoneShortLabel()} — SM: {UpSmProfile.FormatNumber(me.cPower)} | {UpSmQuest.GetCurrentTaskTitle(me)}");
            }
            if (profile.OnMilestoneDone == "keep_farming") return false;
            if (profile.OnMilestoneDone == "stand_home")
            {
                int home = me.cgender + 21;
                if (TileMap.mapID != home) { MapRouter.Instance.GoTo(home); SetState("STORE", "Đạt mốc -> về nhà đứng nghỉ"); return true; }
                SetState("DONE", $"HOÀN THÀNH MỐC ({UpSmProfile.FormatNumber(me.cPower)} SM)");
                return true;
            }

            SetState("DONE", $"Đạt mốc {UpSmProfile.FormatNumber(me.cPower)} SM -> xoay acc");
            PushTelemetryNow(nowMs);
            if (pendingExitAtMs == 0) pendingExitAtMs = nowMs + 750L;
            if (nowMs >= pendingExitAtMs) hostRef?.RequestQuit();
            return true;
        }
    }
}
