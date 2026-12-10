using System;
using System.Collections.Generic;
using System.Globalization;

namespace ModKit
{
    /// <summary>
    /// Điểm nối trung tâm giữa Engine/Game và toàn bộ plugin mod.
    /// Mọi mod mới chỉ cần đăng ký vào ModRegistry — không cần đụng lại file Engine/ hay Game/.
    /// </summary>
    public static class ModHost
    {
        private static readonly List<IModPlugin> Plugins = new List<IModPlugin>();
        private static Win32Host hostRef;
        private static int fpsCount;
        private static long fpsWindowAt;
        private static int measuredFps;
        [ThreadStatic] private static bool suppressInfoHook;

        public static Win32Host Host => hostRef;
        public static string HudStatus { get; set; } = "Base v250 Ready";
        public static string LastDialogText { get; private set; } = "";
        public static long LastDialogAt { get; private set; }
        public static string LastServerInfo { get; private set; } = "";
        public static long LastServerInfoAt { get; private set; }
        public static string LastChatPopup { get; private set; } = "";
        public static long LastChatPopupAt { get; private set; }
        public static int LastLoadedMapId { get; private set; } = -1;
        public static int LastLoadedZoneId { get; private set; } = -1;
        public static long LastMapLoadedAt { get; private set; }
        public static long LastZoneListAt { get; private set; }
        public static int PickOkCount { get; private set; }
        public static void NotifyPickOk() => PickOkCount++;
        public static Action RelogHandler { get; set; }
        public static Func<string, bool> CaptchaAnswerHandler { get; set; }

        public static void Register(IModPlugin plugin)
        {
            if (plugin != null && !Plugins.Contains(plugin))
                Plugins.Add(plugin);
        }

        public static void Initialize(string[] args, Win32Host host)
        {
            hostRef = host;
            Plugins.Clear();
            ModConfig.ParseArgs(args);

            GameCanvas.lowGraphic = ModConfig.LowGraphic;
            if (ModConfig.InitialEcoMode != EcoMode.Full)
                EcoRender.Apply(ModConfig.InitialEcoMode);
            if (host != null)
            {
                if (ModConfig.StartHidden) host.StartHidden = true;
                if (!string.IsNullOrWhiteSpace(ModConfig.WindowTitle)) host.InitialTitle = ModConfig.WindowTitle;
            }

            Mod.ModRegistry.RegisterAll();
            for (int i = 0; i < Plugins.Count; i++)
            {
                try { Plugins[i].OnInit(host); }
                catch (Exception ex) { ModIpc.Log("Plugin init error [" + Plugins[i].Name + "]: " + ex.Message); }
            }

            if (ModConfig.IpcPort > 0 && !ModConfig.GetExtraBool("upsmProtocol", false))
                ModIpc.Start();
        }

        public static void ApplyTargetServer()
        {
            if (!ModConfig.HasPinnedServer) return;
            ServerEntry sv = ModConfig.GetServer();
            GameConfig.ServerIp = sv.Host;
            GameConfig.ServerPort = sv.Port;
            GameConfig.Language = sv.Language;
            LoginScr.serverName = sv.Name;

            int idx = !string.IsNullOrWhiteSpace(ModConfig.CustomHost) && ModConfig.CustomPort > 0
                ? 0
                : System.Math.Clamp(ModConfig.ServerIndex, 0, ModConfig.Servers.Length - 1);

            if (ServerListScreen.address != null && idx < ServerListScreen.address.Length)
            {
                ServerListScreen.ipSelect = idx;
                ServerListScreen.address[idx] = sv.Host;
                if (ServerListScreen.port != null && idx < ServerListScreen.port.Length)
                    ServerListScreen.port[idx] = (short)sv.Port;
                if (ServerListScreen.nameServer != null && idx < ServerListScreen.nameServer.Length)
                    ServerListScreen.nameServer[idx] = sv.Name;
                if (ServerListScreen.language != null && idx < ServerListScreen.language.Length)
                    ServerListScreen.language[idx] = sv.Language;
            }
        }

