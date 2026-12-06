using System;
using System.Collections.Generic;
using ModKit;

namespace Mod.UpSm
{
    /// <summary>
    /// Cộng tiềm năng chuẩn x100/x10/x1 + tự mặc trang bị / cải trang / thú cưỡi / sách kỹ năng
    /// + quét đồ SKH &amp; đồ Sao (rương + hành trang) viết sạch 100% cho v250.
    /// </summary>
    public static class UpSmPotentialAndGear
    {
        private static long lastPotentialAtMs;
        private static long potentialBackoffUntilMs;
        private static long lastEquipCheckAtMs;
        private static long lastSkillBookAtMs;
        private static long lastCapsuleUseAtMs;
        private static long lastMountActAtMs;
        private static readonly Dictionary<int, long> SkillBookCdUntil = new Dictionary<int, long>();

        public static long LastCapsuleUseAtMs => lastCapsuleUseAtMs;
        public static long LastSkillBookAtMs => lastSkillBookAtMs;

        public static void BackoffPotential(long nowMs, long durationMs = 4000L)
        {
            long until = nowMs + System.Math.Max(500L, durationMs);
            if (until > potentialBackoffUntilMs) potentialBackoffUntilMs = until;
        }

        public static void Reset()
        {
            lastPotentialAtMs = 0;
            potentialBackoffUntilMs = 0;
            lastEquipCheckAtMs = 0;
            lastSkillBookAtMs = 0;
            lastCapsuleUseAtMs = 0;
            lastMountActAtMs = 0;
            SkillBookCdUntil.Clear();
        }

        /// <summary>Chọn chỉ số cần cộng tiếp theo (0=HP, 1=KI, 2=SĐ, -1=đủ mốc) — pure logic cho DST.</summary>
        public static int ChooseNextPotentialStat(int hpGoc, int mpGoc, int damGoc, string mode, int targetHp, int targetKi, int targetSd)
        {
            string m = string.IsNullOrEmpty(mode) ? "default_400_sd" : mode;
            long goalHp = targetHp > 0 ? targetHp : 400L;
            long goalKi = targetKi > 0 ? targetKi : 400L;

            if (m == "custom")
            {
                if (targetHp > 0 && hpGoc < targetHp) return 0;
                if (targetKi > 0 && mpGoc < targetKi) return 1;
                if (targetSd > 0 && damGoc < targetSd) return 2;
                return -1;
            }
            if (m == "sd_first" || m == "max_sd")
            {
                if (targetSd <= 0 || damGoc < targetSd) return 2;
                if (hpGoc < goalHp) return 0;
                if (mpGoc < goalKi) return 1;
                return -1;
            }
            if (m == "ki_first")
            {
                if (mpGoc < goalKi) return 1;
                if (hpGoc < goalHp) return 0;
                if (targetSd <= 0 || damGoc < targetSd) return 2;
                return -1;
            }
            if (hpGoc < goalHp) return 0;
            if (mpGoc < goalKi) return 1;
            if (targetSd <= 0 || damGoc < targetSd) return 2;
            return -1;
        }

        /// <summary>Tính bậc cộng x100 / x10 / x1 đúng công thức gốc Panel.cs (không vượt mốc cap) — pure logic cho DST.</summary>
        public static int ComputePotentialBatch(long tiemNang, int hpGoc, int mpGoc, int damGoc, int expForOneAdd,
            int statType, string mode, int targetHp, int targetKi, int targetSd)
        {
            if (tiemNang <= 0) return 0;
            bool isCustom = mode == "custom";
            long cap = statType == 0 ? (targetHp > 0 ? targetHp : (isCustom ? 0L : 400L))
                : (statType == 1 ? (targetKi > 0 ? targetKi : (isCustom ? 0L : 400L))
                : (targetSd > 0 ? targetSd : 0L));

            if (statType == 0 || statType == 1)
            {
                int cur = statType == 0 ? hpGoc : mpGoc;
                long baseCost = cur + 1000L;
                long cost100 = 100L * (2L * baseCost + 1980L) / 2L;
                long cost10 = 10L * (2L * baseCost + 180L) / 2L;
                if (tiemNang >= cost100 && (cap <= 0 || cur + 2000 <= cap)) return 100;
                if (tiemNang >= cost10 && (cap <= 0 || cur + 200 <= cap)) return 10;
                return tiemNang >= baseCost ? 1 : 0;
            }
            if (statType == 2)
            {
                long mult = System.Math.Max(100L, (long)expForOneAdd);
                long cost1 = (long)damGoc * mult;
                long cost10 = (10L * (2L * damGoc + 9L) / 2L) * mult;
                long cost100 = (100L * (2L * damGoc + 99L) / 2L) * mult;
                if (tiemNang >= cost100 && (cap <= 0 || damGoc + 100 <= cap)) return 100;
                if (tiemNang >= cost10 && (cap <= 0 || damGoc + 10 <= cap)) return 10;
                return tiemNang >= cost1 ? 1 : 0;
            }
            return 0;
        }

