use std::path::Path;
use std::sync::Arc;

use crate::bot::combat::{
    can_tdlt_stand_still, effective_no_exp_restart_sec, estimate_conservative_hit_damage, mob_priority_tier,
    should_run_zone_watchdog,
};
use crate::bot::fsm::{BotEvent, BotFsm};
use crate::bot::profile::FarmProfile;
use crate::bot::survival::SurvivalEngine;
use crate::state::{MobState, ScreenPhase, SessionState};
use crate::world::graph::MapGraph;
use crate::world::shared::{MapGrid, SharedWorld, SkillMeta};
use crate::world::xmap::{is_at_drop_threshold, Navigator};

fn mk_v258_world() -> Arc<SharedWorld> {
    let world = SharedWorld::load(Path::new("nonexistent"));
    {
        let mut m = world.meta.write().unwrap();
        m.skills.insert(
            100,
            SkillMeta {
                skill_id: 100,
                template_id: 0,
                point: 1,
                name: "Đấm Dragon".into(),
                skill_type: 1,
                mana_use_type: 0,
                mana_use: 5,
                cooldown_ms: 350,
                dx: 52,
                dy: 52,
                max_fight: 1,
                damage: 100,
            },
        );
    }
    world
}

fn mk_state(gender: i8, map_id: u16) -> SessionState {
    let mut st = SessionState::default();
    st.phase = ScreenPhase::InWorld;
    st.char_id = 2001;
    st.char_name = "v258bot".into();
    st.gender = gender;
    st.map_id = map_id;
    st.zone_id = 0;
    st.hp = 500;
    st.hp_max = 500;
    st.mp = 200;
    st.mp_max = 200;
    st.dam_goc = 500;
    st.power = 50_000;
    st.skill_ids = vec![100];
    st.bag = vec![None; 20];
    st
}

#[test]
fn v258_village_shop_unlock_and_travel_expired_5m_backoff() {
    assert!(!SurvivalEngine::is_village_shop_unlocked(6, 0));
    assert!(!SurvivalEngine::is_village_shop_unlocked(7, 1));
    assert!(SurvivalEngine::is_village_shop_unlocked(7, 2));
    assert!(SurvivalEngine::is_village_shop_unlocked(8, 0));

    assert!(SurvivalEngine::should_backoff_tdlt_buy(0, 0, false, true));
    assert!(SurvivalEngine::should_backoff_tdlt_buy(0, 0, true, false));
    assert!(SurvivalEngine::should_backoff_tdlt_buy(0, 2, false, false));
    assert!(!SurvivalEngine::should_backoff_tdlt_buy(0, 1, false, false));
    assert!(!SurvivalEngine::should_backoff_tdlt_buy(10, 0, false, true));

    let world = mk_v258_world();
    let graph = MapGraph::nro_default();
    let mut prof = FarmProfile::default();
    prof.farm_mode = "sp_tdlt".into();
    prof.auto_buy_tdlt = true;
    prof.tdlt_item_id = 521;
    prof.milestone_mode = "none".into();
    prof.do_main_quest = false;
    prof.dynamic_power_map = false;
    prof.default_map_nm = 9;
    prof.auto_up_potential = false;
    prof.auto_equip_gear = false;

    let mut fsm = BotFsm::new(prof);
    fsm.quest.giftcode_done = true;

    // At NV#7.1: village shop NPC #8 is NOT spawned yet -> must NOT travel to Map 7
    let mut st = mk_state(1, 9);
    st.task.task_id = 7;
    st.task.index = 1;
    st.luong_khoa = 20;
    let _ = fsm.tick(&mut st, &graph, &world, 10_000);
    assert_eq!(fsm.nav.target_map, None, "must not travel to village shop before NV#7.2");

    // Advance to NV#7.2 -> starts traveling to Map 7
    st.task.index = 2;
    let _ = fsm.tick(&mut st, &graph, &world, 11_000);
    assert_eq!(fsm.nav.target_map, Some(7), "must travel to village Map 7 once NV#7.2 unlocked");
    assert_eq!(fsm.survival.tdlt_travel_started_ms, 11_000);

    // Still stuck on Map 9 after > 60s while nav is busy -> aborts travel and sets 5m backoff!
    let (_pkts_to, evs_to) = fsm.tick(&mut st, &graph, &world, 73_000);
    assert_eq!(fsm.nav.target_map, None, "travel timeout must cancel stale shop nav");
    assert_eq!(fsm.survival.tdlt_travel_started_ms, 0, "travel timeout must finish buy session");
    assert_eq!(fsm.survival.tdlt_buy_backoff_until_ms, 373_000, "travel timeout must arm 5-min backoff");
    assert!(
        evs_to.iter().any(|e| matches!(e, BotEvent::QuestInfo(m) if m.contains("60s"))),
        "must log 60s travel backoff event"
    );

    // Immediately next tick: must stay farming and NOT restart shop travel during 5-min backoff
    let _ = fsm.tick(&mut st, &graph, &world, 74_000);
    assert_eq!(fsm.nav.target_map, None, "must not retry village shop during 5-min backoff");
}

