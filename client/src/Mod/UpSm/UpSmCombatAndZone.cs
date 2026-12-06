using System;
using System.Collections.Generic;
using Mod.Core;
using ModKit;

namespace Mod.UpSm
{
    public enum SellTrashAction
    {
        None = 0,
        TimeoutAbort = 1,
        OpenShopNpc = 2,
        SelectShopMenu = 3,
        ConfirmSaleDialog = 4,
        RequestQuote = 5,
        FallbackConfirm = 6
    }

    /// <summary>
    /// Vòng lặp chiến đấu, chọn khu, cất rương SKH/Sao và bán rác viết mới sạch trên nền Mod.Core.
    /// Toàn bộ gói đánh / nhặt / đổi khu đi qua ActionGate + ControlLease (LeaseTier.Task).
    /// </summary>
    public sealed class UpSmCombatAndZone
    {
        private const string LeaseName = "upsm.task";
        private const long SellTimeoutMs = 25000L;

        private long lastExpAtMs;
        private long lastPowerObserved;
        private long lastTnObserved;
        private long lastZoneReqMs;
        private long lastZoneSwitchMs;
        private int pendingManualZone = int.MinValue;
        private bool pendingForceStore;
        private bool pendingForceSell;
        private long lastStoreActionMs;
        private long lastSellActionMs;
        private long sellStartedAtMs;
        private long lastShopNpcOpenMs;
        private int sellQuotedIndex = -1;
        private long sellQuotedAtMs;
        private long boxFullSentAtMs;
        private int totalHits;
        private readonly Queue<long> hitTimestamps = new Queue<long>(128);
        private readonly UpSmHitWatchdog hitWatchdog = new UpSmHitWatchdog();

        public string TargetMobName { get; private set; } = "";
        public string ActiveSkillName { get; private set; } = "";
        public int TotalHits => totalHits;
        public bool HasPendingZoneSwitch => pendingManualZone != int.MinValue;

        public static SellTrashAction EvaluateSellStep(bool shopPanelOpen, bool npcMenuOpen, bool saleYesNoOpen,
            int trashIndexUi, int quotedIndexUi, long nowMs, long sellStartMs, long quotedAtMs)
        {
            if (trashIndexUi < 0) return SellTrashAction.None;
            if (sellStartMs > 0 && nowMs - sellStartMs >= SellTimeoutMs) return SellTrashAction.TimeoutAbort;
            if (saleYesNoOpen) return SellTrashAction.ConfirmSaleDialog;
            if (!shopPanelOpen) return npcMenuOpen ? SellTrashAction.SelectShopMenu : SellTrashAction.OpenShopNpc;
            if (quotedIndexUi == trashIndexUi && quotedAtMs > 0 && nowMs - quotedAtMs >= 900L)
                return SellTrashAction.FallbackConfirm;
            return SellTrashAction.RequestQuote;
        }

        public int GetHitsPerMin(long nowMs)
        {
            while (hitTimestamps.Count > 0 && nowMs - hitTimestamps.Peek() > 60000L)
                hitTimestamps.Dequeue();
            return hitTimestamps.Count;
        }

        public int GetLastExpSec(long nowMs) => lastExpAtMs > 0 ? (int)System.Math.Max(0, (nowMs - lastExpAtMs) / 1000L) : 0;
        public void ResetNoExpTimer(long nowMs) => lastExpAtMs = nowMs;
        public void RequestZoneSwitch(int zoneId) => pendingManualZone = zoneId;
        public void RequestForceStore() => pendingForceStore = true;
        public void RequestForceSell() => pendingForceSell = true;

        public void TrackExpProgress(Char me, long nowMs)
        {
            if (me == null) return;
            if (lastExpAtMs == 0) { lastExpAtMs = nowMs; lastPowerObserved = me.cPower; lastTnObserved = me.cTiemNang; return; }
            if (me.cPower > lastPowerObserved || me.cTiemNang > lastTnObserved)
            { lastExpAtMs = nowMs; lastPowerObserved = me.cPower; lastTnObserved = me.cTiemNang; }
        }

