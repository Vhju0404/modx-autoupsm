using System;
using ModKit;

namespace Mod.UpSm
{
    /// <summary>
    /// Tra cứu quái / map Bò Mộng + bảng mở khóa map theo taskId (map chưa mở tự hủy ngay không kẹt).
    /// </summary>
    public static class UpSmDailyDb
    {
        public const int T_NONE = 0;
        public const int T_MOB = 1;
        public const int T_GOLD = 2;
        public const int T_KILL = 3;
        public const int T_THIEF = 4;

        public readonly struct MobEntry
        {
            public readonly string NameFold;
            public readonly int MapId;
            public readonly int TemplateId;

            public MobEntry(string nameFold, int mapId, int templateId)
            {
                NameFold = nameFold;
                MapId = mapId;
                TemplateId = templateId;
            }
        }

        public static readonly MobEntry[] Mobs =
        {
            new MobEntry("khunglongme", 2, 4), new MobEntry("lonloime", 9, 5), new MobEntry("quydatme", 16, 6),
            new MobEntry("khunglong", 1, 1), new MobEntry("lonloi", 8, 2), new MobEntry("quydat", 15, 3),
            new MobEntry("thanlanme", 4, 10), new MobEntry("philongme", 12, 11), new MobEntry("quybayme", 18, 12),
            new MobEntry("thanlanbay", 3, 7), new MobEntry("philong", 11, 8), new MobEntry("quybay", 17, 9),
            new MobEntry("ocmuonhon", 29, 13), new MobEntry("ocsen", 33, 14), new MobEntry("heoxaydame", 37, 15),
            new MobEntry("heorungme", 28, 19), new MobEntry("heoxanhme", 32, 20), new MobEntry("alien", 36, 21),
            new MobEntry("heorung", 27, 16), new MobEntry("heodaxanh", 31, 17), new MobEntry("heoxayda", 35, 18),
            new MobEntry("bulon", 30, 22), new MobEntry("ukulele", 34, 23), new MobEntry("quymap", 38, 24),
            new MobEntry("tambourine", 6, 25), new MobEntry("drum", 10, 26), new MobEntry("akkuman", 19, 27),
            new MobEntry("khongtac", 29, 31), new MobEntry("quydauto", 33, 32), new MobEntry("quydianguc", 37, 33),
            new MobEntry("nappa", 68, 39), new MobEntry("soldier", 70, 40), new MobEntry("appule", 71, 41),
            new MobEntry("raspberry", 71, 42), new MobEntry("thanlanxanh", 72, 43), new MobEntry("quydaunhon", 64, 44),
            new MobEntry("quydauvang", 63, 45), new MobEntry("quydatim", 66, 46), new MobEntry("quygia", 67, 47),
            new MobEntry("casau", 73, 48), new MobEntry("doidaxanh", 67, 49), new MobEntry("quychim", 81, 50),
            new MobEntry("linhdautroc", 74, 51), new MobEntry("linhtaidai", 76, 52), new MobEntry("linhvutru", 77, 53),
            new MobEntry("khilongden", 82, 54), new MobEntry("khigiapsat", 83, 55), new MobEntry("khilongdo", 79, 56),
            new MobEntry("khilongvang", 80, 57),
            new MobEntry("xenconcap1", 92, 58), new MobEntry("xenconcap2", 93, 59), new MobEntry("xenconcap3", 94, 60),
            new MobEntry("xenconcap4", 96, 61), new MobEntry("xenconcap5", 97, 62), new MobEntry("xenconcap6", 98, 63),
            new MobEntry("xenconcap7", 99, 64), new MobEntry("xenconcap8", 100, 65),
            new MobEntry("taitim", 106, 66), new MobEntry("abo", 107, 67), new MobEntry("kado", 109, 68),
            new MobEntry("daxanh", 110, 69), new MobEntry("mocnhan", 14, 0)
        };

