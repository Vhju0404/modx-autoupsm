using System;
using ModKit;

namespace Mod.Core
{
    public enum SessionPhase
    {
        Standby = 0,
        Booting = 1,
        Authenticating = 2,
        InGame = 3,
        Cooldown = 4,
        Backoff = 5,
        Maintenance = 6,
        Fatal = 7,
        CreateChar = 8
    }

    public enum NoticeKind
    {
        None = 0,
        FatalAuth = 1,
        Maintenance = 2,
        CooldownWait = 3
    }

    public enum MaintenanceNoticeKind
    {
        None = 0,
        AdvanceWarning = 1,
        Imminent = 2,
        Active = 3
    }

    /// <summary>
    /// Máy trạng thái vòng đời phiên kết nối viết mới hoàn toàn cho tool chạy đa tab 24/7.
    /// Đã xác minh thân hàm callee: đồng bộ credential vào RAM Rms trước LoginScr.doLogin(),
    /// chống null ServerListScreen.address và nhận diện màn CreateCharScr.
    /// </summary>
    public sealed class SessionGuard : ModPluginBase
    {
        public static readonly SessionGuard Instance = new SessionGuard();
        private const string LeaseName = "core.session";

        private SessionPhase phase = SessionPhase.Standby;
        private long nextActionAtMs;
        private long enteredPhaseAtMs;
        private long mapLoadingSinceMs;
        private int lastDownloadCount = -1;
        private long lastDownloadProgressAtMs;
        private int consecutiveFailures;
        private string lastReason = "";
        private bool createCharNotified;

        public const long MapLoadTimeoutMs = 12000L;
        public const long AuthStallTimeoutMs = 15000L;
        public const long BootStallTimeoutMs = 18000L;
        public const long DownloadStallTimeoutMs = 30000L;

        public override string Name => "Core.SessionGuard";
        public SessionPhase Phase => phase;
        public string LastReason => lastReason;
        public long NextActionAtMs => nextActionAtMs;
        public int ConsecutiveFailures => consecutiveFailures;

        public bool IsAutomated => ModConfig.ManagedMode
            && (!string.IsNullOrEmpty(ModConfig.Username) || ModConfig.GetExtraBool("autoRegUser", false));

        public void ResetForTest()
        {
            phase = SessionPhase.Standby;
            nextActionAtMs = 0;
            enteredPhaseAtMs = 0;
            mapLoadingSinceMs = 0;
            lastDownloadCount = -1;
            lastDownloadProgressAtMs = 0;
            consecutiveFailures = 0;
            lastReason = "";
            createCharNotified = false;
        }

        public void SetPhaseForTest(SessionPhase nextPhase) => phase = nextPhase;

        /// <summary>
        /// LoginScr.doLogin() đọc trực tiếp Rms.RMS_acc và Rms.RMS_pass thay vì tfUser/tfPass.
        /// Trong ManagedMode, Rms lưu thuần trong RAM (MemRms) nên không ghi đĩa, không đụng tab khác.
        /// </summary>
        public static bool SyncCredentialsToRms()
        {
            if (ModConfig.GetExtraBool("autoRegUser", false))
                return true;
            if (string.IsNullOrEmpty(ModConfig.Username))
                return false;
            if (ModConfig.GetExtraBool("isGuestUser", false))
            {
                Rms.saveRMSString(Rms.RMS_acc, "");
                Rms.saveRMSString(Rms.RMS_pass, "");
                Rms.saveRMSString(Rms.RMS_userAo + ServerListScreen.ipSelect, ModConfig.Username);
                return true;
            }
            if (string.IsNullOrEmpty(ModConfig.Password))
                return false;
            Rms.saveRMSString(Rms.RMS_acc, ModConfig.Username);
            Rms.saveRMSString(Rms.RMS_pass, ModConfig.Password);
            return true;
        }

        public void OnAutoRegReceived(long nowMs)
        {
            enteredPhaseAtMs = nowMs;
            consecutiveFailures = 0;
            if (phase != SessionPhase.InGame && phase != SessionPhase.Fatal)
                Transition(SessionPhase.Authenticating, nowMs, 0, "auto-reg-login");
        }

        public override void OnInit(Win32Host host)
        {
            ModHost.RelogHandler = () => ForceRelog("manual");
            if (IsAutomated)
            {
                ModConfig.OverrideLoginTimer = true;
                ServerListScreen.isAutoLogin = false;
                SyncCredentialsToRms();
                Transition(SessionPhase.Booting, Environment.TickCount64, 0, "init");
            }
        }

