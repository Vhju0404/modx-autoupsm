using System;
using System.Collections.Generic;

namespace Mod.UpSm
{
    public enum HitWatchdogAction
    {
        None = 0,
        ResyncMove = 1,
        SkipMob = 2,
        SwitchZone = 3
    }

    /// <summary>
    /// Watchdog chống đứng đấm không khí (0 EXP / không tụt HP quái do lệch tọa độ hoặc FreezeMobs).
    /// Thuần logic để test DST không cần game runtime.
    /// </summary>
    public sealed class UpSmHitWatchdog
    {
        public const int ResyncWhiffThreshold = 6;
        public const int SkipWhiffThreshold = 12;
        public const long BlacklistDurationMs = 20000L;
        public const int ZoneSwitchSkipCount = 2;

        private readonly Dictionary<int, long> blacklistUntil = new Dictionary<int, long>(8);
        private int trackedMobId = -1;
        private long trackedMobHp = -1;
        private long trackedPower = -1;
        private int whiffHits;
        private int consecutiveSkips;
        private int blacklistCount;
        private int lastMapId = -1;
        private int lastZoneId = -1;

        public int WhiffHits => whiffHits;
        public int ConsecutiveSkips => consecutiveSkips;
        public int BlacklistCount => blacklistCount;

        public void BlacklistMob(int mobId, long nowMs, long durationMs)
        {
            blacklistUntil[mobId] = nowMs + System.Math.Max(2000L, durationMs);
            blacklistCount++;
            if (trackedMobId == mobId)
            {
                trackedMobId = -1;
                whiffHits = 0;
            }
        }

        public void Reset()
        {
            trackedMobId = -1;
            trackedMobHp = -1;
            trackedPower = -1;
            whiffHits = 0;
            consecutiveSkips = 0;
            blacklistUntil.Clear();
        }

        public void SyncLocation(int mapId, int zoneId)
        {
            if (mapId != lastMapId || zoneId != lastZoneId)
            {
                lastMapId = mapId;
                lastZoneId = zoneId;
                Reset();
            }
        }

        public bool IsBlacklisted(int mobId, long nowMs)
        {
            if (!blacklistUntil.TryGetValue(mobId, out long until)) return false;
            if (nowMs >= until)
            {
                blacklistUntil.Remove(mobId);
                return false;
            }
            return true;
        }

        public HitWatchdogAction RecordAttack(int mobId, long mobHp, long charPower, long nowMs)
        {
            if (trackedMobId != mobId)
            {
                trackedMobId = mobId;
                trackedMobHp = mobHp;
                trackedPower = charPower;
                whiffHits = 0;
                return HitWatchdogAction.None;
            }

            if ((trackedMobHp > 0 && mobHp < trackedMobHp) || (trackedPower >= 0 && charPower > trackedPower))
            {
                trackedMobHp = mobHp;
                trackedPower = charPower;
                whiffHits = 0;
                consecutiveSkips = 0;
                return HitWatchdogAction.None;
            }

            trackedMobHp = mobHp;
            trackedPower = charPower;
            whiffHits++;

            if (whiffHits == ResyncWhiffThreshold)
                return HitWatchdogAction.ResyncMove;

            if (whiffHits >= SkipWhiffThreshold)
            {
                blacklistUntil[mobId] = nowMs + BlacklistDurationMs;
                blacklistCount++;
                trackedMobId = -1;
                whiffHits = 0;
                consecutiveSkips++;
                if (consecutiveSkips >= ZoneSwitchSkipCount)
                {
                    consecutiveSkips = 0;
                    return HitWatchdogAction.SwitchZone;
                }
                return HitWatchdogAction.SkipMob;
            }

            return HitWatchdogAction.None;
        }
    }
}
