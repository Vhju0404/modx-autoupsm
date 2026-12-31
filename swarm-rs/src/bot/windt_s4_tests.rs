//! Deterministic Simulation Tests (DST) for Win DT Stage 4 (NV #21 Trung Úy Trắng · Doanh Trại -> NV #22).

use std::sync::Arc;

use crate::bot::fsm::{BotEvent, BotFsm};
use crate::bot::profile::FarmProfile;
use crate::bot::windt_s4::{WinDtStage4Engine, GATE_NPC, GATE_X, GATE_Y};
use crate::state::{
    ItemSlot, MenuState, MobState, NpcState, OtherCharState, ScreenPhase, SessionState, TaskState,
    Waypoint,
};
use crate::world::graph::MapGraph;
use crate::world::shared::{SharedWorld, SkillMeta};

fn mk_stage4_profile() -> FarmProfile {
    let mut p = FarmProfile::default();
    p.milestone_mode = "windt_nv17".into();
    p.target_task_id = 22;
    p.target_power = 0;
    p.do_main_quest = true;
    p.on_milestone_done = "stop_rotate".into();
    p.auto_flag_type = 0;
    p.auto_up_potential = false;
    p.auto_equip_gear = false;
    p.auto_buy_tdlt = false;
    p.auto_buy_charm = false;
    p.auto_sell_trash = false;
    p.auto_store_house = false;
    p.stage4_zone27 = -1;
    p.stage4_min_party = 2;
    p.stage4_wait_party_sec = 25;
    p.stage4_allow_gems = false;
    p
}

fn mk_world_with_punch() -> Arc<SharedWorld> {
    let world = SharedWorld::empty();
    if let Ok(mut meta) = world.meta.write() {
        meta.skills.insert(
            1,
            SkillMeta {
                skill_id: 1,
                template_id: 0,
                point: 1,
                name: "Đấm Dragon".into(),
                skill_type: 1,
                mana_use_type: 0,
                mana_use: 5,
                cooldown_ms: 400,
                dx: 55,
                dy: 45,
                max_fight: 1,
                damage: 100,
            },
        );
    }
    world
}

fn mk_base_state(map_id: u16, task_id: i16, task_index: i8) -> SessionState {
    let mut st = SessionState::default();
    st.phase = ScreenPhase::InWorld;
    st.char_id = 1001;
    st.char_name = "TestS4".into();
    st.gender = 2; // Xayda -> báo cáo tại Vua Vegeta (Map 20, NPC 15)
    st.map_id = map_id;
    st.zone_id = 3;
    st.cx = 400;
    st.cy = 336;
    st.hp = 20_000;
    st.hp_max = 20_000;
    st.mp = 5_000;
    st.mp_max = 5_000;
    st.power = 26_000_000;
    st.clan_id = 777;
    st.clan_name = "BangTest".into();
    st.clan_curr_member = 5;
    st.skill_ids = vec![1];
    st.task = TaskState {
        task_id,
        index: task_index,
        name: "NV".into(),
        detail: String::new(),
        sub_names: if task_id == 21 {
            vec![
                "Đạt 25 triệu sức mạnh".into(),
                "Diệt Trung Úy Trắng (Trại Độc Nhãn)".into(),
                "Báo cáo với Vua Vegeta".into(),
            ]
        } else {
            vec!["s0".into(), "s1".into(), "Báo cáo với Vua Vegeta".into()]
        },
        sub_npc_ids: vec![-1, -1, 15],
        sub_map_ids: vec![-1, -1, 20],
        sub_counts: vec![1, 1, 1],
        count: 0,
    };
    st
}

