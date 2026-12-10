using System;
using System.Collections.Generic;
using Mod.Core;
using ModKit;

namespace Mod.UpSm
{
    public enum LootStepResult
    {
        Idle = 0,
        Moved = 1,
        WaitingToPick = 2,
        Picked = 3,
        Holding = 4
    }

    public readonly struct LootKey : IEquatable<LootKey>
    {
        public readonly int ItemMapId;
        public readonly int TemplateId;
        public readonly int X;
        public readonly int Y;

        public LootKey(int itemMapId, int templateId, int x, int y)
        {
            ItemMapId = itemMapId;
            TemplateId = templateId;
            X = x;
            Y = y;
        }

        public bool Equals(LootKey other)
            => ItemMapId == other.ItemMapId && TemplateId == other.TemplateId && X == other.X && Y == other.Y;

        public override bool Equals(object obj) => obj is LootKey other && Equals(other);
        public override int GetHashCode() => HashCode.Combine(ItemMapId, TemplateId, X, Y);
    }

    /// <summary>
    /// 1 bộ nhặt đồ duy nhất (SSOT) dùng chung cho combat, quest, daily, clan_create, survival — mirror 1-1 `loot_pick.rs`:
    /// - Tầm nhặt gần `dx <= 36`, `dy <= 16` tới `pickY` (`<= 24` tới `itemY`), khớp chuẩn `GameScr.cs:4328` (`<= 40px`).
    /// - Chỉ hút xa khi thực sự có Bùa Thu Hút (`hasThuHut == true`); cấm hút xa giả theo TĐLT.
    /// - Tách tuyệt đối `charMove` (Tick N -> `Moved`) và `pickItem` (Tick N+1 -> `Picked` + giữ vị trí chờ xác nhận `-20`).
    /// - Dùng khóa `(itemMapID, templateId, xEnd, yEnd)` chống TeaMobi tái sử dụng `itemMapID`.
    /// </summary>
    public sealed class UpSmLootPick
    {
        public const int ClosePickDx = 36;
        public const int ClosePickDy = 20;
        public const int ClosePickRawDy = 28;
        public const int GoldCombatMaxDist = 700;
        public const long PostMoveSettleMs = 100L;
        public const long PostBlinkSettleMs = 220L;
        public const long PostPickHoldMs = 450L;
        private const int MaxKeyEntries = 128;

        private readonly Dictionary<LootKey, long> skipUntil = new Dictionary<LootKey, long>(32);
        private readonly Dictionary<LootKey, int> failCycles = new Dictionary<LootKey, int>(32);
        private readonly Dictionary<LootKey, long> firstSeenMs = new Dictionary<LootKey, long>(64);
        private readonly Dictionary<LootKey, long> lastTryMs = new Dictionary<LootKey, long>(64);
        private readonly Dictionary<LootKey, int> tryCount = new Dictionary<LootKey, int>(64);
        private bool hasPendingKey;
        private LootKey pendingKey;
        private long pendingHoldUntilMs;
        private long lastApproachMs;
        private bool lastApproachLongBlink;
        private long lastPickMs;

        public int PickTxCount { get; private set; }

        public static bool IsBusy(LootStepResult r) => r != LootStepResult.Idle;

        public static (int x, int y) ItemRestPos(ItemMap it)
            => (it.xEnd > 0 ? it.xEnd : it.x, it.yEnd > 0 ? it.yEnd : it.y);

        public static LootKey MakeKey(ItemMap it)
        {
            var (ix, iy) = ItemRestPos(it);
            return new LootKey(it.itemMapID, it.template?.id ?? -1, ix, iy);
        }

        public static bool IsInClosePickRange(int cx, int cy, int itemX, int itemY, int pickY)
            => System.Math.Abs(cx - itemX) <= ClosePickDx
                && System.Math.Abs(cy - pickY) <= ClosePickDy
                && System.Math.Abs(cy - itemY) <= ClosePickRawDy;

