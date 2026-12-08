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
        private int lockedMobId = -1;
        private int lastCombatMapId = -1;
        private int lastCombatZoneId = -1;
        private int lastSelectedSkillId = -1;
        private long lastSkillSwitchAtMs;
        private long lastCombatAttackAtMs;
        private readonly List<(int x, int y)> clusterScratch = new List<(int x, int y)>(16);
        private readonly Queue<long> hitTimestamps = new Queue<long>(128);
        private readonly UpSmHitWatchdog hitWatchdog = new UpSmHitWatchdog();
        private readonly Dictionary<int, long> lagLootSkipUntil = new Dictionary<int, long>(32);
        private int lastLootPickId = -1;
        private int lastLootPickTries;

        /// <summary>Ngưỡng an toàn 55% sức đánh để chỉ hạ xuống đấm cơ bản khi chắc chắn kết liễu, tránh đánh hụt để quái còn 1 máu.</summary>
        public static long EstimateConservativeHitDamage(long charDamFull, int skillDamagePct)
        {
            if (charDamFull <= 0) return 0;
            long pct = skillDamagePct >= 50 ? skillDamagePct : 100;
            return System.Math.Max(1L, (charDamFull * pct * 55L) / 10000L);
        }

        /// <summary>Hạng ưu tiên chọn mục tiêu mới: 0 = quái còn 1 HP, 1 = quái đã mất máu (vd dính AoE), 2 = quái đầy máu.</summary>
        public static int GetMobPriorityTier(long mobHp, long mobMaxHp)
        {
            if (mobHp <= 1) return 0;
            if (mobMaxHp > 0 && mobHp < mobMaxHp) return 1;
            return 2;
        }

        /// <summary>
        /// Bất biến chống bỏ quái 1 máu: giữ chặt lockedMobId chừng nào còn sống (KHÔNG đổi target trước gói chết của server);
        /// chỉ khi lockedMobId chết/mất mới chọn quái mới theo thứ tự (tier 0: 1 HP -> tier 1: mất máu -> tier 2: gần nhất).
        /// </summary>
        public static int PickPreferredMobIndex(int curX, int curY, int lockedMobId,
            int[] mobIds, long[] hps, long[] maxHps, int[] xs, int[] ys)
        {
            if (mobIds == null || mobIds.Length == 0) return -1;
            int bestIdx = -1, bestTier = int.MaxValue, bestDist = int.MaxValue;
            for (int i = 0; i < mobIds.Length; i++)
            {
                if (hps[i] <= 0) continue;
                if (mobIds[i] == lockedMobId) return i;
                int tier = GetMobPriorityTier(hps[i], maxHps[i]);
                int d = System.Math.Abs(curX - xs[i]) + System.Math.Abs(curY - ys[i]);
                if (tier < bestTier || (tier == bestTier && d < bestDist))
                {
                    bestTier = tier;
                    bestDist = d;
                    bestIdx = i;
                }
            }
            return bestIdx;
        }

        public static bool CanTdltStandStill(bool canAutoPlay, bool teleToMobTdlt, int mobTemplateId, int whiffHits, int dx, int dy, int rangeX, int rangeY)
            => UpSmCombatHelper.CanTdltStandStill(canAutoPlay, teleToMobTdlt, mobTemplateId, whiffHits, dx, dy, rangeX, rangeY);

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
        public static bool ShouldRunZoneWatchdog(int taskId, int mapId, int homeMapId, bool isTrainingMap)
        {
            if (taskId < 1) return false;
            if (mapId == homeMapId || isTrainingMap || mapId == 46 || mapId == 47) return false;
            return true;
        }

        public bool ProcessPendingZoneSwitch(Char me, UpSmProfile prof, UpSmSurvival surv, long nowMs, Action<string, string> setStatus)
        {
            if (me == null || prof == null) return false;
            int tid = UpSmQuest.GetCurrentTaskId(me);
            if (!ShouldRunZoneWatchdog(tid, TileMap.mapID, me.cgender + 21, TileMap.isTrainingMap())) return false;

            bool blacklisted = surv != null && surv.IsZoneBlacklisted(TileMap.mapID, TileMap.zoneID, nowMs);
            if (pendingManualZone == int.MinValue && !blacklisted) return false;
            return ExecuteZoneSwitchStep(me, prof, surv, "", -1, forcedSwitch: true, nowMs, setStatus);
        }

        public bool HandleZoneManagement(Char me, UpSmProfile prof, UpSmSurvival surv,
            string zoneMode, int fixedZoneId, long nowMs, Action<string, string> setStatus, Win32Host host, UpSmBridge bridge)
        {
            if (me == null || prof == null) return false;
            int tid = UpSmQuest.GetCurrentTaskId(me);
            if (!ShouldRunZoneWatchdog(tid, TileMap.mapID, me.cgender + 21, TileMap.isTrainingMap())) return false;

            // Watchdog không nhảy Tiềm năng -> restart mềm sau NoExpRestartSec (áp dụng cả NV#1.0 Mộc nhân sau KYC 18+)
            int noExpSec = GetLastExpSec(nowMs);
            int effectiveRestartSec = tid == 1 && prof.NoExpRestartSec > 30
                ? System.Math.Min(90, prof.NoExpRestartSec)
                : prof.NoExpRestartSec;
            if (effectiveRestartSec > 30 && noExpSec >= effectiveRestartSec)
            {
                bridge?.SendEvent("stuck", $"Không nhảy TN {noExpSec}s tại map {TileMap.mapID} K{TileMap.zoneID} -> thoát tab mở lại");
                host?.RequestQuit();
                return true;
            }

            if (tid < 2 && pendingManualZone == int.MinValue) return false;

            bool forcedSwitch = pendingManualZone != int.MinValue
                || surv.IsZoneBlacklisted(TileMap.mapID, TileMap.zoneID, nowMs)
                || (zoneMode == "fixed" && fixedZoneId >= 0 && TileMap.zoneID != fixedZoneId)
                || (prof.NoExpSwitchSec > 10 && noExpSec >= prof.NoExpSwitchSec);
            bool crowded = UpSmCombatHelper.ShouldCrowdSwitchZone(prof.MaxPlayersInZone, CountOtherPlayers(me));

            if (!forcedSwitch && !crowded) return false;
            return ExecuteZoneSwitchStep(me, prof, surv, zoneMode, fixedZoneId, forcedSwitch, nowMs, setStatus);
        }

        private bool ExecuteZoneSwitchStep(Char me, UpSmProfile prof, UpSmSurvival surv, string zoneMode, int fixedZoneId, bool forcedSwitch, long nowMs, Action<string, string> setStatus)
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

            int curOthers = CountOtherPlayers(me);
            int bestZone = PickSafeBestZone(prof.MaxPlayersInZone, curOthers, forcedSwitch, surv, nowMs);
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
            if (!forcedSwitch) lastZoneSwitchMs = nowMs + 8000L;
            return false;
        }

        public void TickCombat(Char me, UpSmProfile prof, UpSmQuest quest, long nowMs, Action<string, string> setStatus, string customLabel = null)
        {
            if (me == null || prof == null || GameOps.IsDead) return;
            if (me.statusMe == 16 || GameOps.IsResetPointSettling(nowMs)) return;
            if (GameScr.isAutoPlay) GameScr.isAutoPlay = false;
            if (!ControlLease.TryAcquire(LeaseName, LeaseTier.Task, 1500, nowMs)) return;
            if (TileMap.mapID != lastCombatMapId || TileMap.zoneID != lastCombatZoneId)
            {
                lastCombatMapId = TileMap.mapID;
                lastCombatZoneId = TileMap.zoneID;
                lockedMobId = -1;
                lastSelectedSkillId = -1;
            }
            hitWatchdog.SyncLocation(TileMap.mapID, TileMap.zoneID);

            if (prof.FreezeMobs && GameScr.vMob != null && hitWatchdog.WhiffHits < 3)
            {
                for (int i = 0; i < GameScr.vMob.size(); i++)
                {
                    Mob m = GameScr.vMob.elementAt(i) as Mob;
                    if (UpSmCombatHelper.IsMobAliveForCombat(m) && m.templateId != 0 && m.xFirst > 0 && m.yFirst > 0)
                    { m.x = m.xFirst; m.y = m.yFirst; }
                }
            }

            // Nhặt đồ song song (ActionChannel.Item độc lập ActionChannel.Combat) — không ngắt nhịp đánh
            TryPickLootItem(me, prof, nowMs);

            Mob target = PickTargetMob(me, quest, nowMs);
            if (target == null)
            {
                lockedMobId = -1;
                TargetMobName = "";
                setStatus?.Invoke("FARM", customLabel ?? "Chờ quái hồi sinh...");
                return;
            }
            lockedMobId = target.mobId;

            TargetMobName = target.getTemplate()?.name ?? $"Mob#{target.templateId}";
            long gameNowMs = mSystem.currentTimeMillis();
            bool allowSwitch = nowMs - lastSkillSwitchAtMs >= UpSmCombatHelper.SkillSwitchCooldownMs;
            Skill readySkill = UpSmCombatHelper.ChooseCombatSkill(
                me, prof, target, gameNowMs, hitWatchdog.WhiffHits,
                lastSelectedSkillId, allowSwitch, out Skill rangeSkill, out bool anyHasMp);
            Skill refSkill = readySkill ?? rangeSkill ?? me.myskill;
            if (refSkill?.template != null && !string.IsNullOrEmpty(refSkill.template.name))
                ActiveSkillName = refSkill.template.name;
            if (!anyHasMp)
            {
                setStatus?.Invoke("FARM", customLabel ?? "Hết KI chờ hồi lực...");
                return;
            }

            (int rangeX, int rangeY) = UpSmCombatHelper.EffectiveSkillRange(refSkill);
            bool useAnchor = hitWatchdog.WhiffHits < 2;
            int anchorX = (useAnchor && target.xFirst > 0) ? target.xFirst : target.x;
            int anchorY = (useAnchor && target.yFirst > 0) ? target.yFirst : target.y;
            int dx = System.Math.Abs(me.cx - anchorX);
            int dy = System.Math.Abs(me.cy - anchorY);

            bool isFly = UpSmCombatHelper.IsFlyMob(target);
            bool tdltActive = UpSmBuffAndFlag.IsTDLTActive();
            bool tdltStandStill = CanTdltStandStill(tdltActive, prof.TeleToMobTDLT,
                target.templateId, hitWatchdog.WhiffHits, dx, dy, rangeX, rangeY);

            if (!tdltStandStill && (dx > rangeX || dy > rangeY))
            {
                bool tdltBlink = tdltActive && !GameOps.IsTdltBlinkPaused(nowMs);
                // TĐLT Zero-Chase: đứng im khi chiêu đang hồi; vừa hết hồi chiêu -> InstantBlinkTo 1 gói thẳng tâm quái/cụm + đập cùng tick!
                if (tdltBlink && (readySkill == null || nowMs - lastCombatAttackAtMs < 290L))
                {
                    setStatus?.Invoke("FARM", customLabel ?? $"Đánh {TargetMobName} ({target.hp} HP)");
                    return;
                }
                int standX = ((tdltBlink && hitWatchdog.WhiffHits >= 1) || isFly)
                    ? anchorX
                    : ComputeClusterStandXForMob(target, anchorX, anchorY, rangeX, rangeY, quest, nowMs);
                int floorY = GameOps.FindFloorY(standX, anchorY);
                int standY = UpSmCombatHelper.ComputeCombatStandY(anchorY, floorY, isFly);
                bool snapFloor = !isFly && standY == floorY;
                if (tdltBlink)
                    GameOps.InstantBlinkTo(standX, standY, snapFloor: snapFloor);
                else
                    GameOps.TeleportTo(standX, standY, snapFloor: snapFloor, maxHopPx: 108);

                if (UpSmCombatHelper.ShouldSuspendCombatPhysics(isFly, anchorY, floorY))
                {
                    me.cvx = 0; me.cvy = 0; me.statusMe = 1;
                    GameOps.SuspendPhysicsFor(450L, nowMs);
                }
                dx = System.Math.Abs(me.cx - anchorX);
                dy = System.Math.Abs(me.cy - anchorY);
                if (dx > rangeX || dy > rangeY)
                {
                    setStatus?.Invoke("FARM", customLabel ?? $"Áp sát {TargetMobName}");
                    return;
                }
            }
            else if (!tdltStandStill)
            {
                int mobFloorY = GameOps.FindFloorY(me.cx, anchorY);
                if (UpSmCombatHelper.ShouldSuspendCombatPhysics(isFly, anchorY, mobFloorY))
                {
                    me.cvx = 0; me.cvy = 0; me.statusMe = 1;
                    GameOps.SuspendPhysicsFor(450L, nowMs);
                }
            }

            if (readySkill == null)
            {
                setStatus?.Invoke("FARM", customLabel ?? $"Đánh {TargetMobName} ({target.hp} HP)");
                return;
            }

            bool willSwitch = me.myskill != readySkill || lastSelectedSkillId != readySkill.template.id;
            long minGap = willSwitch ? GameOps.MinSkillSwitchAttackGapMs : GameOps.MinGlobalAttackGapMs;
            if (!GameOps.CanFireGlobalAttack(nowMs, minGap))
            {
                setStatus?.Invoke("FARM", customLabel ?? $"Đánh {TargetMobName} ({target.hp} HP)");
                return;
            }
            if (willSwitch)
            {
                me.myskill = readySkill;
                lastSelectedSkillId = readySkill.template.id;
                lastSkillSwitchAtMs = nowMs;
                Service.gI().selectSkill(readySkill.template.id);
            }

            me.cdir = anchorX >= me.cx ? 1 : -1;
            MyVector targets = BuildAttackTargets(me, target, readySkill, quest, rangeX, rangeY, nowMs);
            bool hideAnim = prof.FastAttackNoAnim || tdltActive;
            if (GameOps.AttackMobs(targets, showAnim: !hideAnim, minGapMs: minGap, staleHits: hitWatchdog.WhiffHits))
            {
                totalHits++;
                lastCombatAttackAtMs = nowMs;
                hitTimestamps.Enqueue(nowMs);
                HitWatchdogAction wd = hitWatchdog.RecordAttack(target.mobId, target.hp, me.cPower, nowMs);
                if (hitWatchdog.WhiffHits == 3 || wd == HitWatchdogAction.ResyncMove)
                {
                    lastSelectedSkillId = -1;
                    GameOps.SelectSkillDirect(readySkill, nowMs, force: true);
                    int rFloorY = GameOps.FindFloorY(target.x, target.y);
                    int rStandY = UpSmCombatHelper.ComputeCombatStandY(target.y, rFloorY, isFly);
                    bool rSnap = !isFly && rStandY == rFloorY;
                    if (tdltActive && !GameOps.IsTdltBlinkPaused(nowMs))
                        GameOps.InstantBlinkTo(target.x, rStandY, snapFloor: rSnap);
                    else
                        GameOps.TeleportTo(target.x, rStandY, snapFloor: rSnap, maxHopPx: 96);
                }
                else if (wd == HitWatchdogAction.SwitchZone && pendingManualZone == int.MinValue)
                    pendingManualZone = -1;
            }
            setStatus?.Invoke("FARM", customLabel ?? $"Đánh {TargetMobName} ({target.hp} HP)");
        }

        public static int ComputeApproachY(int targetY, int floorY, int rangeY)
            => System.Math.Abs(floorY - targetY) <= System.Math.Max(24, System.Math.Min(36, rangeY - 12)) ? floorY : targetY;

        private int ComputeClusterStandXForMob(Mob primary, int anchorX, int anchorY, int rx, int ry, UpSmQuest quest, long nowMs)
        {
            clusterScratch.Clear();
            if (GameScr.vMob != null)
            {
                bool filter = quest != null && (quest.PreferredMobTemplateIds != null || !string.IsNullOrEmpty(quest.PreferredMobKeyword));
                for (int i = 0; i < GameScr.vMob.size(); i++)
                {
                    if (GameScr.vMob.elementAt(i) is not Mob om || om == primary) continue;
                    if (!UpSmCombatHelper.IsMobAliveForCombat(om)) continue;
                    if (filter && quest.StrictPreferredMob && !quest.MatchesPreferredMob(om)) continue;
                    if (hitWatchdog.IsBlacklisted(om.mobId, nowMs)) continue;
                    int ox = om.xFirst > 0 ? om.xFirst : om.x;
                    int oy = om.yFirst > 0 ? om.yFirst : om.y;
                    clusterScratch.Add((ox, oy));
                }
            }
            return UpSmCombatHelper.ComputeClusterStandX(anchorX, anchorY, rx, ry, clusterScratch);
        }

        private MyVector BuildAttackTargets(Char me, Mob primary, Skill skill, UpSmQuest quest, int rangeX, int rangeY, long nowMs)
        {
            var targets = new MyVector();
            targets.addElement(primary);
            int maxFight = System.Math.Clamp(skill != null ? skill.maxFight : 1, 1, 5);
            if (maxFight <= 1 || GameScr.vMob == null) return targets;
            bool filter = quest != null && (quest.PreferredMobTemplateIds != null || !string.IsNullOrEmpty(quest.PreferredMobKeyword));
            for (int i = 0; i < GameScr.vMob.size() && targets.size() < maxFight; i++)
            {
                Mob m = GameScr.vMob.elementAt(i) as Mob;
                if (m == null || m == primary || !UpSmCombatHelper.IsMobAliveForCombat(m)) continue;
                if (filter && quest.StrictPreferredMob && !quest.MatchesPreferredMob(m)) continue;
                if (hitWatchdog.IsBlacklisted(m.mobId, nowMs)) continue;
                int mx = m.xFirst > 0 ? m.xFirst : m.x;
                int my = m.yFirst > 0 ? m.yFirst : m.y;
                if (System.Math.Abs(me.cx - mx) <= rangeX + 8 && System.Math.Abs(me.cy - my) <= rangeY + 6)
                    targets.addElement(m);
            }
            return targets;
        }

        private Mob PickTargetMob(Char me, UpSmQuest quest, long nowMs)
        {
            if (GameScr.vMob == null) return null;
            bool filter = quest != null && (quest.PreferredMobTemplateIds != null || !string.IsNullOrEmpty(quest.PreferredMobKeyword));
            Mob best = null, lockedCand = null, fallback = null;
            int bestTier = int.MaxValue, bestDist = int.MaxValue, fbDist = int.MaxValue;
            for (int i = 0; i < GameScr.vMob.size(); i++)
            {
                Mob m = GameScr.vMob.elementAt(i) as Mob;
                if (!UpSmCombatHelper.IsMobAliveForCombat(m)) continue;
                if (filter && !quest.MatchesPreferredMob(m)) continue;
                int mx = m.xFirst > 0 ? m.xFirst : m.x;
                int my = m.yFirst > 0 ? m.yFirst : m.y;
                int d = System.Math.Abs(me.cx - mx) + System.Math.Abs(me.cy - my);
                if (hitWatchdog.IsBlacklisted(m.mobId, nowMs))
                {
                    if (d < fbDist) { fbDist = d; fallback = m; }
                    continue;
                }
                // Khóa cứng mục tiêu đang đánh tới khi server xác nhận chết (Luật #11: cấm đổi target sớm gây bỏ quái 1 máu)
                if (m.mobId == lockedMobId) { lockedCand = m; continue; }
                int tier = GetMobPriorityTier(m.hp, m.maxHp);
                if (tier < bestTier || (tier == bestTier && d < bestDist))
                {
                    bestTier = tier;
                    bestDist = d;
                    best = m;
                }
            }
            if (lockedCand != null) return lockedCand;
            if (best != null) return best;
            if (fallback != null) return fallback;
            if (filter && !quest.StrictPreferredMob) return GameOps.FindNearestAliveMob();
            return null;
        }

        private bool TryPickLootItem(Char me, UpSmProfile prof, long nowMs)
        {
            if (GameScr.vItemMap == null || GameOps.IsBagFull()) return false;
            if (lagLootSkipUntil.Count > 64) lagLootSkipUntil.Clear();
            for (int i = 0; i < GameScr.vItemMap.size(); i++)
            {
                ItemMap it = GameScr.vItemMap.elementAt(i) as ItemMap;
                if (it?.template == null) continue;
                if (lagLootSkipUntil.TryGetValue(it.itemMapID, out long skipUntil) && nowMs < skipUntil) continue;
                if (it.playerId != -1 && it.playerId != me.charID && it.playerId != -me.charID) continue;
                int tid = it.template.id;
                bool want = prof.PickAll || (it.template.type >= 0 && it.template.type <= 4)
                    || (prof.PickItemIDs != null && prof.PickItemIDs.Contains(tid));
                if (!want) continue;

                int dist = System.Math.Abs(me.cx - it.x) + System.Math.Abs(me.cy - it.y);
                if (dist > 180) continue;
                if (ActionGate.TryPass(ActionChannel.Item, nowMs))
                {
                    if (it.itemMapID == lastLootPickId)
                    {
                        if (++lastLootPickTries >= 4)
                        {
                            lagLootSkipUntil[it.itemMapID] = nowMs + 30000L;
                            lastLootPickId = -1;
                            lastLootPickTries = 0;
                        }
                    }
                    else
                    {
                        lastLootPickId = it.itemMapID;
                        lastLootPickTries = 1;
                    }
                    Service.gI().pickItem(it.itemMapID);
                    return true;
                }
            }
            return false;
        }

        private static int PickSafeBestZone(int maxPlayers, int curOthers, bool forcedSwitch, UpSmSurvival surv, long nowMs)
        {
            GameScr gs = GameScr.instance;
            if (gs?.zones == null || gs.numPlayer == null) return -1;
            int len = System.Math.Min(gs.zones.Length, gs.numPlayer.Length);
            var list = new List<(int zoneId, int numPlayers, int cap, bool blacklisted)>(len);
            for (int i = 0; i < len; i++)
            {
                int z = gs.zones[i];
                int cap = (gs.maxPlayer != null && i < gs.maxPlayer.Length) ? gs.maxPlayer[i] : 15;
                bool bl = surv != null && surv.IsZoneBlacklisted(TileMap.mapID, z, nowMs);
                list.Add((z, gs.numPlayer[i], cap, bl));
            }
            return UpSmCombatHelper.PickSafeBestZonePure(TileMap.zoneID, maxPlayers, curOthers, forcedSwitch, list);
        }

        private static int CountOtherPlayers(Char me)
        {
            if (GameScr.vCharInMap == null) return 0;
            int c = 0;
            for (int i = 0; i < GameScr.vCharInMap.size(); i++)
            {
                Char ch = GameScr.vCharInMap.elementAt(i) as Char;
                if (ch != null && ch != me && ch.charID > 0 && !ch.isDie) c++;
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