#[test]
fn stage4_never_enters_dt_before_nv20_2_dhvt_report_and_nv21_0_25m_sm_are_finished() {
    let world = mk_world_with_punch();
    let graph = MapGraph::nro_default();
    let prof = mk_stage4_profile();
    let mut fsm = BotFsm::new(prof);
    let mut st = mk_base_state(52, 20, 2); // NV #20.2 — won ĐHVT round 2, NOT reported yet!

    assert!(!fsm.windt_s4.is_engaged(&st, &fsm.profile));
    let (_pkts, _evs) = fsm.tick(&mut st, &graph, &world, 10_000);
    // Must navigate toward Map 20 (Vua Vegeta) to report ĐHVT first, NEVER Map 27!
    assert_eq!(fsm.nav.target_map, Some(20));

    // After reporting ĐHVT, server advances to NV #21.0 ("Đạt 25 triệu sức mạnh") at 18M SM:
    // MUST NOT enter Doanh Trại yet — must farm SM to 25M first!
    st.map_id = 20;
    st.power = 18_000_000;
    st.task.task_id = 21;
    st.task.index = 0;
    st.task.sub_names = vec![
        "Đạt 25 triệu sức mạnh".into(),
        "Diệt Trung Úy Trắng (Trại Độc Nhãn)".into(),
        "Báo cáo với Vua Vegeta".into(),
    ];
    st.task.sub_npc_ids = vec![-1, -1, 15];
    st.task.sub_map_ids = vec![-1, -1, 20];
    fsm.nav.cancel();

    assert!(!WinDtStage4Engine::is_nv21_kill_step(&st));
    assert!(!WinDtStage4Engine::is_nv21_kill_completed(&st));
    assert!(!fsm.windt_s4.is_engaged(&st, &fsm.profile));
    let (_pkts_farm, _) = fsm.tick(&mut st, &graph, &world, 11_000);
    assert_ne!(fsm.nav.target_map, Some(27), "NV #21.0 (<25M SM) must NOT go to M27 camp gate!");

    // Once 25M SM is reached, server advances to NV #21.1 ("Diệt Trung Úy Trắng") -> Stage 4 immediately takes over toward Map 27!
    st.power = 25_200_000;
    st.task.index = 1;
    fsm.nav.cancel();

    assert!(WinDtStage4Engine::is_nv21_kill_step(&st));
    assert!(!WinDtStage4Engine::is_nv21_kill_completed(&st));
    assert!(fsm.windt_s4.is_engaged(&st, &fsm.profile));
    let (_pkts2, _evs2) = fsm.tick(&mut st, &graph, &world, 12_000);
    assert_eq!(fsm.nav.target_map, Some(27));
}

#[test]
fn stage4_m27_clan_gather_free_open_gem_guard_and_mate_join() {
    let world = mk_world_with_punch();
    let graph = MapGraph::nro_default();
    let prof = mk_stage4_profile();
    let mut fsm = BotFsm::new(prof);
    let mut st = mk_base_state(27, 21, 1);
    st.cx = 1438;
    st.cy = 336;
    st.npcs.push(NpcState { template_id: 25, status: 1, x: 1462, y: 336 });
    st.others.push(OtherCharState {
        char_id: 1002,
        clan_id: 777,
        name: "Mate".into(),
        gender: 2,
        type_pk: 0,
        c_flag: 0,
        hp: 20_000,
        max_hp: 20_000,
        x: 1445,
        y: 336,
        is_die: false,
    });

    // Opener synced by QLTK at M27 K3
    fsm.windt_s4.apply_sync(3, true, false, false, 2);

    // 1) Menu offers free open -> MUST pick free option (idx 0)
    st.menu = Some(MenuState {
        npc_id: 25,
        chat: "Doanh trại độc nhãn".into(),
        options: vec!["Vào (miễn phí)".into(), "Hướng dẫn".into()],
        sub_options: vec![],
        is_magic_tree: false,
        use_cmd22: false,
    });
    let (pkts, evs) = fsm.tick(&mut st, &graph, &world, 5_000);
    assert!(pkts.iter().any(|p| p.cmd == 32 && p.data == vec![0, 25, 0]), "must confirm free entry idx=0");
    assert!(
        !evs.iter().any(|e| matches!(e, BotEvent::Custom(k, _) if k == "s4_opener_skip")),
        "free entry must not emit s4_opener_skip: {:?}",
        evs
    );

    // 2) Menu only offers paid gem entry while `stage4_allow_gems == false` -> MUST refuse & emit `s4_opener_skip`!
    st.menu = Some(MenuState {
        npc_id: 25,
        chat: "Hôm nay đã đi lượt 1".into(),
        options: vec!["Vào ngay (5 ngọc)".into(), "Đóng".into()],
        sub_options: vec![],
        is_magic_tree: false,
        use_cmd22: false,
    });
    let (pkts2, evs2) = fsm.tick(&mut st, &graph, &world, 6_000);
    assert!(!pkts2.iter().any(|p| p.cmd == 32), "must NEVER spend gems when stage4_allow_gems=false");
    assert!(
        evs2.iter().any(|e| matches!(e, BotEvent::Custom(k, _) if k == "s4_opener_skip")),
        "must emit s4_opener_skip so QLTK rotates opener to next clanmate"
    );

    // 3) Teammate sees "Tham gia" (camp already open by another clanmate) -> MUST click Tham gia (0 gems)!
    st.menu = Some(MenuState {
        npc_id: 25,
        chat: "Đồng đội đang đánh trong trại".into(),
        options: vec!["Tham gia".into(), "Từ chối".into()],
        sub_options: vec![],
        is_magic_tree: false,
        use_cmd22: false,
    });
    let (pkts3, _evs3) = fsm.tick(&mut st, &graph, &world, 7_000);
    assert!(pkts3.iter().any(|p| p.cmd == 32 && p.data == vec![0, 25, 0]), "must click Tham gia");
}