        /// <summary>
        /// Phân loại màn hình ngoài GameScr để SessionGuard không đá nhau với form 18+ (RegisterScreen),
        /// màn tạo nhân vật (CreateCharScr) hoặc ô nhập liệu NPC trong game (ClientInput).
        /// </summary>
        public static bool IsInWorldScreen(mScreen currentScreen, bool hasLoadedChar, bool isLoadingMap, bool isConnected)
        {
            if (currentScreen == null || !hasLoadedChar || isLoadingMap || !isConnected) return false;
            if (GameScr.instance != null && currentScreen == GameScr.instance) return true;
            return currentScreen is Assets.src.g.ClientInput;
        }

        /// <summary>
        /// Màn hình không thuộc cụm đăng nhập (ví dụ kẹt lại ở GameScr/TransportScr/ServerScr/SelectCharScr sau khi đứt mạng)
        /// cần được đưa về ServerListScreen/LoginScr để SessionGuard nối lại sạch.
        /// </summary>
        public static bool NeedsResetToLoginScreen(mScreen currentScreen)
            => currentScreen != null
                && !(currentScreen is SplashScr)
                && !(currentScreen is ServerListScreen)
                && !(currentScreen is LoginScr)
                && !IsYieldLoginScreen(currentScreen);

        /// <summary>
        /// Đang chuyển map hoặc đi tàu vũ trụ khi socket chính vẫn thông — KHÔNG phải mất kết nối (tránh báo giả left-world).
        /// </summary>
        public static bool IsTransitioningWorldMap(mScreen currentScreen, bool hasLoadedChar, bool isLoadingMap, bool isConnected)
        {
            if (!isConnected || !hasLoadedChar || currentScreen == null) return false;
            if (currentScreen is TransportScr) return true;
            return isLoadingMap && currentScreen == GameScr.instance;
        }

        public static bool ShouldAbortStalledAuth(SessionPhase currentPhase, long enteredAtMs, long nowMs)
            => currentPhase == SessionPhase.Authenticating && enteredAtMs > 0 && nowMs - enteredAtMs >= AuthStallTimeoutMs;

        public static bool NeedsInitialDataDownload(bool loadScreen, bool bigOk, bool isGetData)
            => !loadScreen && !bigOk && !isGetData;

        public static bool NeedsInitialDataDownload(bool loadScreen, bool bigOk, bool isGetData, bool presentationActive)
            => presentationActive && NeedsInitialDataDownload(loadScreen, bigOk, isGetData);

        public static bool IsYieldLoginScreenType(Type screenType)
            => screenType == typeof(CreateCharScr) || screenType == typeof(Assets.src.g.RegisterScreen);

        public static bool IsYieldLoginScreen(mScreen currentScreen)
            => currentScreen is CreateCharScr || currentScreen is Assets.src.g.RegisterScreen;

