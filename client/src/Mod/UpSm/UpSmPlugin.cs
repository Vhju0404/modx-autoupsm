using System;
using System.Collections.Generic;
using System.Text.Json;
using Mod.Core;
using ModKit;

namespace Mod.UpSm
{
    /// <summary>
    /// Plugin chính Auto Up Sức Mạnh &amp; Nhiệm Vụ Theo 3 Mốc trên nền clean-room NRO v250.
    /// Điều phối: UpSmBridge (Go QLTK NDJSON) + UpSmCreateChar + UpSmSurvival + UpSmQuest + UpSmCombatAndZone + UpSmTelemetry.
    /// </summary>
    public sealed class UpSmPlugin : ModPluginBase
    {
        public static readonly UpSmPlugin Instance = new UpSmPlugin();

        private readonly UpSmBridge bridge = new UpSmBridge();
        private readonly UpSmAutoReg autoReg = new UpSmAutoReg();
        private readonly UpSmClanCoordinator clanCoord = new UpSmClanCoordinator();
        private readonly UpSmCreateChar createChar = new UpSmCreateChar();
        private readonly UpSmSurvival survival = new UpSmSurvival();
        private readonly UpSmBuffAndFlag buffFlag = new UpSmBuffAndFlag();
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
            clanCoord.Configure(
                ModConfig.GetExtra("accountRole", ""),
                ModConfig.GetExtraInt("assignedClanId", 0),
                ModConfig.GetExtra("assignedClanName", ""),
                ModConfig.GetExtra("clanJoinMode", ""));

            ApplyProfileSettings();
            if (ModConfig.IpcPort > 0)
                bridge.Start(ModConfig.IpcPort, ModConfig.AccountId, ModConfig.Username);
        }

        public override void OnShutdown() => bridge.Stop();
        public override void OnMapLoaded(int mapId, int zoneId) => mapEnteredAtMs = Environment.TickCount64;

        public override void OnDialog(string text)
        {
            if (!active || string.IsNullOrWhiteSpace(text)) return;
            if (GameOps.InGame)
            {
                MaintenanceNoticeKind maint = SessionGuard.ClassifyMaintenanceNotice(text);
                if (maint == MaintenanceNoticeKind.AdvanceWarning) bridge.SendEvent("maint_notice", text);
                else if (maint == MaintenanceNoticeKind.Imminent) bridge.SendEvent("server_maintenance", "imminent|" + text);
                else if (maint == MaintenanceNoticeKind.Active) bridge.SendEvent("server_maintenance", text);
                else if (UpSmCreateChar.ClassifyCreateCharDialog(text) == CreateCharDialogAction.FatalAuth)
                    bridge.SendEvent("fatal_error", text);
                clanCoord.OnServerFeedback(text);
            }
            else createChar.HandleDialog(text, Environment.TickCount64, bridge, SetState);
        }

        public override void OnServerInfo(string text)
        {
            if (!active || string.IsNullOrWhiteSpace(text)) return;
            if (!GameOps.InGame)
            {
                createChar.HandleServerInfo(text, Environment.TickCount64, bridge, SetState);
                return;
            }
            string f = ModConfig.Fold(text);
            MaintenanceNoticeKind maint = SessionGuard.ClassifyMaintenanceNotice(text);
            if (maint == MaintenanceNoticeKind.AdvanceWarning) { bridge.SendEvent("maint_notice", text); return; }
            if (maint == MaintenanceNoticeKind.Imminent) { bridge.SendEvent("server_maintenance", "imminent|" + text); return; }
            if (maint == MaintenanceNoticeKind.Active) { bridge.SendEvent("server_maintenance", text); return; }
            if (f.Contains("canitnhat") && f.Contains("tiemnang"))
                UpSmPotentialAndGear.BackoffPotential(Environment.TickCount64, 4000L);
            if (f.Contains("khongthevao") || f.Contains("chuahoanthanhnhiemvu") || f.Contains("chuatheden"))
            {
                int stepTo = MapRouter.Instance.CurrentStepToMapId;
                if (stepTo >= 0 && stepTo != MapRouter.Instance.TargetMapId)
                {
                    MapRouter.Instance.Graph.PenalizeEdge(TileMap.mapID, stepTo, Environment.TickCount64, 60000);
                    survival.MarkMapLocked(stepTo, UpSmQuest.GetCurrentTaskId(GameOps.Me) + 1);
                    MapRouter.Instance.ReplanCurrentRoute();
                }
                else if (MapRouter.Instance.TargetMapId >= 0)
                    survival.MarkMapLocked(MapRouter.Instance.TargetMapId, UpSmQuest.GetCurrentTaskId(GameOps.Me) + 1);
            }
            quest.OnServerInfo(text, GameOps.Me, msg => bridge.SendEvent("quest_info", msg));
            clanCoord.OnServerFeedback(text);
        }