#[test]
fn v258_no_1hp_pre_reply_abandon_and_sweeps_wounded_mobs_first() {
    assert_eq!(mob_priority_tier(1, 500), 0);
    assert_eq!(mob_priority_tier(120, 500), 1);
    assert_eq!(mob_priority_tier(500, 500), 2);
    assert_eq!(estimate_conservative_hit_damage(200, 100), 110);

    // v260 true TĐLT stand-still: stands still in 1 spot firing across whole map when !tele_to_mob_tdlt && mob != 0 && whiff < 6 (matches HitWatchdog::RESYNC_WHIFF)
    assert!(can_tdlt_stand_still(true, false, 10, 0, 150, 48, 186, 84));
    assert!(can_tdlt_stand_still(true, false, 10, 5, 480, 120, 52, 42));
    assert!(!can_tdlt_stand_still(true, false, 10, 6, 480, 120, 52, 42));
    assert!(!can_tdlt_stand_still(true, true, 10, 0, 40, 0, 52, 42));
    assert!(!can_tdlt_stand_still(true, false, 0, 0, 40, 0, 52, 42));
    assert!(!can_tdlt_stand_still(true, false, 10, 8, 40, 0, 52, 42));

    let world = mk_v258_world();
    let graph = MapGraph::nro_default();
    let mut prof = FarmProfile::default();
    prof.milestone_mode = "none".into();
    prof.do_main_quest = false;
    prof.dynamic_power_map = false;
    prof.default_map_td = 4;
    prof.auto_up_potential = false;
    prof.auto_equip_gear = false;

    let mut fsm = BotFsm::new(prof);
    fsm.quest.giftcode_done = true;

    let mut st = mk_state(0, 4);
    st.task.task_id = 8;
    st.cx = 200;
    st.cy = 336;
    st.mobs = vec![
        MobState {
            mob_id: 1, template_id: 10, hp: 120, max_hp: 500,
            x: 210, y: 336, x_first: 210, y_first: 336,
            status: 5, level_boss: 0, is_boss: false, is_die: false,
        },
        MobState {
            mob_id: 2, template_id: 10, hp: 500, max_hp: 500,
            x: 560, y: 336, x_first: 560, y_first: 336,
            status: 5, level_boss: 0, is_boss: false, is_die: false,
        },
        MobState {
            mob_id: 3, template_id: 10, hp: 500, max_hp: 500,
            x: 680, y: 336, x_first: 680, y_first: 336,
            status: 5, level_boss: 0, is_boss: false, is_die: false,
        },
    ];

    // Tick 1 (T=2000ms): picks wounded mob #1 (hp=120 <= dam_goc=500); MUST NOT arm any overkill defer!
    let (p1, _) = fsm.tick(&mut st, &graph, &world, 2_000);
    assert!(p1.iter().any(|p| p.cmd == 54 && p.data[0] == 1), "must attack mob #1");
    assert_eq!(fsm.combat.locked_mob_id, Some(1));

    // Tick 2 (T+33ms, BEFORE server reply arrives, mob #1 hp is STILL 120):
    // MUST stay locked on mob #1 and NEVER teleport away toward mob #2 or mob #3!
    let (p_pre, _) = fsm.tick(&mut st, &graph, &world, 2_033);
    assert_eq!(fsm.combat.locked_mob_id, Some(1), "must stay locked on mob #1 during T+33ms pre-reply window");
    assert_eq!(st.cx, 200, "must NOT teleport away before server reply arrives");
    assert!(!p_pre.iter().any(|p| p.cmd == -7), "must NOT send charMove away from mob #1 at T+33ms");

    // T+90ms: server replies cmd=-9 leaving mob #1 at 1 HP -> next attack slot (T+450ms) MUST finish mob #1!
    st.mobs[0].hp = 1;
    let (p2, _) = fsm.tick(&mut st, &graph, &world, 2_450);
    let atk2 = p2.iter().find(|p| p.cmd == 54).expect("must finish 1-HP mob #1");
    assert_eq!(atk2.data[0], 1u8, "must finish 1-HP mob #1 instead of jumping to mob #2");

    // Once server confirms mob #1 dead (cmd=-12) and farther mob #3 drops to 1 HP (e.g. AoE splash),
    // bot MUST sweep farther 1-HP mob #3 before closer full-HP mob #2!
    st.mobs[0].hp = 0;
    st.mobs[0].is_die = true;
    st.mobs[0].status = 0;
    st.mobs[2].hp = 1;
    let _ = fsm.tick(&mut st, &graph, &world, 2_900);
    assert_eq!(fsm.combat.locked_mob_id, Some(3), "must prioritize sweeping 1-HP mob #3 before closer full-HP mob #2");
}

