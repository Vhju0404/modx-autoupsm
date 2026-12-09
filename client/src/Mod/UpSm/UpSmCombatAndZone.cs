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
    public sealed partial class UpSmCombatAndZone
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
        private long sellTravelStartedAtMs;
        private long sellBackoffUntilMs;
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
        private long botOpenedZonePanelUntilMs;
        private readonly List<(int x, int y)> clusterScratch = new List<(int x, int y)>(16);
        private readonly Queue<long> hitTimestamps = new Queue<long>(128);
        private readonly UpSmHitWatchdog hitWatchdog = new UpSmHitWatchdog();
        private readonly UpSmAutoTuner autoTuner = new UpSmAutoTuner();
        private long lastHitConfirmAtMs;
        private int lastAttackedMobId = -1;
        private long lastAttackedMobHp = -1;
        private int sameMobMissCount;
        private readonly Dictionary<int, long> lagLootSkipUntil = new Dictionary<int, long>(32);
        private readonly Dictionary<int, long> lootFirstSeenAtMs = new Dictionary<int, long>(64);
        private readonly Dictionary<int, long> lootLastTryAtMs = new Dictionary<int, long>(64);
        private readonly Dictionary<int, int> lootTryCount = new Dictionary<int, int>(64);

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
        public bool ConsumeBotZonePanelClose(long nowMs)
        {
            if (botOpenedZonePanelUntilMs <= 0) return false;
            if (nowMs > botOpenedZonePanelUntilMs) { botOpenedZonePanelUntilMs = 0; return false; }
            botOpenedZonePanelUntilMs = 0;
            return true;
        }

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
            { lastExpAtMs = nowMs; lastHitConfirmAtMs = nowMs; lastPowerObserved = me.cPower; lastTnObserved = me.cTiemNang; }
        }

        /// <summary>
        /// Xử lý ngay lệnh đổi khu đang chờ (từ Né Boss, NV Kết bạn hoặc QLTK switch_zone) —
        /// chạy TRƯỚC các nhánh return sớm để không bao giờ bị nuốt lệnh đổi khu.
        /// </summary>
        public static bool ShouldRunZoneWatchdog(int taskId, int mapId, int homeMapId, bool isTrainingMap)
        {
            if (taskId < 1 || mapId == homeMapId || isTrainingMap) return false;
            if (taskId == 1 && (mapId == 0 || mapId == 7 || mapId == 14)) return true;
            return !UpSmCombatHelper.IsSafeTownOrNpcMap(mapId);
        }

        public void ClearStaleAutoZoneOnMapChange() { if (pendingManualZone == -1) pendingManualZone = int.MinValue; }

        public static bool ShouldRestartHomeStuckPure(int taskId, int mapId, int homeMapId, int noExpSec, int configuredRestartSec)
            => taskId >= 1 && mapId == homeMapId && configuredRestartSec > 30 && noExpSec >= System.Math.Max(120, configuredRestartSec);

        public bool ProcessPendingZoneSwitch(Char me, UpSmProfile prof, UpSmSurvival surv, long nowMs, Action<string, string> setStatus,
            string zoneMode = "", int fixedZoneId = -1, bool groupFarmEnabled = false, bool groupZonePinned = false)
        {
            if (me == null || prof == null || GameScr.instance?.mobCapcha != null) return false;
            int tid = UpSmQuest.GetCurrentTaskId(me);
            if (!ShouldRunZoneWatchdog(tid, TileMap.mapID, me.cgender + 21, TileMap.isTrainingMap())) return false;

            bool pinned = zoneMode == "fixed" && fixedZoneId >= 0 && (groupZonePinned || !groupFarmEnabled);
            bool blacklisted = !pinned && surv != null && surv.IsZoneBlacklisted(TileMap.mapID, TileMap.zoneID, nowMs);
            if (pendingManualZone == int.MinValue && !blacklisted) return false;
            return ExecuteZoneSwitchStep(me, prof, surv, zoneMode, fixedZoneId, forcedSwitch: true, nowMs, setStatus, groupFarmEnabled, groupZonePinned: groupZonePinned);
        }

        public bool HandleZoneManagement(Char me, UpSmProfile prof, UpSmSurvival surv,
            string zoneMode, int fixedZoneId, long nowMs, Action<string, string> setStatus, Win32Host host, UpSmBridge bridge,
            bool groupFarmEnabled = false, bool groupZonePinned = false)
        {
            if (me == null || prof == null || GameScr.instance?.mobCapcha != null) return false;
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

            bool pinned = zoneMode == "fixed" && fixedZoneId >= 0 && (groupZonePinned || !groupFarmEnabled);
            bool noExpSwitch = !groupFarmEnabled && zoneMode != "fixed" && prof.NoExpSwitchSec > 10 && noExpSec >= prof.NoExpSwitchSec;
            bool forcedSwitch = pendingManualZone != int.MinValue
                || (!pinned && surv.IsZoneBlacklisted(TileMap.mapID, TileMap.zoneID, nowMs))
                || (zoneMode == "fixed" && fixedZoneId >= 0 && TileMap.zoneID != fixedZoneId)
                || noExpSwitch;
            bool crowded = !groupFarmEnabled && zoneMode != "fixed" && UpSmCombatHelper.ShouldCrowdSwitchZone(prof.MaxPlayersInZone, CountOtherPlayers(me));

            if (!forcedSwitch && !crowded) return false;
            return ExecuteZoneSwitchStep(me, prof, surv, zoneMode, fixedZoneId, forcedSwitch, nowMs, setStatus, groupFarmEnabled, blacklistOnSuccess: noExpSwitch, groupZonePinned: groupZonePinned);
        }

        private bool ExecuteZoneSwitchStep(Char me, UpSmProfile prof, UpSmSurvival surv, string zoneMode, int fixedZoneId, bool forcedSwitch, long nowMs, Action<string, string> setStatus, bool groupFarmEnabled = false, bool blacklistOnSuccess = false, bool groupZonePinned = false)
        {
            bool pinned = zoneMode == "fixed" && fixedZoneId >= 0 && (groupZonePinned || !groupFarmEnabled);
            if (pendingManualZone >= 0 && pendingManualZone == TileMap.zoneID)
            {
                pendingManualZone = int.MinValue;
                if (pinned || surv == null || !surv.IsZoneBlacklisted(TileMap.mapID, TileMap.zoneID, nowMs)) return false;
            }
            if (nowMs - lastZoneSwitchMs < 4000L) return false;

            // Khi đang Up cùng nhau / Khu cố định: LUÔN nhảy thẳng vào đúng fixedZoneId, tuyệt đối không gọi tìm khu vắng (PickSafeBestZone)!
            if (zoneMode == "fixed" && fixedZoneId >= 0)
            {
                if (TileMap.zoneID == fixedZoneId)
                {
                    pendingManualZone = int.MinValue;
                    return false;
                }
                pendingManualZone = int.MinValue;
                if (GameOps.ChangeZone(fixedZoneId))
                {
                    lastZoneSwitchMs = nowMs;
                    setStatus?.Invoke("ZONE", groupFarmEnabled ? $"Vào khu chung K{fixedZoneId}" : $"Chuyển khu cố định K{fixedZoneId}");
                    return true;
                }
                return false;
            }

            if (pendingManualZone >= 0 && pendingManualZone != TileMap.zoneID)
            {
                int dst = pendingManualZone;
                pendingManualZone = int.MinValue;
                if (GameOps.ChangeZone(dst)) { lastZoneSwitchMs = nowMs; setStatus?.Invoke("ZONE", $"Chuyển sang khu {dst}"); return true; }
                return false;
            }
            if (groupFarmEnabled)
            {
                pendingManualZone = int.MinValue;
                return false;
            }

            if (nowMs - ModHost.LastZoneListAt > 5000L)
            {
                if (nowMs - lastZoneReqMs >= 2500L && GameOps.RequestZoneList())
                {
                    lastZoneReqMs = nowMs;
                    botOpenedZonePanelUntilMs = nowMs + 6000L;
                }
                setStatus?.Invoke("ZONE", "Đang tải danh sách khu...");
                return true;
            }

            int curOthers = CountOtherPlayers(me);
            int bestZone = PickSafeBestZone(prof.MaxPlayersInZone, curOthers, forcedSwitch, surv, nowMs);
            if (ConsumeBotZonePanelClose(nowMs) && GameCanvas.panel != null && GameCanvas.panel.isShow && GameCanvas.panel.type == 3)
                GameCanvas.panel.hide();
            pendingManualZone = int.MinValue;
            if (bestZone >= 0 && GameOps.ChangeZone(bestZone))
            {
                if (blacklistOnSuccess && curOthers > 0)
                    surv?.MarkBossZone(TileMap.mapID, TileMap.zoneID, nowMs + 90_000L);
                lastZoneSwitchMs = nowMs;
                ResetNoExpTimer(nowMs);
                setStatus?.Invoke("ZONE", $"Đổi sang khu vắng K{bestZone}");
                return true;
            }
            if (!forcedSwitch) lastZoneSwitchMs = nowMs + 8000L;
            return false;
        }

        public void TickCombat(Char me, UpSmProfile prof, UpSmQuest quest, long nowMs, Action<string, string> setStatus, string customLabel = null, int forcedMobTemplateId = -1, bool hasThuHut = false)
        {
            if (me == null || prof == null || GameOps.IsDead || GameScr.instance?.mobCapcha != null) return;
            if (me.statusMe == 16 || GameOps.IsResetPointSettling(nowMs)) return;
            if (GameScr.isAutoPlay) GameScr.isAutoPlay = false;
            if (!ControlLease.TryAcquire(LeaseName, LeaseTier.Task, 1500, nowMs)) return;
            if (TileMap.mapID != lastCombatMapId || TileMap.zoneID != lastCombatZoneId)
            {
                lastCombatMapId = TileMap.mapID;
                lastCombatZoneId = TileMap.zoneID;
                lockedMobId = -1;
                lastSelectedSkillId = -1;
                lastAttackedMobId = -1;
                sameMobMissCount = 0;
                lagLootSkipUntil.Clear();
                lootFirstSeenAtMs.Clear();
                lootLastTryAtMs.Clear();
                lootTryCount.Clear();
                autoTuner.OnZoneChange();
            }
            hitWatchdog.SyncLocation(TileMap.mapID, TileMap.zoneID);

            // Ghi nhận server ACK thật nếu quái vừa đánh tụt HP hoặc chết (chống server nuốt đòn AIMD)
            if (lastAttackedMobId >= 0 && lastCombatAttackAtMs > 0 && lastHitConfirmAtMs < lastCombatAttackAtMs)
            {
                Mob prevM = FindMobById(lastAttackedMobId);
                if (prevM == null || prevM.isDie || prevM.hp <= 0 || (lastAttackedMobHp > 0 && prevM.hp < lastAttackedMobHp))
                    lastHitConfirmAtMs = nowMs;
            }

            if (prof.FreezeMobs && GameScr.vMob != null && hitWatchdog.WhiffHits < 3)
            {
                for (int i = 0; i < GameScr.vMob.size(); i++)
                {
                    Mob m = GameScr.vMob.elementAt(i) as Mob;
                    if (UpSmCombatHelper.IsMobAliveForCombat(m) && m.templateId != 0 && m.xFirst > 0 && m.yFirst > 0)
                    { m.x = m.xFirst; m.y = m.yFirst; }
                }
            }

            bool tdltActive = UpSmBuffAndFlag.IsTDLTActive();
            if (UpSmCombatHelper.TryCastSelectedComboBuff(me, prof, mSystem.currentTimeMillis(), nowMs)) return;
            Mob target = PickTargetMob(me, quest, nowMs, forcedMobTemplateId, tdltActive && prof.TeleToMobTDLT);

            // Nhặt đồ / vàng / ngọc rồng song song (không có Bùa Thu Hút phải blink/áp sát <=42px rồi mới gửi pickItem)
            bool hasMobNear = target != null && System.Math.Abs(me.cx - (target.xFirst > 0 ? target.xFirst : target.x)) <= 120;
            if (TryPickLootItem(me, prof, nowMs, tdltActive, hasThuHut, hasMobNear, out bool movedForLoot) && movedForLoot && !tdltActive)
                return;

            if (target == null)
            {
                autoTuner.ClearPendingPreserveConfirmed(lastHitConfirmAtMs);
                lockedMobId = -1;
                sameMobMissCount = 0;
                TargetMobName = "";
                setStatus?.Invoke("FARM", customLabel ?? "Chờ quái hồi sinh...");
                return;
            }
            lockedMobId = target.mobId;
            me.mobFocus = target;

            TargetMobName = target.getTemplate()?.name ?? $"Mob#{target.templateId}";
            long gameNowMs = mSystem.currentTimeMillis();
            bool allowSwitch = nowMs - lastSkillSwitchAtMs >= UpSmCombatHelper.SkillSwitchCooldownMs;
            Skill readySkill = UpSmCombatHelper.ChooseCombatSkill(
                me, prof, target, gameNowMs, hitWatchdog.WhiffHits,
                lastSelectedSkillId, allowSwitch, out Skill rangeSkill, out bool anyHasMp, autoTuner);
            Skill refSkill = readySkill ?? rangeSkill ?? me.myskill;
            if (refSkill?.template != null && !string.IsNullOrEmpty(refSkill.template.name))
                ActiveSkillName = refSkill.template.name;
            if (!anyHasMp)
            {
                autoTuner.ClearPendingPreserveConfirmed(lastHitConfirmAtMs);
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
            bool tdltStandStill = CanTdltStandStill(tdltActive, prof.TeleToMobTDLT,
                target.templateId, hitWatchdog.WhiffHits, dx, dy, rangeX, rangeY);

            // Chống kẹt quái ma: chỉ bỏ khi thực sự đứng sát <=48px + >=8 đòn liền không ACK + quá 3.5s (không xóa sống quái bay/xa khi TĐLT đứng im!)
            bool sameMob = lastAttackedMobId == target.mobId;
            if (!sameMob || (lastCombatAttackAtMs > 0 && lastHitConfirmAtMs >= lastCombatAttackAtMs))
                sameMobMissCount = 0;
            if (sameMob && sameMobMissCount >= 8 && nowMs - lastHitConfirmAtMs >= 3500L && dx <= 48 && dy <= 48)
            {
                target.isDie = true;
                target.status = 0;
                autoTuner.ClearPendingPreserveConfirmed(lastHitConfirmAtMs);
                autoTuner.ResetMissStreak();
                lockedMobId = -1;
                lastAttackedMobId = -1;
                sameMobMissCount = 0;
                if (PickTargetMob(me, quest, nowMs, forcedMobTemplateId, tdltActive && !GameOps.IsTdltBlinkPaused(nowMs)) == null && pendingManualZone == int.MinValue)
                    pendingManualZone = -1;
                return;
            }

            if (!tdltStandStill && (dx > rangeX || dy > rangeY))
            {
                bool tdltBlink = tdltActive && !GameOps.IsTdltBlinkPaused(nowMs);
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
                sameMobMissCount = 0;

                if (UpSmCombatHelper.ShouldSuspendCombatPhysics(isFly, anchorY, floorY))
                {
                    me.cvx = 0; me.cvy = 0; me.statusMe = 1;
                    GameOps.SuspendPhysicsFor(450L, nowMs);
                }
                dx = System.Math.Abs(me.cx - anchorX);
                dy = System.Math.Abs(me.cy - anchorY);
                if (dx > rangeX || dy > rangeY)
                {
                    autoTuner.ClearPendingPreserveConfirmed(lastHitConfirmAtMs);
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
            long effCd = autoTuner.ComputeCooldownMs(readySkill.template.id, readySkill.template.type, readySkill.coolDown);
            long minGap = willSwitch ? System.Math.Max(GameOps.MinSkillSwitchAttackGapMs, effCd) : System.Math.Max(220L, System.Math.Min(GameOps.MinGlobalAttackGapMs, effCd));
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
            bool hideAnim = prof.FastAttackNoAnim || tdltActive;
            if (hideAnim)
            {
                me.skillPaint = null;
                me.currentMovePoint = null;
            }
            MyVector targets = BuildAttackTargets(me, target, readySkill, quest, rangeX, rangeY, nowMs, tdltStandStill, forcedMobTemplateId);
            if (GameOps.AttackMobs(targets, showAnim: !hideAnim, minGapMs: minGap, staleHits: hitWatchdog.WhiffHits))
            {
                bool soloZone = CountOtherPlayers(me) == 0;
                bool inWarmup = nowMs - ModHost.LastMapLoadedAt < 2000L;
                long prevConf = autoTuner.ConfirmedHits;
                long prevMiss = autoTuner.MissedHits;
                autoTuner.OnAttackSent(nowMs, lastHitConfirmAtMs, effCd, soloZone, inWarmup);
                bool inAttackRange = System.Math.Abs(me.cx - anchorX) <= rangeX && System.Math.Abs(me.cy - anchorY) <= rangeY;
                if (sameMob && lastCombatAttackAtMs > 0)
                {
                    if (autoTuner.ConfirmedHits > prevConf) sameMobMissCount = 0;
                    else if (inAttackRange && autoTuner.MissedHits > prevMiss) sameMobMissCount++;
                }
                else sameMobMissCount = 0;

                totalHits++;
                lastCombatAttackAtMs = nowMs;
                lastAttackedMobId = target.mobId;
                lastAttackedMobHp = target.hp;
                hitTimestamps.Enqueue(nowMs);
                HitWatchdogAction wd = hitWatchdog.RecordAttack(target.mobId, target.hp, me.cPower, nowMs);
                if (!tdltStandStill && (hitWatchdog.WhiffHits == 3 || wd == HitWatchdogAction.ResyncMove))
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
            string modeSuffix = tdltStandStill ? " · TĐLT Đứng im" : "";
            setStatus?.Invoke("FARM", customLabel ?? $"Đánh {TargetMobName} ({target.hp} HP{modeSuffix})");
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

        /// <summary>Đánh dứt điểm từng con một ("đánh con nào ra con đó"): chỉ gửi đúng 1 mục tiêu primary để không rỉa lan nửa máu khắp map.</summary>
        private MyVector BuildAttackTargets(Char me, Mob primary, Skill skill, UpSmQuest quest, int rangeX, int rangeY, long nowMs, bool tdltWide = false, int forcedMobTemplateId = -1)
        {
            var targets = new MyVector();
            targets.addElement(primary);
            return targets;
        }

        private Mob PickTargetMob(Char me, UpSmQuest quest, long nowMs, int forcedMobTemplateId = -1, bool tdltBlink = false)
        {
            if (GameScr.vMob == null) return null;
            bool filter = forcedMobTemplateId < 0 && quest != null && (quest.PreferredMobTemplateIds != null || !string.IsNullOrEmpty(quest.PreferredMobKeyword));
            clusterScratch.Clear();
            var candidates = new List<Mob>(16);
            Mob lockedCand = null, fallback = null;
            int fbDist = int.MaxValue;
            for (int i = 0; i < GameScr.vMob.size(); i++)
            {
                Mob m = GameScr.vMob.elementAt(i) as Mob;
                if (!UpSmCombatHelper.IsMobAliveForCombat(m)) continue;
                if (forcedMobTemplateId >= 0 && m.templateId != forcedMobTemplateId) continue;
                if (filter && !quest.MatchesPreferredMob(m)) continue;
                int mx = m.xFirst > 0 ? m.xFirst : m.x;
                int my = m.yFirst > 0 ? m.yFirst : m.y;
                int d = System.Math.Abs(me.cx - mx) + System.Math.Abs(me.cy - my);
                if (hitWatchdog.IsBlacklisted(m.mobId, nowMs))
                {
                    if (d < fbDist) { fbDist = d; fallback = m; }
                    continue;
                }
                // Khóa cứng mục tiêu đang đánh tới khi server xác nhận chết (triệt để chống bỏ quái 1 máu)
                if (m.mobId == lockedMobId) { lockedCand = m; continue; }
                candidates.Add(m);
                clusterScratch.Add((mx, my));
            }
            if (lockedCand != null) return lockedCand;
            if (candidates.Count > 0)
            {
                // Ưu tiên Tier 0 (1 HP) -> Tier 1 (mất máu) -> Tier 2 (chọn cụm 2 pha chuẩn UpSmProCombatHelper.PickBestMob)
                Mob best = null;
                int bestTier = int.MaxValue;
                long bestScore = long.MinValue;
                for (int i = 0; i < candidates.Count; i++)
                {
                    Mob m = candidates[i];
                    int tier = GetMobPriorityTier(m.hp, m.maxHp);
                    int mx = m.xFirst > 0 ? m.xFirst : m.x;
                    int my = m.yFirst > 0 ? m.yFirst : m.y;
                    int dx = System.Math.Abs(me.cx - mx);
                    int dy = System.Math.Abs(me.cy - my);
                    int dist = dx + dy;
                    int cluster = UpSmCombatHelper.CountMobNeighbors(mx, my, 96, 64, clusterScratch);
                    long score = tier < 2
                        ? -dist
                        : ((dx <= 64 && dy <= 52 ? 100_000L + cluster * 500L : cluster * (tdltBlink ? 320L : 90L)) - dist);
                    if (tier < bestTier || (tier == bestTier && score > bestScore))
                    {
                        bestTier = tier;
                        bestScore = score;
                        best = m;
                    }
                }
                if (best != null) return best;
            }
            if (fallback != null) return fallback;
            if (forcedMobTemplateId < 0 && filter && !quest.StrictPreferredMob) return GameOps.FindNearestAliveMob();
            return null;
        }

        private static Mob FindMobById(int mobId)
        {
            if (GameScr.vMob == null) return null;
            for (int i = 0; i < GameScr.vMob.size(); i++)
                if (GameScr.vMob.elementAt(i) is Mob m && m.mobId == mobId) return m;
            return null;
        }

        private bool TryPickLootItem(Char me, UpSmProfile prof, long nowMs, bool tdltActive, bool hasThuHut, bool hasMobNear, out bool movedForLoot)
        {
            movedForLoot = false;
            if (GameScr.vItemMap == null) return false;
            if (lagLootSkipUntil.Count > 64) lagLootSkipUntil.Clear();
            if (lootFirstSeenAtMs.Count > 128) lootFirstSeenAtMs.Clear();
            if (lootLastTryAtMs.Count > 128) lootLastTryAtMs.Clear();
            if (lootTryCount.Count > 128) lootTryCount.Clear();
            bool bagFull = GameOps.IsBagFull();
            bool canTdltBlink = tdltActive && !GameOps.IsTdltBlinkPaused(nowMs);
            ItemMap best = null;
            int bestPrio = 0, bestOwn = -1, bestDist = int.MaxValue, bestX = 0, bestY = 0, bestTries = 0;
            for (int i = 0; i < GameScr.vItemMap.size(); i++)
            {
                if (!(GameScr.vItemMap.elementAt(i) is ItemMap it) || it.template == null || it.status == 2) continue;
                if (lagLootSkipUntil.TryGetValue(it.itemMapID, out long skipUntil) && nowMs < skipUntil) continue;
                if (lootLastTryAtMs.TryGetValue(it.itemMapID, out long lastTry) && nowMs - lastTry < 450L) continue;
                if (!lootFirstSeenAtMs.TryGetValue(it.itemMapID, out long firstSeen))
                    lootFirstSeenAtMs[it.itemMapID] = firstSeen = nowMs;
                if (!UpSmCombatHelper.IsLootOwnerAccessiblePure(it.playerId, me.charID, nowMs - firstSeen)) continue;
                int prio = UpSmCombatHelper.ClassifyLootPriorityPure(
                    bagFull, prof.PickAll, prof.AutoDropItems, prof.DropItemIDs, prof.PickItemIDs,
                    it.template.id, it.template.type, it.playerId);
                if (prio <= 0) continue;
                int ix = it.xEnd > 0 ? it.xEnd : it.x;
                int iy = it.yEnd > 0 ? it.yEnd : it.y;
                int dist = System.Math.Abs(me.cx - ix) + System.Math.Abs(me.cy - iy);
                int maxDist = tdltActive || !hasMobNear ? 10_000 : (prio >= 3 ? 700 : 180);
                if (dist > maxDist) continue;
                int ownRank = (it.playerId == me.charID || it.playerId == -me.charID || it.playerId == -1 || it.playerId == 0) ? 1 : 0;
                int tries = lootTryCount.TryGetValue(it.itemMapID, out int tc) ? tc : 0;
                if (prio > bestPrio || (prio == bestPrio && (ownRank > bestOwn || (ownRank == bestOwn && dist < bestDist))))
                { best = it; bestPrio = prio; bestOwn = ownRank; bestDist = dist; bestX = ix; bestY = iy; bestTries = tries; }
            }
            if (best == null) return false;
            int dxLoot = System.Math.Abs(me.cx - bestX);
            int dyLoot = System.Math.Abs(me.cy - bestY);
            bool directPick = UpSmCombatHelper.ShouldTryRemoteLootPickPure(tdltActive, hasThuHut, dxLoot, dyLoot, bestTries);
            if (!directPick)
            {
                if (canTdltBlink && ActionGate.CooldownRemainingMs(ActionChannel.Item, nowMs) > 0) return false;
                (int pickY, bool snap) = UpSmCombatHelper.ComputeLootPickY(bestY, GameOps.FindFloorY(bestX, bestY));
                if (canTdltBlink) GameOps.InstantBlinkTo(bestX, pickY, snapFloor: snap);
                else GameOps.TeleportTo(bestX, pickY, snapFloor: snap, maxHopPx: 108);
                movedForLoot = true;
                if (System.Math.Abs(me.cx - bestX) > 60 || System.Math.Abs(me.cy - bestY) > 65) return true;
            }
            if (!ActionGate.TryPass(ActionChannel.Item, nowMs)) return movedForLoot;
            if (me.cx != me.cxSend || me.cy != me.cySend) Service.gI().charMove();
            lootLastTryAtMs[best.itemMapID] = nowMs;
            int nextTries = bestTries + 1;
            lootTryCount[best.itemMapID] = nextTries;
            if (nextTries >= 6) { lagLootSkipUntil[best.itemMapID] = nowMs + 10_000L; lootTryCount[best.itemMapID] = 0; }
            Service.gI().pickItem(best.itemMapID);
            return true;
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
    }
}