#[test]
fn stage4_m53_m58_clear_then_m59_skips_normal_mobs_kills_2_bulons_then_boss() {
    let world = mk_world_with_punch();
    let graph = MapGraph::nro_default();
    let prof = mk_stage4_profile();
    let mut fsm = BotFsm::new(prof);

    // 1) M53 with 1 alive mob -> attacks mob; when M53 has 0 mobs -> routes to M58!
    let mut st = mk_base_state(53, 21, 1);
    st.waypoints.push(Waypoint { min_x: 1580, min_y: 260, max_x: 1640, max_y: 360, is_enter: false, is_offline: false, name: "Tường thành 2".into() });
    st.mobs.push(MobState {
        mob_id: 1, template_id: 20, hp: 5_000, max_hp: 5_000,
        x: 410, y: 336, x_first: 410, y_first: 336, status: 5, level_boss: 0, is_boss: false, is_die: false,
    });
    let (pkts_m53, _) = fsm.tick(&mut st, &graph, &world, 10_000);
    assert!(pkts_m53.iter().any(|p| p.cmd == 54 && p.data[0] == 1), "must clear M53 mob first");

    st.mobs[0].hp = 0;
    st.mobs[0].is_die = true;
    let (_pkts_adv, _) = fsm.tick(&mut st, &graph, &world, 10_600);
    assert_eq!(fsm.nav.target_map, Some(58), "cleared M53 must advance to M58");

    // 2) M58 empty -> advances to M59
    st.map_id = 58;
    st.mobs.clear();
    let (_pkts_58, _) = fsm.tick(&mut st, &graph, &world, 11_200);
    assert_eq!(fsm.nav.target_map, Some(59), "cleared M58 must advance to M59");

    // 3) M59: has normal mob (#10 right next to player!), 2 Bulons (#20 & #21, tpl=22), AND Trung Úy Trắng (-59)!
    st.map_id = 59;
    st.cx = 500;
    st.cy = 336;
    st.mobs = vec![
        // Normal mob standing 2px away — MUST BE IGNORED on M59!
        MobState { mob_id: 10, template_id: 20, hp: 4_000, max_hp: 4_000, x: 502, y: 336, x_first: 502, y_first: 336, status: 5, level_boss: 0, is_boss: false, is_die: false },
        // 2 Bulons (tpl=22)
        MobState { mob_id: 20, template_id: 22, hp: 10_000, max_hp: 10_000, x: 515, y: 336, x_first: 515, y_first: 336, status: 5, level_boss: 0, is_boss: false, is_die: false },
        MobState { mob_id: 21, template_id: 22, hp: 10_000, max_hp: 10_000, x: 525, y: 336, x_first: 525, y_first: 336, status: 5, level_boss: 0, is_boss: false, is_die: false },
    ];
    st.others = vec![OtherCharState {
        char_id: -59, clan_id: -1, name: "Trung úy Trắng".into(), gender: 0,
        type_pk: 5, c_flag: 0, hp: 80_000, max_hp: 80_000, x: 520, y: 336, is_die: false,
    }];

    // Tick A: must attack Bulon (20 or 21), NEVER normal mob 10 and NEVER boss -59!
    let (pkts_b1, _) = fsm.tick(&mut st, &graph, &world, 12_000);
    assert!(pkts_b1.iter().any(|p| p.cmd == 54 && (p.data[0] == 20 || p.data[0] == 21)), "M59 must target Bulon first");
    assert!(!pkts_b1.iter().any(|p| p.cmd == 54 && p.data[0] == 10), "M59 must SKIP normal mobs");
    assert!(!pkts_b1.iter().any(|p| p.cmd == -60), "M59 must NOT hit Trung Úy while Bulons alive");

    // Tick B: both Bulons dead, normal mob #10 STILL ALIVE -> must gang up directly on Trung Úy Trắng (-60)!
    st.mobs[1].hp = 0; st.mobs[1].is_die = true;
    st.mobs[2].hp = 0; st.mobs[2].is_die = true;
    let (pkts_boss, _) = fsm.tick(&mut st, &graph, &world, 12_600);
    assert!(pkts_boss.iter().any(|p| p.cmd == -60), "once both Bulons die, must attack Trung Úy Trắng immediately!");
    assert!(!pkts_boss.iter().any(|p| p.cmd == 54 && p.data[0] == 10), "must STILL skip normal mob #10!");
}