#[test]
fn v258_nv1_moc_nhan_no_exp_watchdog_caps_at_90s() {
    assert!(should_run_zone_watchdog(1, 7, 22, false));
    assert!(!should_run_zone_watchdog(0, 7, 22, false));
    assert!(!should_run_zone_watchdog(1, 22, 22, false));
    assert!(!should_run_zone_watchdog(1, 40, 22, true));
    assert_eq!(effective_no_exp_restart_sec(1, 180), 90);
    assert_eq!(effective_no_exp_restart_sec(1, 60), 60);
    assert_eq!(effective_no_exp_restart_sec(5, 180), 180);

    let world = mk_v258_world();
    let graph = MapGraph::nro_default();
    let mut prof = FarmProfile::default();
    prof.no_exp_restart_sec = 180;
    prof.auto_up_potential = false;
    prof.auto_equip_gear = false;
    let mut fsm = BotFsm::new(prof);
    fsm.quest.giftcode_done = true;

    // NV#1.0 on Làng Mori (map 7) fighting Mộc nhân (tpl=0) with 0 EXP progress
    let mut st = mk_state(1, 7);
    st.task.task_id = 1;
    st.task.index = 0;
    st.task.sub_names = vec!["Đánh mộc nhân".into()];
    st.task.sub_map_ids = vec![7];
    st.task.sub_npc_ids = vec![-1];
    st.task.sub_counts = vec![5];
    st.cx = 200;
    st.cy = 336;
    st.mobs.push(MobState {
        mob_id: 0, template_id: 0, hp: 500, max_hp: 500,
        x: 210, y: 336, x_first: 210, y_first: 336,
        status: 5, level_boss: 0, is_boss: false, is_die: false,
    });

    // Seed last_exp_ms at t=1_000
    let _ = fsm.tick(&mut st, &graph, &world, 1_000);
    // At +85s: below 90s cap -> no StuckRestart yet
    let (_, ev_early) = fsm.tick(&mut st, &graph, &world, 86_000);
    assert!(!ev_early.iter().any(|e| matches!(e, BotEvent::StuckRestart(_))));
    // At +92s: exceeds 90s cap for NV#1.0 -> emits StuckRestart!
    let (_, ev_late) = fsm.tick(&mut st, &graph, &world, 93_000);
    assert!(
        ev_late.iter().any(|e| matches!(e, BotEvent::StuckRestart(_))),
        "NV#1.0 post-KYC 0-EXP stall must emit StuckRestart at 90s"
    );
}

#[test]
fn v258_karin_46_to_47_pillar_drop_requires_x_within_96_and_nudges_horizontally() {
    assert!(!is_at_drop_threshold(297, 552, 100, 576, 600, true));
    assert!(is_at_drop_threshold(100, 576, 100, 576, 600, true));
    assert!(is_at_drop_threshold(128, 552, 100, 576, 600, true));

    let world = mk_v258_world();
    let graph = MapGraph::nro_default();
    let mut nav = Navigator::default();
    let mut st = mk_state(0, 46);
    st.map_entered_ms = 0;
    st.map_grid = Some(Arc::new(MapGrid { tmw: 25, tmh: 25, maps: vec![0; 625] }));
    st.tile_types = vec![0; 625];
    st.cx = 297;
    st.cy = 552; // Exact bug position under Karin tower pillar!

    nav.goto(47, 46);
    // Tick 1 at (297, 552): MUST NOT fire -23 early; must move left toward tx=100!
    let p1 = nav.tick(&mut st, &graph, &world, 1_000);
    assert!(!p1.iter().any(|p| p.cmd == -23), "must NOT fire request_change_map under tower pillar at x=297");
    assert!(st.cx < 297, "must move horizontally toward tx=100, got cx={}", st.cx);

    // Continue stepping until -23 fires: must happen only when |cx - 100| <= 96, with 3-packet anchor!
    let mut t = 1_200i64;
    let mut fired = false;
    for _ in 0..10 {
        let pkts = nav.tick(&mut st, &graph, &world, t);
        if pkts.iter().any(|p| p.cmd == -23) {
            assert!((st.cx - 100).abs() <= 96, "fired -23 outside drop column: cx={}", st.cx);
            let move_count = pkts.iter().filter(|p| p.cmd == -7).count();
            assert!(move_count >= 3, "expected 3-packet anchor before -23, got {}", move_count);
            fired = true;
            break;
        }
        t += 180;
    }
    assert!(fired, "expected 46->47 drop to fire once inside |cx - 100| <= 96");

    // Verify horizontal stall nudge pulls back from x=297 toward aim_x=100
    st.cx = 297;
    st.cy = 552;
    nav.last_progress_x = 297;
    nav.last_progress_y = 552;
    nav.last_progress_ms = t;
    let pkts_nudge = nav.tick(&mut st, &graph, &world, t + 6_000);
    assert!(!pkts_nudge.is_empty(), "expected horizontal stall nudge");
    assert!(st.cx < 297, "stall nudge must pull toward tx=100, got cx={}", st.cx);
    assert!(!nav.penalties.contains_key(&(46, 47)), "46->47 must never be penalized");
}

