//! Comprehensive DST tests for integrated Win DT Stage 3/4 ĐHVT (`NV #20.0 -> #20.1 -> #20.2 -> #21`).

use std::path::Path;
use std::sync::Arc;

use crate::bot::dhvt_rules::{
    classify_server_text_for_type, find_dhvt_menu_index, is_on_task20_dhvt,
    menu_shows_already_registered, DhvtTextSignal, WallClock, MAP_DHVT, MAP_RING, NPC_GHI_DANH,
    RING_Y,
};
use crate::bot::fsm::{BotEvent, BotFsm};
use crate::bot::profile::FarmProfile;
use crate::state::{MenuState, MobState, NpcState, OtherCharState, ScreenPhase, SessionState, TaskState};
use crate::world::graph::MapGraph;
use crate::world::shared::{SharedWorld, SkillMeta};

fn mk_clock(hour: u8, minute: u8) -> WallClock {
    WallClock { year: 2026, month: 12, day: 24, hour, minute, second: 0 }
}

fn mk_windt_dhvt_profile(wait_mode: &str, role: &str) -> FarmProfile {
    FarmProfile {
        id: "windt_profile".into(),
        milestone_mode: "windt_nv17".into(),
        target_task_id: 21,
        target_power: 0,
        do_main_quest: true,
        farm_map_id: 37,
        auto_flag_type: 8,
        dhvt_tournament_types: vec![2, 3, 4],
        dhvt_wait_mode: wait_mode.into(),
        dhvt_wake_before_min: 2,
        dhvt_support_skills: vec![6, 8, 12, 13, 19, 20, 21, 22, 23],
        dhvt_role: role.into(),
        ..Default::default()
    }
}

fn mk_world_with_skills() -> Arc<SharedWorld> {
    let world = SharedWorld::load(Path::new("nonexistent"));
    if let Ok(mut m) = world.meta.write() {
        m.skills.insert(1, SkillMeta {
            skill_id: 1, template_id: 4, point: 1, name: "Đấm Galick".into(),
            skill_type: 1, mana_use_type: 0, mana_use: 5, cooldown_ms: 400,
            dx: 60, dy: 60, max_fight: 1, damage: 100,
        });
        m.skills.insert(2, SkillMeta {
            skill_id: 2, template_id: 19, point: 1, name: "Khiên năng lượng".into(),
            skill_type: 2, mana_use_type: 0, mana_use: 20, cooldown_ms: 30_000,
            dx: 100, dy: 100, max_fight: 1, damage: 0,
        });
        m.skills.insert(3, SkillMeta {
            skill_id: 3, template_id: 7, point: 1, name: "Trị thương".into(),
            skill_type: 2, mana_use_type: 0, mana_use: 10, cooldown_ms: 15_000,
            dx: 100, dy: 100, max_fight: 1, damage: 0,
        });
    }
    world
}

fn mk_inworld_state(map_id: u16, task_id: i16, task_idx: i8, sub_name: &str, power: i64) -> SessionState {
    let mut st = SessionState::default();
    st.phase = ScreenPhase::InWorld;
    st.char_id = 1001;
    st.char_name = "testfighter".into();
    st.gender = 2; // XD
    st.map_id = map_id;
    st.zone_id = 0;
    st.cx = 260;
    st.cy = 336;
    st.hp = 10_000;
    st.hp_max = 10_000;
    st.mp = 2_000;
    st.mp_max = 2_000;
    st.power = power;
    st.skill_ids = vec![1, 2];
    st.task = TaskState {
        task_id,
        index: task_idx,
        name: "Nhiệm vụ Đại hội".into(),
        sub_names: vec![
            "Đạt 15.000.000 sức mạnh".into(),
            sub_name.into(),
            "Báo cáo với Vua Vegeta".into(),
        ],
        sub_npc_ids: vec![-1, -1, 15],
        sub_map_ids: vec![-1, 52, 20],
        sub_counts: vec![-1, 3, -1],
        ..Default::default()
    };
    st
}