        public override void OnTick(int frameTick, long nowMs)
        {
            if (!IsAutomated || ModConfig.Paused) return;
            if (phase == SessionPhase.Fatal) return;

            Char me = Char.myCharz();
            bool hasChar = me != null && !string.IsNullOrEmpty(me.cName);
            bool isConnected = Session_ME.gI().isConnected();
            bool currentlyInGame = GameOps.InGame
                || IsInWorldScreen(GameCanvas.currentScreen, hasChar, Char.isLoadingMap, isConnected);
            if (currentlyInGame)
            {
                mapLoadingSinceMs = 0;
                createCharNotified = false;
                if (phase != SessionPhase.InGame)
                {
                    consecutiveFailures = 0;
                    ControlLease.Release(LeaseName);
                    Transition(SessionPhase.InGame, nowMs, 0, "entered-world");
                    ModHost.HudStatus = "InGame";
                    ModIpc.EmitSignal("IN_GAME", $"{me?.cName ?? ""}@map{TileMap.mapID}");
                }
                return;
            }

            if (phase == SessionPhase.InGame && IsTransitioningWorldMap(GameCanvas.currentScreen, hasChar, Char.isLoadingMap, isConnected))
            {
                if (mapLoadingSinceMs == 0) mapLoadingSinceMs = nowMs;
                if (nowMs - mapLoadingSinceMs < MapLoadTimeoutMs)
                    return;
                mapLoadingSinceMs = 0;
                ForceRelog("map-load-timeout");
                return;
            }
            mapLoadingSinceMs = 0;

            if (IsYieldLoginScreen(GameCanvas.currentScreen))
            {
                ControlLease.Release(LeaseName);
                bool isCreate = GameCanvas.currentScreen is CreateCharScr;
                if (phase != SessionPhase.CreateChar)
                {
                    Transition(SessionPhase.CreateChar, nowMs, 0, isCreate ? "create-char-screen" : "register-kyc-screen");
                    ModHost.HudStatus = isCreate ? "CreateChar" : "RegisterKYC";
                }
                if (isCreate && !createCharNotified)
                {
                    createCharNotified = true;
                    ModIpc.EmitSignal("NEED_CREATE_CHAR", ModConfig.Username);
                }
                return;
            }
            createCharNotified = false;

            if (phase == SessionPhase.InGame && !currentlyInGame)
            {
                ScheduleBackoff(nowMs, isConnected ? "left-world" : "socket-lost");
                return;
            }

            if (LoginScr.timeLogin > 0)
            {
                int waitSec = System.Math.Clamp((int)LoginScr.timeLogin + 1, 2, 180);
                LoginScr.timeLogin = 0;
                Transition(SessionPhase.Cooldown, nowMs, waitSec * 1000, $"server-login-wait-{waitSec}s");
                ModHost.HudStatus = $"Cooldown {waitSec}s";
                return;
            }

            if (nowMs < nextActionAtMs)
            {
                long remainSec = System.Math.Max(1, (nextActionAtMs - nowMs + 999) / 1000);
                ModHost.HudStatus = $"{phase} ({remainSec}s)";
                return;
            }

            if (phase == SessionPhase.Cooldown || phase == SessionPhase.Backoff
                || phase == SessionPhase.Maintenance || phase == SessionPhase.CreateChar)
            {
                Transition(SessionPhase.Booting, nowMs, 0, "retry-ready");
            }

            if (!ControlLease.TryAcquire(LeaseName, LeaseTier.Critical, 4000, nowMs))
                return;

            DriveLoginStep(nowMs);
        }

        public override void OnDialog(string text)
        {
            if (!IsAutomated) return;
            if (GameOps.InGame || phase == SessionPhase.InGame)
            {
                if (ClassifyNotice(text) == NoticeKind.Maintenance)
                    HandleNotice(text, Environment.TickCount64);
                return;
            }
            HandleNotice(text, Environment.TickCount64);
        }

        public override void OnServerInfo(string text)
        {
            if (!IsAutomated) return;
            NoticeKind kind = ClassifyNotice(text);
            if (kind == NoticeKind.Maintenance)
                HandleNotice(text, Environment.TickCount64);
        }

        public override void OnDisconnected(bool isMainSession)
            => OnDisconnectedAt(isMainSession, Environment.TickCount64);

        public void OnDisconnectedAt(bool isMainSession, long nowMs)
        {
            if (!isMainSession || !IsAutomated) return;
            ModIpc.EmitSignal("DISCONNECTED", phase.ToString());
            if (phase == SessionPhase.Fatal || phase == SessionPhase.Maintenance) return;
            // Không ghi đè cooldown đăng nhập còn hiệu lực ("Xin chờ X giây") bằng socket-lost backoff ngắn hơn
            if (phase == SessionPhase.Cooldown && nowMs < nextActionAtMs) return;
            ScheduleBackoff(nowMs, "socket-lost");
        }

        public void ForceRelog(string reason = "relog")
        {
            long now = Environment.TickCount64;
            try { Session_ME.gI().close("SG.forceRelog:" + (reason ?? "")); } catch { }
            try { Session_ME2.gI().close(); } catch { }
            if (IsAutomated)
                Transition(SessionPhase.Cooldown, now, 3000, reason);
        }

