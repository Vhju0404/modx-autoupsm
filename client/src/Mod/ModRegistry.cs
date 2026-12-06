using ModKit;
using Mod.Core;
using Mod.UpSm;

namespace Mod
{
    /// <summary>
    /// Nơi duy nhất đăng ký các plugin chạy trên nền NRO v250.
    /// Core plugins (SessionGuard, CaptchaSender, SurvivalGuard, MapRouter) + UpSmPlugin (Auto Up SM Web).
    /// </summary>
    public static class ModRegistry
    {
        public static void RegisterAll()
        {
            ModHost.Register(SessionGuard.Instance);
            ModHost.Register(CaptchaSender.Instance);
            ModHost.Register(SurvivalGuard.Instance);
            ModHost.Register(MapRouter.Instance);
            ModHost.Register(UpSmPlugin.Instance);
            ModHost.Register(DevPilot.Instance);
        }
    }
}
