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
        private int zoneReqAttempts;
        private readonly List<(int x, int y)> clusterScratch = new List<(int x, int y)>(16);
        private readonly Queue<long> hitTimestamps = new Queue<long>(128);
        private readonly UpSmHitWatchdog hitWatchdog = new UpSmHitWatchdog();
        private readonly UpSmAutoTuner autoTuner = new UpSmAutoTuner();
        private readonly UpSmLootPick lootPick = new UpSmLootPick();
        private long lastHitConfirmAtMs;
        private int lastAttackedMobId = -1;
        private long lastAttackedMobHp = -1;
        private int sameMobMissCount;
        private long mapEnteredAtMs;
        private long emptyMobSinceMs;
        private bool emptyMobResyncSent;
        private bool zoneBouncePinned;
        private int blacklistedZonesMapId = -1;
        private readonly HashSet<int> blacklistedZoneIds = new HashSet<int>();
        private long lastAirMoveAtMs;
        private int lastAirX = int.MinValue;
        private int lastAirY = int.MinValue;
        private int hoverDir = UpSmCombatHelper.HoverKeepPx;
        private long lastQuestProgSig;
        private long lastQuestProgAtMs;
        private readonly ApproachEscState approachEsc = new ApproachEscState();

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
        public int PickTxCount => lootPick.PickTxCount;
        public int MobBlacklistCount => hitWatchdog.BlacklistCount;
        public bool HasPendingForceStoreOrSell => pendingForceStore || pendingForceSell;
        public UpSmLootPick SharedLoot => lootPick;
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
            // Chỉ SM thật mới reset watchdog NoExp (chặn TĐLT cộng TN thụ động làm treo khu ma hàng giờ!)
            bool realGain = me.cPower > lastPowerObserved || (me.cPower >= 40_000_000_000L && me.cTiemNang > lastTnObserved);
            if (realGain)
            { lastExpAtMs = nowMs; lastHitConfirmAtMs = nowMs; lastPowerObserved = me.cPower; lastTnObserved = me.cTiemNang; }
            else if (me.cTiemNang < lastTnObserved) lastTnObserved = me.cTiemNang;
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

        public void ClearStaleAutoZoneOnMapChange(long enteredAtMs = 0)
        {
            if (enteredAtMs > 0) mapEnteredAtMs = enteredAtMs;
            if (pendingManualZone == -1) pendingManualZone = int.MinValue;
            emptyMobSinceMs = 0; emptyMobResyncSent = false;
        }

        public static bool ShouldRestartHomeStuckPure(int taskId, int mapId, int homeMapId, int noExpSec, int configuredRestartSec)
            => taskId >= 1 && mapId == homeMapId && configuredRestartSec > 30 && noExpSec >= System.Math.Max(120, configuredRestartSec);

        public bool ProcessPendingZoneSwitch(Char me, UpSmProfile prof, UpSmSurvival surv, long nowMs, Action<string, string> setStatus,
            string zoneMode = "", int fixedZoneId = -1, bool groupFarmEnabled = false, bool groupZonePinned = false)
        {
            if (me == null || prof == null || GameScr.instance?.mobCapcha != null) return false;
            int tid = UpSmQuest.GetCurrentTaskId(me);
            if (!ShouldRunZoneWatchdog(tid, TileMap.mapID, me.cgender + 21, TileMap.isTrainingMap())) return false;

            bool pinned = groupFarmEnabled && zoneMode == "fixed" && fixedZoneId >= 0 && groupZonePinned;
            SyncZoneBounceGuards(surv, zoneMode, groupFarmEnabled, nowMs);
            bool blacklisted = !pinned && surv != null && surv.IsZoneBlacklisted(TileMap.mapID, TileMap.zoneID, nowMs);
            if (pendingManualZone == int.MinValue && !blacklisted) return false;
            return ExecuteZoneSwitchStep(me, prof, surv, zoneMode, fixedZoneId, forcedSwitch: true, nowMs, setStatus, groupFarmEnabled, groupZonePinned: groupZonePinned);
        }

        public bool HandleZoneManagement(Char me, UpSmProfile prof, UpSmSurvival surv,
            string zoneMode, int fixedZoneId, long nowMs, Action<string, string> setStatus, Win32Host host, UpSmBridge bridge,
            bool groupFarmEnabled = false, bool groupZonePinned = false, long mapEnteredAtMs = 0L, bool inQuestCombat = false)
        {
            if (me == null || prof == null || GameScr.instance?.mobCapcha != null) return false;
            int tid = UpSmQuest.GetCurrentTaskId(me);
            if (!ShouldRunZoneWatchdog(tid, TileMap.mapID, me.cgender + 21, TileMap.isTrainingMap())) return false;

            // Watchdog không nhảy Tiềm năng -> restart mềm sau NoExpRestartSec (có grace 45s sau khi vừa chuyển map xuyên hành tinh)
            int noExpSec = GetLastExpSec(nowMs);
            bool mapGraceReady = mapEnteredAtMs <= 0L || (nowMs - mapEnteredAtMs) >= 45_000L;
            int effectiveRestartSec = tid == 1 && prof.NoExpRestartSec > 30
                ? System.Math.Min(90, prof.NoExpRestartSec)
                : prof.NoExpRestartSec;
            if (effectiveRestartSec > 30 && noExpSec >= effectiveRestartSec && mapGraceReady)
            {
                bridge?.SendEvent("stuck", $"Không nhảy TN {noExpSec}s tại map {TileMap.mapID} K{TileMap.zoneID} -> thoát tab mở lại");
                host?.RequestQuit();
                return true;
            }

            if (tid < 2 && pendingManualZone == int.MinValue) return false;

            int curOthers = CountOtherPlayers(me);
            bool questStallSwitch = false;
            if (inQuestCombat)
            {
                long qSig = ((long)(TileMap.mapID & 0xFFFF) << 40) | ((long)(TileMap.zoneID & 0xFF) << 32)
                    | ((long)(tid & 0xFF) << 24) | ((long)(UpSmQuest.GetCurrentTaskIndex(me) & 0xFF) << 16)
                    | ((long)((me.taskMaint?.count ?? 0) & 0xFFFF));
                if (qSig != lastQuestProgSig || lastQuestProgAtMs <= 0L) { lastQuestProgSig = qSig; lastQuestProgAtMs = nowMs; }
                questStallSwitch = UpSmCombatHelper.ShouldSwitchZoneForQuestKillStall(groupFarmEnabled, zoneMode, true, curOthers, nowMs - lastQuestProgAtMs);
            }
            else lastQuestProgAtMs = 0L;

            bool pinned = groupFarmEnabled && zoneMode == "fixed" && fixedZoneId >= 0 && groupZonePinned;
            SyncZoneBounceGuards(surv, zoneMode, groupFarmEnabled, nowMs);
            bool noExpSwitch = !groupFarmEnabled && zoneMode != "fixed" && prof.NoExpSwitchSec > 10 && noExpSec >= prof.NoExpSwitchSec
                && (lastZoneSwitchMs <= 0L || nowMs - lastZoneSwitchMs >= prof.NoExpSwitchSec * 1000L);
            bool forcedSwitch = pendingManualZone != int.MinValue
                || (!pinned && surv.IsZoneBlacklisted(TileMap.mapID, TileMap.zoneID, nowMs))
                || (zoneMode == "fixed" && fixedZoneId >= 0 && TileMap.zoneID != fixedZoneId && !surv.IsZoneBlacklisted(TileMap.mapID, fixedZoneId, nowMs))
                || noExpSwitch || questStallSwitch;
            bool crowded = !groupFarmEnabled && zoneMode != "fixed" && UpSmCombatHelper.ShouldCrowdSwitchZone(prof.MaxPlayersInZone, curOthers);

            if (!forcedSwitch && !crowded) return false;
            return ExecuteZoneSwitchStep(me, prof, surv, zoneMode, fixedZoneId, forcedSwitch, nowMs, setStatus, groupFarmEnabled, blacklistOnSuccess: noExpSwitch || questStallSwitch, groupZonePinned: groupZonePinned);
        }

        private bool ExecuteZoneSwitchStep(Char me, UpSmProfile prof, UpSmSurvival surv, string zoneMode, int fixedZoneId, bool forcedSwitch, long nowMs, Action<string, string> setStatus, bool groupFarmEnabled = false, bool blacklistOnSuccess = false, bool groupZonePinned = false)
        {
            bool pinned = groupFarmEnabled && zoneMode == "fixed" && fixedZoneId >= 0 && groupZonePinned;
            SyncZoneBounceGuards(surv, zoneMode, groupFarmEnabled, nowMs);
            bool curBlacklisted = !pinned && surv != null && surv.IsZoneBlacklisted(TileMap.mapID, TileMap.zoneID, nowMs);
            if (pendingManualZone >= 0 && pendingManualZone == TileMap.zoneID)
            {
                pendingManualZone = int.MinValue;
                if (!curBlacklisted) return false;
            }
            if ((mapEnteredAtMs > 0 && nowMs - mapEnteredAtMs < 1800L) || nowMs - lastZoneSwitchMs < 4000L) return false;

            // Khi đang Up cùng nhau / Khu cố định: nhảy vào đúng fixedZoneId (chỉ trừ khi khu đó đang bị khóa Boss Broly ở chế độ solo)
            if (zoneMode == "fixed" && fixedZoneId >= 0 && !curBlacklisted && (surv == null || !surv.IsZoneBlacklisted(TileMap.mapID, fixedZoneId, nowMs)))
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
                if (zoneReqAttempts >= 2 && nowMs - lastZoneReqMs >= 2500L)
                {
                    zoneReqAttempts = 0;
                    pendingManualZone = int.MinValue;
                    if (forcedSwitch)
                    {
                        int nextZ = UpSmCombatHelper.PickFallbackUnblacklistedZone(TileMap.zoneID, z => surv != null && surv.IsZoneBlacklisted(TileMap.mapID, z, nowMs));
                        if (GameOps.ChangeZone(nextZ))
                        {
                            lastZoneSwitchMs = nowMs;
                            setStatus?.Invoke("ZONE", $"Chuyển thẳng sang khu K{nextZ}");
                            return true;
                        }
                    }
                    lastZoneSwitchMs = nowMs + 56_000L;
                    return false;
                }
                if (nowMs - lastZoneReqMs >= 2500L && GameOps.RequestZoneList())
                {
                    lastZoneReqMs = nowMs;
                    zoneReqAttempts++;
                    botOpenedZonePanelUntilMs = nowMs + 6000L;
                }
                setStatus?.Invoke("ZONE", "Đang tải danh sách khu...");
                return true;
            }
            zoneReqAttempts = 0;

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
                lastQuestProgAtMs = nowMs;
                setStatus?.Invoke("ZONE", $"Đổi sang khu vắng K{bestZone}");
                return true;
            }
            if (!forcedSwitch) lastZoneSwitchMs = nowMs + 56_000L;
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
                approachEsc.Reset();
                lastSelectedSkillId = -1;
                lastAttackedMobId = -1;
                sameMobMissCount = 0;
                emptyMobSinceMs = 0;
                emptyMobResyncSent = false;
                lastAirMoveAtMs = 0;
                lastAirX = int.MinValue;
                lastAirY = int.MinValue;
                lootPick.Clear();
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

            // 1 bộ nhặt đồ duy nhất 2-tick: cấm tuyệt đối gộp charMove + pickItem + attack trong 1 tick (kể cả khi có TĐLT!)
            bool hasMobNear = target != null && System.Math.Abs(me.cx - (target.xFirst > 0 ? target.xFirst : target.x)) <= 120;
            LootStepResult lootRes = lootPick.TickCombatLoot(me, prof, nowMs, tdltActive, hasThuHut, hasMobNear);
            if (UpSmLootPick.IsBusy(lootRes))
            {
                setStatus?.Invoke("FARM", customLabel ?? (lootRes == LootStepResult.Moved ? "Áp sát nhặt vật phẩm..." : "Nhặt vật phẩm..."));
                return;
            }

            if (target == null)
            {
                autoTuner.ClearPendingPreserveConfirmed(lastHitConfirmAtMs);
                lockedMobId = -1;
                sameMobMissCount = 0;
                TargetMobName = "";
                bool noFilter = forcedMobTemplateId < 0 && (quest.PreferredMobTemplateIds == null || quest.PreferredMobTemplateIds.Length == 0) && string.IsNullOrEmpty(quest.PreferredMobKeyword);
                if (noFilter && GameScr.vMob != null && GameScr.vMob.size() > 0)
                {
                    if (emptyMobSinceMs == 0) emptyMobSinceMs = nowMs;
                    long emptyMs = nowMs - emptyMobSinceMs;
                    if (emptyMs >= 22_000L && !emptyMobResyncSent) { emptyMobResyncSent = true; Service.gI().finishLoadMap(); }
                    else if (emptyMs >= 38_000L && nowMs - lastZoneSwitchMs >= 10_000L)
                    {
                        emptyMobSinceMs = nowMs; emptyMobResyncSent = false;
                        int bz = ResolveSafeBounceZone(prof);
                        if (bz >= 0 && GameOps.ChangeZone(bz)) { lastZoneSwitchMs = nowMs; setStatus?.Invoke("ZONE", $"Resync khu K{bz} (quái kẹt không hồi sinh)..."); return; }
                    }
                }
                setStatus?.Invoke("FARM", customLabel ?? "Chờ quái hồi sinh...");
                return;
            }
            emptyMobSinceMs = 0;
            emptyMobResyncSent = false;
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
            int effRangeY = UpSmCombatHelper.ComputeEffectiveVerticalRange(rangeY, isFly);
            bool tdltStandStill = UpSmCombatHelper.CanTdltStandStillForMob(tdltActive, prof.TeleToMobTDLT,
                target.templateId, isFly, hitWatchdog.WhiffHits, dx, dy, rangeX, rangeY);

            // Server-Authoritative State (Luật 14): CẤM gán `target.isDie = true / status = 0` ngoài Controller.cs!
            // Hụt đòn -> resync về tọa độ thật (target.x, target.y), quá 8 đòn -> blacklist tạm trong HitWatchdog + đổi khu.
            bool sameMob = lastAttackedMobId == target.mobId;
            if (!sameMob || (lastCombatAttackAtMs > 0 && lastHitConfirmAtMs >= lastCombatAttackAtMs))
                sameMobMissCount = 0;
            if (sameMob && sameMobMissCount == 5 && nowMs - lastHitConfirmAtMs >= 2500L)
            {
                int rStandX = isFly ? UpSmCombatHelper.ComputeFlyingStandX(me.cx, target.x, TileMap.pxw, flipSide: true) : target.x;
                int rFloorY = GameOps.FindFloorY(rStandX, target.y);
                int rStandY = UpSmCombatHelper.ComputeCombatStandY(target.y, rFloorY, isFly);
                bool rSnap = !isFly && rStandY == rFloorY;
                if (readySkill != null) { lastSelectedSkillId = -1; GameOps.SelectSkillDirect(readySkill, nowMs, force: true); }
                if (tdltActive && !GameOps.IsTdltBlinkPaused(nowMs))
                    GameOps.InstantBlinkTo(rStandX, rStandY, snapFloor: rSnap);
                else
                    GameOps.MoveToward(rStandX, rStandY, rSnap ? 96 : GameOps.AirGlideStepPx, snapFloor: rSnap, exact: true);
                sameMobMissCount = 6;
                setStatus?.Invoke("FARM", customLabel ?? $"Đồng bộ vị trí {TargetMobName}");
                return;
            }
            if (sameMob && sameMobMissCount >= 8 && nowMs - lastHitConfirmAtMs >= 4000L)
            {
                hitWatchdog.BlacklistMob(target.mobId, nowMs, 12_000L);
                autoTuner.ClearPendingPreserveConfirmed(lastHitConfirmAtMs);
                autoTuner.ResetMissStreak();
                lockedMobId = -1;
                lastAttackedMobId = -1;
                sameMobMissCount = 0;
                if (!HasNonBlacklistedAliveMob(me, quest, nowMs, forcedMobTemplateId) && pendingManualZone == int.MinValue)
                    pendingManualZone = -1;
                setStatus?.Invoke("FARM", customLabel ?? $"Tạm né {TargetMobName} (đợi resync/đổi khu)");
                return;
            }

            if (!tdltStandStill && (dx > rangeX || dy > effRangeY))
            {
                bool tdltBlink = tdltActive && !GameOps.IsTdltBlinkPaused(nowMs);
                if (tdltBlink && (readySkill == null || nowMs - lastCombatAttackAtMs < 290L))
                {
                    setStatus?.Invoke("FARM", customLabel ?? $"Đánh {TargetMobName} ({target.hp} HP)");
                    return;
                }
                int standX = isFly
                    ? UpSmCombatHelper.ComputeFlyingStandX(me.cx, anchorX, TileMap.pxw)
                    : (tdltBlink && hitWatchdog.WhiffHits >= 1
                        ? anchorX
                        : ComputeClusterStandXForMob(target, anchorX, anchorY, rangeX, rangeY, quest, nowMs));
                int floorY = GameOps.FindFloorY(standX, anchorY);
                int standY = UpSmCombatHelper.ComputeCombatStandY(anchorY, floorY, isFly);
                bool snapFloor = !isFly && standY == floorY;
                if (tdltBlink)
                {
                    GameOps.InstantBlinkTo(standX, standY, snapFloor: snapFloor);
                }
                else
                {
                    int distM = System.Math.Abs(me.cx - standX) + System.Math.Abs(me.cy - standY);
                    var mode = approachEsc.Evaluate(target.mobId, distM, GameOps.ResetPointCountOnMap, nowMs);
                    if (mode == ApproachMode.Ground)
                    {
                        if (isFly)
                        {
                            bool curAir = !TileMap.isInAirMap() && !TileMap.tileTypeAt(me.cx, me.cy, TileMap.T_TOP);
                            int gfy = GameOps.FindFloorY(standX, me.cy);
                            if (!curAir && System.Math.Abs(me.cx - standX) > 48 && gfy <= me.cy + 48)
                                GameOps.MoveToward(standX, gfy, 72, snapFloor: true);
                            else
                                GameOps.MoveToward(standX, standY, GameOps.AirGlideStepPx, snapFloor: false, exact: true);
                        }
                        else GameOps.MoveToward(standX, standY, 96, snapFloor: snapFloor);
                    }
                    else if (mode == ApproachMode.FlyOver) GameOps.FlyOverStep(standX, standY, ref approachEsc.TopY, nowMs);
                    else { hitWatchdog.BlacklistMob(target.mobId, nowMs, 45_000L); lockedMobId = -1; approachEsc.Reset(); setStatus?.Invoke("FARM", $"Bỏ qua {TargetMobName} (kẹt địa hình)"); return; }
                }
                sameMobMissCount = 0;

                if (UpSmCombatHelper.ShouldSuspendCombatPhysics(isFly, anchorY, floorY))
                {
                    me.cvx = 0; me.cvy = 0; me.statusMe = 1;
                    GameOps.SuspendPhysicsFor(450L, nowMs);
                }
                dx = System.Math.Abs(me.cx - anchorX);
                dy = System.Math.Abs(me.cy - anchorY);
                if (dx > rangeX || dy > effRangeY)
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

            // Chống TeaMobi RESET_POINT khi treo trên không > 3.5s (khớp ModTrain hoverKeep ±4px / 2.5s)
            bool isAirborneNow = !TileMap.isInAirMap() && TileMap.pxh > 48
                && !TileMap.tileTypeAt(me.cx, me.cy, TileMap.T_TOP)
                && me.cy < GameOps.FindFloorY(me.cx, me.cy) - 12;
            if (!isAirborneNow || me.cx != lastAirX || me.cy != lastAirY || lastAirMoveAtMs <= 0)
            {
                lastAirX = me.cx;
                lastAirY = me.cy;
                lastAirMoveAtMs = isAirborneNow ? nowMs : 0;
            }
            else if (UpSmCombatHelper.ShouldHoverKeepNudge(true, me.cx, me.cy, lastAirX, lastAirY, lastAirMoveAtMs, nowMs))
            {
                if (GameOps.AirHoverNudge(hoverDir, nowMs))
                {
                    hoverDir = -hoverDir;
                    lastAirX = me.cx;
                    lastAirY = me.cy;
                    lastAirMoveAtMs = nowMs;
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
                bool inAttackRange = System.Math.Abs(me.cx - anchorX) <= rangeX && System.Math.Abs(me.cy - anchorY) <= effRangeY;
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
                    int rStandX = isFly ? UpSmCombatHelper.ComputeFlyingStandX(me.cx, target.x, TileMap.pxw, flipSide: true) : target.x;
                    int rFloorY = GameOps.FindFloorY(rStandX, target.y);
                    int rStandY = UpSmCombatHelper.ComputeCombatStandY(target.y, rFloorY, isFly);
                    bool rSnap = !isFly && rStandY == rFloorY;
                    if (tdltActive && !GameOps.IsTdltBlinkPaused(nowMs))
                        GameOps.InstantBlinkTo(rStandX, rStandY, snapFloor: rSnap);
                    else
                        GameOps.MoveToward(rStandX, rStandY, rSnap ? 96 : GameOps.AirGlideStepPx, snapFloor: rSnap, exact: true);
                }
                else if (wd == HitWatchdogAction.SkipMob)
                {
                    hitWatchdog.BlacklistMob(target.mobId, nowMs, 12_000L);
                    lockedMobId = -1;
                    lastAttackedMobId = -1;
                    sameMobMissCount = 0;
                    if (!HasNonBlacklistedAliveMob(me, quest, nowMs, forcedMobTemplateId) && pendingManualZone == int.MinValue)
                        pendingManualZone = -1;
                }
                else if (wd == HitWatchdogAction.SwitchZone && pendingManualZone == int.MinValue)
                    pendingManualZone = -1;
            }
            string modeSuffix = tdltStandStill ? " · TĐLT Đứng im" : "";
            setStatus?.Invoke("FARM", customLabel != null
                ? $"{customLabel} · {TargetMobName} ({target.hp}/{target.maxHp} HP)"
                : $"Đánh {TargetMobName} ({target.hp} HP{modeSuffix})");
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

        private bool HasNonBlacklistedAliveMob(Char me, UpSmQuest quest, long nowMs, int forcedMobTemplateId = -1)
        {
            if (GameScr.vMob == null || me == null) return false;
            bool filter = forcedMobTemplateId < 0 && quest != null && (quest.PreferredMobTemplateIds != null || !string.IsNullOrEmpty(quest.PreferredMobKeyword));
            for (int i = 0; i < GameScr.vMob.size(); i++)
            {
                Mob m = GameScr.vMob.elementAt(i) as Mob;
                if (!UpSmCombatHelper.IsMobAliveForCombat(m)) continue;
                if (forcedMobTemplateId >= 0 && m.templateId != forcedMobTemplateId) continue;
                if (filter && !quest.MatchesPreferredMob(m)) continue;
                if (UpSmCombatHelper.ShouldSkipSuperMob(m.levelBoss, me.cHPFull)) continue;
                if (hitWatchdog.IsBlacklisted(m.mobId, nowMs)) continue;
                return true;
            }
            return false;
        }

        private Mob PickTargetMob(Char me, UpSmQuest quest, long nowMs, int forcedMobTemplateId = -1, bool tdltBlink = false)
        {
            if (GameScr.vMob == null) return null;
            bool filter = forcedMobTemplateId < 0 && quest != null && (quest.PreferredMobTemplateIds != null || !string.IsNullOrEmpty(quest.PreferredMobKeyword));
            clusterScratch.Clear();
            var candidates = new List<Mob>(16);
            Mob lockedCand = null, fallback = null, superFallback = null;
            int fbDist = int.MaxValue, sfDist = int.MaxValue;
            for (int i = 0; i < GameScr.vMob.size(); i++)
            {
                Mob m = GameScr.vMob.elementAt(i) as Mob;
                if (!UpSmCombatHelper.IsMobAliveForCombat(m)) continue;
                if (forcedMobTemplateId >= 0 && m.templateId != forcedMobTemplateId) continue;
                if (filter && !quest.MatchesPreferredMob(m)) continue;
                int mx = m.xFirst > 0 ? m.xFirst : m.x;
                int my = m.yFirst > 0 ? m.yFirst : m.y;
                int d = System.Math.Abs(me.cx - mx) + System.Math.Abs(me.cy - my);
                if (UpSmCombatHelper.ShouldSkipSuperMob(m.levelBoss, me.cHPFull))
                {
                    if (d < sfDist) { sfDist = d; superFallback = m; }
                    continue;
                }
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
            if (superFallback != null) return superFallback;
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
            int seed = (GameOps.Me?.charID ?? 0) ^ (int)(nowMs / 10_000L);
            return UpSmCombatHelper.PickSafeBestZoneSeededPure(TileMap.zoneID, maxPlayers, curOthers, forcedSwitch, list, seed);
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