#[test]
fn stage4_trung_uy_dead_aborts_camp_never_goes_m60_exits_and_reports_nv21() {
    let world = mk_world_with_punch();
    let graph = MapGraph::nro_default();
    let prof = mk_stage4_profile();
    let mut fsm = BotFsm::new(prof);

    // 1) In M59 with normal mob alive, Trung Úy Trắng just died -> server flips task to NV #21.2 (Report)!
    //    Case A: has VIP Capsule (194) -> opens Capsule (-43), NEVER navigates to M60!
    let mut st = mk_base_state(59, 21, 2);
    st.mobs.push(MobState { mob_id: 10, template_id: 20, hp: 4_000, max_hp: 4_000, x: 505, y: 336, x_first: 505, y_first: 336, status: 5, level_boss: 0, is_boss: false, is_die: false });
    st.bag = vec![Some(ItemSlot { template_id: 194, quantity: 1, index_ui: 0, options: vec![] })];
    let (pkts_cap, evs_cap) = fsm.tick(&mut st, &graph, &world, 20_000);
    assert!(pkts_cap.iter().any(|p| p.cmd == -43), "must open Capsule to exit M59 immediately");
    assert_ne!(fsm.nav.target_map, Some(60), "must NEVER advance to M60");
    assert!(!evs_cap.iter().any(|e| matches!(e, BotEvent::FastRelog(_) | BotEvent::StuckRestart(_))));

    //    Case B: no Capsule at all -> emits FastRelog (zero stuck/error penalty!)
    let mut st_nocap = mk_base_state(59, 21, 2);
    let mut fsm_nocap = BotFsm::new(mk_stage4_profile());
    let (_pkts_nc, evs_nc) = fsm_nocap.tick(&mut st_nocap, &graph, &world, 21_000);
    assert!(
        evs_nc.iter().any(|e| matches!(e, BotEvent::FastRelog(_))),
        "without Capsule, must FastRelog out of Doanh Trại immediately!"
    );

    // 2) Outside camp on Map 27 with NV #21.2 -> Stage 4 yields to QuestEngine -> routes straight to Map 20 (Vua Vegeta)!
    st.map_id = 27;
    assert!(!WinDtStage4Engine::is_nv21_kill_step(&st));
    assert!(WinDtStage4Engine::is_nv21_kill_completed(&st));
    assert!(!fsm.windt_s4.is_engaged(&st, &fsm.profile));
    let (_pkts_rep, _) = fsm.tick(&mut st, &graph, &world, 25_000);
    assert_eq!(fsm.nav.target_map, Some(20), "after exiting camp, must go straight to report NV #21.2!");

    // 3) Server advances to NV #22 after NPC 15 report -> MilestoneDone emitted cleanly!
    st.map_id = 20;
    st.task.task_id = 22;
    st.task.index = 0;
    fsm.nav.cancel();
    let (_pkts_done, evs_done) = fsm.tick(&mut st, &graph, &world, 30_000);
    assert!(evs_done.iter().any(|e| matches!(e, BotEvent::MilestoneDone(_))), "NV #22 must complete Stage 4 milestone");
}

