use std::path::Path;
use std::sync::Arc;

use crate::bot::fsm::{BotEvent, BotFsm};
use crate::bot::profile::FarmProfile;
use crate::proto::codec::{Packet, Writer};
use crate::proto::rx;
use crate::state::*;
use crate::world::graph::MapGraph;
use crate::world::shared::{ItemTemplateMeta, SharedWorld, SkillMeta};

fn mk_world_with_meta() -> Arc<SharedWorld> {
    let world = SharedWorld::load(Path::new("nonexistent"));
    {
        let mut m = world.meta.write().unwrap();
        m.items.insert(
            60,
            ItemTemplateMeta {
                id: 60,
                item_type: 6,
                gender: 3,
                name: "Đậu thần cấp 2".into(),
                str_require: 0,
            },
        );
        m.items.insert(
            1,
            ItemTemplateMeta {
                id: 1,
                item_type: 0,
                gender: 0,
                name: "Áo vải 3 lỗ".into(),
                str_require: 0,
            },
        );
        m.skills.insert(
            100,
            SkillMeta {
                skill_id: 100,
                template_id: 0,
                name: "Đấm Dragon".into(),
                skill_type: 1,
                mana_use_type: 0,
                mana_use: 5,
                cooldown_ms: 350,
                dx: 52,
                dy: 52,
                damage: 100,
            },
        );
    }
    world
}

fn base_in_world(gender: i8, map_id: u16) -> SessionState {
    let mut st = SessionState::default();
    st.phase = ScreenPhase::InWorld;
    st.char_id = 1001;
    st.char_name = "dstbot".into();
    st.gender = gender;
    st.map_id = map_id;
    st.zone_id = 0;
    st.hp = 500;
    st.hp_max = 500;
    st.mp = 200;
    st.mp_max = 200;
    st.power = 20_000;
    st.skill_ids = vec![100];
    st.bag = vec![None; 20];
    st
}

#[test]
fn combat_approach_breaks_dist36_deadlock_and_stops_zero_mp_spam() {
    let world = mk_world_with_meta();
    let graph = MapGraph::nro_default();
    let mut prof = FarmProfile::default();
    prof.milestone_mode = "none".into();
    prof.do_main_quest = false;
    prof.dynamic_power_map = false;
    prof.default_map_xd = 15;
    let mut fsm = BotFsm::new(prof);
    fsm.quest.giftcode_done = true;

    // Exact live deadlock geometry from Xayda map=15 (384,360) vs mob at (444,360):
    // dx = 60 > range_x(52), dst_x = 444 - 24 = 420 -> |dst_x - 384| = 36 (previously blocked by exact=false!)
    let mut st = base_in_world(2, 15);
    st.task.task_id = 5;
    st.cx = 384;
    st.cy = 360;
    st.mobs.push(MobState {
        mob_id: 3,
        template_id: 3,
        hp: 200,
        max_hp: 200,
        x: 444,
        y: 360,
        x_first: 444,
        y_first: 360,
        status: 5,
        level_boss: 0,
        is_boss: false,
        is_die: false,
    });

    let (pkts, _) = fsm.tick(&mut st, &graph, &world, 5000);
    assert!(pkts.iter().any(|p| p.cmd == -7), "must move closer instead of deadlocking at dist=36");
    assert!((st.cx - 444).abs() <= 52, "must close into attack range");
    assert!(pkts.iter().any(|p| p.cmd == 54), "must attack once inside range");

    // When MP drops below skill requirement (mp=0 < 5), must NOT spam attack_mob (cmd=54)
    st.mp = 0;
    st.hp_potion = 1; // prevent home recovery trigger so we isolate combat check
    let (pkts2, _) = fsm.tick(&mut st, &graph, &world, 6000);
    assert!(!pkts2.iter().any(|p| p.cmd == 54), "must not spam attack_mob at 0 MP");
}