        public static void Tick(int frameTick)
        {
            long now = Environment.TickCount64;
            ControlLease.PurgeExpired(now);
            ModIpc.PumpCommands(hostRef);
            FrameQueue.Drain(16);

            for (int i = 0; i < Plugins.Count; i++)
            {
                try { Plugins[i].OnTick(frameTick, now); }
                catch (Exception ex) { ModIpc.Log("Plugin tick error [" + Plugins[i].Name + "]: " + ex.Message); }
            }

            if (ModConfig.IpcPort > 0 && !ModConfig.GetExtraBool("upsmProtocol", false))
                ModIpc.MaybeSendTelemetry(now, HudStatus);
        }

        public static void SetPaused(bool paused)
        {
            if (ModConfig.Paused == paused) return;
            ModConfig.Paused = paused;
            if (paused) ControlLease.Reset();
            for (int i = 0; i < Plugins.Count; i++)
                try { Plugins[i].OnPauseChanged(paused); } catch { }
            Notify("Tool: " + (paused ? "TẠM DỪNG" : "TIẾP TỤC"));
        }

        public static void RequestManualRelog()
        {
            try { RelogHandler?.Invoke(); } catch { }
        }

        public static bool SubmitCaptchaAnswer(string code)
        {
            if (string.IsNullOrWhiteSpace(code) || CaptchaAnswerHandler == null) return false;
            try { return CaptchaAnswerHandler(code); }
            catch { return false; }
        }

        public static bool OnChatCommand(string text)
        {
            if (string.IsNullOrWhiteSpace(text)) return false;
            string cmd = text.Trim();

            for (int i = 0; i < Plugins.Count; i++)
            {
                try { if (Plugins[i].OnChatCommand(cmd)) return true; }
                catch { }
            }

            if (!cmd.StartsWith("/", StringComparison.Ordinal)) return false;
            string low = cmd.ToLowerInvariant();
            if (low == "/hud")
            {
                ModConfig.ShowHud = !ModConfig.ShowHud;
                Notify("HUD: " + (ModConfig.ShowHud ? "BẬT" : "TẮT"));
                return true;
            }
            if (low == "/lowgfx")
            {
                ModConfig.LowGraphic = !ModConfig.LowGraphic;
                GameCanvas.lowGraphic = ModConfig.LowGraphic;
                Notify("LowGfx: " + (ModConfig.LowGraphic ? "BẬT" : "TẮT"));
                return true;
            }
            if (low.StartsWith("/speed ", StringComparison.Ordinal))
            {
                ModConfig.GameSpeed = System.Math.Clamp(ModConfig.ParseDouble(cmd.Substring(7), ModConfig.GameSpeed), 1.0, 4.0);
                Notify("Speed: x" + ModConfig.GameSpeed.ToString("0.#", CultureInfo.InvariantCulture));
                return true;
            }
            if (low.StartsWith("/fps ", StringComparison.Ordinal))
            {
                ModConfig.TargetFps = System.Math.Clamp(ModConfig.ParseInt(cmd.Substring(5), ModConfig.TargetFps), 10, 60);
                Notify("Target FPS: " + ModConfig.TargetFps);
                return true;
            }
            if (low == "/pos")
            {
                Char me = Char.myCharz();
                if (me != null) Notify($"Map {TileMap.mapID} ({TileMap.mapName}) K{TileMap.zoneID} ({me.cx},{me.cy})");
                return true;
            }
            if (low == "/npcs")
            {
                var sb = new System.Text.StringBuilder(128);
                sb.Append($"NPC[{TileMap.mapID}]: ");
                int count = 0;
                if (GameScr.vNpc != null)
                {
                    for (int i = 0; i < GameScr.vNpc.size(); i++)
                    {
                        Npc n = GameScr.vNpc.elementAt(i) as Npc;
                        if (n == null) continue;
                        int id = n.template != null ? n.template.npcTemplateId : n.npcId;
                        string nm = n.template?.name ?? "?";
                        if (count > 0) sb.Append(", ");
                        sb.Append(id).Append(':').Append(nm);
                        count++;
                    }
                }
                if (count == 0) sb.Append("(none)");
                string line = sb.ToString();
                Notify(line);
                ModIpc.Log(line);
                return true;
            }
            if (low.StartsWith("/eco ", StringComparison.Ordinal))
            {
                EcoMode m = EcoRender.Parse(cmd.Substring(5), EcoRender.Mode);
                EcoRender.Apply(m);
                Notify("Eco: " + m);
                return true;
            }
            if (low == "/pause")
            {
                SetPaused(!ModConfig.Paused);
                return true;
            }
            if (low == "/lease")
            {
                string own = ControlLease.CurrentOwner;
                Notify(string.IsNullOrEmpty(own) ? "Lease: FREE" : $"Lease: {own} (P{ControlLease.CurrentPriority})");
                return true;
            }
            if (low == "/relog")
            {
                RequestManualRelog();
                return true;
            }
            return false;
        }

