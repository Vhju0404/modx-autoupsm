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

#[test]
fn tile_set_lazy_rebuild_and_t_center_and_border_portal_goal_inward() {
    let world = SharedWorld::load(std::path::Path::new("nonexistent"));
    let tmw = 40u16;
    let tmh = 20u16;
    let mut maps = vec![0u8; (tmw * tmh) as usize];
    for x in 0..tmw as usize {
        maps[15 * tmw as usize + x] = 2; // floor T_TOP
        maps[16 * tmw as usize + x] = 1; // earth fill T_CENTER
    }
    let grid = Arc::new(MapGrid { tmw, tmh, maps });
    let mut st = SessionState::default();
    st.tile_id = 1;
    st.map_grid = Some(grid.clone());
    st.tile_types = world.build_tile_types(1, &grid);
    st.tile_types_ready = world.has_tile_sets();
    assert!(!st.tile_types_ready);
    assert!(st.tile_types.iter().all(|&t| t == 0));

    // Once cmd=-82 populates tile_sets, ensure_session_tile_types must rebuild st.tile_types immediately
    if let Ok(mut ts) = world.tile_sets.write() {
        ts.sets.push(vec![(T_TOP, vec![2]), (crate::world::pathfind::T_CENTER, vec![1])]);
    }
    assert!(world.ensure_session_tile_types(&mut st));
    assert!(st.tile_types_ready);
    assert_eq!(st.tile_types[15 * tmw as usize + 5], T_TOP);
    assert_eq!(st.tile_types[16 * tmw as usize + 5], crate::world::pathfind::T_CENTER);

    // T_CENTER must block BFS; border-column solid wall goal at right edge (col 39, row 14) must shift INWARD (row 14), NOT up to y=96!
    let mut types = st.tile_types.clone();
    for y in 4..20usize {
        types[y * tmw as usize + 39] = T_SOLIDGROUND;
    }
    types[14 * tmw as usize + 18] = crate::world::pathfind::T_CENTER;
    let (nx, ny, _) = find_next_hop(&grid, &types, 120, 360, 956, 360, 48).expect("path to right portal");
    assert!(nx > 120 && ny <= 360 && ny >= 312, "goal shifted to wrong height: ({nx},{ny})");
    // Must not step into T_CENTER tile at col 18 row 14
    let (nx2, ny2, _) = find_next_hop(&grid, &types, 420, 360, 468, 360, 48).expect("route over T_CENTER");
    assert!(!(nx2 == 444 && ny2 == 360), "stepped straight into T_CENTER wall: ({nx2},{ny2})");
}

#[test]
fn parse_tile_set_commits_all_sets_on_teamobi_trailing_eof_and_sanitizes_solid_blink() {
    use crate::proto::codec::{Packet, Writer};
    use crate::proto::rx::handle_packet;
    use crate::world::pathfind::{sanitize_open_point, T_BOTTOM, T_LEFT, T_RIGHT};

    // Reproduce exact TeaMobi v250 wire bug: header declares n_tile=37, body contains only 36 sets (0..35) then EOF.
    let mut w = Writer::with_capacity(256);
    w.write_u8(37);
    for t in 0..36u8 {
        if t == 9 {
            // tile_id=10 (Map 17/18): raw=28 has T_BOTTOM|T_RIGHT|T_LEFT|T_TOP
            w.write_i8(4);
            w.write_i32(T_BOTTOM);
            w.write_i8(1);
            w.write_u8(28);
            w.write_i32(T_RIGHT);
            w.write_i8(1);
            w.write_u8(28);
            w.write_i32(T_LEFT);
            w.write_i8(1);
            w.write_u8(28);
            w.write_i32(T_TOP);
            w.write_i8(2);
            w.write_u8(10);
            w.write_u8(28);
        } else {
            w.write_i8(1);
            w.write_i32(T_TOP);
            w.write_i8(1);
            w.write_u8(1);
        }
    }
    let world = SharedWorld::load(std::path::Path::new("nonexistent"));
    let mut st = SessionState::default();
    let pkt = Packet { cmd: -82, data: w.into_bytes() };
    let _ = handle_packet(&pkt, &mut st, &world, 1_000);
    assert!(world.has_tile_sets());
    assert_eq!(world.tile_sets.read().unwrap().sets.len(), 36);

    // Map 18 right-edge column 65 filled with raw=28 (0x200e solid wall): sanitize_open_point must shift inward.
    let tmw = 66u16;
    let tmh = 24u16;
    let mut maps = vec![0u8; (tmw * tmh) as usize];
    for y in 0..tmh as usize {
        maps[y * tmw as usize + 65] = 28;
    }
    let grid = MapGrid { tmw, tmh, maps };
    let types = world.build_tile_types(10, &grid);
    assert_eq!(types[8 * tmw as usize + 65], T_BOTTOM | T_RIGHT | T_LEFT | T_TOP);
    let (sx, sy) = sanitize_open_point(&grid, &types, 1572, 192);
    assert!(sx < 1560, "expected inward open x < 1560, got ({sx},{sy})");
    assert_eq!(sy, 192);
}

