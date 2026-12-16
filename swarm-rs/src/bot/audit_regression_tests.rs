use std::path::Path;
use std::sync::Arc;

use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::net::TcpListener;

use crate::bot::fsm::{BotEvent, BotFsm};
use crate::bot::profile::FarmProfile;
use crate::ipc::HubBridge;
use crate::proxy::ProxyConfig;
use crate::state::*;
use crate::world::graph::MapGraph;
use crate::world::shared::{ItemTemplateMeta, SharedWorld};

fn mk_test_world() -> Arc<SharedWorld> {
    let world = SharedWorld::load(Path::new("nonexistent"));
    {
        let mut m = world.meta.write().unwrap();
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
        m.items.insert(
            2,
            ItemTemplateMeta {
                id: 2,
                item_type: 0,
                gender: 0,
                name: "Áo sợi gai".into(),
                str_require: 0,
            },
        );
    }
    world
}

fn base_state(gender: i8, map_id: u16) -> SessionState {
    let mut st = SessionState::default();
    st.phase = ScreenPhase::InWorld;
    st.char_id = 3001;
    st.char_name = "audittest".into();
    st.gender = gender;
    st.map_id = map_id;
    st.zone_id = 0;
    st.cx = 300;
    st.cy = 336;
    st.hp = 500;
    st.hp_max = 500;
    st.mp = 200;
    st.mp_max = 200;
    st.power = 500_000;
    st.task.task_id = 10;
    st.bag = vec![None; 20];
    st
}

#[test]
fn stand_home_milestone_actually_navigates_and_emits_packets() {
    let world = mk_test_world();
    let graph = MapGraph::nro_default();
    let mut prof = FarmProfile::default();
    prof.milestone_mode = "moc_1_karin".into();
    prof.target_task_id = 10;
    prof.target_power = 0;
    prof.on_milestone_done = "stand_home".into();
    let mut fsm = BotFsm::new(prof);

    // Away from home (Trái Đất home = 21; currently on map 0 Làng Aru with portal to 21)
    let mut st = base_state(0, 0);
    st.waypoints.push(Waypoint {
        min_x: 10,
        min_y: 280,
        max_x: 60,
        max_y: 360,
        is_enter: false,
        is_offline: false,
        name: "Nhà Gôhan".into(),
    });
    let (pkts1, evs1) = fsm.tick(&mut st, &graph, &world, 5_000);
    assert!(evs1.iter().any(|e| matches!(e, BotEvent::MilestoneDone(_))));
    assert_eq!(fsm.fsm_state, "STORE");
    assert_eq!(fsm.nav.target_map, Some(21));
    assert!(!pkts1.is_empty(), "stand_home must run nav.tick and emit movement packets");

    // Second tick still away from home must continue stepping nav (no freeze!)
    let (pkts2, _) = fsm.tick(&mut st, &graph, &world, 5_500);
    assert_eq!(fsm.nav.target_map, Some(21));
    assert!(!pkts2.is_empty(), "stand_home must keep ticking nav on subsequent ticks");

    // Once arrived at home map 21 -> DONE and nav cancelled
    st.map_id = 21;
    let (_pkts3, _) = fsm.tick(&mut st, &graph, &world, 6_000);
    assert_eq!(fsm.fsm_state, "DONE");
    assert!(!fsm.nav.is_busy());
}

