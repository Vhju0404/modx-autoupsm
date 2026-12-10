using System;
using System.Collections.Generic;

namespace Mod.UpSm
{
    /// <summary>
    /// AIMD Auto-Tuner nhịp đánh sát trần theo server ACK thật (port trực tiếp từ auto-up-sm-pro):
    /// - Khởi đầu margin +64ms (min 304ms) sát trần TeaMobi v250 -> triệt để chống server nuốt đòn.
    /// - Theo dõi xác nhận thật từ server (quái tụt HP / quái chết / nhảy TNSM): hụt là nới +8ms ngay,
    ///   dính sạch 8/14/24 đòn liên tiếp mới siết nhẹ -5/-3/-2ms.
    /// </summary>
    public sealed class UpSmAutoTuner
    {
        public const long InitialExtraMarginMs = 64L;
        public const long MinExtraMarginMs = 4L;
        public const long MaxExtraMarginMs = 220L;
        public const long HardMinAutoCdMs = 304L;
        public static readonly HashSet<int> SlowExtraCdSkillIds = new HashSet<int> { 7, 18, 20, 22, 23 };

        public long ExtraMarginMs { get; set; } = InitialExtraMarginMs;
        public long ConfirmedHits { get; private set; }
        public long MissedHits { get; private set; }
        public long LastEffectiveCdMs { get; private set; }
        public int MissStreak => missStreak;

        private long pendingSentAtMs = -1L;
        private int cleanStreak;
        private int missStreak;
        private byte recentMissMask;
        private int recentSamples;
        private int backoffEvents;

        public void ClearPendingPreserveConfirmed(long lastConfirmMs)
        {
            long prev = pendingSentAtMs;
            pendingSentAtMs = -1L;
            if (prev >= 0 && lastConfirmMs >= prev)
            {
                ConfirmedHits++;
                cleanStreak++;
                missStreak = 0;
                recentMissMask = (byte)(recentMissMask << 1);
                if (recentSamples < 8) recentSamples++;
            }
        }

        public void ResetMissStreak() => missStreak = 0;

        public void OnZoneChange()
        {
            pendingSentAtMs = -1L;
            cleanStreak = 0;
            missStreak = 0;
            recentMissMask = 0;
            recentSamples = 0;
            backoffEvents = 0;
            if (ExtraMarginMs > 100L) ExtraMarginMs = 96L;
        }

        public long ComputeCooldownMs(int skillTemplateId, int skillType, int baseCooldownMs)
        {
            long cd = System.Math.Max(0L, baseCooldownMs);
            if (skillType >= 2 || SlowExtraCdSkillIds.Contains(skillTemplateId))
                return System.Math.Max(500L, cd + 500L);
            return System.Math.Max(HardMinAutoCdMs, cd + ExtraMarginMs);
        }

        public void OnAttackSent(long nowMs, long lastConfirmMs, long effectiveCdMs, bool soloZone, bool inWarmup)
        {
            LastEffectiveCdMs = effectiveCdMs;
            if (pendingSentAtMs >= 0 && nowMs - pendingSentAtMs >= 180L)
            {
                if (lastConfirmMs >= pendingSentAtMs)
                {
                    ConfirmedHits++;
                    cleanStreak++;
                    missStreak = 0;
                    recentMissMask = (byte)(recentMissMask << 1);
                    if (recentSamples < 8) recentSamples++;
                    int needed = backoffEvents == 0 ? 8 : (backoffEvents == 1 ? 14 : 24);
                    long step = backoffEvents == 0 ? 5L : (backoffEvents == 1 ? 3L : 2L);
                    if (cleanStreak >= needed)
                    {
                        cleanStreak = 0;
                        ExtraMarginMs = System.Math.Max(MinExtraMarginMs, ExtraMarginMs - step);
                        if (backoffEvents > 0) backoffEvents--;
                    }
                }
                else
                {
                    MissedHits++;
                    cleanStreak = 0;
                    missStreak++;
                    recentMissMask = (byte)((recentMissMask << 1) | 1);
                    if (recentSamples < 8) recentSamples++;
                    int winMisses = PopCount8(recentMissMask);
                    bool shouldBackoff = !inWarmup && (soloZone || missStreak >= 2 || (recentSamples >= 4 && winMisses >= 2));
                    if (shouldBackoff)
                    {
                        backoffEvents = System.Math.Min(3, backoffEvents + 1);
                        ExtraMarginMs = System.Math.Min(MaxExtraMarginMs, ExtraMarginMs + 8L);
                    }
                }
            }
            pendingSentAtMs = nowMs;
        }

        private static int PopCount8(byte v)
        {
            int c = 0;
            for (int x = v; x != 0; x &= x - 1) c++;
            return c;
        }
    }
}
