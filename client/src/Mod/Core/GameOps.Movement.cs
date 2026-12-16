using System;
using ModKit;

namespace Mod.Core
{
    public enum ApproachMode { Ground = 0, FlyOver = 1, Unreachable = 2 }

    public sealed class ApproachEscState
    {
        public int MobId = -1, Stage, BestDist, RpSeen, TopY;
        public long SinceMs;
        public void Reset() { MobId = -1; Stage = 0; BestDist = 0; SinceMs = 0; RpSeen = 0; TopY = 0; }
        public ApproachMode Evaluate(int mobId, int dist, int rpCount, long nowMs)
        {
            if (MobId != mobId) { MobId = mobId; Stage = 0; BestDist = dist; SinceMs = nowMs; RpSeen = rpCount; TopY = 0; return ApproachMode.Ground; }
            bool pulled = rpCount > RpSeen; RpSeen = rpCount;
            if (!pulled && dist < BestDist - 20) { BestDist = dist; SinceMs = nowMs; return Stage == 0 ? ApproachMode.Ground : ApproachMode.FlyOver; }
            long limit = Stage == 0 ? 3500L : 5500L;
            if (pulled || (SinceMs > 0 && nowMs - SinceMs >= limit))
            {
                if (Stage == 0) { Stage = 1; SinceMs = nowMs; BestDist = dist; TopY = 0; return ApproachMode.FlyOver; }
                Reset(); return ApproachMode.Unreachable;
            }
            return Stage == 0 ? ApproachMode.Ground : ApproachMode.FlyOver;
        }
    }

    public static partial class GameOps
    {
        public const int AirGlideStepPx = 30;
        public const long AirGlideGapMs = 200L;
        private static long lastAirGlideAtMs;

        public static bool IsTdltBlinkPaused(long nowMs)
            => IsTdltBlinkPausedPure(resetPointCountOnMap, lastResetPointAtMs, nowMs);

        public static bool IsTdltBlinkPausedPure(int rpCount, long lastRpAtMs, long nowMs)
        {
            if (lastRpAtMs <= 0 || rpCount < 2) return false;
            long windowMs = rpCount >= 6 ? 45_000L : 8_000L;
            return nowMs - lastRpAtMs < windowMs;
        }

        /// <summary>Nhích ngang ±4px giữ độ cao trên không (khớp ModTrain hoverKeep) chống TeaMobi RESET_POINT đứng im giữa trời.</summary>
        public static bool AirHoverNudge(int deltaX, long nowMs)
        {
            Char me = Me;
            if (!InGame || me == null || !CanMoveNow(me.statusMe, nowMs)) return false;
            int maxW = System.Math.Max(20, TileMap.pxw - 2);
            int nx = System.Math.Clamp(me.cx + deltaX, 2, maxW);
            if (nx == me.cx) nx = System.Math.Clamp(me.cx - deltaX, 2, maxW);
            me.currentMovePoint = null;
            me.cvx = 0;
            me.cvy = 0;
            me.cdir = nx >= me.cx ? 1 : -1;
            me.cx = nx;
            me.statusMe = 1;
            SuspendPhysicsFor(450L, nowMs);
            Service.gI().charMove();
            return true;
        }