#[test]
fn sell_timeout_blacklists_slot_sets_backoff_and_unlocks_on_new_item() {
    let world = mk_test_world();
    let graph = MapGraph::nro_default();
    let mut prof = FarmProfile::default();
    prof.milestone_mode = "none".into();
    prof.target_power = 0;
    prof.target_task_id = 0;
    prof.do_main_quest = false;
    prof.auto_equip_gear = false;
    prof.dynamic_power_map = false;
    prof.default_map_td = 0;
    prof.auto_sell_trash = true;
    prof.auto_store_house = false;
    prof.keep_all_skh = false;
    prof.min_keep_stars = 99;
    let mut fsm = BotFsm::new(prof);
    fsm.quest.giftcode_done = true;

    let mut st = base_state(0, 0); // Làng Aru shop map
    st.hp_potion = 5;
    st.task.task_id = 9;
    st.npcs.push(NpcState { template_id: 7, status: 1, x: 310, y: 336 });
    st.body = vec![Some(ItemSlot {
        template_id: 1,
        quantity: 1,
        index_ui: 0,
        options: vec![ItemOption { id: 47, param: 100 }],
    })];
    // Full bag of trash items (tpl=1)
    st.bag = (0..20)
        .map(|i| Some(ItemSlot { template_id: 1, quantity: 1, index_ui: i as i8, options: vec![] }))
        .collect();

    let _ = fsm.tick(&mut st, &graph, &world, 2_000);
    assert_eq!(fsm.fsm_state, "SELL");

    // Advance >= 25s without server completing sale -> must blacklist slot 0 (tpl=1) and set 30s backoff
    let _ = fsm.tick(&mut st, &graph, &world, 28_000);
    assert!(fsm.combat.ss_guards.is_unsellable(0, 1, 29_000));
    assert_eq!(fsm.combat.sell_backoff_until_ms, 58_000);
    // Different template at slot 0 must NOT be blocked
    assert!(!fsm.combat.ss_guards.is_unsellable(0, 2, 29_000));

    // Immediately next tick during 30s backoff must NOT re-enter SELL
    let _ = fsm.tick(&mut st, &graph, &world, 30_000);
    assert_ne!(fsm.fsm_state, "SELL", "must respect 30s sell backoff after 25s timeout");

    // After 30s backoff expires, SELL skips blacklisted slot 0 and targets slot 1!
    st.shop_open = true;
    st.shop_type = 0;
    let (pkts_after, _) = fsm.tick(&mut st, &graph, &world, 59_000);
    assert_eq!(fsm.fsm_state, "SELL");
    let quote = pkts_after.iter().find(|p| p.cmd == 7).expect("must quote next non-blacklisted slot");
    assert_eq!(quote.data, vec![0, 1, 0, 1], "must skip blacklisted slot 0 and quote slot 1");
}

#[test]
fn store_box_full_keep_farming_backs_off_stop_at_home_holds_and_unstorable_blacklists() {
    let world = mk_test_world();
    let graph = MapGraph::nro_default();
    let mut prof = FarmProfile::default();
    prof.milestone_mode = "none".into();
    prof.target_power = 0;
    prof.target_task_id = 0;
    prof.do_main_quest = false;
    prof.auto_equip_gear = false;
    prof.dynamic_power_map = false;
    prof.default_map_td = 21;
    prof.auto_store_house = true;
    prof.auto_sell_trash = false;
    prof.keep_all_skh = true;
    prof.min_keep_stars = 3;
    prof.on_box_full = "keep_farming".into();
    let mut fsm = BotFsm::new(prof);
    fsm.quest.giftcode_done = true;

    let mut st = base_state(0, 21); // Home map
    st.hp_potion = 5;
    st.magic_tree.present = true;
    st.magic_tree.level = 1;
    st.bag = (0..19)
        .map(|i| Some(ItemSlot { template_id: 1, quantity: 1, index_ui: i as i8, options: vec![] }))
        .collect();
    st.bag.push(Some(ItemSlot {
        template_id: 1,
        quantity: 1,
        index_ui: 19,
        options: vec![ItemOption { id: 107, param: 4 }], // 4-star storable item
    }));
    // Full home box
    st.box_items = (0..20)
        .map(|i| Some(ItemSlot { template_id: 1, quantity: 1, index_ui: i as i8, options: vec![] }))
        .collect();

    let (_p1, evs1) = fsm.tick(&mut st, &graph, &world, 10_000);
    assert!(
        evs1.iter().any(|e| matches!(e, BotEvent::Custom(k, _) if k == "box_full")),
        "must emit box_full event when home box is full"
    );
    assert_eq!(fsm.combat.ss_guards.box_full_backoff_until_ms, 190_000);
    assert_ne!(fsm.fsm_state, "STORE", "keep_farming must exit STORE after box_full");

    // In stop_at_home mode: stays DONE at home
    fsm.profile.on_box_full = "stop_at_home".into();
    fsm.combat.ss_guards.box_full_backoff_until_ms = 0;
    let (_p2, _evs2) = fsm.tick(&mut st, &graph, &world, 11_000);
    assert_eq!(fsm.fsm_state, "DONE", "stop_at_home must hold DONE when box is full");

    // Unstorable slot retries: box has free slot, but server ignores get_item(1, 19) 5 times -> blacklists slot 19!
    st.box_items[0] = None;
    let mut get_item_sent = 0;
    for i in 0..7 {
        let t = 50_000 + i * 1_000;
        let (pkts, _) = fsm.tick(&mut st, &graph, &world, t);
        if pkts.iter().any(|p| p.cmd == -40) {
            get_item_sent += 1;
        }
    }
    assert_eq!(get_item_sent, 5, "must stop retrying unstorable slot after 5 attempts");
    assert!(fsm.combat.ss_guards.is_unstorable(19, 1, 60_000));
}

