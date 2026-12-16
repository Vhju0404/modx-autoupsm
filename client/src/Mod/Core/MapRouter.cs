using System;
using System.Collections.Generic;
using ModKit;

namespace Mod.Core
{
    /// <summary>
    /// Bộ điều hướng bản đồ clean-room dựa trên MapGraph (Dijkstra đầy đủ map NRO)
    /// + TilePathfinder BFS + ControlLease + vật lý cổng/rơi tháp chống kẹt/RESET_POINT.
    /// </summary>
    public sealed class MapRouter : ModPluginBase
    {
        public static readonly MapRouter Instance = new MapRouter();
        private const string LeaseName = "core.nav";
        private const int StepTimeoutMs = 5500;
        private const int MaxReplans = 3;

        public readonly MapGraph Graph = new MapGraph(loadDefaultNroMaps: true);

        private int targetMapId = -1;
        private List<RouteEdge> activeRoute;
        private int stepIndex;
        private long stepStartedAtMs;
        private int stepStalls;
        private int replanCount;
        private bool menuOpened;
        private int npcMenuStep;
        private bool setChangingMapByRouter;
        private long changingMapSetAtMs;
        private long engineLockSinceMs;
        private int engineLockMapId = -1;
        private long mapLoadedAtMs;
        private long lastMapChangeReqMs;
        private long lastZoneResyncMs;
        private int mapChangeAttempts;
        private int portalProbeMode;
        private int zoneResyncCountOnMap;
        private long lastProgressAtMs;
        private int lastProgressX;
        private int lastProgressY;
        private long lastPortalMoveAtMs;
        private bool rpProbedOnMap;
        private int dropNudgeDir;
        private int sameMapTravelId = -1;
        private long sameMapTravelSinceMs;
        private long lastCancelAtMs;

        public static bool ShouldResetSameMapTravelClock(int prevMapId, int curMapId, long prevSinceMs, long lastCancelMs, long nowMs)
            => prevMapId != curMapId || prevSinceMs <= 0L || (lastCancelMs > 0L && nowMs - lastCancelMs >= 15_000L);

        public override string Name => "Core.MapRouter";
        public int TargetMapId => targetMapId;
        public int CurrentStepToMapId => (activeRoute != null && stepIndex >= 0 && stepIndex < activeRoute.Count) ? activeRoute[stepIndex].ToMap : -1;
        public bool IsCurrentStepNpcMenu => activeRoute != null && stepIndex >= 0 && stepIndex < activeRoute.Count && activeRoute[stepIndex].Kind == EdgeKind.NpcMenu;
        public void ReplanCurrentRoute() { activeRoute = null; stepIndex = 0; stepStalls = 0; menuOpened = false; npcMenuStep = 0; }
        public bool IsBusy => targetMapId >= 0;
        public bool OwnsChangingMapFlag => setChangingMapByRouter;
        public int GetStuckTravelSec(long nowMs)
            => (IsBusy && sameMapTravelSinceMs > 0 && TileMap.mapID == sameMapTravelId)
                ? (int)System.Math.Max(0L, (nowMs - sameMapTravelSinceMs) / 1000L)
                : 0;
        public string StateLabel => IsBusy ? $"Nav->{targetMapId} ({stepIndex + 1}/{activeRoute?.Count ?? 0})" : "Idle";

        public bool GoTo(int goalMapId)
        {
            if (goalMapId < 0) return false;
            if (GameOps.InGame && TileMap.mapID == goalMapId) { Cancel(); return true; }
            if (targetMapId == goalMapId && activeRoute != null && activeRoute.Count > 0) return true;
            targetMapId = goalMapId; activeRoute = null; stepIndex = 0; stepStalls = 0; replanCount = 0;
            stepStartedAtMs = 0; menuOpened = false; npcMenuStep = 0; lastMapChangeReqMs = 0; mapChangeAttempts = 0;
            portalProbeMode = 0; zoneResyncCountOnMap = 0; lastProgressAtMs = 0; rpProbedOnMap = false; dropNudgeDir = 0;
            long nowMs = Environment.TickCount64;
            if (GameOps.InGame && ShouldResetSameMapTravelClock(sameMapTravelId, TileMap.mapID, sameMapTravelSinceMs, lastCancelAtMs, nowMs))
            {
                sameMapTravelId = TileMap.mapID;
                sameMapTravelSinceMs = nowMs;
            }
            lastCancelAtMs = 0;
            return true;
        }

