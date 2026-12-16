using System;
using System.Text.RegularExpressions;
using Mod.Core;
using ModKit;

namespace Mod.UpSm
{
    /// <summary>
    /// Bảng tra cứu thuần tĩnh cho Nhiệm Vụ Chính (tên quái, map gợi ý, điều kiện boss nhiệm vụ, phân tích chỉ số SM, chọn menu).
    /// </summary>
    public static class UpSmQuestCatalog
    {
        private static readonly Regex NumRegex = new Regex(@"(\d[\d\.,]*)", RegexOptions.Compiled);

        public static int GetCurrentTaskId(Char me) => me == null ? 0 : (me.taskMaint != null ? me.taskMaint.taskId : me.ctaskId);
        public static int GetCurrentTaskIndex(Char me) => me?.taskMaint != null ? me.taskMaint.index : 0;

        public static string GetCurrentSubNameLower(Char me)
        {
            Task t = me?.taskMaint;
            if (t?.subNames == null || t.index < 0 || t.index >= t.subNames.Length) return "";
            return (t.subNames[t.index] ?? "").ToLowerInvariant().Trim();
        }

        public static string GetCurrentMainNameLower(Char me)
            => me?.taskMaint?.names != null ? string.Join(" ", me.taskMaint.names).ToLowerInvariant().Trim() : "";

        public static string GetCurrentTaskTitle(Char me)
        {
            if (me == null) return "";
            Task t = me.taskMaint;
            if (t == null)
            {
                if (TileMap.isTrainingMap()) return "Tân thủ: Chạy vào nhà";
                if (me.ctaskId == 9 && (me.nClass == null || me.nClass.classId == 0)) return "NV #9: Bái sư học nghề";
                return me.ctaskId > 0 ? $"NV #{me.ctaskId}" : "Tân thủ: Nhận nhiệm vụ đầu";
            }
            string sub = (t.subNames != null && t.index >= 0 && t.index < t.subNames.Length) ? (t.subNames[t.index] ?? "").Trim() : "";
            if (sub.Length > 0 && t.counts != null && t.index < t.counts.Length && t.counts[t.index] > 1)
                sub += $" ({t.count}/{t.counts[t.index]})";
            return sub.Length > 0 ? $"NV#{t.taskId}.{t.index}: {sub}" : $"NV#{t.taskId}";
        }

        /// <summary>ID chuẩn NPC Ông ở nhà: 0=Ông Gôhan (TĐ), 1=Ông Paragus (XD), 2=Ông Moori (NM).</summary>
        public static sbyte GetHomeElderNpcId(int cgender) => cgender == 1 ? (sbyte)2 : (cgender == 2 ? (sbyte)1 : (sbyte)0);

        public static bool IsCurrentQuestTargetBoss(Char ch, Char me)
        {
            if (ch == null || ch.charID >= 0) return false;
            string raw = (ch.cName ?? "").Trim();
            if (raw.Length == 0) return false;
            string fn = ModConfig.Fold(raw);
            if (raw.StartsWith("$") || raw.StartsWith("#") || UpSmI18n.ContainsAny(fn,
                "detu", "disciple", "murid", "trongtai", "referee", "wasit",
                "antrom", "trom", "thief", "pencuri", "odo", "virut", "virus", "broly"))
                return false;

            string sub = ModConfig.Fold(GetCurrentSubNameLower(me));
            int tid = GetCurrentTaskId(me);
            if (TileMap.mapID == 46)
                return UpSmI18n.ContainsAny(fn, "karin", "korin", "thanmeo", "yajir")
                    && (tid >= 10 || UpSmI18n.ContainsAny(sub, "thachdau", "tapluyen", "danhbai", "tieudiet", "ha",
                        "challenge", "practice", "defeat", "kill", "train", "tantang", "latihan", "kalahkan", "habisi"));
            if (TileMap.mapID == 47)
                return UpSmI18n.ContainsAny(fn, "pay", "taopaipai", "mercenarytao")
                    && tid >= 10
                    && !UpSmI18n.ContainsAny(sub, "bochay", "dungdo", "thapkarin", "noichuyen",
                        "runaway", "flee", "escape", "encounter", "karintower", "talk", "chat", "lari", "kabur", "menarakarin", "mengobrol");

            if (sub.Length == 0) return false;
            bool kill = UpSmI18n.ContainsAny(sub, "tieudiet", "danhbai", "thachdau", "khieuchien", "ha",
                "kill", "defeat", "knockout", "beat", "challenge", "fight", "habisi", "kalahkan", "bunuh", "tantang", "lawan");
            if (!kill) return false;
            if (fn.Length >= 3 && sub.Contains(fn)) return true;
            return (sub.Contains("kuku") && fn.Contains("kuku"))
                || ((sub.Contains("mapdaudinh") || sub.Contains("daudinh")) && (fn.Contains("mapdaudinh") || fn.Contains("daudinh")))
                || (sub.Contains("rambo") && fn.Contains("rambo"))
                || (UpSmI18n.ContainsAny(sub, "fide", "frieza") && UpSmI18n.ContainsAny(fn, "fide", "frieza"))
                || (UpSmI18n.ContainsAny(sub, "tieudoisatthu", "ginyu", "so4", "so3", "so2", "so1")
                    && UpSmI18n.ContainsAny(fn, "so4", "so3", "so2", "so1", "tieudoitruong", "ginyu"));
        }