        public static bool MoveToward(int targetX, int targetY, int maxStepPx = 96, bool snapFloor = false, bool exact = false)
        {
            Char me = Me;
            if (!InGame || me == null) return false;
            long nowMs = Environment.TickCount64;
            if (!CanMoveNow(me.statusMe, nowMs)) return false;
            bool offline = TileMap.isOfflineMap();
            bool hasTdlt = GameScr.canAutoPlay;
            int capUpper = offline ? 48 : (hasTdlt ? 120 : 48);
            int safeStep = System.Math.Clamp(maxStepPx, 24, capUpper);
            if (IsFastMovePaused(nowMs)) safeStep = System.Math.Min(safeStep, 36);
            int maxW = System.Math.Max(20, TileMap.pxw - 2);
            int maxH = System.Math.Max(20, TileMap.pxh - 2);
            int dstX = System.Math.Clamp(targetX, 2, maxW);
            bool isAir = TileMap.isInAirMap();
            int dstY = (snapFloor && !isAir && TileMap.pxh > 48)
                ? System.Math.Clamp(FindFloorY(dstX, targetY), 2, maxH)
                : System.Math.Clamp(targetY, 2, maxH);
            bool curAirborne = !isAir && TileMap.pxh > 48 && !TileMap.tileTypeAt(me.cx, me.cy, TileMap.T_TOP);
            int dstFloor = (!isAir && TileMap.pxh > 48) ? FindFloorY(dstX, dstY) : dstY;
            bool climbingAir = !snapFloor && !isAir && ((curAirborne && dstY <= me.cy) || (dstY < me.cy - 18 && dstY < dstFloor - 18));
            if (climbingAir)
            {
                safeStep = System.Math.Min(safeStep, AirGlideStepPx);
                if (nowMs - lastAirGlideAtMs < AirGlideGapMs) return false;
            }
            else if (offline || !hasTdlt || IsFastMovePaused(nowMs))
            {
                if (nowMs - lastAirGlideAtMs < AirGlideGapMs) return false;
            }
            if (!exact)
            {
                if (IsWithinMoveTolerance(me.cx, me.cy, dstX, dstY))
                    return true;
                bool reached = TeleportTo(dstX, dstY, snapFloor: false, maxHopPx: safeStep);
                lastAirGlideAtMs = nowMs;
                return reached || IsWithinMoveTolerance(me.cx, me.cy, dstX, dstY);
            }
            if (System.Math.Abs(me.cx - dstX) <= 2 && System.Math.Abs(me.cy - dstY) <= 2)
                return true;
            if (IsFastMovePaused(nowMs))
                safeStep = System.Math.Min(safeStep, climbingAir ? AirGlideStepPx : 36);
            // Không bao giờ bỏ qua TilePathfinder BFS khi còn xa > 1 bước (tránh phóng xuyên vách đá Map 44 dính RP=61!)
            if (System.Math.Abs(me.cx - dstX) > safeStep || System.Math.Abs(me.cy - dstY) > safeStep)
            {
                bool reachedBfs = TeleportTo(dstX, dstY, snapFloor: false, maxHopPx: safeStep);
                lastAirGlideAtMs = nowMs;
                return reachedBfs && System.Math.Abs(me.cx - dstX) <= 2 && System.Math.Abs(me.cy - dstY) <= 2;
            }
            if (!ActionGate.TryPass(ActionChannel.Move)) return false;
            lastAirGlideAtMs = nowMs;
            me.currentMovePoint = null;
            me.cvx = 0;
            me.cvy = 0;
            me.cdir = dstX >= me.cx ? 1 : -1;
            me.cx = dstX;
            me.cy = dstY;
            me.statusMe = 1;
            if (!snapFloor) SuspendPhysicsFor(450L, nowMs);
            else SuspendPhysicsFor(260L, nowMs);
            Service.gI().charMove();
            return true;
        }

        public static bool FlyOverStep(int dstX, int dstY, ref int topY, long nowMs)
        {
            Char me = Me;
            if (!InGame || me == null || !CanMoveNow(me.statusMe, nowMs)) return false;
            if (System.Math.Abs(me.cx - dstX) <= 24 && System.Math.Abs(me.cy - dstY) <= 24) return true;
            if (nowMs - lastAirGlideAtMs < AirGlideGapMs) return false;
            int maxW = System.Math.Max(24, TileMap.pxw - 2);
            int maxH = System.Math.Max(24, TileMap.pxh - 2);
            int tx = System.Math.Clamp(dstX, 2, maxW);
            int ty = System.Math.Clamp(dstY, 2, maxH);
            if (topY <= 0) topY = System.Math.Clamp(System.Math.Min(me.cy, ty) - 72, 36, maxH);
            int nx, ny;
            if (System.Math.Abs(me.cx - tx) > 40)
            {
                if (me.cy > topY + 12) { nx = me.cx; ny = System.Math.Max(topY, me.cy - AirGlideStepPx); }
                else { nx = System.Math.Clamp(me.cx + System.Math.Clamp(tx - me.cx, -AirGlideStepPx, AirGlideStepPx), 2, maxW); ny = me.cy; }
            }
            else
            {
                nx = System.Math.Clamp(me.cx + System.Math.Clamp(tx - me.cx, -AirGlideStepPx, AirGlideStepPx), 2, maxW);
                ny = System.Math.Clamp(me.cy + System.Math.Clamp(ty - me.cy, -AirGlideStepPx, AirGlideStepPx), 2, maxH);
            }
            if (!ActionGate.TryPass(ActionChannel.Move, nowMs)) return false;
            lastAirGlideAtMs = nowMs;
            me.currentMovePoint = null;
            me.cvx = 0; me.cvy = 0;
            me.cdir = nx >= me.cx ? 1 : -1;
            me.cx = nx; me.cy = ny;
            me.statusMe = 1;
            SuspendPhysicsFor(450L, nowMs);
            Service.gI().charMove();
            return System.Math.Abs(me.cx - tx) <= 24 && System.Math.Abs(me.cy - ty) <= 24;
        }