        public static void TickSmartPotential(Char me, UpSmProfile prof, long nowMs, bool reserveForPunchLv2)
        {
            if (me == null || prof == null || !prof.AutoUpPotential || reserveForPunchLv2) return;
            if (me.cTiemNang <= 0 || nowMs < potentialBackoffUntilMs || nowMs - lastPotentialAtMs < 750L) return;

            if (Hint.isOnTask(3, 0) && !Hint.isViewPotential)
                Hint.isViewPotential = true;

            string mode = string.IsNullOrEmpty(prof.PotentialMode) ? "default_400_sd" : prof.PotentialMode;
            int stat = ChooseNextPotentialStat(me.cHPGoc, me.cMPGoc, me.cDamGoc, mode, prof.TargetHP, prof.TargetKI, prof.TargetSD);
            if (stat < 0) return;

            int batch = ComputePotentialBatch(me.cTiemNang, me.cHPGoc, me.cMPGoc, me.cDamGoc, me.expForOneAdd,
                stat, mode, prof.TargetHP, prof.TargetKI, prof.TargetSD);
            if (batch <= 0 && Hint.isOnTask(3, 0) && me.cPower < 2500L)
            {
                for (int alt = 0; alt <= 1; alt++)
                {
                    if (alt == stat) continue;
                    int b = ComputePotentialBatch(me.cTiemNang, me.cHPGoc, me.cMPGoc, me.cDamGoc, me.expForOneAdd,
                        alt, mode, prof.TargetHP, prof.TargetKI, prof.TargetSD);
                    if (b > 0) { stat = alt; batch = b; break; }
                }
            }
            if (batch <= 0 || !ActionGate.TryPass(ActionChannel.Item, nowMs)) return;

            lastPotentialAtMs = nowMs;
            Service.gI().upPotential(stat, batch);
        }

        public static int GetStarCount(Item it)
        {
            if (it?.itemOption == null) return 0;
            for (int i = 0; i < it.itemOption.Length; i++)
            {
                ItemOption o = it.itemOption[i];
                if (o?.optionTemplate != null && o.optionTemplate.id == 107)
                    return o.param;
            }
            return 0;
        }

        public static bool IsSkhItem(Item it, out string setName)
        {
            setName = "";
            if (it?.itemOption == null) return false;
            for (int i = 0; i < it.itemOption.Length; i++)
            {
                ItemOption o = it.itemOption[i];
                if (o?.optionTemplate == null) continue;
                int id = o.optionTemplate.id;
                string name = o.optionTemplate.name ?? "";
                string folded = ModConfig.Fold(name);
                if ((id >= 127 && id <= 144) || (id >= 210 && id <= 215)
                    || (folded.Contains("set", StringComparison.Ordinal) && folded.Contains("kichhoat", StringComparison.Ordinal)))
                {
                    setName = NormalizeSetName(id, folded);
                    return true;
                }
            }
            return false;
        }

        private static string NormalizeSetName(int optId, string folded)
        {
            if (optId == 127 || optId == 139 || folded.Contains("thienxinhang")) return "Thiên Xin Hăng";
            if (optId == 128 || optId == 140 || folded.Contains("kirin")) return "Kirin";
            if (optId == 129 || optId == 141 || folded.Contains("songoku")) return "Songoku";
            if (optId == 130 || optId == 142 || folded.Contains("picolo")) return "Picolo";
            if (optId == 131 || optId == 143 || folded.Contains("octieu")) return "Ốc Tiêu";
            if (optId == 132 || optId == 144 || folded.Contains("pikkoro") || folded.Contains("daimao")) return "Pikkoro Daimao";
            if (optId == 133 || optId == 136 || folded.Contains("kakarot")) return "Kakarot";
            if (optId == 134 || optId == 137 || folded.Contains("cadic")) return "Cadic";
            if (optId == 135 || optId == 138 || folded.Contains("nappa")) return "Nappa";
            return "SKH";
        }