        public bool HandleStoreAndSell(Char me, UpSmProfile prof, long nowMs, Action<string, string> setStatus, UpSmBridge bridge)
        {
            if (me == null || prof == null) return false;

            // 1. Cất đồ SKH / >= MinKeepStars về rương nhà
            int keepIdx = FindStorableLootBagIndex(me, prof);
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
                if (IsBoxFull(me))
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
            if ((pendingForceSell || (prof.AutoSellTrash && GameOps.IsBagFull())) && UpSmQuest.GetCurrentTaskId(me) >= 8)
            {
                int trashIdx = FindTrashBagIndex(me, prof);
                if (trashIdx < 0) { FinishSellSession(); return false; }

                int shopMap = me.cgender == 1 ? 7 : (me.cgender == 2 ? 14 : 0);
                int shopNpc = me.cgender == 1 ? 8 : (me.cgender == 2 ? 9 : 7); // Bunma(7)/Dende(8)/Appule(9)
                if (TileMap.mapID != shopMap)
                {
                    sellStartedAtMs = 0;
                    sellQuotedIndex = -1;
                    if (!MapRouter.Instance.IsBusy || MapRouter.Instance.TargetMapId != shopMap)
                        MapRouter.Instance.GoTo(shopMap);
                    setStatus?.Invoke("SELL", "Về làng bán đồ rác giải phóng hành trang");
                    return true;
                }

                if (sellStartedAtMs == 0) sellStartedAtMs = nowMs;
                Item trash = me.arrItemBag[trashIdx];
                bool shopOpen = GameCanvas.panel != null && GameCanvas.panel.isShow && GameCanvas.panel.type == Panel.TYPE_SHOP;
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

        private void FinishSellSession()
        {
            pendingForceSell = false;
            sellStartedAtMs = 0;
            sellQuotedIndex = -1;
            sellQuotedAtMs = 0;
            if (GameCanvas.panel != null && GameCanvas.panel.isShow && GameCanvas.panel.type == Panel.TYPE_SHOP)
                GameCanvas.panel.hide();
        }

        /// <summary>
        /// Xử lý ngay lệnh đổi khu đang chờ (từ Né Boss, NV Kết bạn hoặc QLTK switch_zone) —
        /// chạy TRƯỚC các nhánh return sớm để không bao giờ bị nuốt lệnh đổi khu.
        /// </summary>
        public bool ProcessPendingZoneSwitch(Char me, UpSmProfile prof, UpSmSurvival surv, long nowMs, Action<string, string> setStatus)
        {
            if (me == null || prof == null || UpSmQuest.GetCurrentTaskId(me) < 2) return false;
            if (TileMap.mapID == me.cgender + 21 || TileMap.isTrainingMap() || TileMap.mapID == 46 || TileMap.mapID == 47) return false;

            bool blacklisted = surv != null && surv.IsZoneBlacklisted(TileMap.mapID, TileMap.zoneID, nowMs);
            if (pendingManualZone == int.MinValue && !blacklisted) return false;
            return ExecuteZoneSwitchStep(prof, surv, "", -1, nowMs, setStatus);
        }

        public bool HandleZoneManagement(Char me, UpSmProfile prof, UpSmSurvival surv,
            string zoneMode, int fixedZoneId, long nowMs, Action<string, string> setStatus, Win32Host host, UpSmBridge bridge)
        {
            if (me == null || prof == null || UpSmQuest.GetCurrentTaskId(me) < 2) return false;
            if (TileMap.mapID == me.cgender + 21 || TileMap.isTrainingMap() || TileMap.mapID == 46 || TileMap.mapID == 47) return false;

            // Watchdog không nhảy Tiềm năng -> restart mềm sau NoExpRestartSec
            int noExpSec = GetLastExpSec(nowMs);
            if (prof.NoExpRestartSec > 30 && noExpSec >= prof.NoExpRestartSec)
            {
                bridge?.SendEvent("stuck", $"Không nhảy TN {noExpSec}s tại map {TileMap.mapID} K{TileMap.zoneID} -> thoát tab mở lại");
                host?.RequestQuit();
                return true;
            }

            bool wantSwitch = pendingManualZone != int.MinValue
                || surv.IsZoneBlacklisted(TileMap.mapID, TileMap.zoneID, nowMs)
                || (zoneMode == "fixed" && fixedZoneId >= 0 && TileMap.zoneID != fixedZoneId)
                || (prof.MaxPlayersInZone > 0 && CountOtherPlayers(me) > prof.MaxPlayersInZone)
                || (prof.NoExpSwitchSec > 10 && noExpSec >= prof.NoExpSwitchSec);

            if (!wantSwitch) return false;
            return ExecuteZoneSwitchStep(prof, surv, zoneMode, fixedZoneId, nowMs, setStatus);
        }

        private bool ExecuteZoneSwitchStep(UpSmProfile prof, UpSmSurvival surv, string zoneMode, int fixedZoneId, long nowMs, Action<string, string> setStatus)
        {
            if (pendingManualZone >= 0 && pendingManualZone == TileMap.zoneID)
            {
                pendingManualZone = int.MinValue;
                if (surv == null || !surv.IsZoneBlacklisted(TileMap.mapID, TileMap.zoneID, nowMs)) return false;
            }
            if (nowMs - lastZoneSwitchMs < 4000L) return false;

            if (pendingManualZone >= 0 && pendingManualZone != TileMap.zoneID)
            {
                int dst = pendingManualZone;
                pendingManualZone = int.MinValue;
                if (GameOps.ChangeZone(dst)) { lastZoneSwitchMs = nowMs; setStatus?.Invoke("ZONE", $"Chuyển sang khu {dst}"); return true; }
                return false;
            }
            if (zoneMode == "fixed" && fixedZoneId >= 0 && TileMap.zoneID != fixedZoneId)
            {
                if (GameOps.ChangeZone(fixedZoneId)) { lastZoneSwitchMs = nowMs; setStatus?.Invoke("ZONE", $"Chuyển khu cố định {fixedZoneId}"); return true; }
                return false;
            }

            if (nowMs - ModHost.LastZoneListAt > 5000L)
            {
                if (nowMs - lastZoneReqMs >= 2500L && GameOps.RequestZoneList()) lastZoneReqMs = nowMs;
                setStatus?.Invoke("ZONE", "Đang tải danh sách khu...");
                return true;
            }

            int bestZone = PickSafeBestZone(prof.MaxPlayersInZone, surv, nowMs);
            if (GameCanvas.panel != null && GameCanvas.panel.isShow && GameCanvas.panel.type == 3)
                GameCanvas.panel.hide();
            pendingManualZone = int.MinValue;
            if (bestZone >= 0 && GameOps.ChangeZone(bestZone))
            {
                lastZoneSwitchMs = nowMs;
                ResetNoExpTimer(nowMs);
                setStatus?.Invoke("ZONE", $"Đổi sang khu vắng K{bestZone}");
                return true;
            }
            return false;
        }

        public void TickCombat(Char me, UpSmProfile prof, UpSmQuest quest, long nowMs, Action<string, string> setStatus, string customLabel = null)
        {
            if (me == null || prof == null || GameOps.IsDead) return;
            if (!ControlLease.TryAcquire(LeaseName, LeaseTier.Task, 1500, nowMs)) return;
            hitWatchdog.SyncLocation(TileMap.mapID, TileMap.zoneID);

            if (prof.FreezeMobs && GameScr.vMob != null)
            {
                for (int i = 0; i < GameScr.vMob.size(); i++)
                {
                    Mob m = GameScr.vMob.elementAt(i) as Mob;
                    if (m != null && !m.isDie && m.hp > 0 && m.templateId != 0 && hitWatchdog.WhiffHits < UpSmHitWatchdog.ResyncWhiffThreshold)
                    { m.x = m.xFirst; m.y = m.yFirst; }
                }
            }

            if (TryPickLootItem(me, prof, nowMs)) return;

            Mob target = PickTargetMob(me, quest, nowMs);
            if (target == null)
            {
                TargetMobName = "";
                setStatus?.Invoke("FARM", customLabel ?? "Chờ quái hồi sinh...");
                return;
            }

            TargetMobName = target.getTemplate()?.name ?? $"Mob#{target.templateId}";
            Skill skill = SelectCombatSkill(me, prof);
            if (skill != null)
            {
                ActiveSkillName = skill.template?.name ?? "";
                if (me.myskill != skill && ActionGate.TryPass(ActionChannel.Combat, nowMs))
                {
                    me.myskill = skill;
                    Service.gI().selectSkill(skill.template.id);
                }
            }

            int rangeX = System.Math.Max(52, skill != null ? skill.dx : 60);
            int rangeY = System.Math.Max(52, skill != null ? skill.dy : 60);
            int dx = System.Math.Abs(me.cx - target.x);
            int dy = System.Math.Abs(me.cy - target.y);

            if (dx > rangeX || dy > rangeY)
            {
                int dstX = target.x + (me.cx < target.x ? -24 : 24);
                int floorY = GameOps.FindFloorY(dstX, target.y);
                int dstY = ComputeApproachY(target.y, floorY, rangeY);
                bool arrived = GameOps.MoveToward(dstX, dstY, 180, snapFloor: false);
                if (dstY < floorY - 12) me.cvy = 0;
                dx = System.Math.Abs(me.cx - target.x);
                dy = System.Math.Abs(me.cy - target.y);
                if (!arrived || dx > rangeX || dy > rangeY)
                {
                    setStatus?.Invoke("FARM", customLabel ?? $"Áp sát {TargetMobName}");
                    return;
                }
            }
            if (target.y < GameOps.FindFloorY(me.cx, target.y) - 12) me.cvy = 0;

            me.cdir = target.x >= me.cx ? 1 : -1;
            if (GameOps.AttackMob(target))
            {
                totalHits++;
                hitTimestamps.Enqueue(nowMs);
                HitWatchdogAction wd = hitWatchdog.RecordAttack(target.mobId, target.hp, me.cPower, nowMs);
                if (wd == HitWatchdogAction.ResyncMove)
                {
                    me.cx = target.x; me.cy = target.y; me.cvx = 0; me.cvy = 0;
                    Service.gI().charMove();
                }
                else if (wd == HitWatchdogAction.SwitchZone && pendingManualZone == int.MinValue)
                    pendingManualZone = -1;
            }
            setStatus?.Invoke("FARM", customLabel ?? $"Đánh {TargetMobName} ({target.hp} HP)");
        }

        public static int ComputeApproachY(int targetY, int floorY, int rangeY)
            => System.Math.Abs(floorY - targetY) <= System.Math.Max(24, rangeY - 12) ? floorY : targetY;

        private Mob PickTargetMob(Char me, UpSmQuest quest, long nowMs)
        {
            if (GameScr.vMob == null) return null;
            bool filter = quest != null && (quest.PreferredMobTemplateIds != null || !string.IsNullOrEmpty(quest.PreferredMobKeyword));
            Mob best = null, fallback = null;
            int bestDist = int.MaxValue, fbDist = int.MaxValue;
            for (int i = 0; i < GameScr.vMob.size(); i++)
            {
                Mob m = GameScr.vMob.elementAt(i) as Mob;
                if (m == null || m.isDie || m.hp <= 0 || m.status == 0 || m.status == 1 || m.isMobMe) continue;
                if (filter && !quest.MatchesPreferredMob(m)) continue;
                int d = System.Math.Abs(me.cx - m.x) + System.Math.Abs(me.cy - m.y);
                if (hitWatchdog.IsBlacklisted(m.mobId, nowMs))
                {
                    if (d < fbDist) { fbDist = d; fallback = m; }
                    continue;
                }
                if (d < bestDist) { bestDist = d; best = m; }
            }
            if (best != null) return best;
            if (fallback != null) return fallback;
            if (filter && !quest.StrictPreferredMob) return GameOps.FindNearestAliveMob();
            return null;
        }

        private static Skill SelectCombatSkill(Char me, UpSmProfile prof)
        {
            if (me?.vSkill == null) return me?.myskill;
            string mode = prof.AttackSkillMode ?? "auto_all";
            Skill best = null;
            for (int i = 0; i < me.vSkill.size(); i++)
            {
                Skill s = me.vSkill.elementAt(i) as Skill;
                if (s?.template == null || s.template.type == 2 || s.template.type == 3 || s.template.type == 4) continue;
                if (mode == "punch_only" && i > 0) continue;
                if (mode == "slots" && prof.AttackSkillSlots != null && !prof.AttackSkillSlots.Contains(i + 1)) continue;
                if (!GameOps.IsSkillReady(s)) continue;
                if (best == null || s.damage > best.damage) best = s;
            }
            return best ?? me.myskill;
        }

        private static bool TryPickLootItem(Char me, UpSmProfile prof, long nowMs)
        {
            if (GameScr.vItemMap == null || GameOps.IsBagFull()) return false;
            for (int i = 0; i < GameScr.vItemMap.size(); i++)
            {
                ItemMap it = GameScr.vItemMap.elementAt(i) as ItemMap;
                if (it?.template == null) continue;
                if (it.playerId != -1 && it.playerId != me.charID && it.playerId != -me.charID) continue;
                int tid = it.template.id;
                bool want = prof.PickAll || (it.template.type >= 0 && it.template.type <= 4)
                    || (prof.PickItemIDs != null && prof.PickItemIDs.Contains(tid));
                if (!want) continue;

                int dist = System.Math.Abs(me.cx - it.x) + System.Math.Abs(me.cy - it.y);
                if (dist > 180) continue;
                if (ActionGate.TryPass(ActionChannel.Item, nowMs))
                {
                    Service.gI().pickItem(it.itemMapID);
                    return true;
                }
            }
            return false;
        }

        private static int PickSafeBestZone(int maxPlayers, UpSmSurvival surv, long nowMs)
        {
            GameScr gs = GameScr.instance;
            if (gs?.zones == null || gs.numPlayer == null) return -1;
            int best = -1, bestCnt = int.MaxValue;
            int len = System.Math.Min(gs.zones.Length, gs.numPlayer.Length);
            for (int i = 0; i < len; i++)
            {
                int z = gs.zones[i];
                if (z == TileMap.zoneID || surv.IsZoneBlacklisted(TileMap.mapID, z, nowMs)) continue;
                int cnt = gs.numPlayer[i];
                int cap = (gs.maxPlayer != null && i < gs.maxPlayer.Length) ? gs.maxPlayer[i] : 15;
                if (cnt >= cap || (maxPlayers > 0 && cnt > maxPlayers)) continue;
                if (cnt < bestCnt) { bestCnt = cnt; best = z; }
            }
            return best;
        }

        private static int CountOtherPlayers(Char me)
        {
            if (GameScr.vCharInMap == null) return 0;
            int c = 0;
            for (int i = 0; i < GameScr.vCharInMap.size(); i++)
            {
                Char ch = GameScr.vCharInMap.elementAt(i) as Char;
                if (ch != null && ch != me && ch.charID > 0) c++;
            }
            return c;
        }

        private static int FindStorableLootBagIndex(Char me, UpSmProfile prof)
        {
            Item[] bag = me?.arrItemBag;
            if (bag == null) return -1;
            for (int i = 0; i < bag.Length; i++)
                if (UpSmPotentialAndGear.ShouldKeepForBox(bag[i], prof)) return i;
            return -1;
        }

        private static int FindTrashBagIndex(Char me, UpSmProfile prof)
        {
            Item[] bag = me?.arrItemBag;
            if (bag == null) return -1;
            for (int i = 0; i < bag.Length; i++)
            {
                Item it = bag[i];
                if (it?.template == null) continue;
                if (UpSmPotentialAndGear.ShouldKeepForBox(it, prof)) continue;
                if (it.template.type >= 0 && it.template.type <= 4) return i;
                if (prof.SellItemIDs != null && prof.SellItemIDs.Contains(it.template.id)) return i;
            }
            return -1;
        }

        private static bool IsBoxFull(Char me)
        {
            Item[] box = me?.arrItemBox;
            if (box == null || box.Length == 0) return false;
            for (int i = 0; i < box.Length; i++) if (box[i] == null) return false;
            return true;
        }
    }
}