#[test]
fn home_hp1_post_revive_eats_chicken_real_bean_and_clears_is_die() {
    let world = mk_world_with_meta();
    let graph = MapGraph::nro_default();
    let mut fsm = BotFsm::new(FarmProfile::default());
    let mut st = base_in_world(1, 22); // Nhà Moori
    st.task.task_id = 6;
    st.task.index = 0;
    st.task.sub_names = vec!["Tiêu diệt 20 Lợn lòi mẹ".into()];
    st.task.sub_map_ids = vec![9];
    st.task.sub_npc_ids = vec![-1];
    st.task.sub_counts = vec![20];
    st.is_die = true; // Server revived via MAP_INFO + HP=1 without cmd=-16
    st.hp = 1;
    st.mp = 1;
    st.cx = 252;
    st.cy = 10; // Spawned in air
    st.hp_potion = 5;
    st.bag[0] = Some(ItemSlot {
        template_id: 60, // Level 2 bean (NOT 13!)
        quantity: 5,
        index_ui: 0,
        options: vec![],
    });
    st.items.push(ItemMapState {
        item_map_id: 777,
        template_id: 74, // Home chicken leg
        x: 320,
        y: 336,
        player_id: -1,
    });

    // Tick 1: clears stale is_die, eats real bean tpl=60, lands on ground (does NOT exit home at HP=1!)
    let (pkts1, _) = fsm.tick(&mut st, &graph, &world, 5000);
    assert!(!st.is_die, "stale is_die must clear at home when hp > 0");
    let use_pkt = pkts1.iter().find(|p| p.cmd == -43).expect("must eat bean from bag");
    // payload: [0, 1, -1, hi(60), lo(60)]
    assert_eq!(use_pkt.data, vec![0, 1, 255, 0, 60], "must use real bean template 60, not hardcoded 13");
    assert_eq!(fsm.fsm_state, "BUFF", "must stay in home recovery instead of walking out at HP=1");
    assert!(st.cy > 24, "must descend from pod spawn cy=10");

    // Tick 2: walks to chicken leg and picks it up
    let (pkts2, _) = fsm.tick(&mut st, &graph, &world, 5500);
    assert!(pkts2.iter().any(|p| p.cmd == -20), "must pick home chicken leg (cmd=-20)");
    assert_eq!(fsm.fsm_state, "BUFF", "must stay in home until HP/MP actually recovers");

    // Once chicken heals HP/MP to full, exits home recovery cleanly
    st.hp = 500;
    st.mp = 200;
    let _ = fsm.tick(&mut st, &graph, &world, 6000);
    assert!(!fsm.survival.need_home_recovery);
}

#[test]
fn quest_combat_runs_zone_switch_and_no_exp_restart_and_single_mob_skip() {
    let world = mk_world_with_meta();
    let graph = MapGraph::nro_default();
    let mut prof = FarmProfile::default();
    prof.max_players_in_zone = 0;
    prof.no_exp_switch_sec = 35;
    prof.no_exp_restart_sec = 180;
    let mut fsm = BotFsm::new(prof);
    fsm.quest.giftcode_done = true;

    let mut st = base_in_world(1, 9); // Thị trấn Moori (NV#5.0 Lợn lòi mẹ)
    st.task.task_id = 5;
    st.task.index = 0;
    st.task.sub_names = vec!["Tiêu diệt 10 Lợn lòi mẹ".into()];
    st.task.sub_map_ids = vec![9];
    st.task.sub_npc_ids = vec![-1];
    st.task.sub_counts = vec![10];
    st.cx = 200;
    st.cy = 336;
    st.mobs.push(MobState {
        mob_id: 2,
        template_id: 5, // Lợn lòi mẹ (single mob in zone)
        hp: 1000,
        max_hp: 1000,
        x: 220,
        y: 336,
        x_first: 220,
        y_first: 336,
        status: 5,
        level_boss: 0,
        is_boss: false,
        is_die: false,
    });
    st.zones = vec![
        ZoneEntry { zone_id: 0, num_players: 5, max_players: 15 },
        ZoneEntry { zone_id: 3, num_players: 1, max_players: 15 },
    ];
    st.zones_updated_ms = 5_000;

    // 13 whiff hits on the ONLY matching quest mob -> immediate SwitchZone pending
    for i in 0..13 {
        let _ = fsm.tick(&mut st, &graph, &world, 5_000 + i * 400);
    }
    assert_eq!(fsm.combat.pending_zone, Some(-1), "single-mob SkipMob must escalate to SwitchZone");

    // Next tick during quest MUST execute process_zone_switch (cmd=21 -> zone 3) instead of returning early!
    st.zones_updated_ms = 12_000;
    let (pkts, _) = fsm.tick(&mut st, &graph, &world, 12_500);
    assert_eq!(fsm.fsm_state, "ZONE");
    assert!(pkts.iter().any(|p| p.cmd == 21 && p.data == vec![3]), "must switch to empty zone 3 during quest");

    // If no EXP for >= 180s during quest combat, must emit StuckRestart
    let (_pkts2, evs) = fsm.tick(&mut st, &graph, &world, 250_000);
    assert!(
        evs.iter().any(|e| matches!(e, BotEvent::StuckRestart(_))),
        "must emit StuckRestart during quest combat when stuck >= 180s"
    );
}