        public static bool MoveTo(int targetX, int targetY, bool snapFloor = true)
            => MoveToward(targetX, targetY, 96, snapFloor);

        internal static bool TryPlanTeleportStep(
            int curX, int curY, int dstX, int dstY,
            int maxHopPx, int maxW, int maxH, bool isAir, bool snapFloor,
            int tmw, int tmh, int[] tileTypes, Func<int, int, int> findFloorY,
            bool isFastMovePaused, out int nextX, out int nextY, out bool arrived)
        {
            int effectiveHop = System.Math.Clamp(maxHopPx, 24, 120);
            bool climbingMidAir = !snapFloor && !isAir && dstY < curY - 18
                && (findFloorY == null || dstY < findFloorY(dstX, dstY) - 18);
            if (climbingMidAir)
                effectiveHop = System.Math.Min(effectiveHop, AirGlideStepPx);
            if (isFastMovePaused)
                effectiveHop = System.Math.Min(effectiveHop, climbingMidAir ? AirGlideStepPx : 64);
            if (curY > maxH || curX > maxW)
            {
                nextX = curX > maxW ? System.Math.Max(2, curX - effectiveHop) : curX;
                nextY = curY > maxH ? System.Math.Max(2, curY - effectiveHop) : curY;
                arrived = false;
                return true;
            }
            if (!isAir && tileTypes != null && tmw > 0 && tmh > 0
                && TilePathfinder.TryComputeNextHop(tmw, tmh, tileTypes, curX, curY, dstX, dstY, effectiveHop, out int bfsX, out int bfsY, out bool bfsReached))
            {
                if (!bfsReached)
                {
                    (int nxBfs, int nyBfs, _) = ComputeClampedHop(curX, curY, bfsX, bfsY, effectiveHop, maxW, maxH);
                    if (System.Math.Abs(nxBfs - curX) > 2 || System.Math.Abs(nyBfs - curY) > 2)
                    {
                        nextX = nxBfs;
                        nextY = nyBfs;
                        arrived = false;
                        return true;
                    }
                }
            }
            else if (System.Math.Abs(dstX - curX) > effectiveHop || System.Math.Abs(dstY - curY) > effectiveHop)
            {
                if (!isAir && maxH > 46 && findFloorY != null)
                {
                    int curSurf = findFloorY(curX, 24);
                    if (curSurf > 0 && curY > curSurf)
                    {
                        nextX = curX;
                        nextY = System.Math.Clamp(System.Math.Max(curSurf, curY - effectiveHop), 2, maxH);
                        arrived = false;
                        return true;
                    }
                }
                int dx = dstX - curX;
                int dy = dstY - curY;
                int nx = System.Math.Clamp(curX + System.Math.Clamp(dx, -effectiveHop, effectiveHop), 2, maxW);
                int ny = System.Math.Clamp(curY + System.Math.Clamp(dy, -effectiveHop, effectiveHop), 2, maxH);
                if (!isAir && maxH > 46 && findFloorY != null)
                {
                    if (snapFloor)
                    {
                        int snapY = findFloorY(nx, System.Math.Max(24, System.Math.Min(curY, dstY) - 48));
                        ny = System.Math.Clamp(snapY, curY - effectiveHop, curY + effectiveHop);
                    }
                    else
                    {
                        int surf = System.Math.Min(findFloorY(nx, 24), findFloorY((curX + nx) / 2, 24));
                        int safeY = ComputeBoundedStepY(curY, ny, surf, effectiveHop, false, false);
                        bool insideTop = tileTypes != null && tmw > 0 && tmh > 0
                            ? ((System.Math.Clamp(safeY / 24, 0, tmh - 1) * tmw + System.Math.Clamp(nx / 24, 0, tmw - 1)) is int ti
                               && ti >= 0 && ti < tileTypes.Length && (tileTypes[ti] & TileMap.T_TOP) != 0)
                            : TileMap.tileTypeAt(nx, safeY, TileMap.T_TOP);
                        ny = AlignStepYAboveSolidTop(safeY, insideTop);
                    }
                }
                nextX = nx;
                nextY = System.Math.Clamp(ny, 2, maxH);
                arrived = false;
                return true;
            }

            (nextX, nextY, arrived) = ComputeClampedHop(curX, curY, dstX, dstY, effectiveHop, maxW, maxH);
            return true;
        }

