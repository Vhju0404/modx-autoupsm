using System;
using ModKit;

namespace Mod.Core
{
    public static partial class GameOps
    {
        public static bool IsTdltBlinkPaused(long nowMs)
            => lastResetPointAtMs > 0 && recentResetPointCount >= 2 && nowMs - lastResetPointAtMs < 8_000L;

        public static bool MoveToward(int targetX, int targetY, int maxStepPx = 96, bool snapFloor = false, bool exact = false)
        {
            Char me = Me;
            if (!InGame || me == null) return false;
            long nowMs = Environment.TickCount64;
            if (!CanMoveNow(me.statusMe, nowMs)) return false;
            int safeStep = System.Math.Clamp(maxStepPx, 36, 120);
            int maxW = System.Math.Max(20, TileMap.pxw - 2);
            int maxH = System.Math.Max(20, TileMap.pxh - 2);
            int dstX = System.Math.Clamp(targetX, 2, maxW);
            bool isAir = TileMap.isInAirMap();
            int dstY = (snapFloor && !isAir && TileMap.pxh > 48)
                ? System.Math.Clamp(FindFloorY(dstX, targetY), 2, maxH)
                : System.Math.Clamp(targetY, 2, maxH);
            if (!exact)
            {
                if (IsWithinMoveTolerance(me.cx, me.cy, dstX, dstY))
                    return true;
                bool reached = TeleportTo(dstX, dstY, snapFloor: false, maxHopPx: safeStep);
                return reached || IsWithinMoveTolerance(me.cx, me.cy, dstX, dstY);
            }
            if (IsFastMovePaused(nowMs))
                safeStep = System.Math.Min(safeStep, 64);
            (int nx, int ny, bool arrived) = ComputeStep(me.cx, me.cy, dstX, dstY, safeStep, exact: true);
            if (arrived) return true;
            if (!ActionGate.TryPass(ActionChannel.Move)) return false;
            nx = System.Math.Clamp(nx, 2, maxW);
            bool isFinalExact = nx == dstX && ny == dstY;
            if (!isFinalExact && TileMap.pxh > 48 && !isAir)
            {
                int surf = System.Math.Min(FindFloorY(nx, 24), FindFloorY((me.cx + nx) / 2, 24));
                int safeY = ComputeBoundedStepY(me.cy, ny, surf, safeStep, false, false);
                ny = AlignStepYAboveSolidTop(safeY, TileMap.tileTypeAt(nx, safeY, TileMap.T_TOP));
            }
            me.currentMovePoint = null;
            me.cvx = 0;
            me.cvy = 0;
            me.cdir = nx >= me.cx ? 1 : -1;
            me.cx = nx;
            me.cy = System.Math.Clamp(ny, 2, maxH);
            me.statusMe = 1;
            SuspendPhysicsFor(260L, nowMs);
            Service.gI().charMove();
            return me.cx == dstX && me.cy == dstY;
        }

        public static bool MoveTo(int targetX, int targetY, bool snapFloor = true)
            => MoveToward(targetX, targetY, 96, snapFloor);

        internal static bool TryPlanTeleportStep(
            int curX, int curY, int dstX, int dstY,
            int maxHopPx, int maxW, int maxH, bool isAir, bool snapFloor,
            int tmw, int tmh, int[] tileTypes, Func<int, int, int> findFloorY,
            bool isFastMovePaused, out int nextX, out int nextY, out bool arrived)
        {
            int effectiveHop = System.Math.Clamp(maxHopPx, 36, 120);
            if (isFastMovePaused)
                effectiveHop = System.Math.Min(effectiveHop, 64);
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
                return TeleportTo(targetX, targetY, snapFloor, maxHopPx: 108);

            int maxW = System.Math.Max(20, TileMap.pxw - 2);
            int maxH = System.Math.Max(20, TileMap.pxh - 2);
            int dstX = System.Math.Clamp(targetX, 2, maxW);
            bool isAir = TileMap.isInAirMap();
            int dstY = (snapFloor && !isAir && TileMap.pxh > 48)
                ? System.Math.Clamp(FindFloorY(dstX, targetY), 2, maxH)
                : System.Math.Clamp(targetY, 2, maxH);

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