#[test]
fn two_step_shop_sell_opens_npc_quotes_and_confirms_cmd7() {
    let world = mk_world_with_meta();
    let graph = MapGraph::nro_default();
    let mut prof = FarmProfile::default();
    prof.auto_sell_trash = true;
    prof.keep_all_skh = false;
    prof.min_keep_stars = 99;
    let mut fsm = BotFsm::new(prof);

    let mut st = base_in_world(0, 0); // Làng Aru (shop NPC 7 = Bunma)
    st.task.task_id = 9;
    st.cx = 300;
    st.cy = 336;
    st.npcs.push(NpcState { template_id: 7, status: 1, x: 310, y: 336 });
    // Fill all 20 bag slots with trash armor (type 0)
    st.bag = (0..20)
        .map(|i| {
            Some(ItemSlot {
                template_id: 1,
                quantity: 1,
                index_ui: i as i8,
                options: vec![],
            })
        })
        .collect();

    // Step 1: opens NPC 7 menu (cmd=33), does NOT prematurely send sale_item(1,...)
    let (p1, _) = fsm.tick(&mut st, &graph, &world, 2_000);
    assert_eq!(fsm.fsm_state, "SELL");
    assert!(p1.iter().any(|p| p.cmd == 33), "must open shop NPC 7 first");
    assert!(!p1.iter().any(|p| p.cmd == 7), "must not send sale_item before shop opens");

    // Step 2: server sends menu -> bot confirms "Cửa hàng" (cmd=32)
    st.menu = Some(MenuState {
        npc_id: 7,
        chat: "Chào bạn".into(),
        options: vec!["Nói chuyện".into(), "Cửa hàng".into()],
        is_magic_tree: false,
        use_cmd22: false,
    });
    let (p2, _) = fsm.tick(&mut st, &graph, &world, 3_000);
    let cm = p2.iter().find(|p| p.cmd == 32).expect("must select Cửa hàng");
    assert_eq!(cm.data, vec![0, 7, 1]);

    // Step 3: server sends RX cmd=-44 (shop open) -> bot sends quote sale_item(0, 1, 0)
    let _ = rx::handle_packet(&Packet { cmd: -44, data: vec![0, 0] }, &mut st, &world, 3_500);
    assert!(st.shop_open);
    let (p3, _) = fsm.tick(&mut st, &graph, &world, 4_000);
    let q = p3.iter().find(|p| p.cmd == 7).expect("must send sale_item quote (action=0)");
    assert_eq!(q.data, vec![0, 1, 0, 0]);

    // Step 4: server sends RX cmd=7 confirm prompt -> bot sends sale_item(1, sale_type, sale_id)
    let mut w = Writer::with_capacity(16);
    w.write_i8(1);
    w.write_i16(0);
    w.write_utf("Bán với giá 100 vàng?");
    let _ = rx::handle_packet(&Packet { cmd: 7, data: w.into_bytes() }, &mut st, &world, 4_200);
    assert_eq!(st.pending_sale_confirm, Some((1, 0)));
    let (p4, _) = fsm.tick(&mut st, &graph, &world, 4_600);
    let c = p4.iter().find(|p| p.cmd == 7).expect("must confirm sale_item (action=1)");
    assert_eq!(c.data, vec![1, 1, 0, 0]);
}

