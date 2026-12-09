using System;
using Mod.Core;
using ModKit;

namespace Mod.UpSm
{
    public sealed partial class UpSmCombatAndZone
    {
        public bool HandleStoreAndSell(Char me, UpSmProfile prof, long nowMs, Action<string, string> setStatus, UpSmBridge bridge)
        {
            if (me == null || prof == null) return false;

            // 1. Cất đồ SKH / >= MinKeepStars về rương nhà
            int keepIdx = UpSmCombatHelper.FindStorableLootBagIndex(me, prof);
            if ((pendingForceStore || (prof.AutoStoreHouse && keepIdx >= 0 && GameOps.FreeBagSlots() <= 2)) && keepIdx >= 0)
            {
                int homeMap = me.cgender + 21;
                if (TileMap.mapID != homeMap)
                {
                    if (!MapRouter.Instance.IsBusy || MapRouter.Instance.TargetMapId != homeMap)
                        MapRouter.Instance.GoTo(homeMap);
                    setStatus?.Invoke("STORE", "Về nhà cất đồ SKH/Sao vào rương");
                    return true;
                }
                if (UpSmCombatHelper.IsBoxFull(me))
                {
                    pendingForceStore = false;
                    if (nowMs - boxFullSentAtMs >= 30000L)
                    {
                        boxFullSentAtMs = nowMs;
                        bridge?.SendEvent("box_full", "Rương nhà đã đầy, không thể cất thêm đồ");
                    }
                    return false;
                }
                if (nowMs - lastStoreActionMs >= 650L && ActionGate.TryPass(ActionChannel.Item, nowMs))
                {
                    lastStoreActionMs = nowMs;
                    Service.gI().getItem(1, (sbyte)me.arrItemBag[keepIdx].indexUI); // BAG_BOX = 1
                }
                setStatus?.Invoke("STORE", "Đang cất đồ SKH/Sao vào rương nhà");
                return true;
            }
            pendingForceStore = false;

            // 2. Bán rác khi đầy hành trang (đúng luồng callee Panel.cs: mở NPC -> chọn Cửa hàng -> saleItem(0) hỏi giá -> confirm 3003/saleItem(1))
            if ((pendingForceSell || (prof.AutoSellTrash && GameOps.IsBagFull() && nowMs >= sellBackoffUntilMs)) && UpSmQuest.GetCurrentTaskId(me) >= 8)
            {
                int trashIdx = UpSmCombatHelper.FindTrashBagIndex(me, prof);
                if (trashIdx < 0) { FinishSellSession(); return false; }

                int shopMap = me.cgender == 1 ? 7 : (me.cgender == 2 ? 14 : 0);
                int shopNpc = me.cgender == 1 ? 8 : (me.cgender == 2 ? 9 : 7); // Bunma(7)/Dende(8)/Appule(9)
                if (TileMap.mapID != shopMap)
                {
                    sellStartedAtMs = 0;
                    sellQuotedIndex = -1;
                    if (sellTravelStartedAtMs == 0) sellTravelStartedAtMs = nowMs;
                    if (nowMs - sellTravelStartedAtMs > 55_000L)
                    {
                        if (MapRouter.Instance.IsBusy && MapRouter.Instance.TargetMapId == shopMap) MapRouter.Instance.Cancel();
                        sellBackoffUntilMs = nowMs + 120_000L;
                        FinishSellSession();
                        return false;
                    }
                    if (!MapRouter.Instance.IsBusy || MapRouter.Instance.TargetMapId != shopMap)
                        MapRouter.Instance.GoTo(shopMap);
                    setStatus?.Invoke("SELL", "Về làng bán đồ rác giải phóng hành trang");
                    return true;
                }
                sellTravelStartedAtMs = 0;

                if (sellStartedAtMs == 0) sellStartedAtMs = nowMs;
                Item trash = me.arrItemBag[trashIdx];
                bool shopOpen = GameCanvas.panel != null && GameCanvas.panel.isShow && GameCanvas.panel.type == Panel.TYPE_SHOP && GameCanvas.panel.typeShop == 0;
                bool menuOpen = GameCanvas.menu != null && GameCanvas.menu.showMenu;
                bool yesNoOpen = GameCanvas.currentDialog == GameCanvas.msgdlg
                    && GameCanvas.msgdlg?.left != null && GameCanvas.msgdlg.left.idAction == 3003;

                SellTrashAction act = EvaluateSellStep(shopOpen, menuOpen, yesNoOpen, trash.indexUI, sellQuotedIndex, nowMs, sellStartedAtMs, sellQuotedAtMs);
                if (act == SellTrashAction.TimeoutAbort) { FinishSellSession(); return false; }
                if (act == SellTrashAction.ConfirmSaleDialog)
                {
                    if (nowMs - lastSellActionMs >= 300L && ActionGate.TryPass(ActionChannel.Item, nowMs))
                    { lastSellActionMs = nowMs; sellQuotedIndex = -1; sellQuotedAtMs = 0; GameCanvas.msgdlg.left.performAction(); }
                }
                else if (act == SellTrashAction.SelectShopMenu)
                {
                    if (nowMs - lastShopNpcOpenMs >= 500L)
                    { lastShopNpcOpenMs = nowMs; if (!GameOps.SelectMenuContains("cuahang", "shop", "muaban", "ban")) GameOps.SelectMenuIndex(0); }
                }
                else if (act == SellTrashAction.OpenShopNpc)
                {
                    Npc npc = GameOps.FindNpc(shopNpc);
                    if (npc != null && nowMs - lastShopNpcOpenMs >= 1000L && GameOps.ApproachAndOpenNpc(npc)) lastShopNpcOpenMs = nowMs;
                }
                else if (act == SellTrashAction.FallbackConfirm)
                {
                    if (nowMs - lastSellActionMs >= 500L && ActionGate.TryPass(ActionChannel.Item, nowMs))
                    { lastSellActionMs = nowMs; sellQuotedIndex = -1; sellQuotedAtMs = 0; Service.gI().saleItem(1, 1, (short)trash.indexUI); }
                }
                else if (act == SellTrashAction.RequestQuote)
                {
                    if (nowMs - lastSellActionMs >= 750L && ActionGate.TryPass(ActionChannel.Item, nowMs))
                    { lastSellActionMs = nowMs; sellQuotedIndex = trash.indexUI; sellQuotedAtMs = nowMs; Service.gI().saleItem(0, 1, (short)trash.indexUI); }
                }
                setStatus?.Invoke("SELL", shopOpen ? $"Đang bán rác: {trash.template?.name ?? ""}" : "Đang mở Cửa hàng bán rác...");
                return true;
            }
            if (pendingForceSell || sellStartedAtMs > 0) FinishSellSession();
            return false;
        }

        public void AbortTimedOutSellTravelIfNeeded(long nowMs)
        {
            if (sellTravelStartedAtMs > 0 && nowMs - sellTravelStartedAtMs > 55_000L)
            {
                MapRouter.Instance.Cancel();
                sellBackoffUntilMs = nowMs + 120_000L;
                FinishSellSession();
            }
        }

        private void FinishSellSession()
        {
            pendingForceSell = false;
            sellStartedAtMs = 0;
            sellTravelStartedAtMs = 0;
            sellQuotedIndex = -1;
            sellQuotedAtMs = 0;
            if (GameCanvas.panel != null && GameCanvas.panel.isShow && GameCanvas.panel.type == Panel.TYPE_SHOP)
                GameCanvas.panel.hide();
        }
    }
}