        public void Cancel()
        {
            targetMapId = -1; activeRoute = null; stepIndex = 0; stepStalls = 0; replanCount = 0;
            menuOpened = false; npcMenuStep = 0; lastMapChangeReqMs = 0; mapChangeAttempts = 0;
            portalProbeMode = 0; zoneResyncCountOnMap = 0; lastProgressAtMs = 0; rpProbedOnMap = false; dropNudgeDir = 0;
            lastCancelAtMs = Environment.TickCount64;
            ClearRouterChangingMapFlag();
            if (Char.isLockKey && !Char.isLoadingMap) { Char.isLockKey = false; InfoDlg.hide(); }
            ControlLease.Release(LeaseName);
        }

        public override void OnPauseChanged(bool paused)
        {
            if (paused) Cancel();
        }

        public override void OnDisconnected(bool isMainSession)
        {
            if (isMainSession)
            {
                ClearRouterChangingMapFlag();
                sameMapTravelSinceMs = 0;
                Cancel();
            }
        }

        public override void OnMapLoaded(int mapId, int zoneId)
        {
            setChangingMapByRouter = false;
            changingMapSetAtMs = 0;
            engineLockSinceMs = 0;
            engineLockMapId = mapId;
            mapLoadedAtMs = Environment.TickCount64;
            lastMapChangeReqMs = 0;
            mapChangeAttempts = 0;
            portalProbeMode = 0;
            zoneResyncCountOnMap = 0;
            rpProbedOnMap = false;
            dropNudgeDir = 0;
            sameMapTravelId = mapId;
            sameMapTravelSinceMs = IsBusy ? Environment.TickCount64 : 0;
            GameOps.ResetMapMoveCounters();
            Char meMap = GameOps.Me;
            if (meMap != null)
            {
                meMap.wdx = 0;
                meMap.wdy = 0;
                meMap.isHide = false;
                if (meMap.statusMe == 16)
                {
                    meMap.statusMe = 1;
                    meMap.cp1 = meMap.cp2 = meMap.cp3 = 0;
                }
            }
            if (!IsBusy) return;
            stepStalls = 0;
            menuOpened = false;
            npcMenuStep = 0;
            stepStartedAtMs = Environment.TickCount64;
            lastProgressAtMs = stepStartedAtMs;

            if (mapId == targetMapId)
            {
                int reached = targetMapId;
                Cancel();
                ModHost.HudStatus = "Arrived map " + reached;
                ModIpc.EmitSignal("NAV_ARRIVED", reached.ToString());
                return;
            }

            if (activeRoute != null && stepIndex < activeRoute.Count && activeRoute[stepIndex].ToMap == mapId)
                stepIndex++;
            else
                activeRoute = null;
        }

        public override bool OnChatCommand(string text)
        {
            string low = text.Trim().ToLowerInvariant();
            if (low == "/stopgo")
            {
                Cancel();
                ModHost.Notify("Đã dừng điều hướng.");
                return true;
            }
            if (low.StartsWith("/go ", StringComparison.Ordinal))
            {
                int mapId = ModConfig.ParseInt(text.Substring(4), -1);
                if (mapId < 0) return false;
                GoTo(mapId);
                ModHost.Notify("Đi tới map " + mapId);
                return true;
            }
            return false;
        }