#[test]
fn magic_tree_menu_confirms_via_cmd22_and_updates_curr_peas() {
    let world = mk_world_with_meta();
    let graph = MapGraph::nro_default();
    let mut fsm = BotFsm::new(FarmProfile::default());
    let mut st = base_in_world(0, 21);
    st.task.task_id = 2;
    st.magic_tree.present = true;
    st.magic_tree.curr_peas = 5;
    st.magic_tree.max_peas = 5;
    st.menu = Some(MenuState {
        npc_id: 4,
        chat: String::new(),
        options: vec!["Nâng cấp".into(), "Thu hoạch".into()],
        is_magic_tree: true,
        use_cmd22: true,
    });

    let (p1, _) = fsm.tick(&mut st, &graph, &world, 5_000);
    let m = p1.iter().find(|p| p.cmd == 22).expect("must confirm MagicTree menu via cmd=22");
    assert_eq!(m.data, vec![4, 1, 0]);
    assert!(st.menu.is_none());

    // RX cmd=-34 act=2 updates remaining peas
    let mut w = Writer::with_capacity(8);
    w.write_i8(2);
    w.write_i16(0);
    w.write_i32(60);
    let _ = rx::handle_packet(&Packet { cmd: -34, data: w.into_bytes() }, &mut st, &world, 5_200);
    assert_eq!(st.magic_tree.curr_peas, 0);
}

#[test]
fn karin_tower_overhead_climb_and_boss_type_pk_sub35() {
    let world = mk_world_with_meta();
    let graph = MapGraph::nro_default();
    let mut prof = FarmProfile::default();
    prof.milestone_mode = "moc_2_clan".into();
    prof.target_task_id = 12;
    let mut fsm = BotFsm::new(prof);
    fsm.quest.giftcode_done = true;

    // 1) Overhead portal climb on map 47 (Rừng Karin -> Tháp Karin 46): cy=24 must NOT snap down!
    let mut st = base_in_world(0, 47);
    st.task.task_id = 10;
    st.task.index = 0;
    st.cx = 200;
    st.cy = 24;
    st.map_entered_ms = 0;
    st.waypoints.push(Waypoint {
        min_x: 180,
        min_y: 0,
        max_x: 220,
        max_y: 24,
        is_enter: true,
        is_offline: false,
        name: "Tháp Karin".into(),
    });
    fsm.nav.goto(46, 47);
    let p_climb = fsm.nav.tick(&mut st, &graph, &world, 2_000);
    assert_eq!(st.cy, 24, "overhead portal climb must NOT snap back to ground");
    assert!(p_climb.iter().any(|p| p.cmd == -23), "must send request_change_map (-23) into Tháp Karin");

    // 2) On Tháp Karin (map 46), Boss starts passive (type_pk=0) -> RX cmd=-30 sub=35 sets type_pk=3 -> bot attacks (-60)
    st.map_id = 46;
    st.cx = 200;
    st.cy = 360;
    fsm.nav.cancel();
    st.others.push(OtherCharState {
        char_id: -101,
        clan_id: -1,
        name: "Thần Mèo Karin".into(),
        gender: 0,
        type_pk: 0,
        hp: 1500,
        max_hp: 1500,
        x: 260,
        y: 360,
        is_die: false,
    });
    let mut w = Writer::with_capacity(8);
    w.write_i8(35);
    w.write_i32(-101);
    w.write_i8(3);
    let _ = rx::handle_packet(&Packet { cmd: -30, data: w.into_bytes() }, &mut st, &world, 3_000);
    assert_eq!(st.others[0].type_pk, 3, "sub=35 must update boss type_pk to hostile");

    let (p_atk, _) = fsm.tick(&mut st, &graph, &world, 3_500);
    assert!(p_atk.iter().any(|p| p.cmd == -7), "must exact-approach boss at dx=60 > 52");
    assert!(p_atk.iter().any(|p| p.cmd == -60), "must attack hostile boss via cmd=-60");
}

