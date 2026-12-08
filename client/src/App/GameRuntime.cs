using System;
using System.Diagnostics;

public sealed class GameRuntime
{
    private const int NormalTickMilliseconds = 33;
    private const int HiddenTickMilliseconds = 50;

    private readonly Win32Host host;
    private readonly GameApplication application;

    public GameRuntime(Win32Host host)
    {
        this.host = host ?? throw new ArgumentNullException(nameof(host));
        application = new GameApplication();

        host.OnPointerPressed = application.PointerPressed;
        host.OnPointerReleased = application.PointerReleased;
        host.OnPointerDragged = application.PointerDragged;
        host.OnPointerMoved = application.PointerMoved;
        host.OnScroll = application.Scroll;
        host.OnKeyDown = application.KeyDown;
        host.OnKeyUp = application.KeyUp;
        host.OnTextInput = application.TextInput;
        host.OnTextEditing = application.TextEditing;
        host.OnQuit = application.Quit;
    }

    public static int ComputeEffectiveRenderFps(int configuredFps, bool isFocused, bool isBlackout, bool managedMode)
    {
        if (isBlackout)
            return System.Math.Clamp(System.Math.Min(configuredFps, 8), 4, 10);
        if (isFocused)
            return System.Math.Clamp(System.Math.Max(configuredFps, 30), 20, 60);
        if (managedMode)
            return System.Math.Clamp(configuredFps, 6, 12);
        return System.Math.Clamp(configuredFps, 10, 60);
    }

    public static int ComputeLogicTickMs(bool active, bool inWorld, bool isFocused, bool managedMode,
        double configuredSpeed, bool changingOrAir, bool routerBusy, int ecoHiddenTickMs)
    {
        double spd = inWorld ? System.Math.Clamp(configuredSpeed, 1.0, 4.0) : 1.0;
        if (inWorld && (changingOrAir || (managedMode && !isFocused)))
            spd = 1.0;
        else if (inWorld && routerBusy)
            spd = System.Math.Min(spd, 1.5);
        if (!active)
            return System.Math.Max(14, (int)System.Math.Round(ecoHiddenTickMs / System.Math.Min(spd, 2.5)));
        if (managedMode && !isFocused && inWorld && !changingOrAir)
            return 40; // 25 Hz: đủ nhanh cho ActionGate 140ms / Combat 415ms, cắt 55% CPU cho tab nền đang mở lưới
        return System.Math.Max(6, (int)System.Math.Round(NormalTickMilliseconds / spd));
    }

