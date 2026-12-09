using System;

namespace ModKit
{
    public enum EcoMode
    {
        Full = 0,     // Hiển thị đầy đủ bình thường
        Lite = 1,     // Tắt âm thanh + tắt hiệu ứng skill thừa + lowGraphic
        Grid = 2,     // Treo lưới nhiều cửa sổ: ẩn nhân vật/quái/NPC phụ, giữ map & HUD nhẹ
        Blackout = 3  // Phủ màn đen chỉ vẽ HUD trạng thái (tối ưu CPU thấp nhất khi mở cửa sổ)
    }

    /// <summary>
    /// Chính sách hiển thị & âm thanh tập trung cho chạy đa tab VPS.
    /// Mọi điểm vẽ trong Game/ chỉ cần hỏi lớp này thay vì rải nhiều cờ rời.
    /// </summary>
    public static class EcoRender
    {
        public static volatile EcoMode Mode = EcoMode.Full;
        public static volatile bool MuteAudio = false;
        public static volatile bool MaskCredentials = false;
        public static volatile bool ShowMobsOverride = true;
        public static volatile bool ShowCharsOverride = true;
        public static volatile bool ShowParallaxBg = true;
        public static volatile bool IsWindowFocused = true;

        public const int WireframeBgColor = 0x16242E;
        public const int WireframeEdgeColor = 0x2DD4BF;
        public const int WireframeTopSurfaceColor = 0x38BDF8;

        public static bool IsBlackout => Mode == EcoMode.Blackout;
        public static bool UseWireframeTiles => Mode == EcoMode.Lite || Mode == EcoMode.Grid;
        public static bool DrawSkillEffects => Mode == EcoMode.Full;
        public static bool DrawBgItems => Mode == EcoMode.Full;
        public static bool DrawOtherCharacters => ShowCharsOverride && Mode == EcoMode.Full;
        public static bool ShowSelfChar => ShowCharsOverride;
        public static bool DrawMobs => ShowMobsOverride && Mode <= EcoMode.Grid;
        public static bool DrawNpcs => Mode <= EcoMode.Grid;
        public static bool DrawParallaxBackground => ShowParallaxBg && Mode == EcoMode.Full;
        public static bool DrawWorldChat => Mode == EcoMode.Full;
        public static bool AllowAudio => !MuteAudio && Mode == EcoMode.Full;

        public static void Apply(EcoMode mode)
        {
            EcoMode prev = Mode;
            Mode = mode;
            MuteAudio = mode != EcoMode.Full;
            if (mode != EcoMode.Full)
            {
                ModConfig.LowGraphic = true;
                GameCanvas.lowGraphic = true;
                try { Sound.stopAllz(); } catch { }
                if (mode >= EcoMode.Lite)
                {
                    try { TileMap.freeTilemap(); } catch { }
                }
            }
            else
            {
                GameCanvas.lowGraphic = ModConfig.LowGraphic;
            }
            if (prev >= EcoMode.Lite && mode == EcoMode.Full)
            {
                TileMap.lastTileID = -1;
                TileMap.lastBgID = -1;
                if (PresentationState.Active && GameScr.instance != null && GameCanvas.currentScreen == GameScr.instance && !Char.isLoadingMap)
                {
                    try { TileMap.loadMainTile(); TileMap.loadTileImage(); } catch { }
                    try { GameCanvas.loadBG(TileMap.bgID >= 0 ? TileMap.bgID : 0); } catch { }
                }
            }
        }

        public static EcoMode Parse(string raw, EcoMode fallback = EcoMode.Full)
        {
            if (string.IsNullOrWhiteSpace(raw)) return fallback;
            switch (raw.Trim().ToLowerInvariant())
            {
                case "0": case "full": case "normal": return EcoMode.Full;
                case "1": case "lite": case "low": return EcoMode.Lite;
                case "2": case "grid": case "eco": return EcoMode.Grid;
                case "3": case "blackout": case "black": case "headless": return EcoMode.Blackout;
                default: return fallback;
            }
        }

        public static bool TryPaintBlackout(mGraphics g)
        {
            if (Mode != EcoMode.Blackout || g == null) return false;
            g.setColor(0x10141C);
            g.fillRect(0, 0, GameCanvas.w, GameCanvas.h);
            return true;
        }
    }
}
