use std::sync::Arc;

use crate::state::SessionState;
use crate::world::graph::MapGraph;
use crate::world::pathfind::{find_next_hop, T_SOLIDGROUND};
use crate::world::shared::{compute_bounded_step_y, MapGrid, SharedWorld, T_TOP};
use crate::world::xmap::{compute_portal_target, move_toward, teleport_to_capped, Navigator};

#[test]
fn drop_from_karin_tower_46_steps_bounded_resends_move_and_never_penalizes_30s() {
    let world = SharedWorld::load(std::path::Path::new("nonexistent"));
    let graph = MapGraph::nro_default();
    let mut nav = Navigator::default();
    let mut st = SessionState::default();
    st.map_id = 46;
    st.map_entered_ms = 0;
    st.map_grid = Some(Arc::new(MapGrid {
        tmw: 25,
        tmh: 25, // pxw=600, pxh=600
        maps: vec![0; 625],
    }));
    st.tile_types = vec![0; 625];
    st.cx = 300;
    st.cy = 240;

    nav.goto(47, 46);
    let mut t = 1000i64;
    let mut saw_change_req = false;
    let mut max_step_dy = 0i16;
    for _ in 0..20 {
        let prev_y = st.cy;
        let pkts = nav.tick(&mut st, &graph, &world, t);
        max_step_dy = max_step_dy.max((st.cy - prev_y).abs());
        if pkts.iter().any(|p| p.cmd == -23) {
            saw_change_req = true;
            assert!(pkts.iter().any(|p| p.cmd == -7), "step_drop must send char_move with request_change_map");
            break;
        }
        t += 180;
    }
    assert!(saw_change_req, "expected request_change_map on 46->47 drop");
    assert!(max_step_dy <= 64, "drop hop exceeded 64px: {max_step_dy}");

    let pkts_stall = nav.tick(&mut st, &graph, &world, t + 6000);
    assert!(!pkts_stall.is_empty(), "expected nudge recovery move on drop stall");
    assert!(!nav.penalties.contains_key(&(46, 47)), "46->47 must never be penalized 30s");
}

#[test]
fn portal_target_and_bounded_step_match_csharp() {
    assert_eq!(compute_portal_target(0, 260, 24, 336, false, false, 1200, 336, 0), (20, 336));
    assert_eq!(compute_portal_target(0, 260, 24, 336, false, false, 1200, 336, 1), (24, 298));
    assert_eq!(compute_portal_target(0, 260, 24, 336, false, false, 1200, 336, 2), (12, 262));
    assert_eq!(compute_portal_target(1176, 260, 1200, 336, false, false, 1200, 336, 0), (1180, 336));
    assert_eq!(compute_portal_target(744, 360, 768, 384, false, true, 768, 384, 0), (748, 384));
    assert_eq!(compute_portal_target(456, 312, 528, 336, true, true, 768, 336, 0), (492, 336));
    assert_eq!(compute_portal_target(400, 0, 520, 160, false, false, 1200, 384, 0), (460, 80));
    assert_eq!(compute_bounded_step_y(1080, 860, 240, 96, false, false), 984);
}

#[test]
fn deep_underground_map47_climbs_purely_vertically_before_horizontal_walk() {
    // Reproduces live sv7 Map 47 (Rừng Karin, tmh=20 => pxh=480, floor at y=336 => gy=14)
    // where bots got pushed to (139, 558) / (100, 552) — 6 tiles below ground (> old r=3 cap!).
    let tmw = 40u16;
    let tmh = 20u16;
    let grid = Arc::new(MapGrid { tmw, tmh, maps: vec![0; (tmw * tmh) as usize] });
    let mut types = vec![0i32; (tmw * tmh) as usize];
    for y in 14..20usize {
        for x in 0..tmw as usize {
            types[y * tmw as usize + x] = if y == 14 { T_TOP | T_SOLIDGROUND } else { T_SOLIDGROUND };
        }
    }

    // 1) Pure BFS hop from (139, 478) buried 6 tiles deep must climb straight UP with dx==0 (never cut sideways!)
    let (nx, ny, done) = find_next_hop(&grid, &types, 139, 478, 520, 336, 48).expect("must escape deep dirt");
    assert!(!done);
    assert_eq!(nx, 139, "must climb purely vertically out of dirt, got nx={nx}");
    assert_eq!(ny, 336, "must target open surface y=336 directly above, got ny={ny}");

    // 2) Full teleport_to_capped simulation from (139, 558) -> (520, 336) with cap=48px:
    //    must NEVER move horizontally while st.cy > 336, and must reach (520, 336) cleanly!
    let mut st = SessionState::default();
    st.map_id = 47;
    st.map_grid = Some(grid);
    st.tile_types = types;
    st.cx = 139;
    st.cy = 558;
    st.reset_point_count = 4; // forces cap=48
    let mut out = Vec::new();
    let mut arrived = false;
    for _ in 0..25 {
        let prev_x = st.cx;
        let prev_y = st.cy;
        arrived = teleport_to_capped(&mut st, 520, 336, false, 48, &mut out);
        if prev_y > 336 {
            assert_eq!(st.cx, prev_x, "moved sideways while still buried at y={prev_y}: {prev_x} -> {}", st.cx);
            assert!(st.cy < prev_y, "must ascend vertically from y={prev_y}, got {}", st.cy);
        }
        if arrived {
            break;
        }
    }
    assert!(arrived, "failed to reach Bo Mong (520,336), stopped at ({},{})", st.cx, st.cy);
    assert_eq!((st.cx, st.cy), (520, 336));

    // 3) move_toward must honor 350ms RESET_POINT settle window
    st.cx = 139;
    st.cy = 336;
    st.last_reset_point_ms = 5_000;
    let mut last_mv = 0i64;
    let mut pkt_settle = Vec::new();
    let ok_early = move_toward(&mut st, 520, 336, 96, false, 5_200, &mut last_mv, &mut pkt_settle);
    assert!(!ok_early && pkt_settle.is_empty(), "must wait 350ms after RESET_POINT");
    let _ = move_toward(&mut st, 520, 336, 96, false, 5_400, &mut last_mv, &mut pkt_settle);
    assert!(!pkt_settle.is_empty(), "must resume moving once 350ms settle elapses");
}