#[test]
fn npc_floor_snap_indoor_hop_cap_and_flyover_escalation() {
    let tmw = 30u16;
    let tmh = 20u16;
    let grid = Arc::new(MapGrid { tmw, tmh, maps: vec![0; (tmw * tmh) as usize] });
    let mut types = vec![0i32; (tmw * tmh) as usize];
    for x in 0..tmw as usize {
        types[14 * tmw as usize + x] = T_TOP | T_SOLIDGROUND; // floor y=336
    }
    let mut st = SessionState::default();
    st.map_id = 23; // offline indoor house (Nhà Broly)
    st.map_grid = Some(grid);
    st.tile_types = types;
    st.cx = 84;
    st.cy = 336;
    assert_eq!(crate::world::move_helper::resolve_npc_stand_y(&st, 320, 339), 336);

    let mut out = Vec::new();
    let mut last_mv = 0i64;
    let _ = crate::world::move_helper::move_toward_npc(&mut st, 320, 339, 1000, &mut last_mv, &mut out);
    assert!((st.cx - 84).abs() <= 48, "indoor hop exceeded 48px: {} -> {}", 84, st.cx);
    assert_eq!(st.cy, 336, "indoor move sank below floor: {}", st.cy);

    // ApproachEscState: Ground -> FlyOver on RESET_POINT -> Unreachable on second pull
    use crate::world::move_helper::{fly_over_step, ApproachEscState, ApproachMode};
    let mut esc = ApproachEscState::default();
    assert_eq!(esc.evaluate(5, 200, 0, 1000), ApproachMode::Ground);
    assert_eq!(esc.evaluate(5, 200, 1, 1500), ApproachMode::FlyOver);
    let mut f_out = Vec::new();
    let mut f_mv = 0i64;
    st.map_id = 9;
    st.cx = 804;
    st.cy = 456;
    let _ = fly_over_step(&mut st, 920, 456, &mut esc.top_y, 2000, &mut f_mv, &mut f_out);
    assert!(st.cy < 456 && (456 - st.cy) <= 30 && st.cx == 804, "flyOver must ascend vertically <=30px first: ({},{})", st.cx, st.cy);
    assert_eq!(esc.evaluate(5, 180, 2, 2600), ApproachMode::Unreachable);
}

#[test]
fn no_exp_watchdog_not_masked_by_zone_switch_plus_seeded_zone_and_grapes() {
    use crate::bot::combat::CombatEngine;
    use crate::bot::combat_helper::pick_safe_best_zone_seeded;
    use crate::bot::profile::FarmProfile;
    use crate::bot::survival::SurvivalEngine;
    use crate::state::{ItemSlot, ZoneEntry};

    // 1) Zone switch MUST NOT reset last_exp_ms
    let mut comb = CombatEngine::default();
    let mut surv = SurvivalEngine::default();
    let mut prof = FarmProfile::default();
    prof.no_exp_switch_sec = 35;
    prof.no_exp_restart_sec = 95;
    let mut st = SessionState::default();
    st.map_id = 9;
    st.zone_id = 5;
    st.task.task_id = 6;
    st.power = 35_000;
    st.zones = vec![ZoneEntry { zone_id: 2, num_players: 0, max_players: 15 }];
    st.zones_updated_ms = 40_000;
    comb.track_exp_progress(&st, 1_000);
    let mut out = Vec::new();
    let sw = comb.process_zone_switch(&mut st, &prof, &mut surv, "empty", -1, false, false, 40_000, &mut out);
    assert!(sw.is_some(), "should switch zone after 35s no-exp");
    assert_eq!(comb.last_exp_sec(40_000), 39, "zone switch MUST NOT reset last_exp_ms!");
    assert_eq!(comb.last_exp_sec(97_000), 96, "no_exp_restart_sec=95s must now trigger cleanly!");

    // 2) Seeded zone picker spreads equal-empty zones across different char_ids
    let zones: Vec<(i8, i8, i8, bool)> = (0..15).map(|z| (z, 0, 15, false)).collect();
    let z_a = pick_safe_best_zone_seeded(0, 3, 4, true, &zones, 101).unwrap();
    let z_b = pick_safe_best_zone_seeded(0, 3, 4, true, &zones, 102).unwrap();
    let z_c = pick_safe_best_zone_seeded(0, 3, 4, true, &zones, 103).unwrap();
    assert!(z_a != z_b && z_b != z_c, "seeded picker must spread across equal empty zones: {z_a},{z_b},{z_c}");

    // 3) Low stamina eats Nho xanh (212) before Nho tím (211)
    st.stamina = 50;
    st.max_stamina = 1000;
    prof.auto_purple_grape = 10;
    st.bag = vec![
        Some(ItemSlot { template_id: 211, quantity: 3, index_ui: 0, options: vec![] }),
        Some(ItemSlot { template_id: 212, quantity: 2, index_ui: 1, options: vec![] }),
    ];
    let mut gout = Vec::new();
    assert!(surv.try_eat_grape_if_low_stamina(&st, &prof, 5_000, &mut gout));
    assert_eq!(gout.len(), 1);
    assert_eq!(gout[0].cmd, -43);
    assert_eq!(gout[0].data[2], 1, "must prefer bag index 1 (Nho xanh 212) over Nho tim 211");
}