#[test]
fn zone_switch_never_starves_combat_and_reconnect_resets_no_exp() {
    let world = mk_world_with_meta();
    let graph = MapGraph::nro_default();
    let mut prof = FarmProfile::default();
    prof.milestone_mode = "none".into();
    prof.do_main_quest = false;
    prof.dynamic_power_map = false;
    prof.default_map_td = 4;
    prof.max_players_in_zone = 1;
    prof.no_exp_switch_sec = 35;
    prof.no_exp_restart_sec = 90;
    let mut fsm = BotFsm::new(prof);
    fsm.quest.giftcode_done = true;

    let mut st = base_in_world(0, 4);
    st.task.task_id = 8;
    st.zone_id = 0;
    // Server never replies to open_ui_zone (cmd=29): after 2 unanswered requests, must direct-switch zone!
    fsm.combat.track_exp_progress(&st, 1_000);
    let (p1, _) = fsm.tick(&mut st, &graph, &world, 40_000);
    assert!(p1.iter().any(|p| p.cmd == 29));
    let (p2, _) = fsm.tick(&mut st, &graph, &world, 43_000);
    assert!(p2.iter().any(|p| p.cmd == 29));
    let (p3, _) = fsm.tick(&mut st, &graph, &world, 46_000);
    assert!(p3.iter().any(|p| p.cmd == 21 && p.data == vec![1]), "must direct-switch to K1 when cmd=29 is unanswered");

    // On reconnect after StuckRestart, no_exp timer must reset cleanly so it never loops every 6s
    fsm.combat.last_exp_ms = 1_000;
    fsm.on_reconnect();
    assert_eq!(fsm.combat.last_exp_sec(200_000), 0);
}

#[test]
fn rx_neg101_emits_guest_login_type1_and_records_registered_user() {
    let world = mk_world_with_meta();
    let mut st = SessionState::default();
    let mut w = Writer::with_capacity(32);
    w.write_utf("User1632599999");
    let replies = rx::handle_packet(&Packet { cmd: -101, data: w.into_bytes() }, &mut st, &world, 1000);
    assert_eq!(st.registered_user.as_deref(), Some("User1632599999"));
    assert_eq!(st.phase, ScreenPhase::LoggingIn);
    assert_eq!(replies.len(), 2);
    assert_eq!(replies[0].cmd, -29); // setClientType
    assert_eq!(replies[1].cmd, -29); // login(User1632599999, "", 2.5.0, type=1)
    assert_eq!(*replies[1].data.last().unwrap(), 1u8);
}