#[test]
fn windt_nv20_full_lifecycle_register_ring_fight_report_and_milestone() {
    let world = mk_world_with_skills();
    let graph = MapGraph::nro_default();
    let mut fsm = BotFsm::new(mk_windt_dhvt_profile("map52", "fighter"));
    fsm.dhvt.test_clock_override = Some(mk_clock(12, 5)); // Ngoại hạng 12:05 (trong giờ ĐK)

    // 1. NV #20.0 (<15M SM) -> MUST farm on Map 37, NOT go to Map 52
    let mut st = mk_inworld_state(37, 20, 0, "Đại hội võ thuật", 12_000_000);
    st.mobs.push(MobState {
        mob_id: 0, template_id: 33, hp: 5000, max_hp: 5000,
        x: 270, y: 336, x_first: 270, y_first: 336, status: 5, level_boss: 0, is_boss: false, is_die: false,
    });
    let (_, _) = fsm.tick(&mut st, &graph, &world, 10_000);
    assert_eq!(fsm.fsm_state, "FARM", "NV #20.0 <15M SM must farm normally");

    // 2. Hit 15M SM -> server advances to NV #20.1 -> immediately navigates toward Map 52, NEVER enables PK flag
    st.power = 15_500_000;
    st.task.index = 1;
    let (pkts, _) = fsm.tick(&mut st, &graph, &world, 11_000);
    assert_eq!(fsm.fsm_state, "TRAVEL");
    assert_eq!(fsm.nav.target_map, Some(MAP_DHVT));
    assert!(!pkts.iter().any(|p| p.cmd == -103), "must NEVER toggle PK flag when heading to ĐHVT");

    // 3. Arrive Map 52 with NPC 23 -> open menu -> pick Ngoại hạng -> never click Hủy đăng ký
    st.map_id = MAP_DHVT;
    st.npcs.push(NpcState { template_id: NPC_GHI_DANH as i8, status: 0, x: 252, y: 339 });
    fsm.on_map_loaded(MAP_DHVT, 15_000);
    let (pkts, _) = fsm.tick(&mut st, &graph, &world, 15_100);
    assert!(pkts.iter().any(|p| p.cmd == 33), "must open NPC 23 menu");

    // Server returns NPC 23 menu with Ngoại hạng
    st.menu = Some(MenuState {
        npc_id: NPC_GHI_DANH,
        chat: "Chào mừng tới Đại hội võ thuật".into(),
        options: vec!["Giải Nhi đồng".into(), "Giải Ngoại hạng (2000 vàng)".into()],
        sub_options: vec![],
        is_magic_tree: false,
        use_cmd22: false,
    });
    let (pkts, _) = fsm.tick(&mut st, &graph, &world, 16_200);
    assert!(pkts.iter().any(|p| p.cmd == 32 && p.data.last() == Some(&1)), "must confirm index 1 (Ngoại hạng)");

    // Server sends registration confirmation via cmd=38 (pending_npc_texts)
    st.pending_npc_texts.push("Bạn đã đăng ký thành công giải Ngoại hạng!".into());
    let (_, evs) = fsm.tick(&mut st, &graph, &world, 17_000);
    assert_eq!(fsm.dhvt.registered_slot, "2026-12-24@12#4");
    assert!(evs.iter().any(|e| matches!(e, BotEvent::Custom(k, m) if k == "dhvt_event" && m.contains("\"registered\""))));

    // 4. Summoned to Map 51 (Đấu trường) at 12:30 -> align RING_Y=312 -> wait "Trận đấu bắt đầu" -> cast Khiên + attack
    fsm.dhvt.test_clock_override = Some(mk_clock(12, 30));
    st.map_id = MAP_RING;
    st.cy = 240;
    st.others.push(OtherCharState {
        char_id: 2002, clan_id: -1, name: "rival01".into(), gender: 0,
        type_pk: 3, c_flag: 0, hp: 9000, max_hp: 9000, x: 280, y: RING_Y, is_die: false,
    });
    let (pkts, evs) = fsm.tick(&mut st, &graph, &world, 20_000);
    assert!(pkts.iter().any(|p| p.cmd == -7), "must align RING_Y=312 upon entering Map 51");
    assert!(evs.iter().any(|e| matches!(e, BotEvent::Custom(k, m) if k == "dhvt_event" && m.contains("\"ring_enter\""))));

    st.cy = RING_Y;
    let (pkts, _) = fsm.tick(&mut st, &graph, &world, 21_000);
    assert!(!pkts.iter().any(|p| p.cmd == -60), "must wait for 'Trận đấu bắt đầu' before attacking");

    st.pending_info_queue.push("Trận đấu bắt đầu!".into());
    let (pkts, _) = fsm.tick(&mut st, &graph, &world, 22_000);
    assert!(pkts.iter().any(|p| p.cmd == -45), "must cast Khiên (19) support skill");

    let (pkts, _) = fsm.tick(&mut st, &graph, &world, 22_800);
    assert!(pkts.iter().any(|p| p.cmd == -60), "must attack opponent with cmd=-60");

    // 5. Win Round 2 -> server advances NV #20.1 -> NV #20.2 WHILE still on Map 51:
    //    MUST NOT call Xmap from Map 51 (no outgoing edges); waits safely on Map 51 until warped to Map 52!
    st.pending_info_queue.push("Đối thủ kiệt sức, testfighter đã thắng!".into());
    st.task.index = 2;
    let (_, evs) = fsm.tick(&mut st, &graph, &world, 24_000);
    assert!(evs.iter().any(|e| matches!(e, BotEvent::Custom(k, m) if k == "dhvt_event" && m.contains("\"round_win\""))));
    assert!(!fsm.nav.is_busy(), "must NEVER Xmap out of Map 51");
    assert_eq!(fsm.fsm_state, "DHVT");

    // 6. Server teleports back to Map 52 -> DhvtEngine releases control -> QuestEngine Xmaps to Map 20 (Vua Vegeta)
    st.map_id = MAP_DHVT;
    fsm.on_map_loaded(MAP_DHVT, 26_000);
    let (_, _) = fsm.tick(&mut st, &graph, &world, 26_500);
    assert_eq!(fsm.nav.target_map, Some(20), "NV #20.2 must report to Vua Vegeta on Map 20");

    // 7. Report completes -> server advances to NV #21 -> MilestoneDone fires!
    st.map_id = 20;
    st.task.task_id = 21;
    st.task.index = 0;
    let (_, evs) = fsm.tick(&mut st, &graph, &world, 30_000);
    assert!(evs.iter().any(|e| matches!(e, BotEvent::MilestoneDone(_))), "NV #21 must trigger MilestoneDone for Stage 3");
}