#[test]
fn guest_protect_wall_emits_fatal_exit_not_request_exit() {
    let world = mk_test_world();
    let graph = MapGraph::nro_default();
    let mut prof = FarmProfile::default();
    prof.milestone_mode = "moc_3_map12k".into();
    let mut fsm = BotFsm::new(prof);

    let mut st = base_state(0, 1);
    st.power = 1_500_000;
    st.pending_dialog_queue.push("Bạn cần đăng ký bảo vệ tài khoản để sang map mới".into());

    let (_pkts, evs) = fsm.tick(&mut st, &graph, &world, 10_000);
    assert!(
        evs.iter().any(|e| matches!(e, BotEvent::FatalExit(_))),
        "guest 1.5M wall must emit BotEvent::FatalExit"
    );
    assert!(
        !evs.iter().any(|e| matches!(e, BotEvent::RequestExit)),
        "guest 1.5M wall must NOT emit MilestoneReached RequestExit"
    );
}

#[test]
fn custom_profile_do_main_quest_parity_with_csharp() {
    let mut p = FarmProfile::default();
    p.milestone_mode = "custom".into();
    p.target_task_id = 15;
    p.do_main_quest = false;
    assert_eq!(p.effective_target_task_id(), 0);
    p.do_main_quest = true;
    assert_eq!(p.effective_target_task_id(), 15);
}

#[test]
fn proxy_parse_fail_closed_rejects_malformed_proxy() {
    assert!(ProxyConfig::parse("not-a-valid-proxy").is_err());
    assert!(ProxyConfig::parse("socks5://missing-port").is_err());
    assert!(ProxyConfig::parse("http://127.0.0.1:8080").is_ok());
}

#[tokio::test]
async fn hub_bridge_flush_and_close_delivers_queued_events() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();

    let server = tokio::spawn(async move {
        let (sock, _) = listener.accept().await.unwrap();
        let mut lines = BufReader::new(sock).lines();
        let mut received = Vec::new();
        while let Ok(Some(line)) = lines.next_line().await {
            received.push(line);
        }
        received
    });

    let bridge = HubBridge::connect(port, "acc_flush".into(), "u_flush".into());
    bridge.send_event("milestone_done", "Mốc 1 done");
    bridge.send_event("fatal_error", "Sai mật khẩu");
    bridge.flush_and_close().await;

    let received = tokio::time::timeout(std::time::Duration::from_secs(2), server)
        .await
        .expect("server must observe EOF promptly")
        .unwrap();
    let joined = received.join("\n");
    assert!(joined.contains("\"kind\":\"milestone_done\""), "missing milestone_done in: {}", joined);
    assert!(joined.contains("\"kind\":\"fatal_error\""), "missing fatal_error in: {}", joined);
}