        /// <summary>Số nhiệm vụ chính tối thiểu để bước vào được map mục tiêu (chuẩn TeaMobi NRO — khóa map chưa mở ở cả Bò Mộng, Bùa và bãi Up).</summary>
        public static int MinTaskForMap(int mapId)
        {
            if (mapId == 0 || mapId == 7 || mapId == 14 || (mapId >= 21 && mapId <= 23) || (mapId >= 39 && mapId <= 41)) return 0;
            if (mapId == 1 || mapId == 8 || mapId == 15) return 2;
            if (mapId >= 42 && mapId <= 44) return 3; // Vách núi Aru/Moori/Kakarot (Bà Hạt Mít) — chỉ mở từ NV #3 Tìm sao băng!
            if (mapId == 2 || mapId == 9 || mapId == 16 || (mapId >= 24 && mapId <= 26)) return 4;
            if (mapId == 3 || mapId == 11 || mapId == 17) return 7;
            if (mapId == 4 || mapId == 12 || mapId == 18) return 8;
            if (mapId == 46 || mapId == 47) return 9; // Rừng & Tháp Karin
            if (mapId == 45 || mapId == 48) return 10;
            if (mapId == 5 || mapId == 13 || mapId == 20) return 11;
            if (mapId == 27 || mapId == 28 || mapId == 31 || mapId == 32 || mapId == 35 || mapId == 36) return 13; // Heo rừng / Da xanh / Xayda
            if (mapId == 29 || mapId == 33 || mapId == 37) return 14; // Nam Kamê / Nam Guru / Thung lũng Đen (mở sau khi xong NV #13 Heo rừng!)
            if (mapId == 30 || mapId == 34 || mapId == 38 || mapId == 84) return 15; // Đảo Bulông / Đông Nam Guru / Bờ vực Đen / Siêu thị
            if (mapId == 6 || mapId == 10 || mapId == 19) return 17; // Đông Karin / Thung lũng Namek / Thành phố Vegeta
            if (mapId >= 63 && mapId <= 83) return 20;   // Nappa
            if (mapId >= 92 && mapId <= 103) return 24;  // Tương lai
            if (mapId >= 105 && mapId <= 110) return 28; // Cold
            if (mapId >= 155) return 32;
            return 0;
        }

        public static bool IsMapAccessibleForTask(int mapId, int currentTaskId)
            => mapId >= 0 && currentTaskId >= MinTaskForMap(mapId);

        /// <summary>
        /// Khi người chơi chọn bãi up chung cao (vd 38 Bờ vực Đen cần NV#15) nhưng acc mới ở NV#14 (Đạt 1M SM):
        /// tự hạ bậc về bãi chung cùng nhánh đã mở gần nhất (38->37, 34->33, 30->29) để cả nhóm vẫn up chung cho tới khi xong NV mở map đích.
        /// Dưới NV#14 trả -1 để acc tập trung cày/làm NV ngay trên hành tinh gốc không bay chéo hành tinh.
        /// </summary>
        public static int StepDownUnlockedGroupMap(int targetMapId, int currentTaskId, Func<int, bool> isMapLocked = null)
        {
            if (targetMapId < 0 || currentTaskId < 14) return -1;
            int[] chain;
            if (targetMapId == 38 || targetMapId == 19 || (targetMapId >= 63 && targetMapId <= 83) || (targetMapId >= 105 && targetMapId <= 110))
                chain = new[] { 19, 38, 37 };
            else if (targetMapId == 34 || targetMapId == 10)
                chain = new[] { 34, 33 };
            else if (targetMapId == 30 || targetMapId == 6 || (targetMapId >= 92 && targetMapId <= 103))
                chain = new[] { 30, 29 };
            else
                return -1;
            for (int i = 0; i < chain.Length; i++)
            {
                int m = chain[i];
                if (IsMapAccessibleForTask(m, currentTaskId) && (isMapLocked == null || !isMapLocked(m)))
                    return m;
            }
            return -1;
        }

        /// <summary>Chỉ nhận diện text thực sự thuộc hộp thoại/tiến độ NV Bò Mộng (tránh dính lời chào "Ngươi...").</summary>
        public static bool IsDailyQuestMessage(string folded)
        {
            if (string.IsNullOrEmpty(folded)) return false;
            if (folded.Contains("nhiemvucuabanla", StringComparison.Ordinal)
                && !folded.Contains("nhiemvucapdo", StringComparison.Ordinal)
                && !folded.Contains("thoigiannhannhiemvu", StringComparison.Ordinal)
                && !folded.Contains("diadiem", StringComparison.Ordinal)
                && !folded.Contains("bomong", StringComparison.Ordinal))
                return false;
            return folded.Contains("thoigiannhannhiemvu", StringComparison.Ordinal)
                || folded.Contains("nhiemvucapdo", StringComparison.Ordinal)
                || folded.Contains("nhiemvuhangngay", StringComparison.Ordinal)
                || folded.Contains("diadiem", StringComparison.Ordinal)
                || folded.Contains("antrom", StringComparison.Ordinal)
                || folded.Contains("hanguoi", StringComparison.Ordinal)
                || folded.Contains("nguoichoi", StringComparison.Ordinal)
                || folded.Contains("nhatvang", StringComparison.Ordinal)
                || (folded.Contains("danhbai", StringComparison.Ordinal) && folded.Contains("nguoi", StringComparison.Ordinal));
        }