#[test]
fn rx_neg53_parses_members_trailing_join_requests_and_leader_stays_isolated() {
    let world = mk_world_with_meta();
    let graph = MapGraph::nro_default();
    let mut st = base_in_world(0, 1);
    st.potential = 50_000;
    st.mobs.push(MobState {
        mob_id: 1, template_id: 1, hp: 100, max_hp: 100, x: 20, y: 20,
        x_first: 20, y_first: 20, status: 5, level_boss: 0, is_boss: false, is_die: false,
    });

    // Build exact TeaMobi v2.5.0 cmd=-53 packet with 1 member + 2 trailing clan messages (type=0 chat + type=2 join req)
    let mut w = Writer::with_capacity(256);
    w.write_i32(555); // clanId
    w.write_utf("BangChuan"); // name
    w.write_utf("Slogan"); // slogan
    w.write_i16(12); // imgID
    w.write_utf("100k"); // powerPoint
    w.write_utf("dstbot"); // leaderName
    w.write_u8(1); // currMember
    w.write_u8(10); // maxMember
    w.write_i8(0); // myRole = Leader
    w.write_i32(0); // clanPoint
    w.write_i8(1); // level
    // 1 member record
    w.write_i32(1001);
    w.write_i16(0);
    w.write_i16(-1);
    w.write_i16(1);
    w.write_i16(2);
    w.write_utf("dstbot");
    w.write_i8(0);
    w.write_utf("50k");
    w.write_i32(0);
    w.write_i32(0);
    w.write_i32(0);
    w.write_i32(0);
    w.write_i32(12345);
    // 2 trailing clan messages
    w.write_u8(2);
    // msg 0: chat (type=0)
    w.write_i8(0);
    w.write_i32(101);
    w.write_i32(1001);
    w.write_utf("dstbot");
    w.write_i8(0);
    w.write_i32(10);
    w.write_utf("hello");
    w.write_i8(0);
    // msg 1: join request (type=2)
    w.write_i8(2);
    w.write_i32(202);
    w.write_i32(2002);
    w.write_utf("CloneZin01");
    w.write_i8(2);
    w.write_i32(20);

    let _ = rx::handle_packet(&Packet { cmd: -53, data: w.into_bytes() }, &mut st, &world, 1000);
    assert!(st.clan_info_received);
    assert_eq!(st.clan_id, 555);
    assert_eq!(st.clan_name, "BangChuan");
    assert_eq!(st.clan_curr_member, 1);
    assert_eq!(st.clan_max_member, 10);
    assert_eq!(st.clan_role, 0);
    assert_eq!(st.clan_join_requests.len(), 1);
    assert_eq!(st.clan_join_requests[0].id, 202);
    assert_eq!(st.clan_join_requests[0].player_name, "CloneZin01");

    // Leader FSM tick must ONLY accept join request (-49, action=0), NEVER attack/move/up-potential
    let mut fsm = BotFsm::new(FarmProfile::default());
    fsm.clan.configure("clan_leader", 0, "", "");
    fsm.clan.apply_leader_config(false, vec!["CloneZin01".into()]);
    let (pkts, evs) = fsm.tick(&mut st, &graph, &world, 2000);
    assert_eq!(fsm.fsm_state, "CLAN_LEADER");
    assert_eq!(pkts.len(), 1);
    assert_eq!(pkts[0].cmd, -49);
    assert_eq!(*pkts[0].data.last().unwrap(), 0u8); // ACCEPT
    assert!(evs.iter().any(|e| matches!(e, BotEvent::Custom(k, _) if k == "clan_leader_info")));
    assert!(evs.iter().any(|e| matches!(e, BotEvent::Custom(k, _) if k == "clan_leader_accepted")));
}

#[test]
fn target_task_override_zero_preserves_profile_and_override12_works() {
    let mut prof = FarmProfile::default();
    prof.milestone_mode = "moc_2_clan".into();
    prof.target_task_id = 12;
    prof.target_power = 0;

    // Override = 0 follows moc_2_clan exactly
    assert!(!crate::bot::profile::evaluate_milestone_with_overrides(&prof, 0, 0, 100_000, 10, false, "", ""));
    assert!(crate::bot::profile::evaluate_milestone_with_overrides(&prof, 0, 0, 100_000, 12, false, "", ""));

    // Override = 10 on moc_3_1m5 stops at Karin task without forcing 1.5M power
    prof.milestone_mode = "moc_3_1m5".into();
    prof.target_power = 1_500_000;
    assert!(crate::bot::profile::evaluate_milestone_with_overrides(&prof, 10, 0, 200_000, 10, false, "", ""));
    assert!(!crate::bot::profile::evaluate_milestone_with_overrides(&prof, 10, 340_000, 200_000, 10, false, "", ""));
}
