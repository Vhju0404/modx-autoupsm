using System;
using System.Globalization;
using ModKit;

namespace Mod.UpSm
{
    /// <summary>
    /// Bộ chuẩn hóa &amp; nhận diện đa ngôn ngữ (VN / EN Universe 1 / ID Naga) 1-to-1 với `swarm-rs/src/bot/i18n.rs`.
    /// </summary>
    public static class UpSmI18n
    {
        public static bool ContainsAny(string hay, params string[] keys)
        {
            if (string.IsNullOrEmpty(hay) || keys == null) return false;
            for (int i = 0; i < keys.Length; i++)
                if (hay.Contains(keys[i], StringComparison.Ordinal)) return true;
            return false;
        }

        /// <summary>Khớp nguyên từ / cụm từ trên chuỗi đã chuẩn hóa khoảng trắng (chặn `"drum"` khớp nhầm `"drumsticks"`).</summary>
        public static bool ContainsWordPhrase(string spaced, string phrase)
        {
            if (string.IsNullOrEmpty(spaced) || string.IsNullOrEmpty(phrase)) return false;
            if (phrase.Length > spaced.Length) return false;
            int idx = 0;
            while ((idx = spaced.IndexOf(phrase, idx, StringComparison.Ordinal)) >= 0)
            {
                bool leftOk = idx == 0 || spaced[idx - 1] == ' ';
                int end = idx + phrase.Length;
                bool rightOk = end == spaced.Length || spaced[end] == ' ';
                if (leftOk && rightOk) return true;
                idx++;
            }
            return false;
        }

        private static readonly (string Alias, string Canonical)[] QuestMobAliases =
        {
            ("induk dinosaurus", "khủng long mẹ"), ("khung long me", "khủng long mẹ"), ("m dinosaur", "khủng long mẹ"),
            ("induk babi liar", "lợn lòi mẹ"), ("m wild boar", "lợn lòi mẹ"), ("lon loi me", "lợn lòi mẹ"),
            ("induk dirt devil", "quỷ đất mẹ"), ("m ground evil", "quỷ đất mẹ"), ("quy dat me", "quỷ đất mẹ"),
            ("induk pterosaurs", "thằn lằn mẹ"), ("m pterosaurs", "thằn lằn mẹ"), ("than lan me", "thằn lằn mẹ"),
            ("induk naga terbang", "phi long mẹ"), ("m flying dragon", "phi long mẹ"), ("phi long me", "phi long mẹ"),
            ("induk iblis terbang", "quỷ bay mẹ"), ("m flying devil", "quỷ bay mẹ"), ("quy bay me", "quỷ bay mẹ"),
            ("induk babi saiya", "heo xayda mẹ"), ("m saiya boar", "heo xayda mẹ"), ("heo xayda me", "heo xayda mẹ"),
            ("heo rung me", "heo rừng mẹ"), ("induk babi", "heo rừng mẹ"), ("m boar", "heo rừng mẹ"),
            ("wooden dummies", "mộc nhân"), ("wooden dummy", "mộc nhân"), ("boneka kayu", "mộc nhân"), ("moc nhan", "mộc nhân"),
            ("green skin boar", "heo da xanh"), ("heo da xanh", "heo da xanh"), ("babi hijau", "heo da xanh"),
            ("hermit crabs", "ốc mượn hồn"), ("hermit crab", "ốc mượn hồn"), ("oc muon hon", "ốc mượn hồn"),
            ("flying dragon", "phi long"), ("naga terbang", "phi long"),
            ("flying devil", "quỷ bay"), ("iblis terbang", "quỷ bay"),
            ("than lan bay", "thằn lằn bay"), ("iblis gendut", "quỷ mập"),
            ("ground evil", "quỷ đất"), ("dirt devil", "quỷ đất"),
            ("khung long", "khủng long"), ("saiya boar", "heo xayda"), ("babi saiya", "heo xayda"), ("heo xayda", "heo xayda"),
            ("wild boars", "lợn lòi"), ("wild boar", "lợn lòi"), ("babi liar", "lợn lòi"),
            ("fat devil", "quỷ mập"), ("heo rung", "heo rừng"), ("phi long", "phi long"),
            ("lon loi", "lợn lòi"), ("quy dat", "quỷ đất"), ("quy bay", "quỷ bay"), ("quy map", "quỷ mập"), ("oc sen", "ốc sên"),
            ("dinosaurs", "khủng long"), ("dinosaurus", "khủng long"), ("dinosaur", "khủng long"),
            ("pterosaurs", "thằn lằn bay"), ("pterosaur", "thằn lằn bay"),
            ("tambourine", "tambourine"), ("akkuman", "akkuman"), ("ukulele", "ukulele"),
            ("snails", "ốc sên"), ("snail", "ốc sên"), ("siput", "ốc sên"),
            ("bulon", "bulon"), ("boars", "heo rừng"), ("boar", "heo rừng"), ("babi", "heo rừng"), ("drum", "drum"),
        };

