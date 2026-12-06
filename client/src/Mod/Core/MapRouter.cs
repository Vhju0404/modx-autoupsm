using System;
using System.Collections.Generic;
using ModKit;

namespace Mod.Core
{
    /// <summary>
    /// Bộ điều hướng bản đồ clean-room dựa trên MapGraph (Dijkstra đầy đủ map NRO)
    /// + ControlLease (tầng Navigation) + vật lý cổng chống kẹt/chống kéo ngược + watchdog phạt cạnh 30s.
    /// </summary>
    public sealed class MapRouter : ModPluginBase
    {
        public static readonly MapRouter Instance = new MapRouter();
        private const string LeaseName = "core.nav";
        private const int StepTimeoutMs = 5500;
        private const int MaxReplans = 3;
        private const int MaxMoveStepPx = 180;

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

        public override string Name => "Core.MapRouter";
        public int TargetMapId => targetMapId;
        public int CurrentStepToMapId => (activeRoute != null && stepIndex >= 0 && stepIndex < activeRoute.Count) ? activeRoute[stepIndex].ToMap : -1;
        public void ReplanCurrentRoute() { activeRoute = null; stepIndex = 0; stepStalls = 0; menuOpened = false; npcMenuStep = 0; }
        public bool IsBusy => targetMapId >= 0;
        public bool OwnsChangingMapFlag => setChangingMapByRouter;
        public string StateLabel => IsBusy ? $"Nav->{targetMapId} ({stepIndex + 1}/{activeRoute?.Count ?? 0})" : "Idle";

        public bool GoTo(int goalMapId)
        {
            if (goalMapId < 0) return false;
            if (GameOps.InGame && TileMap.mapID == goalMapId) { Cancel(); return true; }
            targetMapId = goalMapId; activeRoute = null; stepIndex = 0; stepStalls = 0; replanCount = 0;
            stepStartedAtMs = 0; menuOpened = false; npcMenuStep = 0; lastMapChangeReqMs = 0; mapChangeAttempts = 0;
            return true;
        }

