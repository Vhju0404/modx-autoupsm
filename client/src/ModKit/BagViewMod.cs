using System;
using System.Collections.Generic;

namespace ModKit
{
    /// <summary>
    /// Hành trang / Rương Dọc (danh sách phân trang) ↔ Ngang (Trang bị dòng chi tiết phía trên +
    /// Toàn bộ túi lưới 5 cột liền mạch không phân trang phía dưới) + hiện [ID] vật phẩm không dấu #.
    /// Dùng chung hệ chỉ số (newSelected=0, selected=1..bodyLen là đồ mặc, bodyLen+1..bodyLen+bagLen là túi)
    /// của Panel gốc nên mọi thao tác mặc/tháo/dùng/vứt/cất rương/nâng cấp/giao dịch chạy nguyên bản 100%.
    /// </summary>
    public static class BagViewMod
    {
        public const int GridCols = 5;
        public const int ToggleBtnW = 44;
        public const int ToggleBtnGap = 2;
        public const int HeaderBarH = 21;
        public const int GridCellH = 28;
        public const int BodyToGridGap = 4;
        private const string RmsKey = "modx_bag_grid";

        private static bool loaded;
        private static bool isHorizontalGrid;

        public readonly struct ItemOverlayInfo
        {
            public readonly int FilledStars;
            public readonly int TotalStars;
            public readonly int UpgradeLvl;
            public readonly int TdltMinutes;
            public readonly string HsdTag;
            public readonly string EnchantSummary;
            public readonly bool IsSkh;

            public ItemOverlayInfo(int filledStars, int totalStars, int upgradeLvl, int tdltMinutes, string hsdTag, string enchantSummary, bool isSkh)
            {
                FilledStars = filledStars;
                TotalStars = totalStars;
                UpgradeLvl = upgradeLvl;
                TdltMinutes = tdltMinutes;
                HsdTag = hsdTag;
                EnchantSummary = enchantSummary;
                IsSkh = isSkh;
            }
        }

        public static bool IsHorizontalGrid
        {
            get
            {
                if (!loaded)
                {
                    loaded = true;
                    try { isHorizontalGrid = Rms.loadRMSInt(RmsKey) == 1; }
                    catch { isHorizontalGrid = false; }
                }
                return isHorizontalGrid;
            }
        }

        public static void SetHorizontalGridForTest(bool enabled)
        {
            loaded = true;
            isHorizontalGrid = enabled;
        }

        public static bool ToggleLayout()
        {
            bool next = !IsHorizontalGrid;
            isHorizontalGrid = next;
            loaded = true;
            try { Rms.saveRMSInt(RmsKey, next ? 1 : 0); } catch { }
            ModHost.Notify(next ? "Hành trang: NGANG" : "Hành trang: DỌC");
            return next;
        }

        public static int GetPageTabWidth(int wScroll, int pageCount)
        {
            int avail = System.Math.Max(20, wScroll - ToggleBtnW - ToggleBtnGap);
            return System.Math.Max(16, avail / System.Math.Max(1, pageCount));
        }

        public static int GetGridCellW(int wScroll)
            => System.Math.Max(18, (wScroll - 4) / GridCols);

        public static (int x, int y, int w, int h) GetToggleButtonRect(int xScroll, int yScroll, int wScroll, bool isBox)
        {
            int x = xScroll + wScroll - ToggleBtnW;
            int y = isBox ? (yScroll + 4) : 79;
            int h = isBox ? 18 : HeaderBarH;
            return (x, y, ToggleBtnW, h);
        }

        public static bool HitTestToggleButton(int px, int py, int xScroll, int yScroll, int wScroll, bool isBox)
        {
            var (bx, by, bw, bh) = GetToggleButtonRect(xScroll, yScroll, wScroll, isBox);
            return px >= bx - 2 && px <= bx + bw && py >= by - 2 && py <= by + bh;
        }

        public static int ComputeInventoryHorizontalMaxScroll(int bodyLen, int bagLen, int itemHeight, int hScroll)
        {
            int gridRows = (System.Math.Max(0, bagLen) + GridCols - 1) / GridCols;
            int totalH = System.Math.Max(0, bodyLen) * itemHeight + BodyToGridGap + gridRows * GridCellH + 8;
            return System.Math.Max(0, totalH - System.Math.Max(20, hScroll - HeaderBarH));
        }

        public static int ComputeBoxHorizontalMaxScroll(int boxLen, int hScroll)
        {
            int gridRows = (System.Math.Max(0, boxLen) + GridCols - 1) / GridCols;
            int totalH = gridRows * GridCellH + 8;
            return System.Math.Max(0, totalH - System.Math.Max(20, hScroll - (HeaderBarH + 3)));
        }