        public static int ClassifyQuestText(string raw)
        {
            string folded = ModConfig.Fold(raw);
            if (string.IsNullOrEmpty(folded)) return T_NONE;
            int cut = folded.IndexOf("phanthuong", StringComparison.Ordinal);
            string s = cut > 0 ? folded.Substring(0, cut) : folded;
            if (s.Contains("antrom", StringComparison.Ordinal) || s.Contains("tentrom", StringComparison.Ordinal))
                return T_THIEF;
            if (s.Contains("diadiem", StringComparison.Ordinal))
                return T_MOB;
            if ((s.Contains("nhat", StringComparison.Ordinal) && s.Contains("vang", StringComparison.Ordinal))
                || s.Contains("nhatvang", StringComparison.Ordinal))
                return T_GOLD;
            // CHẶN TRIỆT ĐỂ: KHÔNG match "nguoi" trần vì lời chào NPC "Ngươi..." sau bỏ dấu cũng ra "nguoi"!
            if (s.Contains("hanguoi", StringComparison.Ordinal)
                || s.Contains("gietnguoi", StringComparison.Ordinal)
                || s.Contains("tieudietnguoi", StringComparison.Ordinal)
                || s.Contains("nguoichoi", StringComparison.Ordinal)
                || (s.Contains("danhbai", StringComparison.Ordinal) && s.Contains("nguoi", StringComparison.Ordinal)))
                return T_KILL;
            if (s.Contains("vang", StringComparison.Ordinal) && (s.Contains("nhiemvu", StringComparison.Ordinal) || s.Contains("nhat", StringComparison.Ordinal)))
                return T_GOLD;
            if (s.Contains("nhiemvuhangngay", StringComparison.Ordinal)
                && (s.Contains("ha", StringComparison.Ordinal) || s.Contains("tieudiet", StringComparison.Ordinal)))
                return T_MOB;
            return T_NONE;
        }

        public static bool TryResolveMobQuest(string raw, out int mapId, out int templateId, out string mobName)
        {
            mapId = -1;
            templateId = -1;
            mobName = "";
            string folded = ModConfig.Fold(raw);
            int cut = folded.IndexOf("phanthuong", StringComparison.Ordinal);
            string s = cut > 0 ? folded.Substring(0, cut) : folded;

            int bestLen = 0;
            for (int i = 0; i < Mobs.Length; i++)
            {
                if (s.Contains(Mobs[i].NameFold, StringComparison.Ordinal) && Mobs[i].NameFold.Length > bestLen)
                {
                    bestLen = Mobs[i].NameFold.Length;
                    mapId = Mobs[i].MapId;
                    templateId = Mobs[i].TemplateId;
                    mobName = Mobs[i].NameFold;
                }
            }
            return mapId >= 0;
        }

        public static int PickLevelMenuOption(string[] foldedOpts, int level)
        {
            if (foldedOpts == null || foldedOpts.Length == 0) return -1;
            // Chỉ chọn độ khó khi menu thực sự là bảng chọn Dễ / Khó / Siêu khó (tránh "de" match nhầm từ tiếng Việt ở menu tầng 1!)
            bool hasDifficultyMenu = false;
            for (int i = 0; i < foldedOpts.Length; i++)
            {
                string f = foldedOpts[i] ?? "";
                if (f == "kho" || f.StartsWith("kho", StringComparison.Ordinal) || f.Contains("sieukho", StringComparison.Ordinal))
                {
                    hasDifficultyMenu = true;
                    break;
                }
            }
            if (!hasDifficultyMenu) return -1;
            string want = level == 2 ? "sieukho" : (level == 1 ? "kho" : "de");
            for (int i = 0; i < foldedOpts.Length; i++)
            {
                string f = foldedOpts[i] ?? "";
                if (want == "de")
                {
                    if (f == "de" || f.StartsWith("de", StringComparison.Ordinal)) return i;
                    continue;
                }
                if (want == "kho" && f.Contains("sieukho", StringComparison.Ordinal)) continue;
                if (f.Contains(want, StringComparison.Ordinal)) return i;
            }
            return -1;
        }

