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
                if (UpSmI18n.IsDeclineOption(f))
                    continue;
                if (UpSmI18n.IsCharmWord(f) && UpSmI18n.ContainsAny(f, "thuong", "mienphi", "ngaunhien", "nhan", "free", "bonus", "reward", "random", "claim", "gratis", "hadiah", "acak"))
                    return i;
            }
            return -1;
        }

        public static int PickCharmBuyMenuOption(IReadOnlyList<string> options, string duration)
        {
            if (options == null) return -1;
            string dur = (duration ?? "1h").Trim().ToLowerInvariant();
            string[] durKeys = dur == "8h"
                ? new[] { "8gio", "8h", "8hour", "8jam" }
                : (dur == "1m" ? new[] { "1thang", "30ngay", "1month", "30day", "1bulan", "30hari" } : new[] { "1gio", "1h", "1hour", "1jam" });

            for (int i = 0; i < options.Count; i++)
            {
                string f = ModConfig.Fold(options[i]);
                if (string.IsNullOrEmpty(f)) continue;
                if (UpSmI18n.IsDeclineOption(f) || UpSmI18n.ContainsAny(f, "thuong", "mienphi", "ngaunhien", "free", "bonus", "random", "gratis", "acak"))
                    continue;
                if (!UpSmI18n.IsCharmWord(f)) continue;
                for (int k = 0; k < durKeys.Length; k++)
                    if (f.Contains(durKeys[k], StringComparison.Ordinal))
                        return i;
            }

            for (int i = 0; i < options.Count; i++)
            {
                string f = ModConfig.Fold(options[i]);
                if (string.IsNullOrEmpty(f)) continue;
                if (UpSmI18n.IsCharmWord(f) && UpSmI18n.ContainsAny(f, "cuahang", "shop", "store", "buy", "mua", "toko", "beli"))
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
            if (!UpSmI18n.ContainsAny(f, "conlai", "remaining", "remain", "left", "tersisa", "sisa")) return 0L;
            long parsed = UpSmI18n.ParseDurationMs(rawOptionText, truncatedMinutes: false, padTruncSec: 0, padExactSec: 0);
            return parsed > 0L ? parsed : 3_600_000L;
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
                if (UpSmI18n.ContainsAny(tab, "8gio", "8h", "8hour", "8jam", "thang", "month", "bulan")) return false;
                if (sample218Cost >= 3 || sample214Cost >= 12) return false;
            }
            else if (dur == "8h")
            {
                if (UpSmI18n.ContainsAny(tab, "1gio", "1h", "1hour", "1jam", "thang", "month", "bulan")) return false;
                if ((sample218Cost > 0 && (sample218Cost <= 2 || sample218Cost >= 10))
                    || (sample214Cost > 0 && (sample214Cost <= 8 || sample214Cost >= 40))) return false;
            }
            else if (dur == "1m")
            {
                if (UpSmI18n.ContainsAny(tab, "1gio", "8gio", "1hour", "8hour", "1jam", "8jam")) return false;
                if ((sample218Cost > 0 && sample218Cost <= 6) || (sample214Cost > 0 && sample214Cost <= 25)) return false;
            }
            return true;
        }
    }
}