        /// <summary>Hit-test Hành trang Ngang: nửa trên là đồ đang mặc (1..bodyLen), nửa dưới là lưới túi 5 cột (bodyLen+1..bodyLen+bagLen).</summary>
        public static int HitTestInventoryHorizontal(int px, int py, int xScroll, int yScroll, int wScroll, int cmy, int bodyLen, int bagLen, int itemHeight)
        {
            int relY = cmy + py - (yScroll + HeaderBarH);
            if (relY < 0) return -1;
            int bodyH = System.Math.Max(0, bodyLen) * itemHeight;
            if (relY < bodyH)
            {
                int bIdx = relY / itemHeight;
                return (bIdx >= 0 && bIdx < bodyLen) ? (bIdx + 1) : -1;
            }
            int gridY = relY - (bodyH + BodyToGridGap);
            if (gridY < 0) return -1;
            int cellW = GetGridCellW(wScroll);
            int row = gridY / GridCellH;
            int col = (px - (xScroll + 2)) / cellW;
            if (col < 0 || col >= GridCols || row < 0) return -1;
            int bagIdx = row * GridCols + col;
            return (bagIdx >= 0 && bagIdx < bagLen) ? (bodyLen + 1 + bagIdx) : -1;
        }

        /// <summary>Hit-test Rương Ngang: toàn bộ ô rương lưới 5 cột liền mạch (1..boxLen).</summary>
        public static int HitTestBoxHorizontal(int px, int py, int xScroll, int yScroll, int wScroll, int cmy, int boxLen)
        {
            int relY = cmy + py - (yScroll + HeaderBarH + 3);
            if (relY < 0) return -1;
            int cellW = GetGridCellW(wScroll);
            int row = relY / GridCellH;
            int col = (px - (xScroll + 2)) / cellW;
            if (col < 0 || col >= GridCols || row < 0) return -1;
            int idx = row * GridCols + col;
            return (idx >= 0 && idx < boxLen) ? (idx + 1) : -1;
        }

        /// <summary>Di chuyển chọn ô bằng phím mũi tên cho Hành trang Ngang (Body dòng trên ↔ Bag lưới 5 cột dưới) hoặc Rương Ngang (bodyLen=0).</summary>
        public static int StepHorizontalSelection(int selected, int bodyLen, int gridLen, int dCol, int dRow)
        {
            int maxSlot = bodyLen + gridLen;
            if (maxSlot <= 0) return -1;
            if (selected <= 0) return dRow > 0 ? 1 : selected;

            if (selected <= bodyLen)
            {
                if (dRow < 0) return selected > 1 ? selected - 1 : 0;
                if (dRow > 0) return selected < maxSlot ? selected + 1 : selected;
                return selected;
            }

            int bagIdx = selected - bodyLen - 1;
            if (dRow < 0)
            {
                if (bagIdx >= GridCols) return selected - GridCols;
                return bodyLen > 0 ? bodyLen : 0;
            }
            if (dRow > 0)
            {
                int next = bagIdx + GridCols;
                return next < gridLen ? (bodyLen + 1 + next) : selected;
            }
            if (dCol < 0 && bagIdx > 0) return selected - 1;
            if (dCol > 0 && bagIdx + 1 < gridLen) return selected + 1;
            return selected;
        }

        public static int GetHorizontalSlotTopY(int selected, int bodyLen, int itemHeight, bool isBox)
        {
            if (selected <= 0) return 0;
            if (isBox || selected > bodyLen)
            {
                int idx = isBox ? (selected - 1) : (selected - bodyLen - 1);
                int row = System.Math.Max(0, idx) / GridCols;
                return (isBox ? 0 : (bodyLen * itemHeight + BodyToGridGap)) + row * GridCellH;
            }
            return (selected - 1) * itemHeight;
        }

        public static int GetMenuPopupY(bool isGrid, bool isBox, int selected, int bodyLen, int yScroll, int hScroll, int cmy, int itemHeight, int screenH)
        {
            if (!isGrid || selected <= 0)
                return (selected + 1) * itemHeight - cmy + yScroll;
            int topOff = isBox ? (HeaderBarH + 3) : HeaderBarH;
            int slotY = GetHorizontalSlotTopY(selected, isBox ? 0 : bodyLen, itemHeight, isBox);
            int slotH = (!isBox && selected <= bodyLen) ? itemHeight : GridCellH;
            int y = yScroll + topOff + slotY + slotH - cmy;
            return System.Math.Clamp(y, yScroll + topOff + 4, System.Math.Max(yScroll + 44, screenH - 42));
        }

        /// <summary>Hiển thị ID vật phẩm dạng [225] Tên đồ — KHÔNG dùng dấu #.</summary>
        public static string FormatItemTitle(int templateId, string itemName, string upgradeSuffix = "")
            => "[" + templateId + "] " + (itemName ?? "") + (upgradeSuffix ?? "");

