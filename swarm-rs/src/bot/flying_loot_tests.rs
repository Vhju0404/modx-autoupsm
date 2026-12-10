use std::path::Path;
use std::sync::Arc;

use crate::bot::combat::CombatEngine;
use crate::bot::combat_helper::{
    can_tdlt_stand_still_for_mob, compute_effective_vertical_range, compute_loot_pick_y,
    is_loot_owner_accessible_for_item, should_hover_keep_nudge, AIR_GLIDE_STEP_PX,
};
use crate::bot::loot_pick::LootPickState;
use crate::bot::profile::FarmProfile;
use crate::bot::quest::QuestEngine;
use crate::bot::survival::SurvivalEngine;
use crate::state::{ItemMapState, MobState, ScreenPhase, SessionState};
use crate::world::shared::{ItemTemplateMeta, MapGrid, MobTemplateMeta, SharedWorld, SkillMeta};
use crate::world::xmap::Navigator;

fn flat_floor_grid(floor_row: usize) -> (Arc<MapGrid>, Vec<i32>) {
    let tmw = 60usize;
    let tmh = 20usize;
    let mut maps = vec![0u8; tmw * tmh];
    let mut types = vec![0i32; tmw * tmh];
    for col in 0..tmw {
        let idx = floor_row * tmw + col;
        maps[idx] = 1;
        types[idx] = 2; // T_TOP
    }
    (Arc::new(MapGrid { tmw: tmw as u16, tmh: tmh as u16, maps }), types)
}

fn flying_test_world() -> Arc<SharedWorld> {
    let world = SharedWorld::load(Path::new("nonexistent"));
    if let Ok(mut m) = world.meta.write() {
        m.skills.insert(
            4,
            SkillMeta {
                skill_id: 4,
                template_id: 4,
                name: "Chiêu đấm Galick".into(),
                skill_type: 1,
                mana_use_type: 0,
                mana_use: 1,
                cooldown_ms: 400,
                dx: 56,
                dy: 54,
                max_fight: 1,
                damage: 100,
                point: 1,
            },
        );
        m.skills.insert(
            1,
            SkillMeta {
                skill_id: 1,
                template_id: 1,
                name: "Kamejoko".into(),
                skill_type: 1,
                mana_use_type: 0,
                mana_use: 1,
                cooldown_ms: 400,
                dx: 400,
                dy: 250,
                max_fight: 1,
                damage: 100,
                point: 1,
            },
        );
        m.mobs.insert(
            10,
            MobTemplateMeta { id: 10, mob_type: 4, hp: 1000, name: "Thằn lằn mẹ".into() },
        );
        m.mobs.insert(
            11,
            MobTemplateMeta { id: 11, mob_type: 4, hp: 800, name: "Phi long mẹ".into() },
        );
        m.items.insert(20, ItemTemplateMeta { id: 20, item_type: 12, gender: 3, str_require: 0, name: "Ngọc rồng 7 sao".into() });
        m.items.insert(78, ItemTemplateMeta { id: 78, item_type: 21, gender: 3, str_require: 0, name: "Đứa bé".into() });
        m.items.insert(190, ItemTemplateMeta { id: 190, item_type: 9, gender: 3, str_require: 0, name: "Vàng".into() });
    }
    world
}

#[test]
fn pass19_whiff_resync_when_tdlt_blink_paused_uses_bounded_hop() {
    let world = flying_test_world();
    let mut prof = FarmProfile::default();
    prof.tele_to_mob_tdlt = true;
    let quest = QuestEngine::default();
    let mut combat = CombatEngine::default();
    let mut st = SessionState::default();
    st.map_id = 12;
    st.zone_id = 1;
    st.cx = 500;
    st.cy = 300;
    st.hp = 500;
    st.hp_max = 500;
    st.mp = 500;
    st.mp_max = 500;
    st.power = 150_000;
    st.can_auto_play = true;
    st.reset_point_count = 6;
    st.last_reset_point_ms = 10_000;
    st.skill_ids = vec![1];
    st.mobs.push(MobState {
        mob_id: 0,
        template_id: 11,
        hp: 800,
        max_hp: 800,
        x: 700,
        y: 300,
        x_first: 700,
        y_first: 300,
        status: 5,
        level_boss: 0,
        is_boss: false,
        is_die: false,
    });
    let _ = combat.watchdog.record_attack(0, 800, 150_000, 11_000);
    let _ = combat.watchdog.record_attack(0, 800, 150_000, 11_500);
    let mut out = Vec::new();
    let _ = combat.tick_combat(&mut st, &prof, &quest, &world, 12_000, None, &mut out);
    assert!(out.iter().any(|p| p.cmd == 54), "must have attacked mob on whiff #3");
    assert!(
        (st.cx - 500).abs() <= 96 && (st.cy - 300).abs() <= 96 && st.cx != 700,
        "whiff resync while blink paused must NOT teleport across map: cx={} cy={}",
        st.cx,
        st.cy
    );
}