        public override void OnDisconnected(bool isMainSession)
        {
            if (!active) return;
            if (isMainSession) clanCoord.OnReconnect();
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
        {
            if (!active || pngBytes == null || pngBytes.Length == 0) return;
            bridge.SendCaptcha(pngBytes, challenge ?? "");
            SetState("BUFF", "Đang chờ QLTK giải Captcha...");
        }

        public override void OnCaptchaExploded()
        {
            if (active) bridge.SendEvent("quest_info", "Captcha đã giải thành công");
        }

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
            if (me != null && !Char.ischangingMap && !TileMap.isInAirMap())
            {
                int wantSpeed = System.Math.Clamp(profile.CharSpeed, 4, 9);
                if (me.cspeed != wantSpeed) me.cspeed = wantSpeed;
            }

            // Leader Isolation Invariant: clan_leader accounts NEVER farm/quest/move/spend
            if (clanCoord.IsClanLeader)
            {
                clanCoord.TickLeader(me, nowMs, bridge, SetState);
                MaybeSendTelemetry(nowMs);
                return;
            }

            SamplePowerRate(me, nowMs);
            combat.TrackExpProgress(me, nowMs);
            survival.TrackDeathAndPenalty(me, nowMs, quest.WasFightingQuestBoss, msg => bridge.SendEvent("quest_info", msg));
            buffFlag.TrackFlagDeath(me, GameOps.IsDead, quest.WasFightingQuestBoss, nowMs, msg => bridge.SendEvent("quest_info", msg));

            if (GameOps.IsDead) { SetState("DEAD", "Đang hồi sinh về nhà..."); MaybeSendTelemetry(nowMs); return; }
            if (clanCoord.IsClonePipelineActive)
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
            if (HandleMilestoneCompletion(me, nowMs)) { MaybeSendTelemetry(nowMs); return; }

            survival.TrySilentHarvestHomePea(me, profile, nowMs);
            survival.TryEatGrapeIfLowStamina(me, profile, nowMs);
            buffFlag.TryAutoUseTDLT(me, profile, nowMs, msg => bridge.SendEvent("quest_info", msg));
            buffFlag.TryAutoEnableFlag(me, profile, nowMs, msg => bridge.SendEvent("quest_info", msg));
            if (survival.HandleZeroGemHomeRecovery(me, profile, nowMs, SetState)) { MaybeSendTelemetry(nowMs); return; }
            if (combat.ProcessPendingZoneSwitch(me, profile, survival, nowMs, SetState)) { MaybeSendTelemetry(nowMs); return; }
            if (survival.HandleWildBossDodge(me, nowMs, SetState, msg => bridge.SendEvent("quest_info", msg), () => combat.RequestZoneSwitch(-1)))
            {
                combat.ProcessPendingZoneSwitch(me, profile, survival, nowMs, SetState);
                MaybeSendTelemetry(nowMs);
                return;
            }

            UpSmPotentialAndGear.TickSmartPotential(me, profile, nowMs, reserveForPunchLv2: false);
            UpSmPotentialAndGear.TickAutoEquip(me, profile, nowMs, quest.HoldArmorOffForPayPay, mapEnteredAtMs, msg => bridge.SendEvent("quest_info", msg));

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
                    || popFold.Contains("phienbanhack", StringComparison.Ordinal))
                {
                    if (nagPop.cmdMsg2 != null) nagPop.cmdMsg2.performAction();
                    else if (nagPop.cmdMsg1 != null && nagPop.cmdMsg1.idAction != 1000) nagPop.cmdMsg1.performAction();
                    else { ChatPopup.currChatPopup = null; ChatPopup.serverChatPopUp = null; Char.isLockKey = false; }
                }
            }
            if (!combat.HasPendingZoneSwitch && GameCanvas.panel != null && GameCanvas.panel.isShow && GameCanvas.panel.type == 3)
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
            if (MapRouter.Instance.IsBusy)
            {
                if (GameCanvas.menu == null || !GameCanvas.menu.showMenu) quest.TryDismissBlockingPopup(nowMs);
                SetState("TRAVEL", MapRouter.Instance.StateLabel);
                MaybeSendTelemetry(nowMs);
                return;
            }
            if (combat.HandleStoreAndSell(me, profile, nowMs, SetState, bridge)) { MaybeSendTelemetry(nowMs); return; }
            if (buffFlag.HandleAutoBuyTDLT(me, profile, nowMs, SetState, msg => bridge.SendEvent("quest_info", msg)))
            { MaybeSendTelemetry(nowMs); return; }

            if (quest.ShouldRunQuestNow(me, profile, targetTaskOverride))
            {
                if (quest.RunQuestStep(me, profile, survival, nowMs, mapEnteredAtMs, SetState,
                    msg => bridge.SendEvent("quest_info", msg), () => combat.RequestZoneSwitch(-1), out bool wantCombat))
                {
                    if (wantCombat)
                    {
                        if (combat.HandleZoneManagement(me, profile, survival, overrideZoneMode, overrideZoneId, nowMs, SetState, hostRef, bridge))
                        { MaybeSendTelemetry(nowMs); return; }
                        combat.TickCombat(me, profile, quest, nowMs, SetState, "Làm " + UpSmQuest.GetCurrentTaskTitle(me));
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

            if (combat.HandleZoneManagement(me, profile, survival, overrideZoneMode, overrideZoneId, nowMs, SetState, hostRef, bridge))
            { MaybeSendTelemetry(nowMs); return; }

            combat.TickCombat(me, profile, quest, nowMs, SetState);
            MaybeSendTelemetry(nowMs);
        }

        private int ResolveTargetGrindMap(Char me)
        {
            int curTask = UpSmQuest.GetCurrentTaskId(me);
            if (overrideMapId >= 0 && !survival.IsMapLocked(overrideMapId, curTask)) return overrideMapId;
            if (!profile.DynamicPowerMap)
            {
                int def = me.cgender == 1 ? profile.DefaultMapNM : (me.cgender == 2 ? profile.DefaultMapXD : profile.DefaultMapTD);
                if (def >= 0 && !survival.IsMapLocked(def, curTask)) return def;
            }
            return UpSmSurvival.SelectDynamicPowerMap(me.cgender, me.cPower, curTask, survival.MapTierPenalty, m => survival.IsMapLocked(m, curTask));
        }

        private void HandleServerCmd(UpSmInboundCmd cmd, long nowMs)
        {
            switch (cmd.Cmd)
            {
                case "profile_update":
                    if (!string.IsNullOrWhiteSpace(cmd.RawDataJson))
                    {
                        profile = UpSmProfile.ParseFromJson(cmd.RawDataJson);
                        ApplyProfileSettings();
                        quest.ResetForProfile();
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
                    milestoneSent = false;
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
                        ReadStringArrayField(cmd.RawDataJson, "allowed_chars"));
                    break;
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
                    string ans = ReadStringField(cmd.RawDataJson, "answer");
                    if (!string.IsNullOrWhiteSpace(ans)) CaptchaSender.Instance.EnqueueAnswer(ans, requireActiveCaptcha: true);
                    break;
                case "exit": hostRef?.RequestQuit(); break;
            }
        }

        internal static void ApplyBlackScreenMode(bool enabled)
            => EcoRender.Apply(enabled ? EcoMode.Blackout : EcoMode.Full);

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
            if (blackScreenActive)
                ApplyBlackScreenMode(true);
            else if (ModConfig.InitialEcoMode != EcoMode.Full)
                EcoRender.Apply(ModConfig.InitialEcoMode);
            else if (ModConfig.ManagedMode)
                EcoRender.Apply(EcoMode.Lite);
            else
                ApplyBlackScreenMode(false);
        }

        internal static string FormatPreWorldSessionStatus(SessionPhase phase, long remainSec, string reason)
        {
            string r = string.IsNullOrWhiteSpace(reason) ? "" : $" ({reason})";
            return phase switch
            {
                SessionPhase.Cooldown => remainSec > 0 ? $"Chờ cooldown đăng nhập ({remainSec}s){r}" : $"Hết cooldown đăng nhập{r}",
                SessionPhase.Backoff => remainSec > 0 ? $"Thử kết nối lại sau {remainSec}s{r}" : $"Đang kết nối lại{r}",
                SessionPhase.Maintenance => remainSec > 0 ? $"Server bảo trì — thử lại sau {remainSec}s" : "Đang kiểm tra lại server...",
                SessionPhase.Authenticating => "Đang đăng nhập server...",
                SessionPhase.Fatal => string.IsNullOrWhiteSpace(reason) ? "Lỗi đăng nhập nghiêm trọng" : reason,
                SessionPhase.CreateChar => "Đang tạo nhân vật / khai báo 18+...",
                _ => "Đang kết nối server..."
            };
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

        private void SamplePowerRate(Char me, long nowMs)
        {
            if (me.cPower <= 0) return;
            if (sessionStartAtMs == 0 || sessionStartPower <= 0 || me.cPower < sessionStartPower)
            { sessionStartAtMs = nowMs; sessionStartPower = me.cPower; return; }
            long elapsed = nowMs - sessionStartAtMs;
            if (elapsed >= 10000L && me.cPower > sessionStartPower)
                cachedPowerPerMin = (me.cPower - sessionStartPower) * 60000L / elapsed;
        }

        private void MaybeSendTelemetry(long nowMs)
        {
            if (nowMs - lastTelemetryAtMs < 1500L) return;
            PushTelemetryNow(nowMs);
        }

        private void PushTelemetryNow(long nowMs)
        {
            lastTelemetryAtMs = nowMs;
            UpSmTelemetry.Push(bridge, profile, combat, nowMs, cachedPowerPerMin, milestoneSent, blackScreenActive, fsmState, statusText,
                knownSkhCounts, skhTrackerInit, init => skhTrackerInit = init, targetTaskOverride, targetPowerOverride);
        }

        private void SetState(string state, string text)
        {
            fsmState = state ?? "IDLE";
            statusText = text ?? "";
            ModHost.HudStatus = $"[{fsmState}] {statusText}";
        }

        private static bool ReadBoolField(string json, string key, bool def)
        {
            if (string.IsNullOrWhiteSpace(json)) return def;
            try { using JsonDocument d = JsonDocument.Parse(json); if (d.RootElement.TryGetProperty(key, out JsonElement v)) return v.ValueKind == JsonValueKind.True || (v.ValueKind == JsonValueKind.False ? false : def); }
            catch { }
            return def;
        }

        private static int ReadIntField(string json, string key, int def)
        {
            if (string.IsNullOrWhiteSpace(json)) return def;
            try { using JsonDocument d = JsonDocument.Parse(json); if (d.RootElement.TryGetProperty(key, out JsonElement v) && v.ValueKind == JsonValueKind.Number && v.TryGetInt32(out int n)) return n; }
            catch { }
            return def;
        }

        private static long ReadLongField(string json, string key, long def)
        {
            if (string.IsNullOrWhiteSpace(json)) return def;
            try { using JsonDocument d = JsonDocument.Parse(json); if (d.RootElement.TryGetProperty(key, out JsonElement v) && v.ValueKind == JsonValueKind.Number && v.TryGetInt64(out long n)) return n; }
            catch { }
            return def;
        }

        private static List<string> ReadStringArrayField(string json, string key)
        {
            var list = new List<string>();
            if (string.IsNullOrWhiteSpace(json)) return list;
            try
            {
                using JsonDocument d = JsonDocument.Parse(json);
                if (d.RootElement.TryGetProperty(key, out JsonElement v) && v.ValueKind == JsonValueKind.Array)
                {
                    foreach (JsonElement it in v.EnumerateArray())
                        if (it.ValueKind == JsonValueKind.String) list.Add(it.GetString() ?? "");
                }
            }
            catch { }
            return list;
        }

        private static string ReadStringField(string json, string key, string def = "")
        {
            if (string.IsNullOrWhiteSpace(json)) return def;
            try { using JsonDocument d = JsonDocument.Parse(json); if (d.RootElement.TryGetProperty(key, out JsonElement v) && v.ValueKind == JsonValueKind.String) return v.GetString() ?? def; }
            catch { }
            return def;
        }
    }
}