#[test]
fn v258_stalled_non_combat_quest_step_restarts_and_late_case10_never_poisons_map_grid() {
    use crate::bot::quest::should_restart_stalled_quest_step;
    use crate::proto::codec::Packet;
    use crate::proto::rx;
    use crate::state::NpcState;

    // 1) Pure quest stall classifier: requires no_exp_sec guard (never false-triggers during NV#2 loot pick!)
    //    and fast-recovers at 20s on server RESET_POINT flood (RP >= 20, e.g. Map 47 (x, 576) drop lock).
    assert!(!should_restart_stalled_quest_step(150_000, 0, 4, false, false));
    assert!(!should_restart_stalled_quest_step(30_000, 0, 40, false, false));
    assert!(!should_restart_stalled_quest_step(15_000, 25, 25, false, false));
    assert!(should_restart_stalled_quest_step(20_000, 20, 20, false, false));
    assert!(!should_restart_stalled_quest_step(25_000, 25, 25, true, false));
    assert!(!should_restart_stalled_quest_step(25_000, 25, 25, false, true));
    assert!(!should_restart_stalled_quest_step(85_000, 95, 4, false, false));
    assert!(should_restart_stalled_quest_step(90_000, 90, 4, false, false));
    assert!(!should_restart_stalled_quest_step(95_000, 95, 4, true, false));
    assert!(!should_restart_stalled_quest_step(250_000, 250, 0, false, true));
    assert!(should_restart_stalled_quest_step(240_000, 90, 0, false, false));

    // 2) Live FSM test: NV#10.2 Đối thoại NPC#17 stuck with RP=4 for >= 90s emits StuckRestart!
    let world = mk_v258_world();
    let graph = MapGraph::nro_default();
    let mut prof = FarmProfile::default();
    prof.milestone_mode = "moc_2_clan".into();
    prof.target_task_id = 12;
    prof.auto_up_potential = false;
    prof.auto_equip_gear = false;
    let mut fsm = BotFsm::new(prof);
    fsm.quest.giftcode_done = true;

    let mut st = mk_state(0, 47);
    st.power = 205_000;
    st.task.task_id = 10;
    st.task.index = 2;
    st.task.sub_names = vec![
        "Thách đấu Thần Mèo".into(),
        "Tiêu diệt Tàu Pảy Pảy".into(),
        "Nói chuyện với Bò Mộng".into(),
    ];
    st.task.sub_map_ids = vec![46, 47, 47];
    st.task.sub_npc_ids = vec![18, -1, 17];
    st.task.sub_counts = vec![-1, -1, -1];
    st.npcs.push(NpcState { template_id: 17, status: 1, x: 520, y: 336 });
    st.cx = 100;
    st.cy = 336;
    st.reset_point_count = 4;

    let _ = fsm.tick(&mut st, &graph, &world, 10_000);
    let (_, ev_early) = fsm.tick(&mut st, &graph, &world, 95_000);
    assert!(!ev_early.iter().any(|e| matches!(e, BotEvent::StuckRestart(_))));
    let (_, ev_late) = fsm.tick(&mut st, &graph, &world, 101_000);
    assert!(
        ev_late.iter().any(|e| matches!(e, BotEvent::StuckRestart(_))),
        "stalled NV#10.2 with RP>=4 must emit StuckRestart at 90s"
    );

    // 3) Stale/late cmd=-28 sub=10 (REQUEST_MAPTEMPLATE) must NOT overwrite SharedWorld cache when pending_map_info_raw is None
    let orig = world.store_map_grid(47, 50, 25, vec![0; 50 * 25]);
    assert_eq!(orig.tmh, 25);
    st.pending_map_id = 47;
    st.pending_map_info_raw = None;
    let mut bad_case10 = vec![10u8, 10u8, 10u8];
    bad_case10.extend(std::iter::repeat(0u8).take(100));
    let _ = rx::handle_packet(&Packet { cmd: -28, data: bad_case10 }, &mut st, &world, 102_000);
    let after = world.get_map_grid(47).expect("map 47 grid must remain");
    assert_eq!((after.tmw, after.tmh), (50, 25), "late case 10 must not poison SharedWorld map grid");

    // 4) Map 44 FIFO template guard: stale Map 14 (52x24) reply must NOT poison waiting Map 44 (60x24, WP maxX=1440)
    st.pending_map_id = 44;
    st.pending_map_info_raw = Some(vec![0, 100, 1, 100, 0]);
    st.pending_map_template_queue.clear();
    st.pending_map_template_queue.push_back(14);
    st.pending_map_template_queue.push_back(44);
    let mut m14_tpl = vec![10u8, 52u8, 24u8];
    m14_tpl.extend(std::iter::repeat(0u8).take(52 * 24));
    let _ = rx::handle_packet(&Packet { cmd: -28, data: m14_tpl }, &mut st, &world, 103_000);
    assert!(st.pending_map_info_raw.is_some(), "stale M14 template must keep M44 pending");
    assert!(world.get_map_grid(44).is_none(), "stale M14 template must never cache under M44");
    assert!(crate::world::shared::is_map_grid_too_small(52, 24, 1440, 432));
    let exp = crate::world::shared::expand_map_grid_to_fit(&MapGrid { tmw: 52, tmh: 24, maps: vec![7; 52 * 24] }, 1440, 432);
    assert_eq!((exp.tmw, exp.tmh, exp.pxw(), exp.maps[17 * 60 + 59]), (60, 24, 1440, 7));
}