        public static bool ShouldKeepForBox(Item it, UpSmProfile prof)
        {
            if (it?.template == null || prof == null) return false;
            int tp = it.template.type;
            if (tp < 0 || tp > 4) return false;

            if (IsSkhItem(it, out string setName))
            {
                if (prof.KeepAllSKH || prof.KeepSKHSets == null || prof.KeepSKHSets.Count == 0) return true;
                string fn = ModConfig.Fold(setName);
                for (int i = 0; i < prof.KeepSKHSets.Count; i++)
                    if (ModConfig.Fold(prof.KeepSKHSets[i]) == fn) return true;
                return false;
            }
            int stars = GetStarCount(it);
            return prof.MinKeepStars > 0 && stars >= prof.MinKeepStars;
        }

        public static List<UpSmLootDto> ScanLoot(Char me)
        {
            var list = new List<UpSmLootDto>(16);
            if (me == null) return list;
            ScanArray(me.arrItemBag, "bag", list);
            ScanArray(me.arrItemBox, "box", list);
            return list;
        }

        private static void ScanArray(Item[] arr, string location, List<UpSmLootDto> dest)
        {
            if (arr == null) return;
            for (int i = 0; i < arr.Length; i++)
            {
                Item it = arr[i];
                if (it?.template == null) continue;
                int tp = it.template.type;
                if (tp < 0 || tp > 4) continue;
                bool isSkh = IsSkhItem(it, out string setName);
                int stars = GetStarCount(it);
                if (!isSkh && stars <= 0) continue;

                string slot = tp switch { 0 => "Áo", 1 => "Quần", 2 => "Găng", 3 => "Giày", _ => "Rada" };
                string[] opts = null;
                if (it.itemOption != null && it.itemOption.Length > 0)
                {
                    var ol = new List<string>(it.itemOption.Length);
                    for (int k = 0; k < it.itemOption.Length; k++)
                    {
                        ItemOption o = it.itemOption[k];
                        if (o?.optionTemplate?.name != null)
                            ol.Add(o.optionTemplate.name.Replace("#", o.param.ToString()));
                    }
                    opts = ol.ToArray();
                }
                dest.Add(new UpSmLootDto(it.template.id, it.template.name ?? "", tp, slot, isSkh, setName, stars, location, opts));
            }
        }

        public static int GetGearScore(Item it)
        {
            if (it?.itemOption == null) return 0;
            int score = (int)System.Math.Min(50000L, it.template != null ? it.template.strRequire / 1000L : 0L);
            for (int i = 0; i < it.itemOption.Length; i++)
            {
                ItemOption o = it.itemOption[i];
                if (o?.optionTemplate == null) continue;
                int id = o.optionTemplate.id;
                if (id == 0 || id == 49 || id == 50) score += o.param * 5;
                else if (id == 6 || id == 22 || id == 77) score += o.param;
                else if (id == 7 || id == 23 || id == 103) score += o.param / 2;
                else if (id == 47) score += o.param * 3;
                else if (id == 101) score += o.param * 15;
            }
            if (IsSkhItem(it, out _)) score += 10000;
            return score;
        }

        public static Item FindGiftCapsuleInBag(Char me)
        {
            Item[] bag = me?.arrItemBag;
            if (bag == null) return null;
            for (int i = 0; i < bag.Length; i++)
            {
                Item it = bag[i];
                if (it?.template == null) continue;
                int tid = it.template.id;
                if (tid == 193 || tid == 194 || tid == 521 || tid == 1523 || tid == 1524 || tid == 1825 || tid == 1635) continue;
                if (it.isTypeBody() || it.template.type == 6 || it.template.type == 12) continue;
                if (tid == 963) return it;
                string fn = ModConfig.Fold(it.template.name ?? "");
                if (fn.Contains("kibi") || fn.Contains("kybi") || fn.Contains("dacbiet")) continue;
                if (fn.Contains("capthoitrang") || fn.Contains("cap7") || fn.Contains("capsule")
                    || fn.Contains("hopqua") || fn.Contains("tuiqua") || fn.Contains("quatanthu") || fn.Contains("ruongqua"))
                    return it;
            }
            return null;
        }