        public void Clear()
        {
            skipUntil.Clear();
            failCycles.Clear();
            firstSeenMs.Clear();
            lastTryMs.Clear();
            tryCount.Clear();
            hasPendingKey = false;
            pendingHoldUntilMs = 0;
            lastApproachMs = 0;
            lastApproachLongBlink = false;
        }

        public bool IsSkipped(LootKey key, long nowMs)
            => skipUntil.TryGetValue(key, out long until) && nowMs < until;

        private void TrimBounds()
        {
            if (skipUntil.Count > MaxKeyEntries) { skipUntil.Clear(); failCycles.Clear(); }
            if (firstSeenMs.Count > MaxKeyEntries) firstSeenMs.Clear();
            if (lastTryMs.Count > MaxKeyEntries) lastTryMs.Clear();
            if (tryCount.Count > MaxKeyEntries) tryCount.Clear();
        }

        private bool CheckActiveHold(long nowMs)
        {
            if (!hasPendingKey) return false;
            if (nowMs >= pendingHoldUntilMs || !IsKeyStillPresent(pendingKey))
            {
                hasPendingKey = false;
                pendingHoldUntilMs = 0;
                return false;
            }
            return true;
        }

        private static bool IsKeyStillPresent(LootKey key)
        {
            if (GameScr.vItemMap == null) return false;
            for (int i = 0; i < GameScr.vItemMap.size(); i++)
            {
                if (GameScr.vItemMap.elementAt(i) is ItemMap it && it.status != 2 && MakeKey(it).Equals(key))
                    return true;
            }
            return false;
        }

        public LootStepResult StepPickItem(
            Char me, ItemMap item, long nowMs,
            bool allowTdltBlink, bool hasThuHut,
            int hopPx, long pickGapMs, long holdMs, int maxTries, long blacklistMs)
        {
            if (me == null || item == null) return LootStepResult.Idle;
            TrimBounds();
            LootKey key = MakeKey(item);
            if (CheckActiveHold(nowMs)) return LootStepResult.Holding;

            var (ix, iy) = ItemRestPos(item);
            int floorY = GameOps.FindFloorY(ix, iy);
            (int pickY, bool snap) = UpSmCombatHelper.ComputeLootPickY(iy, floorY);
            bool inClose = IsInClosePickRange(me.cx, me.cy, ix, iy, pickY);

            // Tick N: Move ONLY — NEVER combine charMove + pickItem in the same tick!
            if (!inClose && !hasThuHut)
            {
                int moveDist = System.Math.Abs(me.cx - ix) + System.Math.Abs(me.cy - pickY);
                bool canBlink = allowTdltBlink && !GameOps.IsTdltBlinkPaused(nowMs);
                if (canBlink)
                {
                    GameOps.InstantBlinkTo(ix, pickY, snapFloor: snap);
                    lastApproachLongBlink = moveDist > 120;
                }
                else
                {
                    GameOps.MoveToward(ix, pickY, hopPx, snapFloor: snap, exact: true);
                    lastApproachLongBlink = false;
                }
                lastApproachMs = nowMs;
                return LootStepResult.Moved;
            }

            long settleMs = lastApproachLongBlink ? PostBlinkSettleMs : PostMoveSettleMs;
            if (!hasThuHut && (GameOps.IsResetPointSettling(nowMs) || (lastApproachMs > 0 && nowMs - lastApproachMs < settleMs)))
            {
                if (!snap) GameOps.SuspendPhysicsFor(450L, nowMs);
                return LootStepResult.WaitingToPick;
            }

            if (lastPickMs > 0 && nowMs - lastPickMs < pickGapMs)
            {
                if (!snap) GameOps.SuspendPhysicsFor(450L, nowMs);
                return LootStepResult.Holding;
            }

            if (!ActionGate.TryPass(ActionChannel.Item, nowMs))
            {
                if (!snap) GameOps.SuspendPhysicsFor(450L, nowMs);
                return LootStepResult.Holding;
            }

            // Tick N+1: Pick ONLY and hold briefly until cmd=-20 confirms.
            if (!snap) GameOps.SuspendPhysicsFor(450L, nowMs);
            lastPickMs = nowMs;
            lastTryMs[key] = nowMs;
            int nextTries = (tryCount.TryGetValue(key, out int prev) ? prev : 0) + 1;
            if (nextTries >= maxTries)
            {
                int strike = (failCycles.TryGetValue(key, out int prevS) ? prevS : 0) + 1;
                failCycles[key] = strike;
                long escMs = strike == 1 ? System.Math.Max(blacklistMs, 30_000L) : (strike == 2 ? System.Math.Max(blacklistMs, 120_000L) : 600_000L);
                skipUntil[key] = nowMs + escMs;
                tryCount[key] = 0;
            }
            else
            {
                tryCount[key] = nextTries;
            }
            hasPendingKey = true;
            pendingKey = key;
            pendingHoldUntilMs = nowMs + holdMs;
            PickTxCount++;
            Service.gI().pickItem(item.itemMapID);
            return LootStepResult.Picked;
        }