#[test]
fn pass23_flying_mob_tdlt_stand_still_and_hover_keep_nudge() {
    assert!(!can_tdlt_stand_still_for_mob(true, false, 10, true, 0, 0, 192, 52, 40));
    assert!(can_tdlt_stand_still_for_mob(true, false, 10, true, 0, 0, 12, 52, 40));
    assert!(can_tdlt_stand_still_for_mob(true, false, 3, false, 0, 180, 0, 52, 40));
    assert_eq!(compute_effective_vertical_range(40, true), 18);
    assert_eq!(compute_effective_vertical_range(40, false), 40);
    assert!(!should_hover_keep_nudge(true, 612, 168, 612, 168, 10_000, 12_400));
    assert!(should_hover_keep_nudge(true, 612, 168, 612, 168, 10_000, 12_500));
    assert!(!should_hover_keep_nudge(false, 612, 360, 612, 360, 10_000, 15_000));

    let world = flying_test_world();
    let (grid, types) = flat_floor_grid(15); // floor_y = 360
    let mut prof = FarmProfile::default();
    prof.tele_to_mob_tdlt = false; // Profile 'cụt' TĐLT Đứng im!
    let quest = QuestEngine::default();
    let mut combat = CombatEngine::default();
    let mut st = SessionState::default();
    st.phase = ScreenPhase::InWorld;
    st.map_id = 4;
    st.zone_id = 9;
    st.cx = 612;
    st.cy = 360;
    st.hp = 460;
    st.hp_max = 460;
    st.mp = 400;
    st.mp_max = 400;
    st.power = 180_000;
    st.can_auto_play = true;
    st.skill_ids = vec![4];
    st.map_grid = Some(grid);
    st.tile_types = types;
    st.mobs.push(MobState {
        mob_id: 2,
        template_id: 10, // Thằn lằn mẹ
        hp: 1000,
        max_hp: 1000,
        x: 612,
        y: 168,
        x_first: 612,
        y_first: 168,
        status: 5,
        level_boss: 0,
        is_boss: false,
        is_die: false,
    });

    // Tick 1: Must blink UP to y=168 (±20px beside mob at x=592) instead of whiffing from y=360!
    let mut out = Vec::new();
    let _ = combat.tick_combat(&mut st, &prof, &quest, &world, 10_000, None, &mut out);
    assert_eq!(st.cy, 168, "must blink to flying mob y=168 instead of whiffing on floor 360");
    assert!((st.cx - 612).abs() == 20, "must stand ±20px beside flying mob, got cx={}", st.cx);
    assert!(out.iter().any(|p| p.cmd == 54), "must attack once at y=168");

    // Stand mid-air at (base_x, 168) for 2.6s -> hoverKeep MUST emit ±4px horizontal nudge char_move!
    let base_x = st.cx;
    let mut nudged = false;
    for step in 1..=7i64 {
        out.clear();
        let _ = combat.tick_combat(&mut st, &prof, &quest, &world, 10_000 + step * 500, None, &mut out);
        if st.cx != base_x && (st.cx - base_x).abs() <= 4 && out.iter().any(|p| p.cmd == -7) {
            nudged = true;
            break;
        }
    }
    assert!(nudged, "airborne combat MUST emit hoverKeep ±4px char_move every 2.5s to prevent RESET_POINT");
}