#[test]
fn v259_no_48px_hover_cooldown_gating_tdlt_zero_chase_and_crowd_switch() {
    use crate::bot::combat_helper::{
        compute_cluster_stand_x, compute_combat_stand_y, compute_effective_skill_cooldown_ms_with_stale,
        effective_skill_range_pure, pick_safe_best_zone, should_crowd_switch_zone,
    };
    use crate::state::{OtherCharState, ZoneEntry};
    use crate::world::shared::{MobTemplateMeta, T_TOP};

    // 1) Melee effective range ry < 48px guarantees dropping off a 48px ledge onto ground mobs!
    let (mrx, mry) = effective_skill_range_pure(0, 60, 60);
    assert_eq!((mrx, mry), (52, 42));
    assert!(mry < 48);
    assert_eq!(compute_combat_stand_y(408, 408, false), 408);
    assert_eq!(compute_combat_stand_y(384, 408, false), 408);
    assert_eq!(compute_combat_stand_y(288, 432, true), 288);
    assert_eq!(compute_cluster_stand_x(400, 408, 52, 42, &[(460, 408), (900, 408)]), 430);
    assert_eq!(compute_effective_skill_cooldown_ms_with_stale(350, 1, 0, 0), 365);
    assert_eq!(compute_effective_skill_cooldown_ms_with_stale(350, 1, 0, 2), 390);

    // 2) Live FSM test: player hovering 48px above ground mob (564,336 vs 564,384) MUST drop to y=384 before punching!
    let world = mk_v258_world();
    {
        let mut m = world.meta.write().unwrap();
        m.mobs.insert(
            3,
            MobTemplateMeta { id: 3, mob_type: 1, name: "Khủng long".into(), hp: 200 }, // TYPE_DI ground mob
        );
        m.skills.get_mut(&100).unwrap().dx = 60;
        m.skills.get_mut(&100).unwrap().dy = 60;
        m.skills.get_mut(&100).unwrap().cooldown_ms = 500;
    }
    let graph = MapGraph::nro_default();
    let mut prof = FarmProfile::default();
    prof.milestone_mode = "none".into();
    prof.do_main_quest = false;
    prof.dynamic_power_map = false;
    prof.default_map_td = 1;
    prof.auto_up_potential = false;
    prof.auto_equip_gear = false;
    prof.max_players_in_zone = 1;

    let mut fsm = BotFsm::new(prof);
    fsm.quest.giftcode_done = true;

    let mut st = mk_state(0, 1);
    st.task.task_id = 4;
    st.cx = 564;
    st.cy = 336; // Exact 48px ledge hover from live capture!
    // Simple 40x20 grid with floor at y=384 (row 16)
    let mut tiles = vec![0i32; 40 * 20];
    for x in 0..40 {
        tiles[16 * 40 + x] = T_TOP;
    }
    st.map_grid = Some(Arc::new(MapGrid { tmw: 40, tmh: 20, maps: vec![0; 40 * 20] }));
    st.tile_types = tiles;
    st.mobs = vec![MobState {
        mob_id: 2, template_id: 3, hp: 200, max_hp: 200,
        x: 564, y: 384, x_first: 564, y_first: 384,
        status: 5, level_boss: 0, is_boss: false, is_die: false,
    }];

    // Tick 1 at t=2000: dy=48 > ry(42) -> drops straight to floor y=384 AND attacks!
    let (p1, _) = fsm.tick(&mut st, &graph, &world, 2_000);
    assert_eq!(st.cy, 384, "must drop 48px down to ground mob floor instead of hovering at y=336");
    assert!(p1.iter().any(|p| p.cmd == 54), "must attack once landed on floor");
    assert_eq!(fsm.combat.active_skill_name, "Đấm Dragon");

    // Tick 2 at t=2350 (skill raw CD=500ms -> AIMD initial eff_cd=564ms):
    // Rust MUST NOT bypass cooldown and emit cmd=54!
    let (p2, _) = fsm.tick(&mut st, &graph, &world, 2_350);
    assert!(!p2.iter().any(|p| p.cmd == 54), "must NEVER emit cmd=54 while skill is on cooldown (564ms)");
    assert_eq!(fsm.combat.active_skill_name, "Đấm Dragon", "active_skill_name must stay populated during CD");

    // Tick 3 at t=2570 (570ms >= 564ms): fires cleanly!
    let (p3, _) = fsm.tick(&mut st, &graph, &world, 2_570);
    assert!(p3.iter().any(|p| p.cmd == 54), "must fire cleanly once AIMD skill cooldown elapses");

    // 3) Crowd zone switch >= 1 with max_players_in_zone=1 (fixes Map 1 K3 KS stall!) + anti-ping-pong
    assert!(should_crowd_switch_zone(1, 1));
    assert!(!should_crowd_switch_zone(1, 0));
    assert_eq!(pick_safe_best_zone(3, 1, 1, false, &[(0, 2, 15, false), (1, 0, 15, false), (3, 1, 15, false)]), Some(1));
    assert_eq!(pick_safe_best_zone(3, 1, 1, false, &[(1, 1, 15, false), (3, 1, 15, false)]), None);
    assert_eq!(pick_safe_best_zone(3, 1, 1, true, &[(1, 1, 15, false), (3, 1, 15, false)]), Some(1));

    st.zone_id = 3;
    st.others.push(OtherCharState {
        char_id: 9999, clan_id: -1, name: "KSer".into(), gender: 0, type_pk: 0, c_flag: 0,
        hp: 500, max_hp: 500, x: 560, y: 384, is_die: false,
    });
    st.zones = vec![
        ZoneEntry { zone_id: 1, num_players: 0, max_players: 15 },
        ZoneEntry { zone_id: 3, num_players: 1, max_players: 15 },
    ];
    st.zones_updated_ms = 5_000;
    let (p_sw, _) = fsm.tick(&mut st, &graph, &world, 5_100);
    assert!(
        p_sw.iter().any(|p| p.cmd == 21 && p.data == vec![1u8]),
        "max_players_in_zone=1 with 1 other player MUST immediately switch to empty K1"
    );

    // 4) cmd=-30 sub=23 (ME_ADD_SKILL): fresh created char receives starter punch (e.g. 14) after sub=1 clear,
    //    and skill book upgrade replaces same-template skill level in st.skill_ids immediately (no 90s reconnect!)
    use crate::proto::codec::{Packet, Writer};
    use crate::proto::rx;
    {
        let mut m = world.meta.write().unwrap();
        m.skills.insert(
            14,
            SkillMeta {
                skill_id: 14, template_id: 2, point: 1, name: "Chiêu đấm Demon".into(),
                skill_type: 1, mana_use_type: 0, mana_use: 5, cooldown_ms: 500,
                dx: 60, dy: 60, max_fight: 1, damage: 100,
            },
        );
        m.skills.insert(
            15,
            SkillMeta {
                skill_id: 15, template_id: 2, point: 2, name: "Chiêu đấm Demon".into(),
                skill_type: 1, mana_use_type: 0, mana_use: 6, cooldown_ms: 480,
                dx: 60, dy: 60, max_fight: 1, damage: 115,
            },
        );
    }
    let mut fresh = mk_state(1, 7);
    fresh.skill_ids.clear();
    let mut w23 = Writer::with_capacity(4);
    w23.write_i8(23);
    w23.write_i16(14);
    let _ = rx::handle_packet(&Packet { cmd: -30, data: w23.into_bytes() }, &mut fresh, &world, 1000);
    assert_eq!(fresh.skill_ids, vec![14], "sub=23 must add starter punch skill_id=14 immediately");
    let mut w23_up = Writer::with_capacity(4);
    w23_up.write_i8(23);
    w23_up.write_i16(15);
    let _ = rx::handle_packet(&Packet { cmd: -30, data: w23_up.into_bytes() }, &mut fresh, &world, 2000);
    assert_eq!(fresh.skill_ids, vec![15], "sub=23 skill upgrade must replace old level of same template");
}