        public static bool IsSkillBookConfirmText(string text)
        {
            string f = ModConfig.Fold(text ?? "");
            return f.Contains("cochacmuondung", StringComparison.Ordinal)
                && (f.Contains("sach", StringComparison.Ordinal) || f.Contains("bikip", StringComparison.Ordinal));
        }

        private static bool TryConfirmSkillBookDialog()
        {
            if (GameCanvas.currentDialog != GameCanvas.msgdlg || GameCanvas.msgdlg?.info == null) return false;
            string joined = string.Join(" ", GameCanvas.msgdlg.info);
            if (!IsSkillBookConfirmText(joined)) return false;
            Command yes = GameCanvas.msgdlg.left ?? GameCanvas.msgdlg.center;
            yes?.performAction();
            return true;
        }

        public static bool IsAvatarVip(Item it)
        {
            string fn = ModConfig.Fold(it?.template?.name ?? "");
            return fn.Contains("avatarvip") || fn.Contains("avatavip");
        }

        public static void TickAutoEquip(Char me, UpSmProfile prof, long nowMs, bool holdArmorOffAtKarin,
            long mapEnteredAtMs, Action<string> logEvent, bool forceStarter = false)
        {
            if (me == null) return;
            if (!forceStarter && (prof == null || !prof.AutoEquipGear)) return;
            int homeMap = me.cgender + 21;
            if (TileMap.mapID != homeMap && nowMs - mapEnteredAtMs < 2500L) return;
            if (forceStarter && GameCanvas.panel != null && GameCanvas.panel.isShow) GameCanvas.panel.hideNow();
            if (GameCanvas.panel != null && GameCanvas.panel.isShow && GameCanvas.panel.type == 3) GameCanvas.panel.hide();
            if (nowMs - lastEquipCheckAtMs < 1400L || (GameCanvas.panel != null && GameCanvas.panel.isShow)) return;
            lastEquipCheckAtMs = nowMs;

            Item[] bag = me.arrItemBag;
            Item[] body = me.arrItemBody;
            if (bag == null || body == null) return;

            // 1. Mở Cap thời trang [963] / Capsule quà tân thủ trước
            Item cap = Mod.Core.GameOps.FreeBagSlots() >= 1 ? FindGiftCapsuleInBag(me) : null;
            if (cap != null && nowMs - lastCapsuleUseAtMs >= 2000L && ActionGate.TryPass(ActionChannel.Item, nowMs))
            {
                lastCapsuleUseAtMs = nowMs;
                logEvent?.Invoke($"Tự mở [{cap.template.id}] {cap.template.name} lấy Cải trang");
                Service.gI().useItem(0, 1, (sbyte)cap.indexUI, -1);
                return;
            }

            // 2. Mặc Cải trang (slot 5) ưu tiên Cải trang thường đủ SM hơn Avatar VIP
            Item eq5 = body.Length > 5 ? body[5] : null;
            Item avatarVip = null;
            Item bestDisguise = null;
            int bestDisguiseScore = int.MinValue;
            for (int i = 0; i < bag.Length; i++)
            {
                Item it = bag[i];
                if (it?.template == null || it.template.type != 5) continue;
                if (it.template.gender != 3 && it.template.gender != me.cgender) continue;
                if (it.template.strRequire > me.cPower) continue;
                if (IsAvatarVip(it)) { avatarVip ??= it; continue; }
                int sc = GetGearScore(it);
                if (bestDisguise == null || sc > bestDisguiseScore) { bestDisguise = it; bestDisguiseScore = sc; }
            }
            if (bestDisguise != null && (eq5 == null || IsAvatarVip(eq5) || GetGearScore(bestDisguise) > GetGearScore(eq5) + 2))
            {
                if (ActionGate.TryPass(ActionChannel.Item, nowMs))
                    Service.gI().getItem(4, (sbyte)bestDisguise.indexUI);
                return;
            }
            if (eq5 == null && avatarVip != null && ActionGate.TryPass(ActionChannel.Item, nowMs))
            {
                Service.gI().getItem(4, (sbyte)avatarVip.indexUI);
                return;
            }

            // 3. Dùng thú cưỡi [396] / type 23, 24 (túi hoặc lấy từ rương nhà)
            if (TryEquipMount(me, nowMs, TileMap.mapID == homeMap)) return;

            // 4. Học sách kỹ năng (type 7) khi đủ SM (tự bấm Có khi server hỏi xác nhận dùng sách)
            if (TryConfirmSkillBookDialog()) return;
            if (nowMs - lastSkillBookAtMs >= 2500L)
            {
                for (int i = 0; i < bag.Length; i++)
                {
                    Item book = bag[i];
                    if (book?.template == null || book.template.type != 7) continue;
                    if (book.template.gender != 3 && book.template.gender != me.cgender) continue;
                    if (book.template.strRequire > me.cPower) continue;
                    if (SkillBookCdUntil.TryGetValue(book.template.id, out long cd) && nowMs < cd) continue;
                    if (!ActionGate.TryPass(ActionChannel.Item, nowMs)) return;

                    lastSkillBookAtMs = nowMs;
                    SkillBookCdUntil[book.template.id] = nowMs + 25000L;
                    logEvent?.Invoke($"Tự học sách kỹ năng: {book.template.name}");
                    Service.gI().useItem(0, 1, (sbyte)book.indexUI, -1);
                    return;
                }
            }

            // 5. Mặc trang bị Áo/Quần/Găng/Giày/Rada (slot 0..4) mạnh hơn
            for (int i = 0; i < bag.Length; i++)
            {
                Item it = bag[i];
                if (it?.template == null) continue;
                int slot = it.template.type;
                if (slot < 0 || slot > 4) continue;
                if (slot == 0 && holdArmorOffAtKarin && (TileMap.mapID == 46 || TileMap.mapID == 47)) continue;
                if (slot != 4 && it.template.gender != 3 && it.template.gender != me.cgender) continue;
                if (it.template.strRequire > me.cPower) continue;

                Item cur = slot < body.Length ? body[slot] : null;
                if ((cur == null || GetGearScore(it) > GetGearScore(cur) + 2) && ActionGate.TryPass(ActionChannel.Item, nowMs))
                {
                    Service.gI().getItem(4, (sbyte)it.indexUI);
                    return;
                }
            }
        }