#[test]
fn dhvt_farm_wait_mode_farms_outside_slot_and_heads_to_map52_on_prewake() {
    let world = mk_world_with_skills();
    let graph = MapGraph::nro_default();
    let mut fsm = BotFsm::new(mk_windt_dhvt_profile("farm", "fighter"));
    // 13:10 -> outside [2,3,4] hours (next is Siêu cấp 2 at 15:00)
    fsm.dhvt.test_clock_override = Some(mk_clock(13, 10));

    let mut st = mk_inworld_state(37, 20, 1, "Đại hội võ thuật", 16_000_000);
    st.mobs.push(MobState {
        mob_id: 0, template_id: 33, hp: 5000, max_hp: 5000,
        x: 270, y: 336, x_first: 270, y_first: 336, status: 5, level_boss: 0, is_boss: false, is_die: false,
    });
    let (_, _) = fsm.tick(&mut st, &graph, &world, 10_000);
    assert_eq!(fsm.fsm_state, "FARM", "farm wait mode must farm on Map 37 outside tournament window");

    // Advance clock to 14:58 (2 minutes before Siêu cấp 2 at 15:00) -> immediately cancels farm & heads to Map 52!
    fsm.dhvt.test_clock_override = Some(mk_clock(14, 58));
    let (_, _) = fsm.tick(&mut st, &graph, &world, 12_000);
    assert_eq!(fsm.fsm_state, "TRAVEL");
    assert_eq!(fsm.nav.target_map, Some(MAP_DHVT));
}