        public static int PickAlternateDailyZonePure(int curZone, int[] zones, int[] numPlayer, int[] maxPlayer, Func<int, bool> isBlocked)
        {
            if (zones != null && numPlayer != null)
            {
                int len = System.Math.Min(zones.Length, numPlayer.Length), bestZ = -1, bestP = int.MaxValue;
                for (int i = 0; i < len; i++)
                {
                    int z = zones[i], cap = (maxPlayer != null && i < maxPlayer.Length && maxPlayer[i] > 0) ? maxPlayer[i] : 15;
                    if (z == curZone || numPlayer[i] >= cap || (isBlocked != null && isBlocked(z))) continue;
                    if (numPlayer[i] < bestP) { bestP = numPlayer[i]; bestZ = z; }
                }
                if (bestZ >= 0) return bestZ;
            }
            for (int step = 1; step <= 15; step++)
            {
                int cand = (System.Math.Max(0, curZone) + step) % 15;
                if (isBlocked == null || !isBlocked(cand)) return cand;
            }
            return (System.Math.Max(0, curZone) + 1) % 15;
        }

        /// <summary>Điểm hẹn an toàn cho Bò Mộng Đánh người (cách cổng trái x<=60 & cổng phải >=mapW-60, tránh bị hút lọt cổng K7<->K9).</summary>
        public static int ComputeDailyPvpStandX(int mapW)
        {
            int w = mapW > 300 ? mapW : 1200;
            return System.Math.Clamp(220, 150, System.Math.Max(150, w - 150));
        }

        /// <summary>Chặn hunter bước vào hitbox cổng biên (x<=60 hoặc x>=mapW-60) khi lao tới đấm bạn đấu vừa vào map.</summary>
        public static int ClampDailyPvpAttackX(int victimX, int mapW)
        {
            int w = mapW > 300 ? mapW : 1200;
            return System.Math.Clamp(victimX, 130, System.Math.Max(130, w - 130));
        }

        /// <summary>Đọc tiến độ a/b (hỗ trợ cả "0 / 20" có khoảng trắng &amp; "8.300 / 8.300" dấu chấm nghìn), chặn ngày tháng YYYY/MM/DD.</summary>
        public static bool TryExtractFraction(string text, out int done, out int total)
        {
            done = 0; total = 0;
            if (string.IsNullOrEmpty(text)) return false;
            for (int i = 0; i < text.Length; i++)
            {
                if (text[i] != '/') continue;
                int le = i - 1;
                while (le >= 0 && text[le] == ' ' && (i - 1 - le) < 2) le--;
                int l = le;
                while (l >= 0 && (char.IsDigit(text[l]) || text[l] == '.' || text[l] == ',')) l--;
                int rs = i + 1;
                while (rs < text.Length && text[rs] == ' ' && (rs - (i + 1)) < 2) rs++;
                int r = rs;
                while (r < text.Length && (char.IsDigit(text[r]) || text[r] == '.' || text[r] == ',')) r++;
                if ((l >= 0 && (text[l] == '/' || text[l] == ':')) || (r < text.Length && (text[r] == '/' || text[r] == ':')))
                    continue;
                int leftLen = le - l, rightLen = r - rs;
                if (leftLen <= 0 || leftLen > 10 || rightLen <= 0 || rightLen > 10) continue;
                string ls = text.Substring(l + 1, leftLen), rsStr = text.Substring(rs, rightLen);
                if (!char.IsDigit(ls[0]) || !char.IsDigit(ls[ls.Length - 1]) || !char.IsDigit(rsStr[0]) || !char.IsDigit(rsStr[rsStr.Length - 1])) continue;
                string lc = ls.Replace(".", "").Replace(",", ""), rc = rsStr.Replace(".", "").Replace(",", "");
                if (lc.Length > 8 || rc.Length > 8) continue;
                if (int.TryParse(lc, out int a) && int.TryParse(rc, out int b) && a >= 0 && b > 0 && a <= b && b <= 10_000_000)
                {
                    done = a; total = b; return true;
                }
            }
            return false;
        }
    }
}