#[test]
fn v260_tdlt_stand_still_fires_across_map_without_teleport_and_ghost_mob_clears() {
    let world = mk_v258_world();
    let graph = MapGraph::nro_default();
    let mut prof = FarmProfile::default();
    prof.milestone_mode = "none".into();
    prof.do_main_quest = false;
    prof.dynamic_power_map = false;
    prof.default_map_td = 4;
    prof.auto_up_potential = false;
    prof.auto_equip_gear = false;
    prof.tele_to_mob_tdlt = false;

    let mut fsm = BotFsm::new(prof);
    fsm.quest.giftcode_done = true;

    let mut st = mk_state(0, 4);
    st.task.task_id = 8;
    st.can_auto_play = true; // TĐLT active
    st.cx = 120;
    st.cy = 336;
    st.mobs = vec![MobState {
        mob_id: 5, template_id: 10, hp: 500, max_hp: 500,
        x: 780, y: 336, x_first: 780, y_first: 336, // 660px away!
        status: 5, level_boss: 0, is_boss: false, is_die: false,
    }];

    let (pkts, _) = fsm.tick(&mut st, &graph, &world, 3_000);
    assert!(pkts.iter().any(|p| p.cmd == 54 && p.data[0] == 5), "TĐLT stand-still must attack 660px-away mob");
    assert!(!pkts.iter().any(|p| p.cmd == -7), "TĐLT stand-still must NOT teleport toward mob");
    assert_eq!(st.cx, 120, "player must stay standing in 1 spot");
}

#[test]
fn tutorial_zero_and_potential_backoff_dst() {
    let world = SharedWorld::load(std::path::Path::new("nonexistent"));
    let graph = MapGraph::nro_default();
    let mut fsm = BotFsm::new(FarmProfile::default());
    let mut st = SessionState::default();
    st.phase = ScreenPhase::InWorld;
    st.char_name = "testacc".into();
    st.gender = 0;
    st.map_id = 39;
    st.hp = 100;
    st.hp_max = 100;
    st.mp = 100;
    st.mp_max = 100;
    st.potential = 2000;
    st.hp_goc = 100;
    st.waypoints.push(crate::state::Waypoint {
        min_x: 100, min_y: 200, max_x: 140, max_y: 240,
        is_enter: false, is_offline: true, name: "Nhà Gôhan".into(),
    });

    let (pkts, _evs) = fsm.tick(&mut st, &graph, &world, 1000);
    assert_eq!(fsm.fsm_state, "TRAVEL");
    assert!(pkts.iter().any(|p| p.cmd == -7));

    st.pending_info_queue.push("Cần ít nhất 2000 điểm tiềm năng".into());
    let mut evs = Vec::new();
    fsm.on_server_notice("Cần ít nhất 2000 điểm tiềm năng", &st, 2000, &mut evs);
    assert_eq!(fsm.pot_backoff_until_ms, 12000);
}