        public static string ExtractMobKeyword(string subRaw, int taskId = 0)
        {
            string spaced = ModConfig.FoldWithSpaces(subRaw ?? "");
            if (spaced.Length == 0) return "";
            for (int i = 0; i < QuestMobAliases.Length; i++)
            {
                if (!ContainsWordPhrase(spaced, QuestMobAliases[i].Alias)) continue;
                string canonical = QuestMobAliases[i].Canonical;
                if (taskId > 0)
                {
                    int hm = UpSmQuestCatalog.GetHintMapForMob(canonical, 0);
                    if (hm >= 0 && UpSmDailyDb.MinTaskForMap(hm) > taskId) continue;
                }
                return canonical;
            }
            return "";
        }

        public static long ExtractPowerRequirement(string subRaw)
        {
            string f = ModConfig.Fold(subRaw ?? "");
            if (!ContainsAny(f, "sucmanh", "power", "kekuatan")) return 0;
            string spaced = ModConfig.FoldWithSpaces(subRaw ?? "");
            bool hasBil = ContainsWordPhrase(spaced, "ty") || ContainsWordPhrase(spaced, "ti") || ContainsAny(f, "billion", "miliar", "milyar");
            bool hasMil = ContainsAny(f, "trieu", "million", "juta") || ContainsWordPhrase(spaced, "mil") || ContainsWordPhrase(spaced, "tr");
            bool hasK = ContainsAny(f, "nghin", "ngan", "thousand", "ribu");

            var sb = new System.Text.StringBuilder(24);
            char suffix = '\0';
            bool started = false;
            string raw = subRaw ?? "";
            for (int i = 0; i < raw.Length; i++)
            {
                char ch = raw[i];
                if (ch >= '0' && ch <= '9') { started = true; sb.Append(ch); }
                else if (started && (ch == '.' || ch == ',')) sb.Append(ch);
                else if (started)
                {
                    char lc = char.ToLowerInvariant(ch);
                    if (lc == 'k' || lc == 'm' || lc == 'b') suffix = lc;
                    break;
                }
            }
            while (sb.Length > 0 && (sb[sb.Length - 1] == '.' || sb[sb.Length - 1] == ',')) sb.Length--;
            if (sb.Length == 0) return 0;
            string token = sb.ToString();
            long mult = (suffix == 'b' || hasBil) ? 1_000_000_000L : ((suffix == 'm' || hasMil) ? 1_000_000L : ((suffix == 'k' || hasK) ? 1_000L : 1L));

            int sepCount = 0;
            for (int i = 0; i < token.Length; i++) if (token[i] == '.' || token[i] == ',') sepCount++;
            if (mult > 1 && sepCount == 1)
            {
                string dotNorm = token.Replace(',', '.');
                int dot = dotNorm.IndexOf('.');
                if (dot > 0 && dotNorm.Length - dot - 1 is >= 1 and <= 2
                    && double.TryParse(dotNorm, NumberStyles.Float, CultureInfo.InvariantCulture, out double dv))
                {
                    long outVal = (long)System.Math.Round(dv * mult);
                    return outVal >= 1000L ? outVal : 0L;
                }
            }
            string digits = token.Replace(".", "").Replace(",", "");
            if (!long.TryParse(digits, out long val)) return 0;
            if (mult > 1 && val < 1000L) val *= mult;
            return val >= 1000L ? val : 0L;
        }