        public LootStepResult TickCombatLoot(Char me, UpSmProfile prof, long nowMs, bool tdltActive, bool hasThuHut, bool hasMobNear)
        {
            if (me == null || prof == null || GameScr.vItemMap == null) return LootStepResult.Idle;
            TrimBounds();
            if (CheckActiveHold(nowMs)) return LootStepResult.Holding;

            bool bagFull = GameOps.IsBagFull();
            ItemMap best = null;
            int bestPrio = 0, bestOwn = -1, bestDist = int.MaxValue;
            for (int i = 0; i < GameScr.vItemMap.size(); i++)
            {
                if (!(GameScr.vItemMap.elementAt(i) is ItemMap it) || it.template == null || it.status == 2) continue;
                LootKey key = MakeKey(it);
                if (IsSkipped(key, nowMs)) continue;
                if (lastTryMs.TryGetValue(key, out long lt) && nowMs - lt < 800L) continue;
                if (!firstSeenMs.TryGetValue(key, out long fs))
                    firstSeenMs[key] = fs = nowMs;
                bool isMine = it.playerId == me.charID || it.playerId == -me.charID || it.playerId == -1 || it.playerId == 0;
                if (!isMine && hasMobNear) continue;
                if (!UpSmCombatHelper.IsLootOwnerAccessibleForItem(it.playerId, me.charID, nowMs - fs, it.template.id, it.template.type)) continue;
                int prio = UpSmCombatHelper.ClassifyLootPriorityPure(
                    bagFull, prof.PickAll, prof.AutoDropItems, prof.DropItemIDs, prof.PickItemIDs,
                    it.template.id, it.template.type, it.playerId);
                if (prio <= 0) continue;
                var (ix, iy) = ItemRestPos(it);
                int dist = System.Math.Abs(me.cx - ix) + System.Math.Abs(me.cy - iy);
                int maxDist = tdltActive || !hasMobNear ? 10_000 : (prio >= 2 ? GoldCombatMaxDist : 260);
                if (dist > maxDist) continue;
                int ownRank = isMine ? 1 : 0;
                if (prio > bestPrio || (prio == bestPrio && (ownRank > bestOwn || (ownRank == bestOwn && dist < bestDist))))
                {
                    best = it;
                    bestPrio = prio;
                    bestOwn = ownRank;
                    bestDist = dist;
                }
            }
            if (best == null) return LootStepResult.Idle;
            bool bestMine = bestOwn == 1;
            return StepPickItem(me, best, nowMs, tdltActive, hasThuHut, 108, 260L, PostPickHoldMs,
                bestMine ? 3 : 1, bestMine ? 30_000L : 600_000L);
        }
    }
}