#[test]
fn loot_vacuum_picks_gold_dragon_ball_and_blinks_in_range_under_tdlt() {
    use crate::bot::combat::CombatEngine;
    use crate::bot::combat_helper::{classify_loot_priority, is_loot_owner_accessible};
    use crate::bot::quest::QuestEngine;
    use crate::state::ItemMapState;

    let pick_ids = vec![73, 74, 77, 78, 85, 190, 861];
    let drop_ids = vec![225];
    assert_eq!(classify_loot_priority(true, false, false, &drop_ids, &pick_ids, 188, 9, 10), 2);
    assert_eq!(classify_loot_priority(true, false, false, &drop_ids, &pick_ids, 76, 9, 0), 2);
    assert_eq!(classify_loot_priority(true, false, false, &drop_ids, &pick_ids, 861, 34, -1), 3);
    assert_eq!(classify_loot_priority(false, false, false, &drop_ids, &pick_ids, 17, 12, 10), 3);
    assert_eq!(classify_loot_priority(false, false, false, &drop_ids, &pick_ids, 6, 1, 10), 3);
    assert_eq!(classify_loot_priority(true, false, false, &drop_ids, &pick_ids, 6, 1, 10), 0);
    assert_eq!(classify_loot_priority(false, true, false, &drop_ids, &pick_ids, 343, 22, -2), 0);
    assert_eq!(classify_loot_priority(false, true, true, &drop_ids, &pick_ids, 225, 14, 10), 0);
    assert!(is_loot_owner_accessible(0, 10, 0));
    assert!(!is_loot_owner_accessible(-2, 10, 60_000));
    assert!(!is_loot_owner_accessible(99, 10, 35_000));
    assert!(is_loot_owner_accessible(99, 10, 46_000));

    let world = SharedWorld::load(std::path::Path::new("nonexistent"));
    let mut prof = FarmProfile::default();
    prof.pick_item_ids = pick_ids;
    prof.tele_to_mob_tdlt = false;
    let mut st = SessionState::default();
    st.char_id = 10;
    st.map_id = 37;
    st.zone_id = 13;
    st.cx = 1135;
    st.cy = 248;
    st.can_auto_play = true;
    st.items.push(ItemMapState {
        item_map_id: 501,
        template_id: 188, // Vàng rơi xa 585px khi đang TĐLT đứng im
        x: 550,
        y: 360,
        player_id: 10,
    });
    let mut combat = CombatEngine::default();
    let quest = QuestEngine::default();
    let mut out = Vec::new();
    // Without Bùa Thu Hút: even under TĐLT, Tick 1 blinks into close range ONLY (zero pick_item in same tick),
    // Tick 2 (>= 220ms after long cross-map blink so RESET_POINT RTT settles first) sends pick_item ONLY!
    combat.tick_combat(&mut st, &prof, &quest, &world, 10_000, None, &mut out);
    assert_eq!(st.cx, 550, "Tick 1 must blink to gold rest X without Bùa Thu Hút");
    assert_eq!(st.cy, 360, "Tick 1 must blink to gold rest Y");
    assert!(out.iter().any(|p| p.cmd == -7), "Tick 1 must send char_move");
    assert!(!out.iter().any(|p| p.cmd == -20), "Tick 1 must NEVER combine char_move + pick_item in same tick");
    out.clear();
    combat.tick_combat(&mut st, &prof, &quest, &world, 10_250, None, &mut out);
    assert!(out.iter().any(|p| p.cmd == -20), "Tick 2 in close range must send pick_item");
    assert!(!out.iter().any(|p| p.cmd == 54), "Tick 2 picking must NOT attack in same tick");
    // With Bùa Thu Hút active: picks directly from distance on Tick 1 without moving!
    out.clear();
    st.cx = 1135;
    st.cy = 248;
    st.items[0].item_map_id = 502;
    combat.loot.clear();
    combat.has_thu_hut_active = true;
    combat.tick_combat(&mut st, &prof, &quest, &world, 11_000, None, &mut out);
    assert_eq!(st.cx, 1135, "With real Bùa Thu Hút, remote pick does not teleport");
    assert!(out.iter().any(|p| p.cmd == -20), "With real Bùa Thu Hút, sends pick_item remotely");

    // NV#12 with 4-member clan (<5) MUST immediately report to Master NPC (no fake >=5 lock!)
    let mut qst = SessionState::default();
    qst.gender = 2;
    qst.map_id = 18;
    qst.hp = 500;
    qst.hp_max = 500;
    qst.clan_id = 1754429;
    qst.clan_curr_member = 4;
    qst.task.task_id = 12;
    qst.task.index = 0;
    qst.task.sub_names = vec!["Vào 1 bang hội".into()];
    qst.task.sub_npc_ids = vec![-1];
    qst.task.sub_map_ids = vec![-1];
    qst.task.sub_counts = vec![-1];
    let mut qeng = QuestEngine::default();
    let mut qsurv = crate::bot::survival::SurvivalEngine::default();
    let mut qnav = crate::world::xmap::Navigator::default();
    let mut qloot = crate::bot::loot_pick::LootPickState::default();
    let mut qout = Vec::new();
    let (q_handled, _, q_label, _) = qeng.run_quest_step(&mut qst, &prof, &world, &mut qsurv, &mut qnav, &mut qloot, 12_000, &mut qout);
    assert!(q_handled && qnav.target_map == Some(20), "NV#12 with 4-member clan must report to Master M20, got {} {:?}", q_label, qnav.target_map);
    assert!(crate::bot::charm::is_charm_shop_matching_duration("1h", 1, 5));
    assert!(!crate::bot::charm::is_charm_shop_matching_duration("1h", 4, 20));
    assert!(crate::bot::charm::is_charm_shop_matching_duration("8h", 4, 20));
    assert!(crate::bot::survival::should_recover_empty_ki_at_home(13, 32, 21, false, false, false, false, 54, 4000, 10000, 0));
    assert!(!crate::bot::survival::should_recover_empty_ki_at_home(13, 32, 21, false, true, false, false, 54, 4000, 10000, 0));
    assert!(!crate::bot::survival::should_recover_empty_ki_at_home(13, 32, 21, false, false, true, false, 54, 4000, 10000, 0));
    assert!(!crate::bot::survival::should_recover_empty_ki_at_home(13, 32, 21, false, false, false, true, 54, 4000, 10000, 0));
    assert!(!crate::bot::survival::should_recover_empty_ki_at_home(13, 32, 21, false, false, false, false, 20, 4000, 10000, 0));

    // Exact TeaMobi v250 live wire-capture Magic Tree Lv1->Lv2 & cmd=32 confirm + home tree load wait
    use crate::bot::survival::{is_safe_magic_tree_confirm_chat, pick_magic_tree_menu_option, SurvivalEngine};
    let live_tree_opts = vec![
        "Thu\nhoạch".to_string(),
        "Nâng cấp\n10'\n5 k\nvàng".to_string(),
        "Kết hạt\nnhanh\n1 ngọc".to_string(),
    ];
    assert_eq!(pick_magic_tree_menu_option(&live_tree_opts, true, true, false), Some(0));
    assert_eq!(pick_magic_tree_menu_option(&live_tree_opts, false, true, false), Some(1));
    assert_eq!(pick_magic_tree_menu_option(&["OK".into(), "Từ chối".into()], false, true, true), Some(0));
    assert!(is_safe_magic_tree_confirm_chat("Bạn có chắc chắn nâng cấp cây đậu?"));
    assert!(!is_safe_magic_tree_confirm_chat("Bạn có muốn kết hạt nhanh bằng 1 ngọc?"));
    assert!(!is_safe_magic_tree_confirm_chat("Ngươi muốn đi đâu?"));

    // Rust handle_home_chores MUST wait when magic_tree.present=true but level=0 (before cmd=-34 act=0 arrives!)
    let mut surv = SurvivalEngine::default();
    let mut nav = crate::world::xmap::Navigator::default();
    let mut hst = SessionState::default();
    hst.gender = 0;
    hst.map_id = 21;
    hst.task.task_id = 14;
    hst.hp = 200;
    hst.hp_max = 200;
    hst.mp = 100;
    hst.mp_max = 100;
    hst.xu = 20_000;
    hst.magic_tree.present = true;
    hst.magic_tree.level = 0; // rx_map sets present=true BEFORE cmd=-34 act=0!
    let mut hout = Vec::new();
    let wait_res = surv.handle_home_chores(&mut hst, &prof, &world, &mut nav, 1_000, &mut hout);
    assert!(wait_res.is_some(), "must wait for cmd=-34 act=0 when magic_tree.level==0");

    // cmd=122 (`LoginScr.timeLogin`) keeps TCP socket OPEN and sets `login_retry_after_ms` (never disconnects)
    let mut lst = SessionState::default();
    let _ = crate::proto::rx::handle_packet(
        &crate::proto::codec::Packet { cmd: 122, data: vec![0, 27] },
        &mut lst,
        &world,
        1_000,
    );
    assert_eq!(lst.login_retry_after_ms, 29_200);
    assert_eq!(lst.last_dialog.as_deref(), Some("Xin chờ 27s"));
    assert!(lst.pending_info_queue.is_empty());
}