        public void Cancel()
        {
            targetMapId = -1; activeRoute = null; stepIndex = 0; stepStalls = 0; replanCount = 0;
            menuOpened = false; npcMenuStep = 0; lastMapChangeReqMs = 0; mapChangeAttempts = 0;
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
            if (!IsBusy) return;
            stepStalls = 0;
            menuOpened = false;
            npcMenuStep = 0;
            stepStartedAtMs = Environment.TickCount64;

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
            // Tự xả cờ Char.ischangingMap nếu chính MapRouter vừa bật nhưng server rớt gói quá hạn
            // (kể cả khi user vừa Cancel/Pause), không bao giờ đụng cờ do engine/Teleport tự bật.
            TryRecoverStaleChangingMap(nowMs);
            RecoverStuckEngineLocks(nowMs);

            if (!IsBusy || ModConfig.Paused || !GameOps.InGame || GameOps.IsDead) return;
            Char meCur = GameOps.Me;
            if (meCur == null || meCur.isTeleport || meCur.isUsePlane || Char.isLoadingMap) return;

            if (TileMap.mapID == targetMapId)
            {
                int reached = targetMapId;
                Cancel();
                ModIpc.EmitSignal("NAV_ARRIVED", reached.ToString());
                return;
            }

            if (!ControlLease.TryAcquire(LeaseName, LeaseTier.Navigation, 2500, nowMs, _ => { menuOpened = false; npcMenuStep = 0; }))
                return;

            if (activeRoute == null || stepIndex >= activeRoute.Count || activeRoute[stepIndex].FromMap != TileMap.mapID)
            {
                int planet = GameOps.Me != null ? GameOps.Me.cgender : -1;
                activeRoute = Graph.FindPath(TileMap.mapID, targetMapId, nowMs, allowCapsule: false, planet: planet);
                stepIndex = 0;
                stepStartedAtMs = nowMs;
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

            if (stepStartedAtMs > 0 && nowMs - stepStartedAtMs >= StepTimeoutMs)
            {
                ClearRouterChangingMapFlag();
                stepStalls++;
                stepStartedAtMs = nowMs;
                menuOpened = false; npcMenuStep = 0;
                if (stepStalls == 1 && edge.Kind == EdgeKind.Portal && GameOps.Me != null)
                {
                    int awayX = GameOps.Me.cx > 140 ? GameOps.Me.cx - 72 : GameOps.Me.cx + 72;
                    GameOps.MoveToward(awayX, GameOps.Me.cy, 72, snapFloor: true);
                }
                if (stepStalls >= 2)
                {
                    if (edge.Kind == EdgeKind.Portal && !TileMap.isOfflineMap() && nowMs - lastZoneResyncMs >= 15000L)
                    {
                        lastZoneResyncMs = nowMs;
                        int alt = GameOps.PickResyncZone(TileMap.zoneID, GameOps.PickBestZone(excludeCurrent: true));
                        if (GameOps.ChangeZone(alt)) { stepStalls = 0; mapChangeAttempts = 0; return; }
                    }
                    Graph.PenalizeEdge(edge.FromMap, edge.ToMap, nowMs, 30000);
                    activeRoute = null; replanCount++;
                    if (replanCount > MaxReplans)
                    {
                        int failedGoal = targetMapId; Cancel();
                        ModIpc.EmitSignal("NAV_STUCK", $"{TileMap.mapID}->{failedGoal}");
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

        /// <summary>
        /// Tính đúng điểm đích của waypoint (thuần logic, test độc lập được):
        /// luôn nằm chặt bên trong hitbox [minX..maxX, minY..maxY] theo Char.isInWaypoint() (Char.cs:1718)
        /// và không kéo snapFloor làm lệch cổng treo trên cao.
        /// </summary>
        public static (int x, int y) ComputePortalTarget(int minX, int minY, int maxX, int maxY,
            bool isEnter, bool isOffline, int mapWidth, int floorY)
        {
            int tx;
            if (!isEnter && !isOffline && maxX <= 60)
                tx = System.Math.Clamp(minX + 12, minX, maxX);
            else if (!isEnter && !isOffline && mapWidth > 120 && minX >= mapWidth - 60)
                tx = System.Math.Clamp(maxX - 12, minX, maxX);
            else
                tx = (minX + maxX) / 2;

            int ty = maxY;
            if (!isEnter && !isOffline && floorY > 0 && System.Math.Abs(floorY - maxY) <= 36)
                ty = System.Math.Clamp(floorY, minY, maxY);

            return (tx, ty);
        }

        /// <summary>
        /// Tính tọa độ rơi đáy map trên không (Thần Điện 45 / Tháp Karin 46 / Hành tinh Kaio 48).
        /// Callee Char.isInWaypoint() (Char.cs:1698) kiểm tra TileMap.isInAirMap() &amp;&amp; cy >= TileMap.pxh - 48,
        /// nên luôn nhắm TileMap.pxh - 24 thay vì giá trị cứng 576.
        /// </summary>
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

        /// <summary>
        /// Kiểm tra tọa độ (cx, cy) đã nằm trong vùng kích hoạt waypoint chưa (thuần logic, test độc lập được).
        /// Khớp Char.isInWaypoint() (Char.cs:1710, 1718) và hitbox [minX..maxX, minY..maxY] của cổng isEnter.
        /// </summary>
        public static bool IsInsideWaypoint(int cx, int cy, int minX, int minY, int maxX, int maxY,
            int mapId, bool isAirMap)
        {
            if ((mapId == 47 || isAirMap) && cy <= minY + maxY && cx > minX && cx < maxX)
                return true;
            return cx >= minX && cx <= maxX && cy >= minY && cy <= maxY;
        }

        public static bool IsAtDropThreshold(int cx, int cy, int tx, int ty, int mapHeight, bool isAirMap)
            => (isAirMap && mapHeight > 48 && cy >= mapHeight - 48) || (cx == tx && cy == ty);

        /// <summary>
        /// Chuyển cảnh atomic trong đúng 1 slot ActionChannel.Move:
        /// nếu chưa ở trong vùng kích hoạt thì bước MoveToward tự tiêu thụ 1 slot và gửi charMove();
        /// ngay khi đáp vào vùng kích hoạt ở bước cuối, gọi thẳng fireMapChange trên CÙNG tick (không gọi lại ActionGate,
        /// chặn hẳn cửa sổ 140ms bị trọng lực kéo lệch ở cổng treo / cổng isEnter).
        /// </summary>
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
            bool locked = Char.ischangingMap || me.isTeleport || me.isUsePlane;
            if (!locked) { engineLockSinceMs = 0; engineLockMapId = TileMap.mapID; return; }
            if (engineLockSinceMs == 0 || engineLockMapId != TileMap.mapID)
            {
                engineLockSinceMs = nowMs;
                engineLockMapId = TileMap.mapID;
                return;
            }
            long limit = (me.isTeleport || me.isUsePlane) ? 14000L : 8500L;
            if (nowMs - engineLockSinceMs >= limit)
            {
                Char.ischangingMap = false;
                Char.isLockKey = false;
                me.isTeleport = false;
                me.isUsePlane = false;
                setChangingMapByRouter = false;
                changingMapSetAtMs = 0;
                InfoDlg.hide();
                engineLockSinceMs = 0;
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
            if (lastMapChangeReqMs > 0 && nowMs - lastMapChangeReqMs < 1200L) return;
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
            if (lastMapChangeReqMs > 0 && nowMs - lastMapChangeReqMs < 1200L) return;
            if (mapLoadedAtMs > 0 && nowMs - mapLoadedAtMs < 750L) return;
            Waypoint wp = MatchWaypoint(edge);
            if (wp == null) return;
            bool isTraining = TileMap.isTrainingMap();
            bool isAir = TileMap.isInAirMap();
            int probeX = (wp.minX + wp.maxX) / 2;
            int floorY = (!wp.isEnter && !wp.isOffline) ? GameOps.FindFloorY(probeX, wp.maxY) : wp.maxY;
            (int tx, int ty) = ComputePortalTarget(wp.minX, wp.minY, wp.maxX, wp.maxY,
                wp.isEnter, wp.isOffline, TileMap.pxw, floorY);

            bool isEdgeWalk = !wp.isEnter && (wp.maxX <= 60 || (TileMap.pxw > 120 && wp.minX >= TileMap.pxw - 60));
            int walkX = wp.maxX <= 60 ? 4 : TileMap.pxw - 4;
            if ((isTraining || stepStalls >= 1 || mapChangeAttempts >= 1) && isEdgeWalk && System.Math.Abs(me.cx - walkX) <= 140)
            {
                if (System.Math.Abs(me.cx - walkX) <= 24)
                {
                    int inX = wp.maxX <= 60 ? 72 : TileMap.pxw - 72;
                    GameOps.MoveToward(inX, ty, 72, snapFloor: true);
                    return;
                }
                if (me.currentMovePoint == null || System.Math.Abs(me.currentMovePoint.xEnd - walkX) > 24)
                { me.currentMovePoint = new MovePoint(walkX, ty); me.cdir = walkX >= me.cx ? 1 : -1; }
                return;
            }

            bool inBox = IsInsideWaypoint(me.cx, me.cy, wp.minX, wp.minY, wp.maxX, wp.maxY, TileMap.mapID, isAir);
            ExecuteAtomicTransition(
                Char.ischangingMap,
                inBox,
                () => GameOps.MoveToward(tx, ty, MaxMoveStepPx, snapFloor: false, exact: true),
                () => IsInsideWaypoint(me.cx, me.cy, wp.minX, wp.minY, wp.maxX, wp.maxY, TileMap.mapID, isAir),
                () => ActionGate.TryPass(ActionChannel.Move),
                ForceSendCharMove,
                () => TriggerMapChange(wp.isOffline || isTraining, nowMs));
        }

        private void ExecuteDropCoordStep(RouteEdge edge, long nowMs)
        {
            Char me = GameOps.Me;
            if (me == null || Char.ischangingMap) return;

            bool isAir = TileMap.isInAirMap();
            (int tx, int ty) = ComputeDropTarget(edge.TargetX, edge.TargetY, TileMap.pxw, TileMap.pxh, isAir);
            if (tx < 0 || ty < 0) return;

            bool reachedDrop = IsAtDropThreshold(me.cx, me.cy, tx, ty, TileMap.pxh, isAir);
            ExecuteAtomicTransition(
                Char.ischangingMap,
                reachedDrop,
                () => GameOps.MoveToward(tx, ty, MaxMoveStepPx, snapFloor: false, exact: true),
                () => IsAtDropThreshold(me.cx, me.cy, tx, ty, TileMap.pxh, isAir),
                () => ActionGate.TryPass(ActionChannel.Move),
                ForceSendCharMove,
                () => TriggerMapChange(isOffline: false, nowMs));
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