        public override void OnTick(int frameTick, long nowMs)
        {
            // Nếu server vừa gửi RESET_POINT (Char.setResetPoint đã hạ Char.ischangingMap), xả ngay cờ router không chờ timeout.
            if (setChangingMapByRouter && !Char.ischangingMap)
            {
                setChangingMapByRouter = false;
                changingMapSetAtMs = 0;
                lastMapChangeReqMs = 0;
            }
            TryRecoverStaleChangingMap(nowMs);
            RecoverStuckEngineLocks(nowMs);

            if (IsBusy && GameCanvas.currentScreen is TransportScr)
            {
                stepStartedAtMs = nowMs;
                ModHost.HudStatus = $"Tàu vũ trụ -> Map {targetMapId}";
                return;
            }
            if (!IsBusy || ModConfig.Paused || !GameOps.InGame || GameOps.IsDead) return;
            Char meCur = GameOps.Me;
            if (meCur == null || meCur.isTeleport || meCur.isUsePlane || Char.isLoadingMap) return;
            if (meCur.statusMe == 16 || GameOps.IsResetPointSettling(nowMs)) return;

            if (TileMap.mapID == targetMapId)
            {
                int reached = targetMapId;
                sameMapTravelSinceMs = 0;
                Cancel();
                ModIpc.EmitSignal("NAV_ARRIVED", reached.ToString());
                return;
            }
            if (sameMapTravelId != TileMap.mapID || sameMapTravelSinceMs == 0)
            {
                sameMapTravelId = TileMap.mapID;
                sameMapTravelSinceMs = nowMs;
            }

            if (!ControlLease.TryAcquire(LeaseName, LeaseTier.Navigation, 2500, nowMs, _ => { menuOpened = false; npcMenuStep = 0; }))
                return;

            int planet = meCur.cgender;
            if (activeRoute == null || stepIndex >= activeRoute.Count || activeRoute[stepIndex].FromMap != TileMap.mapID)
            {
                activeRoute = Graph.FindPath(TileMap.mapID, targetMapId, nowMs, allowCapsule: false, planet: planet);
                stepIndex = 0;
                stepStartedAtMs = nowMs;
                lastProgressAtMs = nowMs;
                lastProgressX = meCur.cx;
                lastProgressY = meCur.cy;
                stepStalls = 0;
                menuOpened = false;
                npcMenuStep = 0;
                if (activeRoute == null || activeRoute.Count == 0)
                {
                    int failedGoal = targetMapId;
                    Cancel();
                    ModIpc.EmitSignal("NAV_NO_ROUTE", $"{TileMap.mapID}->{failedGoal}");
                    return;
                }
            }

            RouteEdge edge = activeRoute[stepIndex];
            ModHost.HudStatus = $"Nav {TileMap.mapID}->{edge.ToMap} (goal {targetMapId})";
            bool soleExit = edge.Kind == EdgeKind.DropCoord || Graph.OutgoingCount(edge.FromMap, planet) <= 1;

            if (GameOps.ResetPointCountOnMap >= 10 && edge.Kind == EdgeKind.Portal)
            {
                GameOps.ResetMapMoveCounters();
                rpProbedOnMap = false;
                portalProbeMode = (portalProbeMode + 1) % 4;
                if (!soleExit)
                {
                    Graph.PenalizeEdge(edge.FromMap, edge.ToMap, nowMs, 30000);
                    activeRoute = null;
                    replanCount++;
                    if (replanCount > MaxReplans)
                    {
                        int failedGoal = targetMapId; Cancel();
                        ModIpc.EmitSignal("NAV_STUCK", $"{TileMap.mapID}->{failedGoal}");
                    }
                }
                return;
            }
            if (GameOps.ResetPointCountOnMap >= 4 && edge.Kind == EdgeKind.Portal && !rpProbedOnMap)
            {
                rpProbedOnMap = true;
                portalProbeMode = (portalProbeMode + 1) % 4;
            }

            if (lastProgressAtMs == 0)
            {
                lastProgressAtMs = nowMs;
                lastProgressX = meCur.cx;
                lastProgressY = meCur.cy;
            }
            else if (System.Math.Abs(meCur.cx - lastProgressX) + System.Math.Abs(meCur.cy - lastProgressY) >= 24)
            {
                lastProgressX = meCur.cx;
                lastProgressY = meCur.cy;
                lastProgressAtMs = nowMs;
            }

            long mapW = TileMap.pxw > 0 ? TileMap.pxw : 1200;
            long hardTimeoutMs = System.Math.Clamp((mapW / 100L) * 320L + 8000L, 16000L, 26000L);
            bool noProgress = lastProgressAtMs > 0 && nowMs - lastProgressAtMs >= StepTimeoutMs;
            bool hardTimeout = stepStartedAtMs > 0 && nowMs - stepStartedAtMs >= hardTimeoutMs;
            if (noProgress || hardTimeout)
            {
                ClearRouterChangingMapFlag();
                if (Char.ischangingMap)
                {
                    Char.ischangingMap = false;
                    Char.isLockKey = false;
                    InfoDlg.hide();
                }
                stepStalls++;
                stepStartedAtMs = nowMs;
                lastProgressAtMs = nowMs;
                lastMapChangeReqMs = 0;
                menuOpened = false; npcMenuStep = 0;

                if (edge.Kind == EdgeKind.DropCoord)
                {
                    // Tháp Karin (46->47) / Thần Điện (45->46): tuyệt đối không phạt cạnh 30s; kéo ngang về gần cột rơi (tx=100) thay vì đẩy ngược lên tháp.
                    dropNudgeDir = dropNudgeDir >= 0 ? -1 : 1;
                    int aimX = edge.TargetX > 0 ? edge.TargetX : 100;
                    int targetNudgeX = System.Math.Abs(meCur.cx - aimX) > 72
                        ? aimX
                        : System.Math.Clamp(aimX + dropNudgeDir * 28, 24, System.Math.Max(24, TileMap.pxw - 24));
                    int safeY = System.Math.Clamp(meCur.cy - 24, 24, System.Math.Max(24, TileMap.pxh - 60));
                    GameOps.TeleportTo(targetNudgeX, safeY, snapFloor: false, maxHopPx: 64);
                    return;
                }

                if (stepStalls == 1 && edge.Kind == EdgeKind.Portal)
                {
                    portalProbeMode = (portalProbeMode + 1) % 4;
                    int awayX = meCur.cx > 140 ? meCur.cx - 84 : meCur.cx + 84;
                    GameOps.TeleportTo(awayX, meCur.cy, snapFloor: true, maxHopPx: 84);
                    return;
                }
                if (stepStalls >= 2)
                {
                    portalProbeMode = (portalProbeMode + 1) % 4;
                    if (edge.Kind == EdgeKind.Portal && !TileMap.isOfflineMap() && zoneResyncCountOnMap < 1 && nowMs - lastZoneResyncMs >= 15000L)
                    {
                        lastZoneResyncMs = nowMs;
                        zoneResyncCountOnMap++;
                        int alt = GameOps.PickResyncZone(TileMap.zoneID, GameOps.PickBestZone(excludeCurrent: true));
                        if (GameOps.ChangeZone(alt)) { stepStalls = 0; mapChangeAttempts = 0; return; }
                    }
                    if (!soleExit)
                    {
                        Graph.PenalizeEdge(edge.FromMap, edge.ToMap, nowMs, 30000);
                        activeRoute = null; replanCount++;
                        if (replanCount > MaxReplans)
                        {
                            int failedGoal = targetMapId; Cancel();
                            ModIpc.EmitSignal("NAV_STUCK", $"{TileMap.mapID}->{failedGoal}");
                        }
                    }
                    else
                    {
                        stepStalls = 0;
                    }
                    return;
                }
            }

            if (edge.Kind == EdgeKind.Portal)
                ExecutePortalStep(edge, nowMs);
            else if (edge.Kind == EdgeKind.NpcMenu)
                ExecuteNpcStep(edge);
            else if (edge.Kind == EdgeKind.DropCoord)
                ExecuteDropCoordStep(edge, nowMs);
        }

