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
            if (raw.StartsWith("$") || raw.StartsWith("#") || fn.Contains("detu") || fn.Contains("trongtai")
                || fn.Contains("antrom") || fn.Contains("trom") || fn.Contains("odo") || fn.Contains("virut")
                || fn.Contains("virus") || fn.Contains("broly"))
                return false;

            string sub = ModConfig.Fold(GetCurrentSubNameLower(me));
            int tid = GetCurrentTaskId(me);
            if (TileMap.mapID == 46)
                return (fn.Contains("karin") || fn.Contains("thanmeo") || fn.Contains("yajir"))
                    && (tid >= 10 || sub.Contains("thachdau") || sub.Contains("tapluyen") || sub.Contains("danhbai") || sub.Contains("tieudiet") || sub.Contains("ha"));
            if (TileMap.mapID == 47)
                return fn.Contains("pay")
                    && tid >= 10
                    && !sub.Contains("bochay") && !sub.Contains("dungdo") && !sub.Contains("thapkarin") && !sub.Contains("noichuyen");

            if (sub.Length == 0) return false;
            bool kill = sub.Contains("tieudiet") || sub.Contains("danhbai") || sub.Contains("thachdau") || sub.Contains("khieuchien") || sub.Contains("ha");
            if (!kill) return false;
            if (fn.Length >= 3 && sub.Contains(fn)) return true;
            return (sub.Contains("kuku") && fn.Contains("kuku"))
                || ((sub.Contains("mapdaudinh") || sub.Contains("daudinh")) && (fn.Contains("mapdaudinh") || fn.Contains("daudinh")))
                || (sub.Contains("rambo") && fn.Contains("rambo"))
                || (sub.Contains("fide") && fn.Contains("fide"))
                || ((sub.Contains("tieudoisatthu") || sub.Contains("so4") || sub.Contains("so3") || sub.Contains("so2") || sub.Contains("so1"))
                    && (fn.Contains("so4") || fn.Contains("so3") || fn.Contains("so2") || fn.Contains("so1") || fn.Contains("tieudoitruong")));
        }

        public static bool IsPayPayEncounterStep(Task t, string subFold)
            => t != null && ((subFold.Contains("dungdo") && (subFold.Contains("pay") || subFold.Contains("77") || t.taskId == 9))
                || (t.taskId == 9 && t.index == 1 && (subFold.Contains("pay") || subFold.Contains("tau"))));

        public static int ResolveEffectiveMapId(Char me, Task t, int taskMapId, sbyte taskNpcId,
            string subLow, string subFold, long nowMs, long stepEnteredAtMs, UpSmSurvival surv)
        {
            if (subFold.Contains("heorung") && !subFold.Contains("heorungme") && taskMapId == 28 && !surv.IsMapLocked(27, t.taskId))
                return 27;

            if (taskMapId >= 0)
            {
                if (t.taskId >= 11 && taskMapId >= 21 && taskMapId <= 23 && !subFold.Contains("ong")
                    && (subFold.Contains("baocao") || subFold.Contains("quylao") || subFold.Contains("guru") || subFold.Contains("vegeta")))
                    return me.cgender == 1 ? 13 : (me.cgender == 2 ? 20 : 5);

                if (taskMapId == 47 && taskNpcId < 0 && (subFold.Contains("thapkarin") || subFold.Contains("timthap")))
                    return (TileMap.mapID == 46 || (TileMap.mapID == 47 && stepEnteredAtMs > 0 && nowMs - stepEnteredAtMs >= 2200L)) ? 46 : 47;

                return taskMapId;
            }

            string kw = ExtractMobKeyword(subLow);
            if (kw.Length > 0) { int hm = GetHintMapForMob(kw, me.cgender); if (hm >= 0) return hm; }
            if (subFold.Contains("truyen") || subFold.Contains("doremon")) return me.cgender == 1 ? 13 : (me.cgender == 2 ? 20 : 5);
            if (subFold.Contains("thanmeo") || subFold.Contains("thapkarin")) return 46;
            if (subFold.Contains("rungkarin") || subFold.Contains("bomong") || subFold.Contains("pay")) return 47;
            if (subFold.Contains("thandien")) return 45;
            if (subFold.Contains("venha") || subFold.Contains("gohan") || subFold.Contains("paragus")) return me.cgender + 21;
            if (subFold.Contains("quylao") || subFold.Contains("daokame")) return 5;
            if (subFold.Contains("daoguru")) return 13;
            if (subFold.Contains("vuavegeta")) return 20;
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
            if (!string.IsNullOrEmpty(subFold) && (subFold.Contains("ngocrong") || subFold.Contains("7sao")
                || subFold.Contains("tieudiet") || subFold.Contains("danhbai") || subFold.Contains("danhbon")
                || subFold.Contains("laytruyen") || subFold.Contains("danhquai") || subFold.Contains("giet")))
                return true;
            return taskId == 8 && index == 1;
        }

        public static string ExtractMobKeyword(string subLow)
        {
            string[] mobs = { "mộc nhân", "khủng long mẹ", "khủng long", "lợn lòi mẹ", "lợn lòi", "quỷ đất mẹ", "quỷ đất",
                "thằn lằn mẹ", "thằn lằn bay", "phi long mẹ", "phi long", "quỷ bay mẹ", "quỷ bay",
                "ốc mượn hồn", "ốc sên", "heo xayda mẹ", "heo rừng mẹ", "heo rừng", "heo da xanh", "heo xayda",
                "bulon", "ukulele", "quỷ mập", "tambourine", "drum", "akkuman" };
            for (int i = 0; i < mobs.Length; i++) if (subLow.Contains(mobs[i], StringComparison.Ordinal)) return mobs[i];
            return "";
        }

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
        {
            string f = ModConfig.Fold(subLow);
            if (!f.Contains("sucmanh")) return 0;
            Match m = NumRegex.Match(subLow);
            if (!m.Success) return 0;
            string digits = m.Groups[1].Value.Replace(".", "").Replace(",", "");
            if (!long.TryParse(digits, out long val) || val < 1000L) return 0;
            if (f.Contains("trieu")) val *= 1000000L;
            else if (f.Contains("nghin") || f.Contains("ngan")) val *= 1000L;
            return val;
        }

        public static bool IsPromoMenu(MyVector items)
        {
            if (items == null) return false;
            string[] promo = { "goicuoc", "dangkygoi", "xemthongtingoi", "khuyenmai", "quangcao", "viettel", "mobifone", "vinaphone" };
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
            return f.Contains("matanthu", StringComparison.Ordinal)
                || f.Contains("tanthunro", StringComparison.Ordinal)
                || f.Contains("giftcode", StringComparison.Ordinal)
                || f.Contains("maqua", StringComparison.Ordinal)
                || f.Contains("nhapma", StringComparison.Ordinal);
        }

        private static bool IsAvoidQuestMenuOption(string f)
        {
            if (f.Length == 0) return true;
            if (f == "dong" || f == "khong" || f == "donglai" || f == "dongmenu" || f == "dongcua"
                || f.StartsWith("khongdong", StringComparison.Ordinal) || f.Contains("khongcamon", StringComparison.Ordinal))
                return true;
            string[] avoid = { "tuchoi", "huy", "cuahang", "shop", "nap", "matkhau", "xoa", "hangngay", "thanhtich", "bxh", "sukien", "vip", "ngoc", "nangcap", "kethatnhanh", "giaitan", "nhiemvukol", "kol", "nhiemvubang", "conghien", "tanghoptra", "doidiem", "kiemtralai", "goicuoc", "dangkygoi", "xemthongtin", "khuyenmai", "quangcao", "viettel", "mobifone", "vinaphone" };
            return ContainsAny(f, avoid);
        }

        public static int ChooseQuestMenuIndex(MyVector items)
        {
            string[] prio = { "thachdau", "tapluyen", "truyentranh", "duatruyen", "giaotruyen", "nhannhiemvu", "nhiemvu", "baocao", "hoanthanh", "thuhoach", "baisu", "gianhap", "dongy", "ok", "noichuyen", "tieptuc", "hoc" };
            string[] promo = { "goicuoc", "dangkygoi", "xemthongtingoi", "khuyenmai", "quangcao", "viettel", "mobifone", "vinaphone" };
            string[] decline = { "tuchoi", "khong", "boqua", "huy" };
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
                if (declineIdx < 0 && (f == "dong" || ContainsAny(f, decline))) declineIdx = i;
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