        public static bool IsPayPayEncounterStep(Task t, string subFold)
        {
            if (t == null) return false;
            bool hasPay = UpSmI18n.ContainsAny(subFold, "pay", "77", "tau", "mercenarytao");
            return (UpSmI18n.ContainsAny(subFold, "dungdo", "encounter", "meet", "bertemu") && (hasPay || t.taskId == 9))
                || (t.taskId == 9 && t.index == 1 && (hasPay || UpSmI18n.ContainsAny(subFold, "bora", "bomong")));
        }

        public static int ResolveEffectiveMapId(Char me, Task t, int taskMapId, sbyte taskNpcId,
            string subLow, string subFold, long nowMs, long stepEnteredAtMs, UpSmSurvival surv)
        {
            string kw = ExtractMobKeyword(subLow, t?.taskId ?? 0);
            if (kw == "heo rừng" && taskMapId == 28 && !surv.IsMapLocked(27, t.taskId))
                return 27;

            if (taskMapId >= 0)
            {
                if (t.taskId >= 11 && taskMapId >= 21 && taskMapId <= 23
                    && !UpSmI18n.ContainsAny(subFold, "ong", "gohan", "moori", "paragus")
                    && UpSmI18n.ContainsAny(subFold, "baocao", "report", "lapor", "quylao", "masterroshi", "roshi", "guru", "vegeta"))
                    return me.cgender == 1 ? 13 : (me.cgender == 2 ? 20 : 5);

                if (taskMapId == 47 && taskNpcId < 0
                    && UpSmI18n.ContainsAny(subFold, "thapkarin", "timthap", "karintower", "korintower", "menarakarin", "climb"))
                    return (TileMap.mapID == 46 || (TileMap.mapID == 47 && stepEnteredAtMs > 0 && nowMs - stepEnteredAtMs >= 2200L)) ? 46 : 47;

                return taskMapId;
            }

            if (kw.Length > 0) { int hm = GetHintMapForMob(kw, me.cgender); if (hm >= 0) return hm; }
            if (UpSmI18n.ContainsAny(subFold, "truyen", "doremon", "comic", "komik")) return me.cgender == 1 ? 13 : (me.cgender == 2 ? 20 : 5);
            if (UpSmI18n.ContainsAny(subFold, "thanmeo", "thapkarin", "karintower", "karinsama", "korin", "menarakarin")) return 46;
            if (UpSmI18n.ContainsAny(subFold, "rungkarin", "karinforest", "hutankarin", "bomong", "bora", "pay", "taopaipai")) return 47;
            if (UpSmI18n.ContainsAny(subFold, "thandien", "kamipalace", "lookout")) return 45;
            if (UpSmI18n.ContainsAny(subFold, "venha", "gohome", "pulang", "gohan", "paragus", "moori")) return me.cgender + 21;
            if (UpSmI18n.ContainsAny(subFold, "quylao", "daokame", "kameisland", "pulaukame", "masterroshi", "roshi")) return 5;
            if (UpSmI18n.ContainsAny(subFold, "daoguru", "guruisland", "pulauguru", "guruelder")) return 13;
            if (UpSmI18n.ContainsAny(subFold, "vuavegeta", "vegetaking", "rajavegeta")) return 20;
            if (subFold.Contains("kuku") || subFold.Contains("thunglungnappa")) return 68;
            if (subFold.Contains("mapdaudinh") || subFold.Contains("vucnappa")) return 69;
            if (subFold.Contains("rambo") || subFold.Contains("nuinappa")) return 70;
            if (subFold.Contains("nappa")) return 68;
            return -1;
        }

