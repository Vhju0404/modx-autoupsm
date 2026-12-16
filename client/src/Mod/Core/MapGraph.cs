using System;
using System.Collections.Generic;

namespace Mod.Core
{
    public enum EdgeKind
    {
        Portal = 0,
        NpcMenu = 1,
        Capsule = 2,
        DropCoord = 3
    }

    public enum PortalSide
    {
        Auto = 0,
        Left = 1,
        Right = 2,
        Center = 3
    }

    public readonly struct RouteEdge
    {
        public readonly int FromMap;
        public readonly int ToMap;
        public readonly EdgeKind Kind;
        public readonly int Cost;
        public readonly PortalSide Side;
        public readonly int NpcId;
        public readonly string[] MenuHints;
        public readonly int FallbackMenuIndex;
        public readonly int[] FallbackMenuSteps;
        public readonly int TargetX;
        public readonly int TargetY;
        public readonly int RequiredPlanet; // -1 = mọi hành tinh, 0=TĐ, 1=NM, 2=XD

        public RouteEdge(int fromMap, int toMap, EdgeKind kind, int cost = 10,
            PortalSide side = PortalSide.Auto, int npcId = -1, string[] menuHints = null,
            int fallbackMenuIndex = -1, int targetX = -1, int targetY = -1, int requiredPlanet = -1,
            int[] fallbackMenuSteps = null)
        {
            FromMap = fromMap;
            ToMap = toMap;
            Kind = kind;
            Cost = cost < 1 ? 1 : cost;
            Side = side;
            NpcId = npcId;
            MenuHints = menuHints;
            FallbackMenuIndex = fallbackMenuIndex;
            FallbackMenuSteps = fallbackMenuSteps;
            TargetX = targetX;
            TargetY = targetY;
            RequiredPlanet = requiredPlanet;
        }

        public int GetFallbackMenuIndex(int menuStep)
        {
            if (FallbackMenuSteps != null && FallbackMenuSteps.Length > 0)
            {
                int idx = System.Math.Clamp(menuStep, 0, FallbackMenuSteps.Length - 1);
                return FallbackMenuSteps[idx];
            }
            return FallbackMenuIndex;
        }
    }

    /// <summary>
    /// Đồ thị bản đồ NRO v250 đầy đủ, đối chiếu trực tiếp từ liên kết map thực tế.
    /// Chạy Dijkstra có trọng số + lọc hành tinh + phạt cạnh kẹt 30s tự tìm đường vòng.
    /// </summary>
    public sealed class MapGraph
    {
        private const int MaxPathNodes = 128;
        private readonly Dictionary<int, List<RouteEdge>> adj = new Dictionary<int, List<RouteEdge>>();
        private readonly Dictionary<long, long> penaltyUntil = new Dictionary<long, long>();
        private readonly object graphLock = new object();

        public MapGraph(bool loadDefaultNroMaps = true)
        {
            if (loadDefaultNroMaps)
                SeedVerifiedNroMaps();
        }

        public void RegisterEdge(RouteEdge edge)
        {
            lock (graphLock)
            {
                if (!adj.TryGetValue(edge.FromMap, out var list))
                {
                    list = new List<RouteEdge>(4);
                    adj[edge.FromMap] = list;
                }
                for (int i = 0; i < list.Count; i++)
                {
                    if (list[i].ToMap == edge.ToMap && list[i].Kind == edge.Kind && list[i].RequiredPlanet == edge.RequiredPlanet)
                    {
                        list[i] = edge;
                        return;
                    }
                }
                list.Add(edge);
            }
        }

        public void RegisterBidirectionalPortal(int mapA, int mapB, int cost = 10)
        {
            RegisterEdge(new RouteEdge(mapA, mapB, EdgeKind.Portal, cost, PortalSide.Right));
            RegisterEdge(new RouteEdge(mapB, mapA, EdgeKind.Portal, cost, PortalSide.Left));
        }

        public void RegisterChain(int[] maps, int cost = 10)
        {
            if (maps == null || maps.Length < 2) return;
            for (int i = 0; i < maps.Length - 1; i++)
                RegisterBidirectionalPortal(maps[i], maps[i + 1], cost);
        }

        public void PenalizeEdge(int fromMap, int toMap, long nowMs, int durationMs = 30000)
        {
            long key = EdgeKey(fromMap, toMap);
            lock (graphLock)
                penaltyUntil[key] = nowMs + System.Math.Max(1000, durationMs);
        }

        public void ClearPenalties()
        {
            lock (graphLock) penaltyUntil.Clear();
        }