        public static void OnDialog(string text)
        {
            if (string.IsNullOrEmpty(text)) return;
            LastDialogText = text.Replace('\n', ' ').Trim();
            LastDialogAt = Environment.TickCount64;
            for (int i = 0; i < Plugins.Count; i++)
                try { Plugins[i].OnDialog(LastDialogText); } catch { }
        }

        public static void OnServerInfo(string text)
        {
            if (suppressInfoHook || string.IsNullOrEmpty(text)) return;
            LastServerInfo = text.Trim();
            LastServerInfoAt = Environment.TickCount64;
            suppressInfoHook = true;
            try
            {
                for (int i = 0; i < Plugins.Count; i++)
                    try { Plugins[i].OnServerInfo(LastServerInfo); } catch { }
            }
            finally { suppressInfoHook = false; }
        }

        public static void OnClientInput(string title, TField[] fields)
        {
            for (int i = 0; i < Plugins.Count; i++)
                try { Plugins[i].OnClientInput(title, fields); } catch { }
        }

        public static void OnCaptchaImage(byte[] pngBytes, string challenge)
        {
            if (ModConfig.IpcPort > 0)
                ModIpc.EmitCaptcha(pngBytes, challenge ?? "");
            for (int i = 0; i < Plugins.Count; i++)
                try { Plugins[i].OnCaptchaImage(pngBytes, challenge ?? ""); } catch { }
        }

        public static void OnCaptchaExploded()
        {
            if (ModConfig.IpcPort > 0)
                ModIpc.EmitSignal("CAPTCHA_DONE", "");
            for (int i = 0; i < Plugins.Count; i++)
                try { Plugins[i].OnCaptchaExploded(); } catch { }
        }

        public static void OnCharChat(Char speaker, string text)
        {
            if (string.IsNullOrEmpty(text)) return;
            for (int i = 0; i < Plugins.Count; i++)
                try { Plugins[i].OnCharChat(speaker, text); } catch { }
        }

        public static void OnChatPopup(string text)
        {
            if (string.IsNullOrEmpty(text)) return;
            LastChatPopup = text.Replace('\n', ' ').Trim();
            LastChatPopupAt = Environment.TickCount64;
            for (int i = 0; i < Plugins.Count; i++)
                try { Plugins[i].OnChatPopup(LastChatPopup); } catch { }
        }

        public static void OnDisconnected(bool isMainSession)
        {
            for (int i = 0; i < Plugins.Count; i++)
                try { Plugins[i].OnDisconnected(isMainSession); } catch { }
        }

        public static void OnMapLoaded(int mapId, int zoneId)
        {
            LastLoadedMapId = mapId;
            LastLoadedZoneId = zoneId;
            LastMapLoadedAt = Environment.TickCount64;
            for (int i = 0; i < Plugins.Count; i++)
                try { Plugins[i].OnMapLoaded(mapId, zoneId); } catch { }
        }

        public static void OnZoneListReceived()
        {
            LastZoneListAt = Environment.TickCount64;
            for (int i = 0; i < Plugins.Count; i++)
                try { Plugins[i].OnZoneListReceived(); } catch { }
        }

        internal static void DispatchIpcCommand(string type, Dictionary<string, string> fields)
        {
            for (int i = 0; i < Plugins.Count; i++)
                try { Plugins[i].OnIpcCommand(type, fields); } catch { }
        }

        public static void DrawHud(mGraphics g)
        {
            if (!PresentationState.Active || g == null) return;
            try
            {
                long now = Environment.TickCount64;
                if (fpsWindowAt == 0) fpsWindowAt = now;
                fpsCount++;
                if (now - fpsWindowAt >= 1000)
                {
                    measuredFps = fpsCount;
                    fpsCount = 0;
                    fpsWindowAt = now;
                }

                if (ModConfig.ShowHud)
                    DrawBaseOverlay(g);

                for (int i = 0; i < Plugins.Count; i++)
                    try { Plugins[i].OnDrawHud(g); } catch { }
            }
            catch { }
        }