        public static bool ShouldUseCombat(Task t, int dstMap, string subFold)
        {
            int subCount = (t?.counts != null && t.index >= 0 && t.index < t.counts.Length) ? t.counts[t.index] : 0;
            return ShouldUseCombatPure(t?.taskId ?? 0, t?.index ?? 0, subCount, dstMap, subFold);
        }

        public static bool ShouldUseCombatPure(int taskId, int index, int subCount, int dstMap, string subFold)
        {
            if (dstMap == 46 || dstMap == 47) return false;
            if (subCount > 1) return true;
            if (!string.IsNullOrEmpty(subFold) && UpSmI18n.ContainsAny(subFold,
                "ngocrong", "7sao", "dragonball", "7star", "bolanaga", "7bintang",
                "tieudiet", "danhbai", "danhbon", "laytruyen", "danhquai", "giet",
                "kill", "defeat", "knockout", "beat", "gather", "collect", "hunt", "comic",
                "habisi", "kalahkan", "bunuh", "kumpulkan", "komik"))
                return true;
            return taskId == 8 && index == 1;
        }

        public static string ExtractMobKeyword(string subLow, int taskId = 0)
            => UpSmI18n.ExtractMobKeyword(subLow, taskId);

        public static int[] GetMobTemplateIds(string kw) => kw switch
        {
            "mộc nhân" => new[] { 0 }, "khủng long" => new[] { 1 }, "lợn lòi" => new[] { 2 }, "quỷ đất" => new[] { 3 },
            "khủng long mẹ" => new[] { 4 }, "lợn lòi mẹ" => new[] { 5 }, "quỷ đất mẹ" => new[] { 6 },
            "thằn lằn bay" => new[] { 7 }, "phi long" => new[] { 8 }, "quỷ bay" => new[] { 9 },
            "thằn lằn mẹ" => new[] { 10 }, "phi long mẹ" => new[] { 11 }, "quỷ bay mẹ" => new[] { 12 },
            "ốc mượn hồn" => new[] { 13 }, "ốc sên" => new[] { 14 }, "heo xayda mẹ" => new[] { 15 },
            "heo rừng" => new[] { 16 }, "heo da xanh" => new[] { 17 }, "heo xayda" => new[] { 18 }, "heo rừng mẹ" => new[] { 19 },
            "bulon" => new[] { 22 }, "ukulele" => new[] { 23 }, "quỷ mập" => new[] { 24 },
            "tambourine" => new[] { 25 }, "drum" => new[] { 26 }, "akkuman" => new[] { 27 },
            _ => null
        };

        public static int GetHintMapForMob(string kw, int g) => kw switch
        {
            "mộc nhân" => g == 1 ? 7 : (g == 2 ? 14 : 0),
            "khủng long" => 1, "lợn lòi" => 8, "quỷ đất" => 15,
            "khủng long mẹ" => 2, "lợn lòi mẹ" => 9, "quỷ đất mẹ" => 16,
            "thằn lằn bay" => 3, "phi long" => 11, "quỷ bay" => 17,
            "heo rừng" => 27, "heo rừng mẹ" => 28, "heo da xanh" => 31, "heo xayda" => 35,
            "ốc mượn hồn" => 29, "ốc sên" => 33, "heo xayda mẹ" => 37,
            "bulon" => 30, "ukulele" => 34, "quỷ mập" => 38,
            "tambourine" => 6, "drum" => 10, "akkuman" => 19,
            "thằn lằn mẹ" => 4, "phi long mẹ" => 12, "quỷ bay mẹ" => 18,
            _ => -1
        };

        public static long ExtractPowerRequirement(string subLow)
            => UpSmI18n.ExtractPowerRequirement(subLow);

        public static bool IsPromoMenu(MyVector items)
        {
            if (items == null) return false;
            string[] promo = { "goicuoc", "dangkygoi", "xemthongtingoi", "khuyenmai", "quangcao", "viettel", "mobifone", "vinaphone", "promotion", "promo" };
            for (int i = 0; i < items.size(); i++)
            {
                string f = ModConfig.Fold(GameOps.GetCommandText(items.elementAt(i) as Command));
                if (f.Length > 0 && ContainsAny(f, promo)) return true;
            }
            return false;
        }

        public static bool IsGiftcodeClientInputTitle(string title, string firstFieldName)
        {
            string f = ModConfig.Fold((title ?? "") + " " + (firstFieldName ?? ""));
            if (f.Length == 0) return false;
            return UpSmI18n.ContainsAny(f, "matanthu", "tanthunro", "giftcode", "maqua", "nhapma", "entercode", "code", "gift", "kode", "hadiah");
        }