        /// <summary>15 bộ SKH thật trên TeaMobi (127..144, 233..234, 237..248, 254..255, 268). KHÔNG tính 210..215!</summary>
        public static bool TryGetSkhSetName(int optId, string foldedOptName, out string setName)
        {
            setName = optId switch
            {
                127 or 139 => "Thiên Xin Hăng",
                128 or 140 => "Kirin",
                129 or 141 => "Songoku",
                130 or 142 => "Picolo",
                131 or 143 => "Ốc Tiêu",
                132 or 144 => "Pikkoro Daimao",
                133 or 136 => "Kakarot",
                134 or 137 => "Cadic",
                135 or 138 => "Nappa",
                233 or 234 => "Gohan",
                >= 237 and <= 240 => "Nail Chiến Binh Namếc",
                >= 241 and <= 244 => "Cadic M",
                >= 245 and <= 248 => "Thần Vũ Trụ Kaio",
                254 or 255 => "Thần Hủy Diệt Champa",
                268 => "Thần Hủy Diệt Beerus",
                _ => null,
            };
            if (setName != null) return true;
            if (!string.IsNullOrEmpty(foldedOptName) && foldedOptName.Contains("set", StringComparison.Ordinal) && foldedOptName.Contains("kichhoat", StringComparison.Ordinal))
            {
                setName = "SKH";
                return true;
            }
            setName = "";
            return false;
        }

        public static int SkillIdFromBookTemplateId(int tid) => tid switch
        {
            >= 66 and <= 72 => 0,
            >= 94 and <= 100 => 1,
            (>= 79 and <= 84) or 86 => 2,
            >= 101 and <= 107 => 3,
            >= 87 and <= 93 => 4,
            >= 108 and <= 114 => 5,
            >= 115 and <= 121 => 6,
            >= 122 and <= 128 => 7,
            >= 129 and <= 135 => 8,
            >= 300 and <= 306 => 9,
            >= 307 and <= 313 => 10,
            >= 328 and <= 334 => 11,
            >= 335 and <= 341 => 12,
            >= 314 and <= 320 => 13,
            >= 321 and <= 327 => 14,
            >= 481 and <= 487 => 17,
            >= 474 and <= 480 => 18,
            >= 434 and <= 440 => 19,
            >= 488 and <= 494 => 20,
            >= 509 and <= 515 => 21,
            >= 495 and <= 501 => 22,
            >= 502 and <= 508 => 23,
            _ => -1,
        };

        public static bool IsAvatarVip(int tid, string foldedName)
            => tid == 227 || ContainsAny(foldedName, "avatarvip", "avatavip", "vipavatar");

        public static bool IsSafeGiftCapsule(int tid, int itemType, string foldedName)
        {
            if (tid is 193 or 194 or 379 or 380 or 521 or 1523 or 1524 or 1634 or 1635 or 1690 or 1825 or 1909) return false;
            if ((itemType >= 0 && itemType <= 6) || itemType == 12) return false;
            if (tid is 962 or 963 or 627) return true;
            if (ContainsAny(foldedName, "kibi", "kybi", "dacbiet", "fantastic", "special", "broken", "rusak", "ticket", "tiket", "fragment", "pecahan", "radar", "maydo"))
                return false;
            return ContainsAny(foldedName, "capthoitrang", "cap7", "cap5", "fashioncapsule", "kapsulmode", "giftcapsule", "kapsulhadiah", "hopqua", "tuiqua", "quatanthu", "ruongqua", "giftbox", "kotakhadiah");
        }

        public static bool IsWaitCooldownNotice(string f)
            => (f.Contains("xincho", StringComparison.Ordinal) && f.Contains("giay", StringComparison.Ordinal))
            || (f.Contains("wait", StringComparison.Ordinal) && ContainsAny(f, "sec", "second"))
            || (f.Contains("tunggu", StringComparison.Ordinal) && f.Contains("detik", StringComparison.Ordinal));

        public static bool IsLockedMapNotice(string f)
            => ContainsAny(f, "khongthevao", "chuahoanthanhnhiemvu", "chuatheden",
                "cannotenter", "cantenter", "finishquest", "completequest", "notunlocked", "mustfinish",
                "tidakbisamasuk", "belumselesai", "belumterbuka", "selesaikanmisi");