        /// <summary>
        /// Dịch chuyển theo lưới tile BFS + giới hạn hop chống TeaMobi RESET_POINT &amp; chặn Char.update() kéo ngược.
        /// </summary>
        public static bool TeleportTo(int targetX, int targetY, bool snapFloor = false, int maxHopPx = 96)
        {
            Char me = Me;
            if (!InGame || me == null) return false;
            long nowMs = Environment.TickCount64;
            if (!CanMoveNow(me.statusMe, nowMs)) return false;
            int maxW = System.Math.Max(20, TileMap.pxw - 2);
            int maxH = System.Math.Max(20, TileMap.pxh - 2);
            int dstX = System.Math.Clamp(targetX, 2, maxW);
            bool isAir = TileMap.isInAirMap();
            int dstY = (snapFloor && !isAir && TileMap.pxh > 48)
                ? System.Math.Clamp(FindFloorY(dstX, targetY), 2, maxH)
                : System.Math.Clamp(targetY, 2, maxH);

            me.currentMovePoint = null;
            me.cvx = 0;
            me.cvy = 0;
            me.cp1 = 0;
            me.cp2 = 0;
            me.cp3 = 0;
            if (dstX == me.cx && dstY == me.cy)
            {
                if (!snapFloor) SuspendPhysicsFor(260L, nowMs);
                me.statusMe = 1;
                if (me.cx == me.cxSend && me.cy == me.cySend)
                    me.cxSend = me.cx > 2 ? me.cx - 1 : me.cx + 1;
                Service.gI().charMove();
                return true;
            }
            if (!ActionGate.TryPass(ActionChannel.Move)) return false;

            TryPlanTeleportStep(
                me.cx, me.cy, dstX, dstY, maxHopPx, maxW, maxH, isAir, snapFloor,
                TileMap.tmw, TileMap.tmh, TileMap.types, FindFloorY, IsFastMovePaused(nowMs),
                out int nx, out int ny, out bool arrived);
            me.cdir = nx >= me.cx ? 1 : -1;
            me.cx = nx;
            me.cy = ny;
            me.statusMe = 1;
            if (!snapFloor || !arrived) SuspendPhysicsFor(260L, nowMs);
            if (arrived && me.cx == me.cxSend && me.cy == me.cySend)
                me.cxSend = me.cx > 2 ? me.cx - 1 : me.cx + 1;
            Service.gI().charMove();
            return arrived;
        }

        /// <summary>
        /// Dịch chuyển 1 gói thẳng đích chuẩn cơ chế TĐLT gốc (GameScr.autoPlay: cx/cy -> charMove).
        /// Tự lùi về TeleportTo 108px trong 8s nếu dính &gt;= 2 RESET_POINT; không khóa vật lý khi hạ mặt đất.
        /// </summary>
        public static bool InstantBlinkTo(int targetX, int targetY, bool snapFloor = false)
        {
            Char me = Me;
            if (!InGame || me == null) return false;
            long now = Environment.TickCount64;
            if (!CanMoveNow(me.statusMe, now)) return false;
            if (IsTdltBlinkPaused(now))
                return MoveToward(targetX, targetY, snapFloor ? 96 : AirGlideStepPx, snapFloor, exact: true);

            int maxW = System.Math.Max(24, TileMap.pxw - 25);
            int maxH = System.Math.Max(20, TileMap.pxh - 2);
            int dstX = System.Math.Clamp(targetX, 24, maxW);
            bool isAir = TileMap.isInAirMap();
            int dstY = (snapFloor && !isAir && TileMap.pxh > 48)
                ? System.Math.Clamp(FindFloorY(dstX, targetY), 2, maxH)
                : System.Math.Clamp(targetY, 2, maxH);
            if (!isAir)
            {
                TilePathfinder.SanitizeOpenPoint(dstX, dstY, out int sx, out int sy);
                dstX = sx;
                dstY = (snapFloor && TileMap.pxh > 48)
                    ? System.Math.Clamp(FindFloorY(dstX, sy), 2, maxH)
                    : sy;
            }

            me.currentMovePoint = null;
            me.endMovePointCommand = null;
            me.cvx = 0;
            me.cvy = 0;
            me.cp1 = 0;
            me.cp2 = 0;
            me.cp3 = 0;
            if (me.cx == dstX && me.cy == dstY)
            {
                if (!snapFloor) SuspendPhysicsFor(450L, now);
                me.statusMe = 1;
                if (me.cx != me.cxSend || me.cy != me.cySend)
                    Service.gI().charMove();
                return true;
            }
            if (!ActionGate.TryPass(ActionChannel.Move, now)) return false;

            me.cdir = dstX >= me.cx ? 1 : -1;
            me.cx = dstX;
            me.cy = dstY;
            me.statusMe = 1;
            if (!snapFloor) SuspendPhysicsFor(450L, now);
            Service.gI().charMove();
            return true;
        }
    }
}