#[test]
fn dhvt_feeder_holds_still_and_records_round_loss_on_death_before_revive() {
    let world = mk_world_with_skills();
    let graph = MapGraph::nro_default();
    let mut fsm = BotFsm::new(mk_windt_dhvt_profile("map52", "feeder"));
    fsm.dhvt.test_clock_override = Some(mk_clock(12, 30));

    let mut st = mk_inworld_state(MAP_RING, 20, 1, "Đại hội võ thuật", 16_000_000);
    st.cy = RING_Y;
    st.char_id = 5000;
    st.others.push(OtherCharState {
        char_id: 1000, clan_id: -1, name: "fighter01".into(), gender: 0,
        type_pk: 3, c_flag: 0, hp: 9000, max_hp: 9000, x: 270, y: RING_Y, is_die: false,
    });
    let (pkts, _) = fsm.tick(&mut st, &graph, &world, 10_000);
    assert!(!pkts.iter().any(|p| p.cmd == -60), "feeder must NOT attack fighter");
    assert!(fsm.status_text.contains("Acc Kẹp"));

    // Feeder dies on ring -> observe_ring_death must emit round_loss BEFORE try_auto_revive returns!
    st.is_die = true;
    st.hp = 0;
    let (_, evs) = fsm.tick(&mut st, &graph, &world, 14_000);
    assert_eq!(fsm.dhvt.losses, 1);
    assert!(evs.iter().any(|e| matches!(e, BotEvent::Custom(k, m) if k == "dhvt_event" && m.contains("\"round_loss\""))));
}

#[test]
fn dhvt_rules_never_click_cancel_and_detect_eligible_exclusion_and_reg_pick_cap() {
    assert!(menu_shows_already_registered(&["Hướng dẫn".into(), "Hủy đăng ký".into()]));
    assert_eq!(find_dhvt_menu_index(&["Hủy đăng ký".into(), "Đóng".into()], 4), None);
    assert_eq!(
        classify_server_text_for_type("Bạn chỉ có thể tham gia giải Siêu cấp 2, Siêu cấp 3, Ngoại hạng", false, "me", Some(0)),
        DhvtTextSignal::RegisterFailed
    );
    assert_eq!(
        classify_server_text_for_type("Bạn chỉ có thể tham gia giải Siêu cấp 2, Siêu cấp 3, Ngoại hạng", false, "me", Some(2)),
        DhvtTextSignal::None
    );
    assert!(is_on_task20_dhvt(20, 1, "Đại hội võ thuật"));
    assert!(!is_on_task20_dhvt(20, 2, "Báo cáo với Vua Vegeta"));
}

#[test]
fn dhvt_sleep_wait_mode_does_not_travel_or_stand_at_map52_outside_slot() {
    let world = mk_world_with_skills();
    let graph = MapGraph::nro_default();
    let mut prof = mk_windt_dhvt_profile("sleep", "fighter");
    prof.dhvt_tournament_types = vec![4]; // Ngoại hạng: 12, 17, 22, 23h
    let mut fsm = BotFsm::new(prof);
    // 18:07 VN -> outside Ngoại hạng window (next is 22:00)
    fsm.dhvt.test_clock_override = Some(mk_clock(18, 7));

    let mut st = mk_inworld_state(19, 20, 1, "Đại hội võ thuật", 15_000_000);
    let (pkts, _) = fsm.tick(&mut st, &graph, &world, 10_000);
    assert_eq!(fsm.fsm_state, "SLEEP", "sleep wait mode must report SLEEP outside tournament window");
    assert!(pkts.is_empty(), "must NOT send travel/anti-afk packets while waiting for QLTK to put account OFF");
    assert_eq!(fsm.nav.target_map, None, "must NOT navigate to Map 52 in sleep mode outside window");

    // At 21:58 VN (pre-wake 2m before 22:00) -> immediately heads to Map 52!
    fsm.dhvt.test_clock_override = Some(mk_clock(21, 58));
    let (_, _) = fsm.tick(&mut st, &graph, &world, 12_000);
    assert_eq!(fsm.fsm_state, "TRAVEL");
    assert_eq!(fsm.nav.target_map, Some(MAP_DHVT));
}