        public static (int x, int y) ComputePortalTarget(int minX, int minY, int maxX, int maxY,
            bool isEnter, bool isOffline, int mapWidth, int floorY, int probeMode = 0)
        {
            int safeLoX = maxX >= 10 ? System.Math.Max(10, minX) : minX;
            int safeHiX = (mapWidth > 20 && minX <= mapWidth - 10) ? System.Math.Min(maxX, mapWidth - 10) : maxX;
            if (safeLoX > safeHiX) { safeLoX = minX; safeHiX = maxX; }

            int tx;
            if (!isEnter && maxX <= 60)
            {
                tx = probeMode == 1
                    ? System.Math.Clamp(maxX, safeLoX, safeHiX)
                    : probeMode == 2
                        ? System.Math.Clamp((minX + maxX) / 2, safeLoX, safeHiX)
                        : System.Math.Clamp(maxX - 4, safeLoX, safeHiX);
            }
            else if (!isEnter && mapWidth > 120 && minX >= mapWidth - 60)
            {
                tx = probeMode == 1
                    ? System.Math.Clamp(minX, safeLoX, safeHiX)
                    : probeMode == 2
                        ? System.Math.Clamp((minX + maxX) / 2, safeLoX, safeHiX)
                        : probeMode == 3
                            ? System.Math.Clamp(maxX - 4, safeLoX, safeHiX)
                            : System.Math.Clamp(minX + 4, safeLoX, safeHiX);
            }
            else
            {
                tx = System.Math.Clamp((minX + maxX) / 2, safeLoX, safeHiX);
            }

            bool floorInside = !isEnter && floorY >= minY && floorY <= maxY;
            int effMaxY = floorInside ? floorY : maxY;
            int midY = (minY + effMaxY) / 2;
            int ty;
            if (probeMode == 0)
            {
                if (isEnter || isOffline)
                    ty = System.Math.Abs(floorY - maxY) <= 36 ? System.Math.Clamp(floorY, minY, maxY) : maxY;
                else if (floorInside)
                    ty = floorY;
                else
                    ty = midY;
            }
            else if (probeMode == 1)
            {
                if (isEnter || isOffline || floorInside) ty = midY;
                else ty = (effMaxY > minY + 24) ? System.Math.Clamp(effMaxY - 12, minY, effMaxY) : System.Math.Clamp(effMaxY - 2, minY, effMaxY);
            }
            else if (probeMode == 2)
            {
                ty = (effMaxY > minY + 4) ? System.Math.Clamp(minY + 2, minY, effMaxY) : maxY;
            }
            else
            {
                ty = floorInside ? floorY : maxY;
            }
            return (tx, ty);
        }