#[test]
fn on_reconnect_clears_was_fighting_quest_boss_and_transient_states() {
    let mut fsm = BotFsm::new(FarmProfile::default());
    fsm.quest.was_fighting_quest_boss = true;
    fsm.on_reconnect();
    assert!(
        !fsm.quest.was_fighting_quest_boss,
        "on_reconnect must clear was_fighting_quest_boss so side features & no_exp watchdog never lock"
    );
}

#[test]
fn cmd56_clears_other_char_is_die_on_revive_hp_positive() {
    let world = mk_test_world();
    let mut st = SessionState::default();
    st.char_id = 10;
    st.others.push(crate::state::OtherCharState {
        char_id: 20,
        clan_id: 0,
        name: "dongdoi".into(),
        gender: 0,
        type_pk: 0,
        c_flag: 0,
        hp: 0,
        max_hp: 1000,
        x: 100,
        y: 200,
        is_die: true,
    });
    let mut data_revive = Vec::new();
    data_revive.extend_from_slice(&20i32.to_be_bytes());
    data_revive.extend_from_slice(&500i64.to_be_bytes());
    let _ = crate::proto::rx::handle_packet(
        &crate::proto::codec::Packet { cmd: 56, data: data_revive },
        &mut st,
        &world,
        1000,
    );
    assert_eq!(st.others[0].hp, 500);
    assert!(!st.others[0].is_die, "cmd=56 with hp>0 must clear is_die for revived teammate");

    let mut data_die = Vec::new();
    data_die.extend_from_slice(&20i32.to_be_bytes());
    data_die.extend_from_slice(&0i64.to_be_bytes());
    let _ = crate::proto::rx::handle_packet(
        &crate::proto::codec::Packet { cmd: 56, data: data_die },
        &mut st,
        &world,
        2000,
    );
    assert!(st.others[0].is_die);
}

#[test]
fn store_sell_session_latches_until_all_trash_and_loot_drained() {
    let world = mk_test_world();
    {
        let mut m = world.meta.write().unwrap();
        // Item 9001: Rác Áo vải Xayda không hợp hệ (gender=2) -> trash
        m.items.insert(
            9001,
            ItemTemplateMeta {
                id: 9001,
                item_type: 0,
                gender: 2,
                name: "Áo vải Xayda rác".into(),
                str_require: 0,
            },
        );
    }
    let mut prof = FarmProfile::default();
    prof.auto_sell_trash = true;
    prof.auto_store_house = true;
    prof.keep_all_skh = true;
    prof.min_keep_stars = 3;

    let mut combat = crate::bot::combat::CombatEngine::default();
    let mut nav = crate::world::xmap::Navigator::default();
    let mut out = Vec::new();
    let mut evs = Vec::new();

    // 1. Sell latch: 20/20 slots đầy với 3 món rác ở Làng Aru (map 0) -> bán món #1 còn 1 free slot, vẫn phải bán tiếp món #2!
    let mut st = base_state(0, 0);
    st.task.task_id = 12;
    st.shop_open = true;
    st.shop_type = 0;
    st.bag = (0..20)
        .map(|i| {
            if i < 3 {
                Some(ItemSlot { template_id: 9001, quantity: 1, index_ui: i as i8, options: vec![] })
            } else {
                Some(ItemSlot { template_id: 74, quantity: 1, index_ui: i as i8, options: vec![] })
            }
        })
        .collect();
    let r1 = combat.handle_store_and_sell(&mut st, &prof, &world, &mut nav, 10_000, &mut out, &mut evs);
    assert_eq!(r1.map(|x| x.0), Some("SELL"));
    assert!(combat.ss_guards.sell_session_active);

    // Sau khi bán slot 0 -> túi còn 1 ô trống (free_bag_slots() == 1 > 0), sell_session_active vẫn phải giữ SELL tiếp cho slot 1!
    st.bag[0] = None;
    out.clear();
    let r2 = combat.handle_store_and_sell(&mut st, &prof, &world, &mut nav, 11_000, &mut out, &mut evs);
    assert_eq!(r2.map(|x| x.0), Some("SELL"), "sell session must NOT exit after freeing 1st slot while trash remains");

    // Khi bán hết cả món rác cuối -> tắt sell_session_active sạch sẽ
    st.bag[1] = None;
    st.bag[2] = None;
    let r3 = combat.handle_store_and_sell(&mut st, &prof, &world, &mut nav, 12_000, &mut out, &mut evs);
    assert!(r3.is_none());
    assert!(!combat.ss_guards.sell_session_active);

    // 2. Store latch: bắt đầu khi <= 2 slot trống và có 4 món 3 sao ở Nhà (map 21) -> cất món 1..3 còn 5 slot trống vẫn cất nốt món 4!
    let mut st_home = base_state(0, 21);
    st_home.bag = (0..20)
        .map(|i| {
            if i < 4 {
                Some(ItemSlot {
                    template_id: 1,
                    quantity: 1,
                    index_ui: i as i8,
                    options: vec![crate::state::ItemOption { id: 107, param: 3 }],
                })
            } else if i < 19 {
                Some(ItemSlot { template_id: 74, quantity: 1, index_ui: i as i8, options: vec![] })
            } else {
                None
            }
        })
        .collect();
    let s1 = combat.handle_store_and_sell(&mut st_home, &prof, &world, &mut nav, 20_000, &mut out, &mut evs);
    assert_eq!(s1.map(|x| x.0), Some("STORE"));
    assert!(combat.ss_guards.store_session_active);

    st_home.bag[0] = None;
    st_home.bag[1] = None;
    st_home.bag[2] = None; // free_bag_slots() == 4 (> 2), nhưng món #3 vẫn còn
    let s2 = combat.handle_store_and_sell(&mut st_home, &prof, &world, &mut nav, 21_000, &mut out, &mut evs);
    assert_eq!(s2.map(|x| x.0), Some("STORE"), "store session must continue until all kept SKH/star items are stored");
}