        public static bool IsNeedPotentialNotice(string f)
            => (f.Contains("canitnhat", StringComparison.Ordinal) && f.Contains("tiemnang", StringComparison.Ordinal))
            || f.Contains("notenoughpotential", StringComparison.Ordinal)
            || (f.Contains("needatleast", StringComparison.Ordinal) && f.Contains("potential", StringComparison.Ordinal))
            || (f.Contains("potensial", StringComparison.Ordinal) && ContainsAny(f, "kurang", "butuh", "tidakcukup"))
            || (f.Contains("potential", StringComparison.Ordinal) && ContainsAny(f, "notenough", "insufficient"));

        public static bool IsNotEnoughGoldNotice(string f)
            => ContainsAny(f, "khongduvang", "thieuvang", "notenoughgold", "insufficientgold", "notenoughcoin",
                "tidakcukupemas", "tidakcukupuang", "uangtidakcukup", "emastidakcukup", "kurangemas");

        public static bool IsNotEnoughGemNotice(string f)
            => ContainsAny(f, "khongdungoc", "thieungoc", "khongduhongngoc", "khongduluong", "khongthemua",
                "notenoughgem", "notenoughruby", "notenoughdiamond", "cannotbuy",
                "tidakcukupgem", "tidakcukuppermata", "tidakbisamembeli", "kuranggem");

        public static bool IsCannotSellNotice(string f)
            => ContainsAny(f, "khongtheban", "khongbanduoc", "cannotsell", "cantsell", "unabletosell", "tidakbisadijual", "tidakdapatdijual");

        public static bool IsBagFullNotice(string f)
            => ContainsAny(f, "hanhtrangday", "dauday", "khongthethuhoach", "bagisfull", "inventoryfull", "fullbag", "cannotpick", "cannotharvest", "taspenuh", "ranselpenuh", "tidakbisamemanen", "tidakbisapanen")
            || (ContainsAny(f, "toida", "max", "maksimal") && ContainsAny(f, "dau", "bean", "senzu", "kacang"));

        public static bool IsCharmWord(string f) => ContainsAny(f, "bua", "charm", "jimat");

        public static int DetectCharmId(string f)
        {
            if (!IsCharmWord(f)) return 0;
            if (ContainsAny(f, "trituex4", "intellectcharmx4", "intellectx4")) return 672;
            if (ContainsAny(f, "trituex3", "intellectcharmx3", "intellectx3")) return 671;
            if (ContainsAny(f, "tritue", "intellect", "kecerdasan")) return 213;
            if (ContainsAny(f, "manhme", "powercharm", "kekuatan")) return 214;
            if (ContainsAny(f, "datrau", "buffcharm", "kulitkerbau")) return 215;
            if (ContainsAny(f, "oaihung", "heroic", "gagah")) return 216;
            if (ContainsAny(f, "battu", "imortal", "immortal", "abadi")) return 217;
            if (ContainsAny(f, "deodai", "edurable", "endurable", "durable", "stamina")) return 218;
            if (ContainsAny(f, "thuhut", "attract", "menarik")) return 219;
            return 0;
        }

        public static bool IsTalkOption(string f)
            => ContainsAny(f, "noichuyen", "mengobrol", "bicara") || f == "chat" || f == "talk" || f.StartsWith("chat", StringComparison.Ordinal) || f.StartsWith("talk", StringComparison.Ordinal);

        public static bool IsAgreeOption(string f)
            => ContainsAny(f, "dongy", "xacnhan", "agree", "accept", "confirm", "setuju", "terima")
            || f is "ok" or "co" or "yes" or "ya" || f.StartsWith("co ", StringComparison.Ordinal);

        public static bool IsDeclineOption(string f)
            => f is "dong" or "khong" or "huy" or "tuchoi" or "boqua" or "no" or "cancel" or "close" or "reject" or "decline" or "skip" or "tidak" or "batal" or "tutup" or "tolak"
            || ContainsAny(f, "tuchoi", "khongcamon", "donglai", "dongmenu", "dongcua", "nothanks", "cancel", "decline", "reject", "tidakjadi", "batalkan")
            || f.StartsWith("khongdong", StringComparison.Ordinal) || f.StartsWith("khong", StringComparison.Ordinal);

        public static bool IsGemOrFastWord(string f)
        {
            string cur = (f ?? "").Replace("nangluong", "");
            return ContainsAny(cur, "ngoc", "luong", "captoc", "nhanh", "gem", "ruby", "diamond", "fast", "quick", "speedup", "instant", "permata", "cepat", "kilat");
        }