#[test]
fn pass23_flying_mob_non_blink_climb_walks_ground_first_then_caps_30px_per_200ms() {
    let world = flying_test_world();
    let (grid, types) = flat_floor_grid(15); // floor_y = 360
    let prof = FarmProfile::default();
    let quest = QuestEngine::default();
    let mut combat = CombatEngine::default();
    let mut st = SessionState::default();
    st.phase = ScreenPhase::InWorld;
    st.map_id = 4;
    st.zone_id = 9;
    st.cx = 300;
    st.cy = 360;
    st.hp = 460;
    st.hp_max = 460;
    st.mp = 400;
    st.mp_max = 400;
    st.power = 180_000;
    st.can_auto_play = false; // No TĐLT -> non-blink approach
    st.skill_ids = vec![4];
    st.map_grid = Some(grid);
    st.tile_types = types;
    st.mobs.push(MobState {
        mob_id: 2,
        template_id: 10,
        hp: 1000,
        max_hp: 1000,
        x: 612,
        y: 168,
        x_first: 612,
        y_first: 168,
        status: 5,
        level_boss: 0,
        is_boss: false,
        is_die: false,
    });

    // Step 1: Far horizontally (dx=312 > 48) -> must stay on ground y=360 walking toward x=612 first!
    let mut out = Vec::new();
    let _ = combat.tick_combat(&mut st, &prof, &quest, &world, 10_000, None, &mut out);
    assert!(st.cx > 300 && st.cy == 360, "far flying mob must walk ground first, got ({},{})", st.cx, st.cy);

    // Move underneath beside-anchor (592, 360) and climb up: every hop MUST be <= 30px and spaced >= 200ms!
    st.cx = 592;
    st.cy = 360;
    combat.last_move_ms = 10_000;
    out.clear();
    let _ = combat.tick_combat(&mut st, &prof, &quest, &world, 10_150, None, &mut out);
    assert_eq!(st.cy, 360, "must wait >= 200ms before next airborne climb hop");
    let _ = combat.tick_combat(&mut st, &prof, &quest, &world, 10_210, None, &mut out);
    assert!(
        360 - st.cy > 0 && 360 - st.cy <= AIR_GLIDE_STEP_PX,
        "airborne climb step must be <= {}px, got dy={}",
        AIR_GLIDE_STEP_PX,
        360 - st.cy
    );
}

#[test]
fn pass23_other_player_7_star_never_unlocks_and_shared_loot_deduplicates_quest_combat() {
    assert!(!is_loot_owner_accessible_for_item(999, 100, 60_000, 20, 12));
    assert!(!is_loot_owner_accessible_for_item(999, 100, 60_000, 78, 21));
    assert!(!is_loot_owner_accessible_for_item(999, 100, 35_000, 190, 9));
    assert!(is_loot_owner_accessible_for_item(999, 100, 46_000, 190, 9));
    assert!(is_loot_owner_accessible_for_item(100, 100, 0, 20, 12));
    assert_eq!(compute_loot_pick_y(344, 360), (360, true));
    assert_eq!(compute_loot_pick_y(340, 360), (340, false));

    let world = flying_test_world();
    let (grid, types) = flat_floor_grid(15);
    let mut st = SessionState::default();
    st.phase = ScreenPhase::InWorld;
    st.char_id = 100;
    st.map_id = 4;
    st.cx = 600;
    st.cy = 360;
    st.hp = 400;
    st.hp_max = 400;
    st.map_grid = Some(grid);
    st.tile_types = types;
    st.task.task_id = 8;
    st.task.index = 1;
    st.task.sub_names = vec!["s0".into(), "Tìm viên ngọc rồng 7 sao".into()];
    st.task.sub_npc_ids = vec![-1, -1];
    st.task.sub_map_ids = vec![4, 4];
    st.task.sub_counts = vec![1, 1];
    let unpickable = ItemMapState { item_map_id: 55, template_id: 20, x: 600, y: 360, player_id: 100 };
    st.items.push(unpickable.clone());

    let prof = FarmProfile::default();
    let mut quest = QuestEngine::default();
    quest.giftcode_done = true;
    let mut surv = SurvivalEngine::default();
    let mut nav = Navigator::default();
    let mut shared_loot = LootPickState::default();
    let mut out = Vec::new();
    // Simulate combat skipping the unpickable item -> quest MUST see the exact same skip!
    shared_loot.skip_until.insert(crate::bot::loot_pick::make_loot_key(&unpickable), 50_000);
    let found = quest.find_quest_ground_item(&st, &world, &shared_loot, "timvienngocrong7sao", -1, 12_000);
    assert!(found.is_none(), "shared LootPickState skip MUST block quest from re-hammering skipped item");
    let (_, want_combat, _, _) = quest.run_quest_step(&mut st, &prof, &world, &mut surv, &mut nav, &mut shared_loot, 12_000, &mut out);
    assert!(want_combat && !out.iter().any(|p| p.cmd == -20), "quest must continue combat instead of re-hammering skipped loot");
}