        private static bool IsAvoidQuestMenuOption(string f)
        {
            if (f.Length == 0 || UpSmI18n.IsDeclineOption(f)) return true;
            string[] avoid = {
                "cuahang", "shop", "store", "toko", "nap", "topup", "recharge", "matkhau", "password", "xoa", "delete",
                "hangngay", "daily", "harian", "thanhtich", "achievement", "prestasi", "bxh", "rank", "peringkat",
                "sukien", "event", "acara", "vip", "ngoc", "gem", "ruby", "permata",
                "nangcap", "upgrade", "tingkatkan", "kethatnhanh", "fast", "quick", "cepat", "giaitan", "disband",
                "nhiemvukol", "kol", "nhiemvubang", "clanquest", "conghien", "donate", "tanghoptra", "doidiem", "exchange",
                "kiemtralai", "goicuoc", "dangkygoi", "xemthongtin", "khuyenmai", "quangcao", "viettel", "mobifone", "vinaphone"
            };
            return ContainsAny(f, avoid);
        }

        public static int ChooseQuestMenuIndex(MyVector items)
        {
            string[] prio = {
                "thachdau", "challenge", "tantang", "tapluyen", "practice", "latihan", "train",
                "truyentranh", "duatruyen", "giaotruyen", "comic", "komik",
                "nhannhiemvu", "nhiemvu", "quest", "mission", "misi", "task",
                "baocao", "report", "lapor", "hoanthanh", "complete", "finish", "selesai",
                "thuhoach", "harvest", "panen", "baisu", "gianhap", "join", "gabung",
                "dongy", "agree", "accept", "yes", "ok", "ya", "setuju", "terima",
                "noichuyen", "chat", "talk", "mengobrol", "bicara", "tieptuc", "continue", "lanjut", "hoc", "learn", "belajar"
            };
            string[] promo = { "goicuoc", "dangkygoi", "xemthongtingoi", "khuyenmai", "quangcao", "viettel", "mobifone", "vinaphone", "promotion", "promo" };
            for (int p = 0; p < prio.Length; p++)
            {
                for (int i = 0; i < items.size(); i++)
                {
                    Command c = items.elementAt(i) as Command;
                    string f = ModConfig.Fold(GameOps.GetCommandText(c));
                    if (IsAvoidQuestMenuOption(f)) continue;
                    if (f.Contains(prio[p], StringComparison.Ordinal)) return i;
                }
            }
            bool hasPromo = false;
            int declineIdx = -1;
            for (int i = 0; i < items.size(); i++)
            {
                string f = ModConfig.Fold(GameOps.GetCommandText(items.elementAt(i) as Command));
                if (f.Length == 0) continue;
                if (ContainsAny(f, promo)) hasPromo = true;
                if (declineIdx < 0 && UpSmI18n.IsDeclineOption(f)) declineIdx = i;
            }
            if (hasPromo && declineIdx >= 0) return declineIdx;
            for (int i = 0; i < items.size(); i++)
            {
                Command c = items.elementAt(i) as Command;
                string f = ModConfig.Fold(GameOps.GetCommandText(c));
                if (!IsAvoidQuestMenuOption(f)) return i;
            }
            return declineIdx >= 0 ? declineIdx : 0;
        }

        public static int FindTutorialBoxItemIndex(Char me)
        {
            if (me?.arrItemBox == null) return -1;
            int firstAny = -1;
            for (int i = 0; i < me.arrItemBox.Length; i++)
            {
                Item it = me.arrItemBox[i];
                if (it?.template == null) continue;
                if (it.template.type == 4) return i;
                if (firstAny < 0) firstAny = i;
            }
            return firstAny;
        }

        public static bool IsGiftcodeInputOpen(Dialog curDlg, InputDlg inputDlg, mScreen curScr)
            => (curDlg != null && curDlg == inputDlg) || curScr is Assets.src.g.ClientInput;

        public static int FindRadarIndexInBag(Char me)
        {
            if (me?.arrItemBag == null || (me.arrItemBody != null && me.arrItemBody.Length > 4 && me.arrItemBody[4] != null)) return -1;
            for (int i = 0; i < me.arrItemBag.Length; i++)
                if (me.arrItemBag[i]?.template != null && me.arrItemBag[i].template.type == 4) return i;
            return -1;
        }

        private static bool ContainsAny(string text, string[] keys)
        {
            for (int i = 0; i < keys.Length; i++) if (text.Contains(keys[i], StringComparison.Ordinal)) return true;
            return false;
        }
    }
}