        public static NoticeKind ClassifyNotice(string raw)
        {
            string f = ModConfig.Fold(raw);
            if (f.Length == 0) return NoticeKind.None;

            if (f.Contains("saitaikhoan") || f.Contains("saimatkhau") || f.Contains("khongchinhxac")
                || f.Contains("khongdung") || f.Contains("khongtontai")
                || f.Contains("bikhoa") || f.Contains("vinhvien") || f.Contains("taikhoanbikhoa")
                || f.Contains("wrongpassword") || f.Contains("wrongaccount") || f.Contains("incorrect")
                || f.Contains("invalidaccount") || f.Contains("invalidpassword") || f.Contains("banned")
                || f.Contains("accountlocked") || f.Contains("akunsalah") || f.Contains("katasandisalah")
                || f.Contains("passwordsalah") || f.Contains("terkunci") || f.Contains("diblokir"))
                return NoticeKind.FatalAuth;

            MaintenanceNoticeKind maint = ClassifyMaintenanceNotice(raw);
            if (maint == MaintenanceNoticeKind.Active || maint == MaintenanceNoticeKind.Imminent)
                return NoticeKind.Maintenance;

            if (f.Contains("dangonline") || f.Contains("vuilongdoi") || f.Contains("ketnoilai")
                || f.Contains("quanhieu") || f.Contains("thulai")
                || f.Contains("pleasewait") || f.Contains("tryagain") || f.Contains("silakantunggu") || f.Contains("cobalagi"))
                return NoticeKind.CooldownWait;

            return NoticeKind.None;
        }

        public static MaintenanceNoticeKind ClassifyMaintenanceNotice(string raw)
        {
            string f = ModConfig.Fold(raw);
            if (f.Length == 0) return MaintenanceNoticeKind.None;
            if (!f.Contains("baotri") && !f.Contains("dangcapnhat") && !f.Contains("serverdangdong")
                && !f.Contains("maychudangbaotri") && !f.Contains("maintenance") && !f.Contains("perbaikan"))
                return MaintenanceNoticeKind.None;

            if (f.Contains("dangbaotri") || f.Contains("maychudangbaotri")
                || f.Contains("dangcapnhat") || f.Contains("serverdangdong")
                || f.Contains("undermaintenance") || f.Contains("serverisupdating")
                || f.Contains("sedangperbaikan") || f.Contains("sedangmaintenance"))
                return MaintenanceNoticeKind.Active;

            bool isCountdown = f.Contains("sebaotri") || f.Contains("sapbaotri") || f.Contains("sau") || f.Contains("con")
                || f.Contains("willmaintain") || f.Contains("maintenancein") || f.Contains("akanperbaikan") || f.Contains("akanmaintenance");
            if (isCountdown)
            {
                if (f.Contains("gio") || f.Contains("tieng") || f.Contains("hour") || f.Contains("jam")) return MaintenanceNoticeKind.AdvanceWarning;
                if (f.Contains("phut") || f.Contains("min") || f.Contains("menit"))
                {
                    int mins = ExtractFirstNumber(raw);
                    return mins > 1 ? MaintenanceNoticeKind.AdvanceWarning : MaintenanceNoticeKind.Imminent;
                }
                if (f.Contains("giay") || f.Contains("sec") || f.Contains("detik")) return MaintenanceNoticeKind.Imminent;
            }
            return MaintenanceNoticeKind.Active;
        }

        private static int ExtractFirstNumber(string raw)
        {
            if (string.IsNullOrEmpty(raw)) return -1;
            int val = 0;
            bool found = false;
            for (int i = 0; i < raw.Length; i++)
            {
                char c = raw[i];
                if (c >= '0' && c <= '9') { found = true; val = val * 10 + (c - '0'); if (val > 9999) break; }
                else if (found) break;
            }
            return found ? val : -1;
        }

        public static int ComputeBackoffMs(int attempt, int seed = 0)
        {
            int capped = System.Math.Clamp(attempt, 1, 6);
            int baseMs = 2000 << (capped - 1); // 2s, 4s, 8s, 16s, 32s, 64s
            int jitter = System.Math.Abs((seed * 7919 + capped * 313) % 1500);
            return System.Math.Min(65000, baseMs + jitter);
        }

        public void HandleNotice(string raw, long nowMs)
        {
            NoticeKind kind = ClassifyNotice(raw);
            if (kind == NoticeKind.None) return;

            if (kind == NoticeKind.FatalAuth)
            {
                if (phase == SessionPhase.InGame || GameOps.InGame) return;
                Transition(SessionPhase.Fatal, nowMs, 0, raw);
                ControlLease.Release(LeaseName);
                ModHost.HudStatus = "FATAL: Auth";
                ModIpc.EmitSignal("FATAL_ERROR", raw);
                return;
            }
            if (kind == NoticeKind.Maintenance)
            {
                Transition(SessionPhase.Maintenance, nowMs, 60000, raw);
                ModHost.HudStatus = "Maintenance 60s";
                ModIpc.EmitSignal("MAINTENANCE", raw);
                return;
            }
            if (kind == NoticeKind.CooldownWait)
            {
                int cdMs = System.Math.Clamp(ModConfig.RelogCooldownSec, 5, 180) * 1000;
                Transition(SessionPhase.Cooldown, nowMs, cdMs, raw);
                ModHost.HudStatus = $"Cooldown {ModConfig.RelogCooldownSec}s";
            }
        }