        public static (int x, int y) ComputeDropTarget(int edgeTargetX, int edgeTargetY,
            int mapWidth, int mapHeight, bool isAirMap)
        {
            int tx = edgeTargetX > 0
                ? (mapWidth > 48 ? System.Math.Clamp(edgeTargetX, 24, mapWidth - 24) : edgeTargetX)
                : (mapWidth > 48 ? mapWidth / 2 : 100);
            int ty = (isAirMap && mapHeight > 48)
                ? mapHeight - 24
                : (edgeTargetY > 0 ? edgeTargetY : System.Math.Max(24, mapHeight - 24));
            return (tx, ty);
        }

        public static bool IsInsideWaypoint(int cx, int cy, int minX, int minY, int maxX, int maxY,
            int mapId, bool isAirMap)
        {
            if ((mapId == 47 || isAirMap) && cy <= minY + maxY && cx > minX && cx < maxX)
                return true;
            return cx >= minX && cx <= maxX && cy >= minY && cy <= maxY;
        }

        public static bool IsAtDropThreshold(int cx, int cy, int tx, int ty, int mapHeight, bool isAirMap)
            => (isAirMap && mapHeight > 48 && cy >= mapHeight - 48 && System.Math.Abs(cx - tx) <= 96) || (cx == tx && cy == ty);

        public static bool ExecuteAtomicTransition(bool isChangingMap, bool alreadyInside,
            Func<bool> moveTowardStep, Func<bool> isInsideNow,
            Func<bool> passMoveGate, Action sendCharMove, Action fireMapChange)
        {
            if (isChangingMap) return false;
            if (!alreadyInside)
            {
                if (!moveTowardStep()) return false;
                if (!isInsideNow()) return false;
                fireMapChange();
                return true;
            }
            if (!passMoveGate()) return false;
            sendCharMove();
            fireMapChange();
            return true;
        }

        public void MarkChangingMapByRouter(long nowMs)
        {
            Char.ischangingMap = true;
            setChangingMapByRouter = true;
            changingMapSetAtMs = nowMs;
        }

        public void ClearRouterChangingMapFlag()
        {
            if (!setChangingMapByRouter) return;
            Char.ischangingMap = false;
            setChangingMapByRouter = false;
            changingMapSetAtMs = 0;
        }

        public bool TryRecoverStaleChangingMap(long nowMs)
        {
            if (!setChangingMapByRouter) return false;
            if (changingMapSetAtMs > 0 && nowMs - changingMapSetAtMs < StepTimeoutMs) return false;
            ClearRouterChangingMapFlag();
            return true;
        }