        public static bool IsShopMenuOption(string f)
            => !IsDeclineOption(f) && ContainsAny(f, "cuahang", "shop", "store", "muaban", "mua", "ban", "buy", "sell", "toko", "beli", "jual");

        public static long ParseDurationMs(string text, bool truncatedMinutes, int padTruncSec = 60, int padExactSec = 0)
        {
            string s = ModConfig.FoldWithSpaces(text ?? "");
            if (s.Length == 0) return 0;
            string[] toks = s.Split(' ', StringSplitOptions.RemoveEmptyEntries);
            long totalSec = 0;
            bool sawMinOnly = false, sawSec = false;
            for (int i = 0; i < toks.Length; i++)
            {
                if (TrySplitNumUnit(toks[i], out long v1, out string u1) && TryUnitToSec(v1, u1, out long s1, out bool isS1))
                {
                    totalSec += s1;
                    if (isS1) sawSec = true; else sawMinOnly = true;
                    continue;
                }
                if (i + 1 < toks.Length && long.TryParse(toks[i], out long v2) && v2 >= 0
                    && TryUnitToSec(v2, toks[i + 1], out long s2, out bool isS2))
                {
                    totalSec += s2;
                    if (isS2) sawSec = true; else sawMinOnly = true;
                }
            }
            if (totalSec <= 0) return 0;
            long pad = (truncatedMinutes && sawMinOnly && !sawSec) ? padTruncSec : padExactSec;
            return (totalSec + pad) * 1000L;
        }

        private static bool TrySplitNumUnit(string tok, out long val, out string unit)
        {
            val = 0; unit = "";
            int n = 0;
            while (n < tok.Length && tok[n] >= '0' && tok[n] <= '9') n++;
            if (n == 0 || n == tok.Length) return false;
            if (!long.TryParse(tok.Substring(0, n), out val)) return false;
            unit = tok.Substring(n);
            return true;
        }

        private static bool TryUnitToSec(long val, string u, out long sec, out bool isSec)
        {
            sec = 0; isSec = false;
            if (u.StartsWith("ngay", StringComparison.Ordinal) || u.StartsWith("day", StringComparison.Ordinal) || u.StartsWith("hari", StringComparison.Ordinal) || u == "d" || u == "n")
            { sec = val * 86400L; return true; }
            if (u.StartsWith("gio", StringComparison.Ordinal) || u.StartsWith("hour", StringComparison.Ordinal) || u.StartsWith("hr", StringComparison.Ordinal) || u.StartsWith("jam", StringComparison.Ordinal) || u == "h")
            { sec = val * 3600L; return true; }
            if (u.StartsWith("phut", StringComparison.Ordinal) || u.StartsWith("min", StringComparison.Ordinal) || u.StartsWith("menit", StringComparison.Ordinal) || u == "p" || u == "m")
            { sec = val * 60L; return true; }
            if (u.StartsWith("giay", StringComparison.Ordinal) || u.StartsWith("sec", StringComparison.Ordinal) || u.StartsWith("detik", StringComparison.Ordinal) || u == "s")
            { sec = val; isSec = true; return true; }
            return false;
        }

        public static bool IsClanQuestText(string sf, string mf)
        {
            if (ContainsAny(sf, "truyen", "doremon", "comic", "komik", "thanmeo", "karin", "korin", "pay", "taopaipai")) return false;
            return ContainsAny(sf, "vao1bang", "gianhapbang", "banghoi", "joinaclan", "joinclan", "gabungklan", "gabungclan", "masukklan", "masukclan", "guild")
                || ContainsAny(mf, "banghoi", "joinaclan", "clan", "klan", "guild");
        }

        public static bool IsKarinQuestText(string sf, string mf)
            => ContainsAny(mf, "thanmeo", "karin", "korin")
            || (ContainsAny(sf, "thanmeo", "karin", "korin") && ContainsAny(sf, "tapluyen", "thachdau", "practice", "challenge", "defeat", "train", "latihan", "tantang", "kalahkan"));

        public static bool IsReceivedGiftText(string f)
            => ContainsAny(f, "nhanduoc", "vuanhan", "bandanhan", "youreceived", "received", "yougot", "claimed", "andamenerima", "menerima", "mendapatkan");
    }
}