#[test]
fn combat_bounce_z_respects_group_pinned_fixed_and_boss_blacklist() {
    let world = mk_test_world();
    let quest = crate::bot::quest::QuestEngine::default();
    let mut surv = crate::bot::survival::SurvivalEngine::default();
    let mut combat = crate::bot::combat::CombatEngine::default();
    let mut prof = FarmProfile::default();
    prof.group_farm_enabled = true;
    prof.zone_strategy = "fixed".into();

    let mut st = base_state(0, 38);
    st.zone_id = 5;
    st.zones = (0..10)
        .map(|z| crate::state::ZoneEntry { zone_id: z, num_players: 0, max_players: 15 })
        .collect();
    st.mobs.push(MobState {
        mob_id: 1,
        template_id: 10,
        hp: 0,
        max_hp: 1000,
        x: 200,
        y: 336,
        x_first: 200,
        y_first: 336,
        status: 0,
        level_boss: 0,
        is_boss: false,
        is_die: true,
    });

    let mut out = Vec::new();
    combat.tick_combat(&mut st, &prof, &quest, &world, 10_000, None, &mut out);
    combat.tick_combat(&mut st, &prof, &quest, &world, 50_000, None, &mut out);
    assert!(
        !out.iter().any(|p| p.cmd == 21),
        "pinned/group_farm must NEVER emit bounce request_change_zone(21) on empty mobs!"
    );

    // Chế độ "empty" được phép nhảy khu, nhưng PHẢI né khu K6 đang bị boss-blacklist!
    prof.group_farm_enabled = false;
    prof.zone_strategy = "empty".into();
    surv.mark_boss_zone(38, 6, 300_000);
    let _ = combat.process_zone_switch(&st, &prof, &mut surv, "empty", -1, false, false, 10_000, &mut out);
    out.clear();
    combat.last_combat_map_id = 38;
    combat.last_combat_zone_id = 5;
    combat.empty_mob_since_ms = 0;
    combat.tick_combat(&mut st, &prof, &quest, &world, 10_000, None, &mut out);
    let lbl = combat.tick_combat(&mut st, &prof, &quest, &world, 50_000, None, &mut out);
    assert!(
        lbl.contains("K7") && out.iter().any(|p| p.cmd == 21 && p.data == vec![7]),
        "empty mode bounce_z must skip blacklisted K6 and pick K7, got lbl={lbl}"
    );
}