        private void RecoverStuckEngineLocks(long nowMs)
        {
            Char me = GameOps.Me;
            if (!GameOps.InGame || me == null) { engineLockSinceMs = 0; return; }
            bool locked = Char.ischangingMap || me.isTeleport || me.isUsePlane || me.statusMe == 16;
            if (!locked) { engineLockSinceMs = 0; engineLockMapId = TileMap.mapID; return; }
            if (engineLockSinceMs == 0 || engineLockMapId != TileMap.mapID)
            {
                engineLockSinceMs = nowMs;
                engineLockMapId = TileMap.mapID;
                return;
            }
            long limit = me.statusMe == 16 ? 3500L : ((me.isTeleport || me.isUsePlane) ? 12000L : 5000L);
            if (nowMs - engineLockSinceMs >= limit)
            {
                bool wasChanging = Char.ischangingMap;
                bool wasResetPt = me.statusMe == 16;
                Char.ischangingMap = false;
                Char.isLockKey = false;
                me.isTeleport = false;
                me.isUsePlane = false;
                me.isHide = false;
                if (wasResetPt)
                {
                    me.statusMe = 1;
                    me.cp1 = me.cp2 = me.cp3 = 0;
                    me.wdx = 0;
                    me.wdy = 0;
                    if (TileMap.pxw > 48 && (me.cx < 24 || me.cx > TileMap.pxw - 24))
                        me.cx = System.Math.Clamp(me.cx, 24, TileMap.pxw - 24);
                    if (TileMap.pxh > 48 && (me.cy < 24 || me.cy > TileMap.pxh - 24))
                        me.cy = System.Math.Clamp(GameOps.FindFloorY(me.cx, TileMap.pxh - 48), 24, TileMap.pxh - 24);
                    me.cxSend = me.cx - 1;
                    Service.gI().charMove();
                }
                setChangingMapByRouter = false;
                changingMapSetAtMs = 0;
                InfoDlg.hide();
                engineLockSinceMs = 0;
                if (wasChanging && me.isInWaypoint())
                {
                    // Đổi chế độ dò tọa độ cổng + tăng stepStalls ngay (tránh ping-pong 5s reset lastProgressAtMs ở cùng 1 điểm chết!)
                    portalProbeMode = (portalProbeMode + 1) % 4;
                    stepStalls++;
                    int safeX = TileMap.pxw > 160
                        ? (me.cx < TileMap.pxw / 2 ? me.cx + 72 : me.cx - 72)
                        : (me.cx > 80 ? me.cx - 48 : me.cx + 48);
                    me.cx = System.Math.Clamp(safeX, 24, System.Math.Max(24, TileMap.pxw - 24));
                    me.cxSend = me.cx - 1;
                    Service.gI().charMove();
                }
            }
        }

        private static void ForceSendCharMove()
        {
            Char me = GameOps.Me;
            if (me != null && me.cx == me.cxSend && me.cy == me.cySend)
                me.cxSend = me.cx - 1;
            Service.gI().charMove();
        }

        private void TriggerMapChange(bool isOffline, long nowMs)
        {
            if (lastMapChangeReqMs > 0 && nowMs - lastMapChangeReqMs < 950L) return;
            lastMapChangeReqMs = nowMs;
            mapChangeAttempts++;
            if (isOffline) Service.gI().getMapOffline();
            else Service.gI().requestChangeMap();
            MarkChangingMapByRouter(nowMs);
        }