#[test]
fn v263_pre_clan_empty_zone_vs_post_clan_group_zone_zero_conflict() {
    use crate::bot::combat_helper::resolve_effective_zone_config_pure;
    use crate::state::{OtherCharState, ZoneEntry};

    assert_eq!(
        resolve_effective_zone_config_pure(true, true, false, true, 37, 13, 37, 13, 12, "empty", -1),
        ("empty".into(), -1, false)
    );
    assert_eq!(
        resolve_effective_zone_config_pure(true, true, false, false, -1, -1, 37, 13, 37, "empty", -1),
        ("empty".into(), -1, false)
    );
    assert_eq!(
        resolve_effective_zone_config_pure(true, true, true, true, 37, 13, 37, 13, 18, "empty", -1),
        ("empty".into(), -1, false)
    );
    assert_eq!(
        resolve_effective_zone_config_pure(true, true, true, true, 37, 13, 37, 13, 37, "empty", -1),
        ("fixed".into(), 13, true)
    );
    assert_eq!(
        resolve_effective_zone_config_pure(false, true, false, false, -1, -1, 37, 13, 12, "empty", -1),
        ("empty".into(), -1, false)
    );
    assert_eq!(
        resolve_effective_zone_config_pure(false, true, false, false, -1, -1, 37, 13, 37, "empty", -1),
        ("fixed".into(), 13, false)
    );

    // End-to-end FSM: pre-clan account with group_farm_enabled=true & farm_zone_id=13 on M12 K13
    // with 1 rival griefer MUST dodge to empty K1 instead of staying trapped in K13!
    let world = mk_v258_world();
    let graph = MapGraph::nro_default();
    let mut prof = FarmProfile::default();
    prof.milestone_mode = "none".into();
    prof.do_main_quest = false;
    prof.dynamic_power_map = false;
    prof.default_map_nm = 12;
    prof.group_farm_enabled = true;
    prof.group_by_clan = true;
    prof.farm_map_id = 37;
    prof.farm_zone_id = 13;
    prof.max_players_in_zone = 1;
    prof.auto_up_potential = false;
    prof.auto_equip_gear = false;

    let mut fsm = BotFsm::new(prof);
    fsm.quest.giftcode_done = true;

    let mut st = mk_state(1, 12);
    st.task.task_id = 8;
    st.clan_id = -1; // Pre-clan!
    st.zone_id = 13;
    st.zones_updated_ms = 5_000;
    st.zones = vec![
        ZoneEntry { zone_id: 1, num_players: 0, max_players: 15 },
        ZoneEntry { zone_id: 13, num_players: 2, max_players: 15 },
    ];
    st.others.push(OtherCharState {
        char_id: 7777, clan_id: -1, name: "ToolPha".into(), gender: 1, type_pk: 0, c_flag: 0,
        x: 200, y: 336, hp: 500, max_hp: 500, is_die: false,
    });

    let (pkts, _) = fsm.tick(&mut st, &graph, &world, 6_000);
    assert!(
        pkts.iter().any(|p| p.cmd == 21 && p.data.first() == Some(&1)),
        "pre-clan account on M12 K13 with rival must switch to empty K1 (cmd=21 data=[1]), got {:?}",
        pkts.iter().map(|p| (p.cmd, &p.data)).collect::<Vec<_>>()
    );
}