#[test]
fn pass25_flying_beside_x_vuc_maima_chasm_hop_clamp_and_cmd45_miss() {
    use crate::bot::combat_helper::compute_flying_stand_x;
    use crate::bot::tuner::MAX_EXTRA_MARGIN_MS;
    use crate::proto::codec::Packet;
    use crate::proto::rx::handle_packet;
    use crate::world::pathfind::{find_next_hop, T_SOLIDGROUND};

    // 1. Flying stand stands ±20px beside mob (never dx=0) and flips side on resync
    assert_eq!(compute_flying_stand_x(500, 612, 1200, false), 592);
    assert_eq!(compute_flying_stand_x(700, 612, 1200, false), 632);
    assert_eq!(compute_flying_stand_x(612, 612, 1200, false), 592);
    assert_eq!(compute_flying_stand_x(592, 612, 1200, true), 632);
    assert_eq!(MAX_EXTRA_MARGIN_MS, 220);

    // 2. Vực maima (587, 520) buried in chasm MUST escape vertically in <= 30px steps via teleport_to_capped,
    //    and normal BFS hop at max_hop=30 must not round up to 36px!
    let grid = MapGrid { tmw: 40, tmh: 24, maps: vec![0u8; 40 * 24] };
    let mut types = vec![0i32; 40 * 24];
    for y in 18..24 {
        for x in 0..40 {
            types[y * 40 + x] = T_SOLIDGROUND;
        }
    }
    let (bnx, bny, _) = find_next_hop(&grid, &types, 587, 360, 516, 144, 30).expect("30px air bfs hop");
    assert!((bnx - 587).abs() <= 30 && (bny - 360).abs() <= 30, "30px bfs hop rounded up: ({},{})", bnx, bny);
    let mut st_pit = SessionState::default();
    st_pit.map_id = 12;
    st_pit.map_grid = Some(std::sync::Arc::new(grid));
    st_pit.tile_types = types;
    st_pit.cx = 587;
    st_pit.cy = 520;
    let mut pit_out = Vec::new();
    let _ = crate::world::xmap::teleport_to_capped(&mut st_pit, 516, 144, false, 30, &mut pit_out);
    assert!(st_pit.cx == 587 && st_pit.cy < 520 && (520 - st_pit.cy) <= 30, "chasm escape exceeded 30px: ({},{})", st_pit.cx, st_pit.cy);

    // 3. cmd=45 (NPC_MISS) syncs server mob HP without crashing
    let world = flying_test_world();
    let mut st = SessionState::default();
    st.mobs.push(MobState {
        mob_id: 0, template_id: 12, hp: 500, max_hp: 1000,
        x: 612, y: 144, x_first: 612, y_first: 144, status: 5, level_boss: 0, is_boss: false, is_die: false,
    });
    let mut data = Vec::new();
    data.push(0u8);
    data.extend_from_slice(&870i64.to_be_bytes());
    let _ = handle_packet(&Packet { cmd: 45, data }, &mut st, &world, 1_000);
    assert_eq!(st.mobs[0].hp, 870);
}