        public int OutgoingCount(int mapId, int planet = -1)
        {
            lock (graphLock)
            {
                if (!adj.TryGetValue(mapId, out var edges)) return 0;
                int cnt = 0;
                for (int i = 0; i < edges.Count; i++)
                {
                    RouteEdge e = edges[i];
                    if (e.RequiredPlanet >= 0 && planet >= 0 && e.RequiredPlanet != planet) continue;
                    cnt++;
                }
                return cnt;
            }
        }

        public List<RouteEdge> FindPath(int startMap, int goalMap, long nowMs, bool allowCapsule = false, int planet = -1)
        {
            if (startMap == goalMap) return new List<RouteEdge>(0);

            lock (graphLock)
            {
                var dist = new Dictionary<int, int>(96) { [startMap] = 0 };
                var prev = new Dictionary<int, RouteEdge>(96);
                var visited = new HashSet<int>();
                var frontier = new List<int>(96) { startMap };

                while (frontier.Count > 0)
                {
                    int bestIdx = 0;
                    int bestDist = dist[frontier[0]];
                    for (int i = 1; i < frontier.Count; i++)
                    {
                        int d = dist[frontier[i]];
                        if (d < bestDist) { bestDist = d; bestIdx = i; }
                    }

                    int u = frontier[bestIdx];
                    frontier.RemoveAt(bestIdx);
                    if (!visited.Add(u)) continue;
                    if (u == goalMap) break;

                    if (!adj.TryGetValue(u, out var edges)) continue;
                    for (int i = 0; i < edges.Count; i++)
                    {
                        RouteEdge e = edges[i];
                        if (e.Kind == EdgeKind.Capsule && !allowCapsule) continue;
                        if (e.RequiredPlanet >= 0 && planet >= 0 && e.RequiredPlanet != planet) continue;

                        int stepCost = e.Cost;
                        if (penaltyUntil.TryGetValue(EdgeKey(e.FromMap, e.ToMap), out long until) && until > nowMs)
                            stepCost += 500;

                        int nd = bestDist + stepCost;
                        if (!dist.TryGetValue(e.ToMap, out int cur) || nd < cur)
                        {
                            dist[e.ToMap] = nd;
                            prev[e.ToMap] = e;
                            if (!visited.Contains(e.ToMap)) frontier.Add(e.ToMap);
                        }
                    }
                }

                if (!prev.ContainsKey(goalMap)) return null;

                var path = new List<RouteEdge>(24);
                int curNode = goalMap;
                int guard = 0;
                while (curNode != startMap && guard++ < MaxPathNodes)
                {
                    if (!prev.TryGetValue(curNode, out RouteEdge edge)) return null;
                    path.Add(edge);
                    curNode = edge.FromMap;
                }
                if (curNode != startMap) return null;
                path.Reverse();
                return path;
            }
        }

        private static long EdgeKey(int from, int to) => ((long)from << 32) | (uint)to;