#[test]
fn stage4_death_in_camp_m59_never_sets_boss_power_gate_or_locks_zone() {
    let world = mk_world_with_punch();
    let graph = MapGraph::nro_default();
    let prof = mk_stage4_profile();
    let mut fsm = BotFsm::new(prof);
    let mut st = mk_base_state(59, 21, 1);
    st.zone_id = 5;
    st.others.push(OtherCharState {
        char_id: -59,
        clan_id: -1,
        name: "Trung úy Trắng".into(),
        gender: 0,
        type_pk: 5,
        c_flag: 0,
        hp: 80_000,
        max_hp: 80_000,
        x: 410,
        y: 336,
        is_die: false,
    });
    // Alive tick first
    let _ = fsm.tick(&mut st, &graph, &world, 10_000);
    // Player dies to Trung Úy Trắng in M59
    st.is_die = true;
    st.hp = 0;
    let (_pkts, evs) = fsm.tick(&mut st, &graph, &world, 11_000);
    assert_eq!(fsm.survival.boss_power_gate, 0, "camp death MUST NEVER set boss_power_gate");
    assert!(
        !evs.iter().any(|e| matches!(e, BotEvent::Custom(k, _) if k == "boss_zone")),
        "camp death MUST NEVER emit boss_zone lock"
    );
    assert!(
        !evs.iter().any(|e| matches!(e, BotEvent::QuestInfo(m) if m.contains("khóa khu") || m.contains("up lên"))),
        "camp death MUST NEVER emit wild-boss penalty log: {:?}",
        evs
    );
}

#[test]
fn m27_stand_position_has_zero_dead_zone_between_31_and_36px() {
    let world = mk_world_with_punch();
    let graph = MapGraph::nro_default();
    let mut fsm = BotFsm::new(mk_stage4_profile());
    let mut st = mk_base_state(27, 21, 1);
    st.zone_id = 6;
    st.char_id = 1002; // spread = (2 - 2)*8 = 0 -> stand_x = 1462 - 24 = 1438
    st.npcs.push(NpcState { template_id: GATE_NPC, status: 1, x: GATE_X, y: GATE_Y });
    // Exact live dead-zone repro: 33px away from stand_x (between 31 and 36!)
    st.cx = GATE_X - 24 - 33;
    st.cy = GATE_Y;
    st.others.push(OtherCharState {
        char_id: 2002, clan_id: 777, name: "mate".into(), gender: 2,
        x: GATE_X - 10, y: GATE_Y, hp: 20_000, max_hp: 20_000, type_pk: 0, c_flag: 0, is_die: false,
    });
    fsm.windt_s4.apply_sync(6, true, false, false, 2);

    // Tick 1 MUST move inside <= 30px (not no-op inside 36px tolerance!)
    let (pkts1, _) = fsm.tick(&mut st, &graph, &world, 10_000);
    assert!(pkts1.iter().any(|p| p.cmd == -7), "must emit char_move to close 33px gap");
    assert!((st.cx - (GATE_X - 24)).abs() <= 30, "must arrive within <=30px, got cx={}", st.cx);

    // Tick 2 MUST immediately open Lính Canh NPC#25!
    let (pkts2, _) = fsm.tick(&mut st, &graph, &world, 12_000);
    assert!(
        pkts2.iter().any(|p| p.cmd == 33),
        "after closing 33px gap, opener must immediately call open_menu(25): state={}",
        fsm.status_text
    );
}