        private void ExecutePortalStep(RouteEdge edge, long nowMs)
        {
            Char me = GameOps.Me;
            if (me == null || Char.ischangingMap) return;
            if (GameCanvas.menu != null && GameCanvas.menu.showMenu) GameOps.CloseMenu();
            if (lastMapChangeReqMs > 0 && nowMs - lastMapChangeReqMs < 1050L) return;
            if (mapLoadedAtMs > 0 && nowMs - mapLoadedAtMs < 550L) return;
            Waypoint wp = MatchWaypoint(edge);
            if (wp == null) return;
            bool isTraining = TileMap.isTrainingMap();
            bool isAir = TileMap.isInAirMap();
            int prelimX = ComputePortalTarget(wp.minX, wp.minY, wp.maxX, wp.maxY,
                wp.isEnter, wp.isOffline, TileMap.pxw, wp.maxY, portalProbeMode).x;
            int floorY = (!wp.isEnter && !wp.isOffline) ? GameOps.FindFloorY(prelimX, wp.maxY) : wp.maxY;
            (int tx, int ty) = ComputePortalTarget(wp.minX, wp.minY, wp.maxX, wp.maxY,
                wp.isEnter, wp.isOffline, TileMap.pxw, floorY, portalProbeMode);

            bool inBox = IsInsideWaypoint(me.cx, me.cy, wp.minX, wp.minY, wp.maxX, wp.maxY, TileMap.mapID, isAir);
            // Nếu lần dò cổng trước vừa thất bại (portalProbeMode > 0) mà vẫn đứng đúng tọa độ cũ -> bắt buộc bước tới (tx, ty) mới!
            bool alreadyAligned = inBox && (portalProbeMode == 0 || (System.Math.Abs(me.cx - tx) <= 6 && System.Math.Abs(me.cy - ty) <= 12));
            long moveGap = (TileMap.isOfflineMap() || GameOps.ResetPointCountOnMap >= 2) ? 220L : (!GameScr.canAutoPlay ? 200L : 155L);
            if (!alreadyAligned && lastPortalMoveAtMs > 0 && nowMs - lastPortalMoveAtMs < moveGap)
                return;
            bool nearPortal = System.Math.Abs(me.cx - tx) <= 140 && System.Math.Abs(me.cy - ty) <= 140;
            int hopCap = GameOps.ResetPointCountOnMap >= 2 ? 36 : ((TileMap.isOfflineMap() || !GameScr.canAutoPlay || nearPortal) ? 48 : 96);
            ExecuteAtomicTransition(
                Char.ischangingMap,
                alreadyAligned,
                () => { lastPortalMoveAtMs = nowMs; return GameOps.TeleportTo(tx, ty, snapFloor: false, maxHopPx: hopCap); },
                () => IsInsideWaypoint(me.cx, me.cy, wp.minX, wp.minY, wp.maxX, wp.maxY, TileMap.mapID, isAir),
                () => ActionGate.TryPass(ActionChannel.Move),
                ForceSendCharMove,
                () => TriggerMapChange(wp.isOffline || isTraining, nowMs));
        }

        private static void ForceSendDropAnchorAndMove()
        {
            Char me = GameOps.Me;
            if (me == null) return;
            // Anti-rollback 3-packet anchor (x,y)->(x,y+1)->(x,y) từ MOD X PC XMap trước -23 khi nhảy Tháp Karin 46->47
            int baseY = me.cy;
            int bumpY = System.Math.Min(baseY + 1, System.Math.Max(24, TileMap.pxh - 1));
            me.cxSend = me.cx - 1;
            Service.gI().charMove();
            if (bumpY != baseY)
            {
                me.cy = bumpY;
                Service.gI().charMove();
                me.cy = baseY;
                Service.gI().charMove();
            }
        }

        private void ExecuteDropCoordStep(RouteEdge edge, long nowMs)
        {
            Char me = GameOps.Me;
            if (me == null || Char.ischangingMap) return;
            if (mapLoadedAtMs > 0 && nowMs - mapLoadedAtMs < 550L) return;
            if (lastMapChangeReqMs > 0 && nowMs - lastMapChangeReqMs < 950L) return;

            bool isAir = TileMap.isInAirMap();
            // Sau khi hạ Thần Mèo Karin (map 46), chờ tối đa 2.2s để cờ cTypePk hạ về 0 trước khi nhảy tháp
            if (isAir && me.cTypePk != 0 && stepStartedAtMs > 0 && nowMs - stepStartedAtMs < 2200L)
                return;

            (int baseTx, int ty) = ComputeDropTarget(edge.TargetX, edge.TargetY, TileMap.pxw, TileMap.pxh, isAir);
            if (baseTx < 0 || ty < 0) return;
            int tx = System.Math.Clamp(baseTx + dropNudgeDir * 28, 24, System.Math.Max(24, TileMap.pxw - 24));

            bool reachedDrop = IsAtDropThreshold(me.cx, me.cy, tx, ty, TileMap.pxh, isAir);
            if (!reachedDrop && lastPortalMoveAtMs > 0 && nowMs - lastPortalMoveAtMs < 140L)
                return;
            int dropHop = GameOps.ResetPointCountOnMap >= 3 ? GameOps.AirGlideStepPx : (GameOps.ResetPointCountOnMap >= 1 ? 48 : 64);
            int stepY = (isAir && System.Math.Abs(me.cx - tx) > 36 && me.cy < ty - 48) ? me.cy : ty;
            ExecuteAtomicTransition(
                Char.ischangingMap,
                reachedDrop,
                () => { lastPortalMoveAtMs = nowMs; return GameOps.TeleportTo(tx, stepY, snapFloor: false, maxHopPx: dropHop); },
                () => IsAtDropThreshold(me.cx, me.cy, tx, ty, TileMap.pxh, isAir),
                () => ActionGate.TryPass(ActionChannel.Move),
                ForceSendDropAnchorAndMove,
                () => { ForceSendDropAnchorAndMove(); TriggerMapChange(isOffline: false, nowMs); });
        }