#[test]
fn pass26_other_player_gold_single_probe_and_rx_clan_msg_type2() {
    use crate::bot::clan::ClanCoordinator;
    use crate::bot::loot_pick::LootStepResult;
    use crate::proto::codec::Packet;
    use crate::proto::rx::handle_packet;

    // 1. Other player's gold is ignored while has_mob_near=true, and gets at most 1 probe then 10m skip when idle
    let world = flying_test_world();
    let (grid, types) = flat_floor_grid(15);
    let mut prof = FarmProfile::default();
    prof.pick_all = true;
    let mut lp = LootPickState::default();
    let mut st = SessionState::default();
    st.char_id = 100;
    st.cx = 600;
    st.cy = 360;
    st.map_grid = Some(grid);
    st.tile_types = types;
    st.items.push(ItemMapState {
        item_map_id: 42,
        template_id: 190, // gold
        player_id: 999,   // other player
        x: 600,
        y: 360,
    });
    let mut out = Vec::new();
    // Seed first_seen at t=1_000; at t=50_000 with has_mob_near=true -> Idle (never leaves combat for other's gold)
    assert_eq!(lp.tick_combat_loot(&mut st, &prof, &world, 1_000, true, false, false, &mut out), LootStepResult::Idle);
    assert_eq!(lp.tick_combat_loot(&mut st, &prof, &world, 50_000, true, false, true, &mut out), LootStepResult::Idle);
    // When !has_mob_near at t=50_000 -> 1 single pick probe, then immediately skipped for 10m!
    assert_eq!(lp.tick_combat_loot(&mut st, &prof, &world, 50_000, true, false, false, &mut out), LootStepResult::Picked);
    assert_eq!(st.pick_tx, 1);
    out.clear();
    assert_eq!(lp.tick_combat_loot(&mut st, &prof, &world, 52_000, true, false, false, &mut out), LootStepResult::Idle);
    assert_eq!(st.pick_tx, 1, "must NOT re-spam pick_tx on rejected other-player gold");

    // 2. Exact TeaMobi cmd=-51 (type=2) join request wire packet -> rx::handle_packet -> ClanCoordinator::tick_leader accept
    let mut st_cl = SessionState::default();
    st_cl.char_name = "knvwxm29".into();
    st_cl.clan_info_received = true;
    st_cl.clan_id = 1754483;
    st_cl.clan_name = "knvwxm29".into();
    st_cl.clan_curr_member = 1;
    st_cl.clan_max_member = 10;
    st_cl.clan_role = 0;
    let mut buf = Vec::new();
    buf.push(2u8); // msg_type = 2 (join request)
    buf.extend_from_slice(&8182223i32.to_be_bytes());
    buf.extend_from_slice(&99901i32.to_be_bytes());
    let name_bytes = b"rxwjufmat (522,9 k)";
    buf.extend_from_slice(&(name_bytes.len() as u16).to_be_bytes());
    buf.extend_from_slice(name_bytes);
    buf.push(2u8); // role
    buf.extend_from_slice(&12345i32.to_be_bytes()); // time
    let _ = handle_packet(&Packet { cmd: -51, data: buf }, &mut st_cl, &world, 10_000);
    assert_eq!(st_cl.clan_join_requests.len(), 1);
    let mut cc = ClanCoordinator::default();
    cc.promote_to_auto_leader();
    cc.apply_leader_config(false, vec!["rxwjufmat".into()], false);
    let mut cout = Vec::new();
    let mut cevs = Vec::new();
    let msg = cc.tick_leader(&mut st_cl, 11_000, &mut cout, &mut cevs);
    assert!(msg.contains("rxwjufmat") && cout.len() == 1 && cout[0].cmd == -49);

    // 3. Pass 27: skip empty-pocket zero-trash village shop trip
    use crate::bot::shop_gear::should_skip_empty_shop_trip;
    assert!(should_skip_empty_shop_trip(false, 1_076, false));
    assert!(!should_skip_empty_shop_trip(false, 3_000, false));
    assert!(!should_skip_empty_shop_trip(false, 0, true));
    assert!(!should_skip_empty_shop_trip(true, 1_000, false));

    // 4. Pass 28: solo kill/drop quest KS-escape after 75s stall with other players
    use crate::bot::combat_helper::should_switch_zone_for_quest_kill_stall;
    assert!(should_switch_zone_for_quest_kill_stall(false, "empty", true, 1, 75_000));
    assert!(!should_switch_zone_for_quest_kill_stall(false, "empty", true, 1, 74_999));
    assert!(!should_switch_zone_for_quest_kill_stall(false, "empty", true, 0, 120_000));
    assert!(!should_switch_zone_for_quest_kill_stall(true, "empty", true, 2, 120_000));
    assert!(!should_switch_zone_for_quest_kill_stall(false, "fixed", true, 2, 120_000));
    assert!(!should_switch_zone_for_quest_kill_stall(false, "empty", false, 2, 120_000));

    // 5. Pass 29: Navigator resets stale same_map_travel_since_ms when idle >= 15s after cancel
    use crate::world::graph::MapGraph;
    use crate::world::xmap::Navigator;
    let graph = MapGraph::nro_default();
    let mut nav = Navigator::default();
    let mut st_nav = SessionState::default();
    st_nav.map_id = 18;
    st_nav.map_entered_ms = 1_000;
    nav.goto(20, 18);
    let _ = nav.tick(&mut st_nav, &graph, &world, 5_000);
    assert_eq!(nav.same_map_travel_since_ms, 5_000);
    nav.cancel();
    // Stay idle 420s (e.g. CLAN_LEADER), then resume goto on same map 18 -> must reset clock!
    nav.goto(20, 18);
    let _ = nav.tick(&mut st_nav, &graph, &world, 425_000);
    assert_eq!(nav.get_stuck_travel_sec(18, 425_000), 0);
}