#[test]
fn m27_cmd38_popup_rejection_triggers_s4_opener_skip_and_surfaces_reason() {
    let world = mk_world_with_punch();
    let graph = MapGraph::nro_default();
    let mut fsm = BotFsm::new(mk_stage4_profile());
    let mut st = mk_base_state(27, 21, 1);
    st.zone_id = 4;
    st.char_id = 1002;
    st.npcs.push(NpcState { template_id: GATE_NPC, status: 1, x: GATE_X, y: GATE_Y });
    st.cx = GATE_X - 24;
    st.cy = GATE_Y;
    st.others.push(OtherCharState {
        char_id: 2002, clan_id: 777, name: "mate".into(), gender: 2,
        x: GATE_X - 10, y: GATE_Y, hp: 20_000, max_hp: 20_000, type_pk: 0, c_flag: 0, is_die: false,
    });
    fsm.windt_s4.apply_sync(4, true, false, false, 2);

    // Server sends TeaMobi cmd=38 NpcChat rejection on Lính Canh
    st.popup_text = Some((25, "Hôm nay bạn đã tham gia doanh trại rồi".into()));
    let (_pkts, evs) = fsm.tick(&mut st, &graph, &world, 20_000);
    assert!(fsm.windt_s4.opener_skipped, "cmd=38 rejection must mark opener_skipped");
    assert!(
        evs.iter().any(|e| matches!(e, BotEvent::Custom(k, v) if k == "s4_opener_skip" && v.contains("doanh trại"))),
        "cmd=38 rejection must emit s4_opener_skip to QLTK: {:?}",
        evs
    );
    assert!(
        fsm.status_text.contains("Hôm nay bạn đã tham gia"),
        "status_text must surface real Lính Canh reason: {}",
        fsm.status_text
    );

    // Server sends TeaMobi Super 3 crowded message via cmd=38 ("Trại độc nhãn hiện tại quá đông")
    let mut fsm2 = BotFsm::new(mk_stage4_profile());
    let mut st2 = mk_base_state(27, 21, 1);
    st2.zone_id = 8;
    st2.char_id = 1002;
    st2.npcs.push(NpcState { template_id: GATE_NPC, status: 1, x: GATE_X, y: GATE_Y });
    st2.cx = GATE_X - 24;
    st2.cy = GATE_Y;
    st2.others.push(OtherCharState {
        char_id: 2002, clan_id: 777, name: "mate".into(), gender: 2,
        x: GATE_X - 10, y: GATE_Y, hp: 20_000, max_hp: 20_000, type_pk: 0, c_flag: 0, is_die: false,
    });
    fsm2.windt_s4.apply_sync(8, true, false, false, 2);
    st2.popup_text = Some((25, "Trại độc nhãn hiện tại quá đông. Hãy quay lại vào lúc khác".into()));
    let _ = fsm2.tick(&mut st2, &graph, &world, 25_000);
    assert!(!fsm2.windt_s4.opener_skipped, "crowded camp must NOT skip opener");
    assert!(fsm2.windt_s4.full_retry_until_ms > 25_000, "must enter fast-slot spam mode on 'quá đông'");
    assert_eq!(fsm2.windt_s4.full_spam_count, 1);
}