        private void ExecuteNpcStep(RouteEdge edge)
        {
            if (GameCanvas.menu != null && GameCanvas.menu.showMenu)
            {
                bool picked = edge.MenuHints != null && edge.MenuHints.Length > 0
                    && GameOps.SelectMenuContains(edge.MenuHints);
                if (!picked)
                {
                    MyVector items = GameCanvas.menu.menuItems;
                    if (items != null && items.size() == 1 && ModConfig.Fold(GameOps.GetCommandText(items.elementAt(0) as Command)) == "ok")
                    { GameOps.SelectMenuIndex(0); menuOpened = false; return; }
                    int fb = edge.GetFallbackMenuIndex(npcMenuStep);
                    if (items != null && fb >= 0 && fb < items.size()) picked = GameOps.SelectMenuIndex(fb);
                    else { GameOps.CloseMenu(); menuOpened = false; return; }
                }
                if (picked) npcMenuStep++;
                return;
            }
            if (!menuOpened)
            {
                Npc npc = GameOps.FindNpc(edge.NpcId);
                if (npc != null && GameOps.ApproachAndOpenNpc(npc))
                {
                    menuOpened = true;
                    npcMenuStep = 0;
                }
            }
        }

        private static Waypoint MatchWaypoint(RouteEdge edge)
        {
            MyVector gos = TileMap.vGo;
            if (gos == null || gos.size() == 0) return null;

            string goalName = (TileMap.mapNames != null && edge.ToMap >= 0 && edge.ToMap < TileMap.mapNames.Length)
                ? ModConfig.Fold(TileMap.mapNames[edge.ToMap])
                : "";
            if (goalName.Length > 0)
            {
                for (int i = 0; i < gos.size(); i++)
                {
                    Waypoint w = gos.elementAt(i) as Waypoint;
                    string label = ExtractPopupFolded(w);
                    if (label.Length > 0 && label.Contains(goalName, StringComparison.Ordinal))
                        return w;
                }
            }

            Waypoint best = null;
            int bestMetric = edge.Side == PortalSide.Left ? int.MaxValue : int.MinValue;
            int midX = TileMap.pxw / 2;
            for (int i = 0; i < gos.size(); i++)
            {
                Waypoint w = gos.elementAt(i) as Waypoint;
                if (w == null) continue;
                int cx = (w.minX + w.maxX) / 2;
                if (edge.Side == PortalSide.Left)
                {
                    if (cx < bestMetric) { bestMetric = cx; best = w; }
                }
                else if (edge.Side == PortalSide.Right)
                {
                    if (cx > bestMetric) { bestMetric = cx; best = w; }
                }
                else
                {
                    int distMid = -System.Math.Abs(cx - midX);
                    if (distMid > bestMetric) { bestMetric = distMid; best = w; }
                }
            }
            return best ?? (gos.elementAt(0) as Waypoint);
        }

        private static string ExtractPopupFolded(Waypoint wp)
        {
            if (wp?.popup?.says == null || wp.popup.says.Length == 0) return "";
            return ModConfig.Fold(string.Join(" ", wp.popup.says));
        }
    }
}