        private static bool TryEquipMount(Char me, long nowMs, bool allowTakeFromBox)
        {
            if (me.arrItemBody != null)
            {
                for (int i = 0; i < me.arrItemBody.Length; i++)
                {
                    Item b = me.arrItemBody[i];
                    if (b?.template != null && (b.template.id == 396 || b.template.type == 23 || b.template.type == 24))
                        return false;
                }
            }
            if (nowMs - lastMountActAtMs < 1200L) return false;

            Item bagMount = FindUsableMount(me, me.arrItemBag);
            if (bagMount != null && ActionGate.TryPass(ActionChannel.Item, nowMs))
            {
                lastMountActAtMs = nowMs;
                if (bagMount.isTypeBody()) Service.gI().getItem(4, (sbyte)bagMount.indexUI);
                else Service.gI().useItem(0, 1, (sbyte)bagMount.indexUI, -1);
                return true;
            }
            if (allowTakeFromBox && Mod.Core.GameOps.FreeBagSlots() >= 1)
            {
                Item boxMount = FindUsableMount(me, me.arrItemBox);
                if (boxMount != null && ActionGate.TryPass(ActionChannel.Item, nowMs))
                {
                    lastMountActAtMs = nowMs;
                    Service.gI().getItem(0, (sbyte)boxMount.indexUI);
                    return true;
                }
            }
            return false;
        }

        private static Item FindUsableMount(Char me, Item[] arr)
        {
            if (arr == null) return null;
            for (int i = 0; i < arr.Length; i++)
            {
                Item it = arr[i];
                if (it?.template == null) continue;
                if (it.template.id != 396 && it.template.type != 23 && it.template.type != 24) continue;
                if (it.template.gender != 3 && it.template.gender != me.cgender) continue;
                if (it.template.strRequire > me.cPower) continue;
                return it;
            }
            return null;
        }
    }
}