#[test]
fn m59_missed_boss_does_not_reenter_same_open_camp_via_tham_gia() {
    let world = mk_world_with_punch();
    let graph = MapGraph::nro_default();
    let mut fsm = BotFsm::new(mk_stage4_profile());
    let mut st = mk_base_state(27, 21, 1);
    st.zone_id = 4;
    st.char_id = 1002;
    st.npcs.push(NpcState { template_id: GATE_NPC, status: 1, x: GATE_X, y: GATE_Y });
    st.cx = GATE_X - 24;
    st.cy = GATE_Y;
    fsm.windt_s4.missed_camp_until_ms = 500_000;
    st.menu = Some(MenuState {
        npc_id: 25,
        chat: "Bang hội đang mở doanh trại, thời gian còn lại là 18 phút".into(),
        options: vec!["Tham gia".into(), "Từ chối".into()],
        sub_options: vec![],
        is_magic_tree: false,
        use_cmd22: false,
    });
    let (pkts, _) = fsm.tick(&mut st, &graph, &world, 100_000);
    // MUST click "Từ chối" (idx 1), NEVER "Tham gia" (idx 0)!
    assert!(
        pkts.iter().any(|p| p.cmd == 32 && p.data.last() == Some(&1)),
        "must decline Tham gia while dead-boss camp is still open: pkts={:?}",
        pkts
    );
    assert!(fsm.windt_s4.missed_camp_until_ms >= 100_000 + 18 * 60_000);

    // Once old camp closes and Lính Canh offers free "Vào (miễn phí)", cooldown clears immediately!
    st.menu = Some(MenuState {
        npc_id: 25,
        chat: "Ngươi muốn vào doanh trại?".into(),
        options: vec!["Vào (miễn phí)".into(), "Từ chối".into()],
        sub_options: vec![],
        is_magic_tree: false,
        use_cmd22: false,
    });
    let (pkts2, _) = fsm.tick(&mut st, &graph, &world, 102_000);
    assert!(pkts2.iter().any(|p| p.cmd == 32 && p.data.last() == Some(&0)));
    assert_eq!(fsm.windt_s4.missed_camp_until_ms, 0);
}

