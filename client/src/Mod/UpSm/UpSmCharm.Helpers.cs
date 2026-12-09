using System;
using System.Collections.Generic;
using ModKit;

namespace Mod.UpSm
{
    public sealed partial class UpSmCharm
    {
        public static int PickFreeCharmMenuOption(IReadOnlyList<string> options)
        {
            if (options == null) return -1;
            for (int i = 0; i < options.Count; i++)
            {
                string f = ModConfig.Fold(options[i]);
                if (string.IsNullOrEmpty(f)) continue;
                if (f.Contains("dong", StringComparison.Ordinal) || f.Contains("tuchoi", StringComparison.Ordinal))
                    continue;
                if (f.Contains("bua", StringComparison.Ordinal) && (f.Contains("thuong", StringComparison.Ordinal)
                    || f.Contains("mienphi", StringComparison.Ordinal)
                    || f.Contains("ngaunhien", StringComparison.Ordinal)
                    || f.Contains("nhan", StringComparison.Ordinal)))
                    return i;
            }
            return -1;
        }

        public static int PickCharmBuyMenuOption(IReadOnlyList<string> options, string duration)
        {
            if (options == null) return -1;
            string dur = (duration ?? "1h").Trim().ToLowerInvariant();
            string[] durKeys = dur == "8h"
                ? new[] { "8gio", "8h" }
                : (dur == "1m" ? new[] { "1thang", "30ngay" } : new[] { "1gio", "1h" });

            for (int i = 0; i < options.Count; i++)
            {
                string f = ModConfig.Fold(options[i]);
                if (string.IsNullOrEmpty(f)) continue;
                if (f.Contains("thuong", StringComparison.Ordinal) || f.Contains("mienphi", StringComparison.Ordinal)
                    || f.Contains("ngaunhien", StringComparison.Ordinal) || f.Contains("dong", StringComparison.Ordinal))
                    continue;
                if (!f.Contains("bua", StringComparison.Ordinal)) continue;
                for (int k = 0; k < durKeys.Length; k++)
                    if (f.Contains(durKeys[k], StringComparison.Ordinal))
                        return i;
            }

            for (int i = 0; i < options.Count; i++)
            {
                string f = ModConfig.Fold(options[i]);
                if (string.IsNullOrEmpty(f)) continue;
                if (f.Contains("cuahangbua", StringComparison.Ordinal)
                    || (f.Contains("cuahang", StringComparison.Ordinal) && f.Contains("bua", StringComparison.Ordinal)))
                    return i;
            }
            return -1;
        }

        /// <summary>Đọc thời gian còn lại chuẩn TeaMobi NRitem0: OPT[63]=ngày, OPT[64]=giờ, OPT[65]=phút, OPT[66]=chưa có.</summary>
        public static long ParseCharmOptionIdMs(int optionId, int param)
        {
            if (param <= 0) return 0L;
            return optionId switch
            {
                63 => param * 86_400_000L,
                64 => param * 3_600_000L,
                65 => param * 60_000L,
                _ => 0L
            };
        }

        public static long ParseCharmRemainTextMs(string rawOptionText)
        {
            if (string.IsNullOrWhiteSpace(rawOptionText)) return 0L;
            string f = ModConfig.Fold(rawOptionText);
            int k = f.IndexOf("conlai", StringComparison.Ordinal);
            if (k < 0) return 0L;
            int i = k + 6;
            while (i < f.Length && !char.IsDigit(f[i])) i++;
            int j = i;
            while (j < f.Length && char.IsDigit(f[j])) j++;
            if (j == i) return 3_600_000L;
            if (!long.TryParse(f.Substring(i, System.Math.Min(j - i, 9)), out long n) || n <= 0)
                return 3_600_000L;
            string unit = f.Substring(j);
            long mul = unit.StartsWith("ngay", StringComparison.Ordinal) ? 86_400_000L
                : unit.StartsWith("phut", StringComparison.Ordinal) ? 60_000L
                : unit.StartsWith("giay", StringComparison.Ordinal) ? 1_000L
                : 3_600_000L;
            return n * mul;
        }

        public static long GetItemCharmRemainMs(Item item)
        {
            if (item?.itemOption == null) return 0L;
            long totalMs = 0L;
            for (int i = 0; i < item.itemOption.Length; i++)
            {
                ItemOption opt = item.itemOption[i];
                if (opt?.optionTemplate == null) continue;
                int oid = opt.optionTemplate.id;
                if (oid == 66) return 0L;
                long byId = ParseCharmOptionIdMs(oid, opt.param);
                if (byId > 0L) { totalMs += byId; continue; }
                string txt;
                try { txt = opt.getOptionString(); } catch { txt = ""; }
                long byTxt = ParseCharmRemainTextMs(txt);
                if (byTxt > 0L) totalMs += byTxt;
            }
            return totalMs;
        }

        public static bool IsCharmShopMatchingDurationPure(string duration, string shopTabText, int sample218Cost, int sample214Cost)
        {
            string dur = (duration ?? "1h").Trim().ToLowerInvariant();
            string tab = ModConfig.Fold(shopTabText ?? "");
            if (dur == "1h")
            {
                if (tab.Contains("8gio") || tab.Contains("8h") || tab.Contains("thang")) return false;
                if (sample218Cost >= 3 || sample214Cost >= 12) return false;
            }
            else if (dur == "8h")
            {
                if (tab.Contains("1gio") || tab.Contains("1h") || tab.Contains("thang")) return false;
                if ((sample218Cost > 0 && (sample218Cost <= 2 || sample218Cost >= 10))
                    || (sample214Cost > 0 && (sample214Cost <= 8 || sample214Cost >= 40))) return false;
            }
            else if (dur == "1m")
            {
                if (tab.Contains("1gio") || tab.Contains("8gio")) return false;
                if ((sample218Cost > 0 && sample218Cost <= 6) || (sample214Cost > 0 && sample214Cost <= 25)) return false;
            }
            return true;
        }
    }
}