        private void SeedVerifiedNroMaps()
        {
            // 1. Trái Đất (đối chiếu chuỗi thật: 42-0-1-2-3-4-5-6, 39-21-0, 3-27-28-29-30, 5-29, 2-24, 1-47-111)
            RegisterChain(new[] { 42, 0, 1, 2, 3, 4, 5, 6 });
            RegisterChain(new[] { 39, 21, 0 }, 8);
            RegisterChain(new[] { 3, 27, 28, 29, 30 });
            RegisterBidirectionalPortal(5, 29, 10);
            RegisterBidirectionalPortal(2, 24, 10);
            RegisterBidirectionalPortal(1, 47, 12);
            RegisterBidirectionalPortal(47, 111, 12);
            // Tháp Karin & Thần Điện: đi lên qua portal, đi xuống bằng rơi tọa độ (100, 576)
            RegisterEdge(new RouteEdge(47, 46, EdgeKind.Portal, 12, PortalSide.Center));
            RegisterEdge(new RouteEdge(46, 45, EdgeKind.Portal, 12, PortalSide.Center));
            RegisterEdge(new RouteEdge(46, 47, EdgeKind.DropCoord, 12, targetX: 100, targetY: 576));
            RegisterEdge(new RouteEdge(45, 46, EdgeKind.DropCoord, 12, targetX: 100, targetY: 576));
            RegisterEdge(new RouteEdge(45, 48, EdgeKind.NpcMenu, 18, npcId: 19, menuHints: new[] { "denkaio", "gotokaio", "kaio" }, fallbackMenuIndex: 3));
            RegisterEdge(new RouteEdge(48, 45, EdgeKind.NpcMenu, 18, npcId: 20,
                menuHints: new[] { "vethandien", "dichuyen", "palace", "kami", "move", "pindah" },
                fallbackMenuIndex: 3, fallbackMenuSteps: new[] { 3, 0 }));

            // 2. Namek (đối chiếu chuỗi thật: 43-7-8-9-11-12-13-10 — map 10 nằm sau Đảo Guru 13!)
            RegisterChain(new[] { 43, 7, 8, 9, 11, 12, 13, 10 });
            RegisterChain(new[] { 40, 22, 7 }, 8);
            RegisterChain(new[] { 11, 31, 32, 33, 34 });
            RegisterBidirectionalPortal(13, 33, 10);
            RegisterBidirectionalPortal(9, 25, 10);

            // 3. Xayda (đối chiếu chuỗi thật: 52-44-14-15-16-17-18-20-19 và nhánh 17-35-36-37-38)
            RegisterChain(new[] { 52, 44, 14, 15, 16, 17, 18, 20, 19 });
            RegisterChain(new[] { 41, 23, 14 }, 8);
            RegisterChain(new[] { 17, 35, 36, 37, 38 });
            RegisterBidirectionalPortal(20, 37, 10);
            RegisterBidirectionalPortal(16, 26, 10);

            // 4. Liên hành tinh & Siêu Thị (84) qua Trạm tàu vũ trụ (24/25/26) — VN / EN (u1) / ID (naga)
            RegisterEdge(new RouteEdge(24, 25, EdgeKind.NpcMenu, 25, npcId: 10, menuHints: new[] { "namek", "namec" }, fallbackMenuIndex: 0));
            RegisterEdge(new RouteEdge(24, 26, EdgeKind.NpcMenu, 25, npcId: 10, menuHints: new[] { "xayda", "saiya", "saiyan" }, fallbackMenuIndex: 1));
            RegisterEdge(new RouteEdge(24, 84, EdgeKind.NpcMenu, 25, npcId: 10, menuHints: new[] { "sieuthi", "supermarket", "market" }, fallbackMenuIndex: 2));
            RegisterEdge(new RouteEdge(25, 24, EdgeKind.NpcMenu, 25, npcId: 11, menuHints: new[] { "traidat", "earth", "bumi" }, fallbackMenuIndex: 0));
            RegisterEdge(new RouteEdge(25, 26, EdgeKind.NpcMenu, 25, npcId: 11, menuHints: new[] { "xayda", "saiya", "saiyan" }, fallbackMenuIndex: 1));
            RegisterEdge(new RouteEdge(25, 84, EdgeKind.NpcMenu, 25, npcId: 11, menuHints: new[] { "sieuthi", "supermarket", "market" }, fallbackMenuIndex: 2));
            RegisterEdge(new RouteEdge(26, 24, EdgeKind.NpcMenu, 25, npcId: 12, menuHints: new[] { "traidat", "earth", "bumi" }, fallbackMenuIndex: 0));
            RegisterEdge(new RouteEdge(26, 25, EdgeKind.NpcMenu, 25, npcId: 12, menuHints: new[] { "namek", "namec" }, fallbackMenuIndex: 1));
            RegisterEdge(new RouteEdge(26, 84, EdgeKind.NpcMenu, 25, npcId: 12, menuHints: new[] { "sieuthi", "supermarket", "market" }, fallbackMenuIndex: 2));
            // Rời Siêu Thị (84) về đúng trạm tàu hành tinh gốc (24 + planet)
            RegisterEdge(new RouteEdge(84, 24, EdgeKind.NpcMenu, 25, npcId: 10, menuHints: new[] { "traidat", "earth", "bumi", "ve", "back", "return", "kembali" }, fallbackMenuIndex: 0, requiredPlanet: 0));
            RegisterEdge(new RouteEdge(84, 25, EdgeKind.NpcMenu, 25, npcId: 10, menuHints: new[] { "namek", "namec", "ve", "back", "return", "kembali" }, fallbackMenuIndex: 0, requiredPlanet: 1));
            RegisterEdge(new RouteEdge(84, 26, EdgeKind.NpcMenu, 25, npcId: 10, menuHints: new[] { "xayda", "saiya", "saiyan", "ve", "back", "return", "kembali" }, fallbackMenuIndex: 0, requiredPlanet: 2));

            // 5. Nappa / Fide (68..83, 63..67) qua Thành phố Vegeta (19)
            RegisterEdge(new RouteEdge(19, 68, EdgeKind.NpcMenu, 25, npcId: 12, menuHints: new[] { "nappa" }, fallbackMenuIndex: 1));
            RegisterEdge(new RouteEdge(68, 19, EdgeKind.NpcMenu, 25, npcId: 12, menuHints: new[] { "vegeta", "xayda", "saiya", "ve", "back", "kembali" }, fallbackMenuIndex: 0));
            RegisterChain(new[] { 68, 69, 70, 71, 72, 64, 65, 63, 66, 67, 73, 74, 75, 76, 77, 81, 82, 83, 79, 80 });

            // 6. Hành tinh Cold (105..110): vào nhanh 19->109 qua Cui (NPC 12); nối thông 2 chiều 80<->105 (Núi Khỉ Đỏ <-> Cánh đồng tuyết)
            //    để mọi map Cold (109->105->80->...->68->19) đều có đường thoát hợp lệ không cần bịa NPC ảo ở 109.
            RegisterEdge(new RouteEdge(19, 109, EdgeKind.NpcMenu, 25, npcId: 12, menuHints: new[] { "cold" }, fallbackMenuIndex: 0));
            RegisterChain(new[] { 109, 108, 107, 110, 106 });
            RegisterBidirectionalPortal(109, 105, 10);
            RegisterBidirectionalPortal(109, 106, 10);
            RegisterBidirectionalPortal(106, 107, 10);
            RegisterBidirectionalPortal(108, 105, 10);
            RegisterBidirectionalPortal(80, 105, 10);

            // 7. Tương Lai (92..103) qua Rừng Bamboo/Dương Xỉ/Nam Kamê (27/28/29) <-> Nhà Bunma Tương Lai (102)
            RegisterEdge(new RouteEdge(27, 102, EdgeKind.NpcMenu, 25, npcId: 38, menuHints: new[] { "tuonglai", "future", "masadepan" }, fallbackMenuIndex: 1));
            RegisterEdge(new RouteEdge(28, 102, EdgeKind.NpcMenu, 25, npcId: 38, menuHints: new[] { "tuonglai", "future", "masadepan" }, fallbackMenuIndex: 1));
            RegisterEdge(new RouteEdge(29, 102, EdgeKind.NpcMenu, 25, npcId: 38, menuHints: new[] { "tuonglai", "future", "masadepan" }, fallbackMenuIndex: 1));
            RegisterEdge(new RouteEdge(102, 27, EdgeKind.NpcMenu, 25, npcId: 38, menuHints: new[] { "quakhu", "past", "masalalu", "bamboo", "traidat", "earth", "bumi" }, fallbackMenuIndex: 1));
            RegisterChain(new[] { 102, 92, 93, 94, 96, 97, 98, 99, 100, 103 });

            // 8. Doanh Trại (53..62), Khí Ga (147..152) & Khu vực mở rộng (127, 131..133)
            //    Vào 27->53 bắt buộc 1 chiều qua NPC Lính canh (25); ra 53->27 là 1 chiều qua cổng trái.
            //    Chuỗi phòng 53..57 có cổng đi tiếp (mở sau khi dọn quái/boss phòng) và cổng lùi về tới 53->27.
            RegisterEdge(new RouteEdge(27, 53, EdgeKind.NpcMenu, 25, npcId: 25, menuHints: new[] { "doanhtrai", "vao", "barracks", "redribbon", "enter", "masuk" }, fallbackMenuIndex: 0));
            RegisterEdge(new RouteEdge(53, 27, EdgeKind.Portal, 10, PortalSide.Left));
            RegisterChain(new[] { 53, 58, 59, 60, 61, 62, 55, 56, 54, 57 });
            RegisterChain(new[] { 149, 147, 152, 151, 148 });
            RegisterEdge(new RouteEdge(52, 127, EdgeKind.NpcMenu, 25, npcId: 44, menuHints: new[] { "ngocrong", "sao", "den" }, fallbackMenuIndex: 0));
            RegisterEdge(new RouteEdge(127, 52, EdgeKind.NpcMenu, 25, npcId: 44, menuHints: new[] { "ve", "xayda" }, fallbackMenuIndex: 2));
            RegisterEdge(new RouteEdge(80, 131, EdgeKind.NpcMenu, 25, npcId: 60, menuHints: new[] { "yardart", "hanh" }, fallbackMenuIndex: 0));
            RegisterEdge(new RouteEdge(131, 80, EdgeKind.NpcMenu, 25, npcId: 60, menuHints: new[] { "ve", "nappa" }, fallbackMenuIndex: 1));
            RegisterChain(new[] { 131, 132, 133 });
        }
    }
}