#[test]
fn m27_paid_gem_turn2_opens_5_gems_when_enabled_and_emits_clan_exhausted_when_disabled() {
    let world = mk_world_with_punch();
    let graph = MapGraph::nro_default();

    // Case 1: `stage4_allow_gems = true` + 8 blue gems -> Turn 2 chat `"đã vào 1 lần rồi"` MUST NOT skip;
    // MUST click `"Vào ngay (5 ngọc xanh)"` (idx 0) and confirm `"Đồng ý"`!
    let mut prof_gem = mk_stage4_profile();
    prof_gem.stage4_allow_gems = true;
    let mut fsm = BotFsm::new(prof_gem);
    let mut st = mk_base_state(27, 21, 1);
    st.zone_id = 4;
    st.char_id = 1002;
    st.luong = 8;
    st.npcs.push(NpcState { template_id: GATE_NPC, status: 1, x: GATE_X, y: GATE_Y });
    st.cx = GATE_X - 24;
    st.cy = GATE_Y;
    st.others.push(OtherCharState {
        char_id: 2002, clan_id: 777, name: "mate".into(), gender: 2,
        x: GATE_X - 10, y: GATE_Y, hp: 20_000, max_hp: 20_000, type_pk: 0, c_flag: 0, is_die: false,
    });
    fsm.windt_s4.apply_sync(4, true, false, false, 2);
    st.menu = Some(MenuState {
        npc_id: 25,
        chat: "Bang hội của ngươi ngày hôm nay đã vào 1 lần rồi (thành viên hsvuwe7k) lúc 8h41".into(),
        options: vec!["Vào ngay (5 ngọc xanh)".into(), "Từ chối".into()],
        sub_options: vec![],
        is_magic_tree: false,
        use_cmd22: false,
    });
    let (pkts, evs) = fsm.tick(&mut st, &graph, &world, 10_000);
    assert!(!fsm.windt_s4.opener_skipped, "must NOT skip opener on Turn 2 when stage4_allow_gems=true");
    assert!(evs.iter().all(|e| !matches!(e, BotEvent::Custom(k, _) if k == "s4_opener_skip" || k == "s4_clan_free_exhausted")));
    assert!(pkts.iter().any(|p| p.cmd == 32 && p.data.last() == Some(&0)), "must click 5-gem option");

    // Confirmation dialog -> click "Đồng ý"
    st.menu = Some(MenuState {
        npc_id: 25,
        chat: "Bạn có chắc muốn tốn 5 ngọc xanh để mở doanh trại?".into(),
        options: vec!["Đồng ý".into(), "Không".into()],
        sub_options: vec![],
        is_magic_tree: false,
        use_cmd22: false,
    });
    let (pkts_yes, _) = fsm.tick(&mut st, &graph, &world, 11_000);
    assert!(pkts_yes.iter().any(|p| p.cmd == 32 && p.data.last() == Some(&0)), "must confirm Đồng ý");

    // Case 2: `stage4_allow_gems = false` -> MUST NOT spend gems and MUST emit `s4_clan_free_exhausted`!
    let mut fsm_free = BotFsm::new(mk_stage4_profile());
    let mut st2 = mk_base_state(27, 21, 1);
    st2.zone_id = 4;
    st2.char_id = 1002;
    st2.luong = 50;
    st2.npcs.push(NpcState { template_id: GATE_NPC, status: 1, x: GATE_X, y: GATE_Y });
    st2.cx = GATE_X - 24;
    st2.cy = GATE_Y;
    fsm_free.windt_s4.apply_sync(4, true, false, false, 2);
    st2.menu = Some(MenuState {
        npc_id: 25,
        chat: "Bang hội của ngươi ngày hôm nay đã vào 1 lần rồi (thành viên hsvuwe7k) lúc 8h41".into(),
        options: vec!["Vào ngay (5 ngọc xanh)".into(), "Từ chối".into()],
        sub_options: vec![],
        is_magic_tree: false,
        use_cmd22: false,
    });
    let (pkts_free, evs_free) = fsm_free.tick(&mut st2, &graph, &world, 20_000);
    assert!(!pkts_free.iter().any(|p| p.cmd == 32), "0-gem mode must NEVER click paid gem option");
    assert!(
        evs_free.iter().any(|e| matches!(e, BotEvent::Custom(k, _) if k == "s4_clan_free_exhausted")),
        "must emit s4_clan_free_exhausted so QLTK puts whole clan to SLEEP: {:?}",
        evs_free
    );
}

#[test]
fn m27_solo_clan_emits_solo_wait_sleep_after_60s_instead_of_idling() {
    let world = mk_world_with_punch();
    let graph = MapGraph::nro_default();
    let mut fsm = BotFsm::new(mk_stage4_profile());
    let mut st = mk_base_state(27, 21, 1);
    st.zone_id = 5;
    st.char_id = 1002;
    st.npcs.push(NpcState { template_id: GATE_NPC, status: 1, x: GATE_X, y: GATE_Y });
    st.cx = GATE_X - 24;
    st.cy = GATE_Y;
    fsm.windt_s4.apply_sync(5, true, false, false, 1);

    // Arrival at T=10_000 -> no sleep yet
    let (_, evs1) = fsm.tick(&mut st, &graph, &world, 10_000);
    assert!(!evs1.iter().any(|e| matches!(e, BotEvent::Custom(k, _) if k == "s4_solo_wait_sleep")));

    // After 61s alone at M27 with clan_online == 1 -> MUST emit s4_solo_wait_sleep!
    let (_, evs2) = fsm.tick(&mut st, &graph, &world, 71_000);
    assert!(
        evs2.iter().any(|e| matches!(e, BotEvent::Custom(k, _) if k == "s4_solo_wait_sleep")),
        "solo account must request anti-ban sleep after 60s alone at M27: {:?}",
        evs2
    );
}