        public static void Shutdown()
        {
            for (int i = 0; i < Plugins.Count; i++)
                try { Plugins[i].OnShutdown(); } catch { }
            ControlLease.Reset();
            FrameQueue.Clear();
            ModIpc.Stop();
        }

        public static void Notify(string text)
        {
            bool prev = suppressInfoHook;
            suppressInfoHook = true;
            try { GameScr.info1?.addInfo(text, 0); }
            catch { }
            finally { suppressInfoHook = prev; }
        }

        private static void DrawBaseOverlay(mGraphics g)
        {
            if (GameCanvas.currentDialog != null ||
                (GameCanvas.menu != null && GameCanvas.menu.showMenu) ||
                (GameCanvas.panel != null && GameCanvas.panel.isShow))
                return;

            int fps = measuredFps > 0 ? measuredFps : ModConfig.TargetFps;
            string spd = ModConfig.GameSpeed.ToString("0.#", CultureInfo.InvariantCulture);
            Char me = Char.myCharz();
            bool inGame = GameCanvas.currentScreen == GameScr.instance && me != null && !string.IsNullOrEmpty(me.cName) && !Char.isLoadingMap;
            if (!inGame)
            {
                if (!string.IsNullOrEmpty(HudStatus))
                    DrawOutlined(g, mFont.tahoma_7b_yellow, $"{HudStatus} ({fps}FPS)", 4, 4);
                return;
            }

            string ecoTag = EcoRender.Mode != EcoMode.Full ? $" [{EcoRender.Mode}]" : "";
            string tag = ModConfig.Paused ? " [PAUSE]" : ecoTag;
            if (GameCanvas.w <= 240)
            {
                string compact1 = $"M{TileMap.mapID} K{TileMap.zoneID} SM:{FormatCompact(me.cPower)} {fps}F{tag}";
                DrawOutlined(g, mFont.tahoma_7b_yellow, compact1, 3, 2);
                if (!string.IsNullOrEmpty(HudStatus))
                {
                    string st = HudStatus.Length > 28 ? HudStatus.Substring(0, 28) : HudStatus;
                    DrawOutlined(g, mFont.tahoma_7b_green2, st, 3, 13);
                }
                return;
            }
            string line1 = $"{me.cName} | {TileMap.mapName} [{TileMap.mapID}] K{TileMap.zoneID} ({me.cx},{me.cy})";
            string line2 = $"SM:{FormatCompact(me.cPower)} HP:{FormatCompact(me.cHP)}/{FormatCompact(me.cHPFull)} KI:{FormatCompact(me.cMP)}/{FormatCompact(me.cMPFull)} | x{spd} {fps}FPS{tag}";
            DrawOutlined(g, mFont.tahoma_7b_yellow, line1, 4, 41);
            DrawOutlined(g, mFont.tahoma_7b_white, line2, 4, 52);
            if (!string.IsNullOrEmpty(HudStatus))
                DrawOutlined(g, mFont.tahoma_7b_green2, HudStatus, 4, 63);
        }

        private static void DrawOutlined(mGraphics g, mFont font, string text, int x, int y)
        {
            if (string.IsNullOrEmpty(text)) return;
            mFont.tahoma_7b_dark?.drawString(g, text, x + 1, y + 1, 0);
            (font ?? mFont.tahoma_7b_white)?.drawString(g, text, x, y, 0);
        }

        private static string FormatCompact(long v)
        {
            if (v >= 1_000_000_000L) return (v / 1_000_000_000.0).ToString("0.00", CultureInfo.InvariantCulture) + "B";
            if (v >= 1_000_000L) return (v / 1_000_000.0).ToString("0.00", CultureInfo.InvariantCulture) + "M";
            if (v >= 100_000L) return (v / 1_000.0).ToString("0.0", CultureInfo.InvariantCulture) + "K";
            return v.ToString("#,0", CultureInfo.InvariantCulture);
        }
    }
}