#[test]
fn skill_learn_non_learning_gem_menu_never_triggers_false_120s_lock() {
    let world = mk_test_world();
    {
        let mut m = world.meta.write().unwrap();
        m.skills.insert(
            35,
            crate::world::shared::SkillMeta {
                skill_id: 35,
                template_id: 8,
                point: 1,
                name: "TTNL".into(),
                skill_type: 2,
                mana_use_type: 0,
                mana_use: 15,
                cooldown_ms: 1000,
                dx: 200,
                dy: 100,
                max_fight: 1,
                damage: 120,
            },
        );
    }
    let graph = MapGraph::nro_default();
    let mut prof = FarmProfile::default();
    prof.auto_learn_skills = true;
    prof.learn_skill_plan = vec![crate::bot::profile::SkillLearnRule { skill_id: 8, target_level: 3 }];

    let mut st = base_state(2, 20);
    st.task.task_id = 12;
    st.power = 500_000;
    st.potential = 200_000;
    st.skill_ids.push(35);
    st.npcs.push(NpcState { template_id: 15, status: 0, x: 310, y: 336 });
    st.menu = Some(MenuState {
        npc_id: 15,
        chat: "Ta là Vua Vegeta, con cần gì?".into(),
        options: vec!["Mua bùa ngọc".into(), "Học Kỹ năng".into()],
        sub_options: vec![],
        is_magic_tree: false,
        use_cmd22: false,
    });

    let mut eng = crate::bot::skill_learn::SkillLearnEngine::default();
    let mut surv = crate::bot::survival::SurvivalEngine::default();
    let mut nav = crate::world::xmap::Navigator::default();
    let mut out = Vec::new();
    let mut evs = Vec::new();
    let res = eng.tick_learn_skills_at(&mut st, &prof, &mut surv, &graph, &world, &mut nav, 10_000, 10_000, &mut out, &mut evs);
    assert!(res.is_some(), "menu with 'ngoc' option must NOT trigger false 120s learning lock");
    assert_eq!(eng.learn_ready_unix_ms, 0);
    assert!(out.iter().any(|p| p.cmd == 32 && p.data == vec![0, 15, 1]));
}

#[test]
fn farm_profile_defaults_and_go_json_contract_parity() {
    let def = FarmProfile::default();
    assert_eq!(def.max_players_in_zone, 3);
    assert_eq!(def.no_exp_restart_sec, 95);
    assert!(def.auto_buy_tdlt);
    assert_eq!(def.auto_bean_hp, 30);
    assert_eq!(def.target_hp, 0);
    assert_eq!(def.target_ki, 0);
    assert_eq!(def.target_sd, 0);
    assert_eq!(def.pick_item_ids, vec![73, 74, 77, 78, 85, 190, 861]);

    // Contract JSON y hệt Go Profile UI sinh ra
    let go_json = r#"{
        "id":"p_contract","name":"Contract","on_box_full":"mark_done_rotate",
        "keep_all_skh":false,"keep_skh_sets":["Songoku"],"min_keep_stars":4,
        "pick_all":true,"pick_item_ids":[73,190],"sell_item_ids":[12,13],
        "max_players_zone":1,"target_hp":10000,"target_ki":1000,"target_sd":300
    }"#;
    let parsed: FarmProfile = serde_json::from_str(go_json).expect("Rust must parse Go FarmProfile JSON cleanly");
    assert_eq!(parsed.on_box_full, "mark_done_rotate");
    assert!(!parsed.keep_all_skh);
    assert_eq!(parsed.keep_skh_sets, vec!["Songoku".to_string()]);
    assert_eq!(parsed.min_keep_stars, 4);
    assert!(parsed.pick_all);
    assert_eq!(parsed.pick_item_ids, vec![73, 190]);
    assert_eq!(parsed.sell_item_ids, vec![12, 13]);
    assert_eq!(parsed.max_players_in_zone, 1);
}