        public void ScheduleBackoff(long nowMs, string reason, int seed = -1)
        {
            if (!ModConfig.AutoRelog)
            {
                Transition(SessionPhase.Standby, nowMs, 0, reason);
                ControlLease.Release(LeaseName);
                return;
            }
            consecutiveFailures++;
            int actualSeed = seed >= 0 ? seed : Environment.ProcessId;
            int delay = ComputeBackoffMs(consecutiveFailures, actualSeed);
            Transition(SessionPhase.Backoff, nowMs, delay, reason);
        }

        private void DriveLoginStep(long nowMs)
        {
            if (GameCanvas.currentDialog != null)
                GameCanvas.endDlg();

            if (NeedsResetToLoginScreen(GameCanvas.currentScreen))
            {
                if (ActionGate.TryPass(ActionChannel.Login, nowMs))
                {
                    CloseStaleSockets();
                    ServerListScreen.isGetData = false;
                    ServerListScreen.waitToLogin = false;
                    if (GameCanvas.instance != null)
                        GameCanvas.instance.doResetToLoginScr(GameCanvas.serverScreen);
                    else
                    {
                        if (GameCanvas.serverScreen == null) GameCanvas.serverScreen = new ServerListScreen();
                        GameCanvas.serverScreen.switchToMe();
                    }
                    enteredPhaseAtMs = nowMs;
                    ModHost.HudStatus = "Resetting session...";
                }
                return;
            }

            if (GameCanvas.currentScreen is SplashScr)
            {
                if (phase == SessionPhase.Booting && enteredPhaseAtMs > 0 && nowMs - enteredPhaseAtMs >= BootStallTimeoutMs)
                {
                    CloseStaleSockets();
                    if (GameCanvas.serverScreen == null) GameCanvas.serverScreen = new ServerListScreen();
                    GameCanvas.serverScreen.switchToMe();
                    enteredPhaseAtMs = nowMs;
                    return;
                }
                ModHost.HudStatus = "Splash...";
                return;
            }

            if (GameCanvas.currentScreen is ServerListScreen server)
            {
                if (ServerListScreen.isGetData && ServerListScreen.bigOk && ServerListScreen.loadScreen)
                    ServerListScreen.isGetData = false;
                if (ServerListScreen.isGetData)
                {
                    int curCount = ServerListScreen.demPercent;
                    if (curCount != lastDownloadCount || lastDownloadProgressAtMs == 0)
                    {
                        lastDownloadCount = curCount;
                        lastDownloadProgressAtMs = nowMs;
                        enteredPhaseAtMs = nowMs;
                    }
                    if (nowMs - lastDownloadProgressAtMs >= DownloadStallTimeoutMs)
                    {
                        CloseStaleSockets();
                        ServerListScreen.isGetData = false;
                        lastDownloadCount = -1;
                        lastDownloadProgressAtMs = 0;
                        ScheduleBackoff(nowMs, "download-timeout");
                        return;
                    }
                    ModHost.HudStatus = $"Đang tải dữ liệu ({ServerListScreen.percent}%)";
                    return;
                }
                lastDownloadCount = -1;
                lastDownloadProgressAtMs = 0;

                if (phase == SessionPhase.Booting && enteredPhaseAtMs > 0 && nowMs - enteredPhaseAtMs >= BootStallTimeoutMs)
                {
                    CloseStaleSockets();
                    ServerListScreen.isGetData = false;
                    ScheduleBackoff(nowMs, "serverlist-timeout");
                    return;
                }
                if (ActionGate.TryPass(ActionChannel.Login, nowMs))
                {
                    ModHost.ApplyTargetServer();
                    if (!Session_ME.gI().isConnected())
                        ConnectTargetServerSafe();
                    else if (Session_ME.HandshakeComplete && !Controller.isConnectOK)
                    {
                        if (NeedsInitialDataDownload(ServerListScreen.loadScreen, ServerListScreen.bigOk, ServerListScreen.isGetData, PresentationState.Active))
                        {
                            server.perform(2, null);
                            enteredPhaseAtMs = nowMs;
                            lastDownloadCount = ServerListScreen.demPercent;
                            lastDownloadProgressAtMs = nowMs;
                            ModHost.HudStatus = "Đang tải dữ liệu game...";
                        }
                        else
                        {
                            if (!PresentationState.Active && !ServerListScreen.loadScreen)
                            {
                                PresentationState.ResourcesNeedRefresh = true;
                                ServerListScreen.loadScreen = true;
                            }
                            if (GameCanvas.loginScr == null) GameCanvas.loginScr = new LoginScr();
                            GameCanvas.loginScr.switchToMe();
                        }
                    }
                }
                return;
            }

            if (GameCanvas.currentScreen is LoginScr login)
            {
                if (ShouldAbortStalledAuth(phase, enteredPhaseAtMs, nowMs))
                {
                    CloseStaleSockets();
                    ScheduleBackoff(nowMs, "auth-timeout");
                    return;
                }
                if (phase == SessionPhase.Authenticating)
                    return;

                if (phase == SessionPhase.Booting && enteredPhaseAtMs > 0 && nowMs - enteredPhaseAtMs >= BootStallTimeoutMs)
                {
                    CloseStaleSockets();
                    ScheduleBackoff(nowMs, "handshake-timeout");
                    return;
                }

                if (!ActionGate.TryPass(ActionChannel.Login, nowMs))
                    return;

                if (!SyncCredentialsToRms())
                {
                    Transition(SessionPhase.Fatal, nowMs, 0, "missing-credentials");
                    ControlLease.Release(LeaseName);
                    ModHost.HudStatus = "FATAL: Missing Pass";
                    ModIpc.EmitSignal("FATAL_ERROR", "missing-credentials");
                    return;
                }

                ModHost.ApplyTargetServer();
                if (!Session_ME.gI().isConnected())
                {
                    ConnectTargetServerSafe();
                    ModHost.HudStatus = "Connecting...";
                    return;
                }
                if (!Session_ME.HandshakeComplete || Controller.isConnectOK)
                    return;

                bool isAutoReg = ModConfig.GetExtraBool("autoRegUser", false);
                bool isGuest = ModConfig.GetExtraBool("isGuestUser", false);
                if (isAutoReg)
                {
                    login.isLogin2 = true;
                    Transition(SessionPhase.Authenticating, nowMs, 0, "login2-auto-reg");
                    ModHost.HudStatus = "Auto-Reg User (-101)...";
                    Service.gI().login2(string.Empty);
                    GameCanvas.timeBreakLoading = mSystem.currentTimeMillis() + 30000L;
                }
                else if (isGuest)
                {
                    login.isLogin2 = true;
                    login.tfUser?.setText(ModConfig.Username);
                    login.tfPass?.setText("");
                    Transition(SessionPhase.Authenticating, nowMs, 0, "guest-login-type1");
                    ModHost.HudStatus = "Authenticating Guest...";
                    Service.gI().setClientType();
                    Service.gI().login(ModConfig.Username, string.Empty, GameConfig.Version, 1);
                    GameCanvas.timeBreakLoading = mSystem.currentTimeMillis() + 30000L;
                }
                else
                {
                    login.tfUser?.setText(ModConfig.Username);
                    login.tfPass?.setText(ModConfig.Password ?? "");
                    Transition(SessionPhase.Authenticating, nowMs, 0, "doLogin");
                    ModHost.HudStatus = "Authenticating...";
                    login.doLogin();
                }
            }
        }

        private static void CloseStaleSockets()
        {
            Controller.isConnectOK = false;
            Controller.isMainConnectOK = false;
            Controller.isLoadingData = false;
            Controller.isStopReadMessage = false;
            Char.isLoadingMap = false;
            GameCanvas.isLoading = false;
            try { Session_ME.gI().close("SG.closeStale"); } catch { }
            try { Session_ME2.gI().close(); } catch { }
        }

        private static void ConnectTargetServerSafe()
        {
            int idx = ServerListScreen.ipSelect;
            if (ServerListScreen.address != null && ServerListScreen.port != null
                && idx >= 0 && idx < ServerListScreen.address.Length && idx < ServerListScreen.port.Length)
            {
                ServerListScreen.ConnectIP();
                return;
            }
            if (GameConfig.Language != mResources.language)
                mResources.loadLanguague((sbyte)GameConfig.Language);
            GameCanvas.connect();
        }

        private void Transition(SessionPhase next, long nowMs, int delayMs, string reason)
        {
            phase = next;
            enteredPhaseAtMs = nowMs;
            nextActionAtMs = delayMs > 0 ? nowMs + delayMs : nowMs;
            lastReason = reason ?? "";
        }
    }
}