    public int Run(int maxFrames, string screenshotPath, int windowWidth, int windowHeight, string frameMetricsPath = null, string memoryMetricsPath = null)
    {
        using MemoryMetrics memoryMetrics = memoryMetricsPath == null ? null : new MemoryMetrics(memoryMetricsPath);
        if (!host.Initialize(windowWidth, windowHeight))
            return 1;

        CrashDiagnostics.Mark("Win32 initialized");
        application.Init(host.Frame);
        CrashDiagnostics.Mark("game initialized");

        if (Win32Host.FontTest)
        {
            host.RenderFontTest();
            host.Complete(screenshotPath);
            return 0;
        }

        FrameMetrics metrics = frameMetricsPath == null ? null : new FrameMetrics(frameMetricsPath);
        Session_ME.Diagnostics = metrics;
        Session_ME2.Diagnostics = metrics;
        Stopwatch clock = Stopwatch.StartNew();
        long nextTick = 0;
        long nextRenderAt = 0;
        int tick = 0;
		int lastPresentedTick = -4;
		bool previousStaticDataGate = false;

        try
        {
            while (!host.QuitRequested && application.IsRunning)
            {
                host.PumpEvents();
                PresentationState.ResumeDownloads();
                if (host.QuitRequested || !application.IsRunning)
                    break;

                bool active = PresentationState.Active;
                bool focused = active && host.IsFocused;
                ModKit.EcoRender.IsWindowFocused = focused;
                bool inWorld = GameCanvas.currentScreen == GameScr.instance && !Char.isLoadingMap;
                bool changingOrAir = inWorld && (Char.ischangingMap || TileMap.isInAirMap());
                bool routerBusy = inWorld && Mod.Core.MapRouter.Instance.IsBusy;
                int currentTickMs = ComputeLogicTickMs(active, inWorld, focused, ModKit.ModConfig.ManagedMode,
                    ModKit.ModConfig.GameSpeed, changingOrAir, routerBusy, ModKit.ModConfig.EcoHiddenTickMs);
                double spd = (inWorld && !changingOrAir && !(ModKit.ModConfig.ManagedMode && !focused))
                    ? System.Math.Clamp(ModKit.ModConfig.GameSpeed, 1.0, 4.0) : 1.0;

                int effFps = ComputeEffectiveRenderFps(ModKit.ModConfig.TargetFps, focused, ModKit.EcoRender.IsBlackout, ModKit.ModConfig.ManagedMode);
                int renderGapMs = System.Math.Max(16, 1000 / effFps);

                long now = clock.ElapsedMilliseconds;
                if (now < nextTick)
                {
                    int waitMs = (int)(nextTick - now);
                    if (!active && waitMs < 14) waitMs = 14;
                    host.WaitForEventOrTick(waitMs);
                    continue;
                }

                if (nextTick == 0 || now - nextTick > 100)
                    nextTick = now;

                int steps = 0;
                int maxSteps = active
                    ? System.Math.Clamp((int)System.Math.Ceiling(spd) + 1, 2, 4)
                    : System.Math.Clamp((int)System.Math.Ceiling(System.Math.Min(spd, 2.5)), 1, 3);
                long updateStart = metrics == null ? 0 : Stopwatch.GetTimestamp();
                while (nextTick <= now && steps < maxSteps && !host.QuitRequested && application.IsRunning)
                {
                    tick++;
					if (tick % 600 == 0) CrashDiagnostics.Mark("tick=" + tick);
                    host.DispatchDebugInput(tick);
                    host.DispatchPointerState();
                    if (!Win32Host.Empty)
                        application.Tick(tick, metrics);
                    ModKit.ModHost.Tick(tick);
                    nextTick += currentTickMs;
                    steps++;
                }
				if (active && steps > 0)
					host.AudioEngine?.Update();

				bool staticDataGate = GameCanvas.currentScreen == GameCanvas.serverScreen &&
					!ServerListScreen.loadScreen && !ServerListScreen.isGetData &&
					GameCanvas.currentDialog == null && !InfoDlg.isShow &&
					!GameCanvas.menu.showMenu && GameCanvas.panel?.isShow != true &&
					ChatPopup.currChatPopup == null && ChatPopup.serverChatPopUp == null &&
					!GameCanvas.isWait();
				now = clock.ElapsedMilliseconds;
				bool fpsDue = (effFps >= 60) || (now >= nextRenderAt) || host.HasPendingVisualEvent;
				bool drawFrame = PresentationState.Active && fpsDue && (!staticDataGate || !previousStaticDataGate ||
					host.HasPendingVisualEvent || tick - lastPresentedTick >= 4);
				if (fpsDue)
				{
					nextRenderAt = (nextRenderAt == 0 || now - nextRenderAt > renderGapMs * 2L)
						? now + renderGapMs
						: nextRenderAt + renderGapMs;
				}
				previousStaticDataGate = staticDataGate;
				long renderStart = metrics == null ? 0 : Stopwatch.GetTimestamp();
				if (drawFrame && !Win32Host.Empty)
				{
					TField.BeginInputFrame();
					if (host.BeginRender())
					{
						try { application.Render(host.Frame); }
						finally { host.EndRender(); }
					}
				}
				long presentStart = metrics == null ? 0 : Stopwatch.GetTimestamp();
				if (drawFrame)
				{
					host.PresentFrame();
					host.ClearVisualEvent();
					lastPresentedTick = tick;
				}
				memoryMetrics?.Sample(host, tick, drawFrame);
				if (metrics != null)
					metrics.Add(tick, steps, clock.Elapsed.TotalMilliseconds,
						renderStart - updateStart,
						presentStart - renderStart, Stopwatch.GetTimestamp() - presentStart);

                if (maxFrames > 0 && tick >= maxFrames)
                    break;
            }

            return 0;
        }
        finally
        {
            try { host.Complete(screenshotPath); }
            finally
            {
                Session_ME.Diagnostics = null;
                Session_ME2.Diagnostics = null;
                if (metrics != null) metrics.Save();
            }
        }
    }
}