        public static string FormatDetailIdLine(int templateId)
            => "\n|2|1|ID vật phẩm: " + templateId;

        public static string ClipText(mFont font, string text, int maxW)
        {
            if (string.IsNullOrEmpty(text) || font == null || maxW <= 12) return string.Empty;
            if (font.getWidth(text) <= maxW) return text;
            int target = maxW - font.getWidth("..");
            if (target <= 6) return string.Empty;
            int len = text.Length - 1;
            while (len > 1 && font.getWidth(text.Substring(0, len)) > target) len--;
            return text.Substring(0, len) + "..";
        }

        public static ItemOverlayInfo ExtractOverlayInfo(Item item)
        {
            if (item?.template == null || item.itemOption == null)
                return new ItemOverlayInfo(0, 0, 0, -1, "", "", false);

            int filled = 0, total = 0, up = 0, tdltMin = -1;
            string hsd = "";
            bool isSkh = false;
            int firstOid = (item.itemOption.Length > 0 && item.itemOption[0]?.optionTemplate != null)
                ? item.itemOption[0].optionTemplate.id : -1;
            var tags = new List<string>(4);

            if ((item.template.id == 521 || item.template.id == 1523 || item.template.id == 1524)
                && item.itemOption.Length > 0 && item.itemOption[0] != null)
                tdltMin = item.itemOption[0].param;

            for (int i = 0; i < item.itemOption.Length; i++)
            {
                ItemOption opt = item.itemOption[i];
                if (opt?.optionTemplate == null) continue;
                int oid = opt.optionTemplate.id;
                int val = opt.param;
                if (oid == 102 && val > filled) filled = val;
                else if (oid == 107 && val > total) total = val;
                else if (oid == 72 && val > up) up = val;
                else if ((oid == 93 || oid == 63) && val > 0 && hsd.Length == 0) hsd = val + "D";
                else if ((oid == 252 || oid == 64) && val > 0 && hsd.Length == 0) hsd = val + "H";
                else if ((oid >= 127 && oid <= 144) || (oid >= 210 && oid <= 217))
                {
                    isSkh = true;
                }
                else if (val > 0 && i > 0 && oid != firstOid && tags.Count < 2)
                {
                    string tag = oid switch
                    {
                        77 => val + "% HP",
                        103 => val + "% KI",
                        50 => val + "% SD",
                        101 => val + "% TN",
                        100 => val + "% Vang",
                        95 => val + "% BS",
                        96 => val + "% MS",
                        97 => val + "% PS",
                        94 => val + "% GST",
                        108 => val + "% Ne",
                        5 => val + "% SDCM",
                        _ => null
                    };
                    if (tag != null) tags.Add(tag);
                }
            }
            if (isSkh) tags.Insert(0, "SKH");
            string summary = tags.Count > 0 ? string.Join(" ", tags) : "";
            return new ItemOverlayInfo(filled, total, up, tdltMin, hsd, summary, isSkh);
        }

        public static void PaintHorizontalHeader(mGraphics g, string title, int xScroll, int yScroll, int wScroll, bool isBox)
        {
            int barY = isBox ? (yScroll + 4) : 79;
            int barH = isBox ? 18 : HeaderBarH;
            int tabsAreaW = System.Math.Max(20, wScroll - ToggleBtnW - ToggleBtnGap);
            g.setColor(15723751);
            g.fillRect(xScroll, barY, tabsAreaW, barH);
            g.setColor(13524492);
            g.fillRect(xScroll, barY + barH - 3, tabsAreaW, 3);
            mFont.tahoma_7b_dark.drawString(g, title, xScroll + tabsAreaW / 2, barY + (barH - 12) / 2, mFont.CENTER);
        }

        public static void PaintToggleButton(mGraphics g, int xScroll, int yScroll, int wScroll, bool isBox)
        {
            var (bx, by, bw, bh) = GetToggleButtonRect(xScroll, yScroll, wScroll, isBox);
            bool horiz = IsHorizontalGrid;
            g.setColor(horiz ? 16096779 : 13946038);
            g.fillRect(bx, by, bw - 1, bh);
            g.setColor(9541120);
            g.drawRect(bx, by, bw - 2, bh - 1);
            mFont.tahoma_7b_dark.drawString(g, horiz ? "Ngang" : "Dọc", bx + bw / 2, by + (bh - 11) / 2, mFont.CENTER);
        }

        public static void PaintGridIdTag(mGraphics g, int templateId, int cellX, int cellY)
        {
            string idStr = templateId.ToString();
            mFont.tahoma_7_greySmall.drawString(g, idStr, cellX + 2, cellY + 1, mFont.LEFT);
            mFont.tahoma_7_whiteSmall.drawString(g, idStr, cellX + 1, cellY, mFont.LEFT);
        }
    }
}
