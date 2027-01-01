//! Comprehensive Tier-1 unit & DST tests locking every v3.2.0-beta invariant.

use std::path::Path;

use crate::bot::clan_join::{check_windt_prereq_violation, ClanJoinMemberEngine};
use crate::bot::fsm::{BotEvent, BotFsm};
use crate::bot::group_drop::{is_protected_from_drop, GroupDropEngine};
use crate::bot::potential::{
    choose_next_stat, compute_potential_batch, resolve_effective_potential_config_for_task, tick_auto_equip,
};
use crate::bot::profile::{evaluate_milestone_reached, FarmProfile};
use crate::bot::shop_gear::ShopGearCandidate;
use crate::bot::shop_gear_cache::{advise_shop_trip, clear_cache_for_test, record_shop_candidates, ShopTripAdvice};
use crate::proto::codec::Packet;
use crate::proto::rx;
use crate::state::{ItemOption, ItemSlot, ScreenPhase, SessionState};
use crate::world::graph::MapGraph;
use crate::world::shared::{ItemTemplateMeta, SharedWorld};

fn make_world_with_items(items: Vec<(i16, i8, i8, i32, &str)>) -> std::sync::Arc<SharedWorld> {
    let w = SharedWorld::load(Path::new("nonexistent"));
    if let Ok(mut m) = w.meta.write() {
        for (id, item_type, gender, str_req, name) in items {
            m.items.insert(
                id,
                ItemTemplateMeta {
                    id,
                    item_type,
                    gender,
                    name: name.to_string(),
                    str_require: str_req,
                },
            );
        }
    }
    w
}

#[test]
fn stage3_potential_ramp_matches_three_user_phases() {
    let mut prof = FarmProfile::default();
    prof.potential_mode = "stage3_auto".into();
    prof.target_hp = 0;
    prof.target_ki = 0;
    prof.target_sd = 0;

    // Stage 1 (NV #0..12): HP -> 200, leave KI untouched, dump rest into SĐ
    let (m1, hp1, ki1, sd1) = resolve_effective_potential_config_for_task(&prof, 8);
    assert_eq!(choose_next_stat(100, 100, 15, m1, hp1, ki1, sd1), 0);
    assert_eq!(choose_next_stat(200, 100, 15, m1, hp1, ki1, sd1), 2);
    assert_eq!(choose_next_stat(200, 100, 500, m1, hp1, ki1, sd1), 2);
    assert!(compute_potential_batch(200_000, 200, 100, 20, 100, 2, m1, hp1, ki1, sd1) > 0);

    // Stage 2 (NV #13..14): HP -> 1,000, KI -> 400, SĐ -> 300
    let (m2, hp2, ki2, sd2) = resolve_effective_potential_config_for_task(&prof, 13);
    assert_eq!((hp2, ki2, sd2), (1_000, 400, 300));
    assert_eq!(choose_next_stat(200, 100, 100, m2, hp2, ki2, sd2), 0);
    assert_eq!(choose_next_stat(1_000, 100, 100, m2, hp2, ki2, sd2), 1);
    assert_eq!(choose_next_stat(1_000, 400, 100, m2, hp2, ki2, sd2), 2);
    assert_eq!(choose_next_stat(1_000, 400, 300, m2, hp2, ki2, sd2), -1);

    // Stage 3 (NV #15+): HP -> 10,000, KI -> 1,000, SĐ -> 300
    let (m3, hp3, ki3, sd3) = resolve_effective_potential_config_for_task(&prof, 15);
    assert_eq!((hp3, ki3, sd3), (10_000, 1_000, 300));
    assert_eq!(choose_next_stat(1_000, 400, 300, m3, hp3, ki3, sd3), 0);
    assert_eq!(choose_next_stat(10_000, 400, 300, m3, hp3, ki3, sd3), 1);
    assert_eq!(choose_next_stat(10_000, 1_000, 290, m3, hp3, ki3, sd3), 2);
    assert_eq!(choose_next_stat(10_000, 1_000, 300, m3, hp3, ki3, sd3), -1);
}

#[test]
fn mount_slot10_auto_equips_type23_and_type24_and_is_protected() {
    let w = make_world_with_items(vec![
        (396, 24, 3, 0, "Thú cưỡi cực VIP"),
        (349, 23, 3, 0, "Ván bay"),
    ]);
    assert!(is_protected_from_drop(396, 24, false, -1));
    assert!(is_protected_from_drop(349, 23, false, -1));

    let mut st = SessionState::default();
    st.power = 500_000;
    st.body = vec![None; 10];
    st.bag = vec![Some(ItemSlot { index_ui: 3, template_id: 396, quantity: 1, options: vec![] })];
    let mut last_ms = 0;
    let mut acc_eq = crate::bot::accessory::AccessoryEquipState::default();
    let prof = FarmProfile { auto_equip_gear: true, ..Default::default() };
    let mut out = Vec::new();
    tick_auto_equip(&st, &w, &prof, false, 5_000, &mut last_ms, &mut acc_eq, &mut out);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].cmd, -43); // type 24 -> useItem(0, 1, 3, -1)
    assert_eq!(out[0].data[0], 0);

    // Type 23 -> getItem(4, idx)
    st.bag = vec![Some(ItemSlot { index_ui: 4, template_id: 349, quantity: 1, options: vec![] })];
    out.clear();
    tick_auto_equip(&st, &w, &prof, false, 8_000, &mut last_ms, &mut acc_eq, &mut out);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].cmd, -40); // getItem(BAG_BODY=4, 4)
    assert_eq!(out[0].data, vec![4, 4]);

    // Already equipped in slot 9 -> does nothing
    st.body[9] = Some(ItemSlot { index_ui: 9, template_id: 396, quantity: 1, options: vec![] });
    out.clear();
    tick_auto_equip(&st, &w, &prof, false, 11_000, &mut last_ms, &mut acc_eq, &mut out);
    assert!(out.is_empty());
}

#[test]
fn auto_drop_confirms_both_act_modes_and_blacklists_undroppable_slots() {
    let w = make_world_with_items(vec![(225, 14, 3, 0, "Mảnh đá vụn")]);
    let mut prof = FarmProfile::default();
    prof.auto_drop_items = true;
    prof.drop_item_ids = vec![225];
    prof.drop_speed_ms = 500;

    let mut eng = GroupDropEngine::new();
    let mut st = SessionState::default();
    st.hp = 500;
    st.bag = vec![Some(ItemSlot { index_ui: 1, template_id: 225, quantity: 1, options: vec![] })];

    // Step 1: request drop
    let mut out = Vec::new();
    eng.tick_auto_drop(&mut st, &prof, &w, false, 1_000, &mut out);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].data[0], 1);

    // Step 2: act == 0 must send useItem(3, 1, 1, -1) matching Panel.cs:9418
    st.pending_item_confirm = Some((0, 1, 1, "Xác nhận".into()));
    out.clear();
    assert!(eng.tick_pending_drop_confirm(&mut st, 1_200, &mut out));
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].cmd, -43);
    assert_eq!(out[0].data[0], 3);

    // Server refuses drop -> slot blacklisted so it never loops
    out.clear();
    eng.tick_auto_drop(&mut st, &prof, &w, false, 2_000, &mut out);
    assert_eq!(out.len(), 1);
    eng.on_server_notice("Không thể vứt vật phẩm này", 2_100);
    out.clear();
    eng.tick_auto_drop(&mut st, &prof, &w, false, 4_000, &mut out);
    assert!(out.is_empty());
}

#[test]
fn shop_gear_cache_skips_when_already_equipped_or_gold_short() {
    clear_cache_for_test();
    let w = make_world_with_items(vec![
        (10, 2, 0, 3_200_000, "Găng 3M2"),
        (11, 0, 0, 2_200_000, "Áo 2M2"),
    ]);
    let mut prof = FarmProfile::default();
    prof.auto_shop_gear_enabled = true;
    prof.auto_shop_gear_min_power = 3_200_000;
    prof.auto_shop_gear_max_power = 3_200_000;
    prof.auto_shop_gear_slot_order = vec![2];

    record_shop_candidates(
        0,
        &[ShopGearCandidate {
            template_id: 10,
            name: "Găng 3M2".into(),
            slot_type: 2,
            gender: 0,
            str_require: 3_200_000,
            buy_coin: 120_000,
            buy_gold: 0,
            score: 4_000,
        }],
    );

    let mut st = SessionState::default();
    st.gender = 0;
    st.power = 3_500_000;
    st.body = vec![None; 6];
    // Gold 50k < 120k -> skip without traveling!
    assert_eq!(
        advise_shop_trip(&st, &prof, &w, false, 50_000, false),
        ShopTripAdvice::InsufficientGold(120_000)
    );
    // Gold 150k >= 120k -> visit!
    assert_eq!(
        advise_shop_trip(&st, &prof, &w, false, 150_000, false),
        ShopTripAdvice::Visit
    );
    // Already wearing stronger gear -> skip!
    st.body[2] = Some(ItemSlot {
        index_ui: 2,
        template_id: 10,
        quantity: 1,
        options: vec![ItemOption { id: 0, param: 300 }],
    });
    assert_eq!(
        advise_shop_trip(&st, &prof, &w, false, 500_000, false),
        ShopTripAdvice::AlreadyEquipped
    );
}

#[test]
fn spaceship_minus105_skips_immediately_with_zero_gems() {
    let w = make_world_with_items(vec![]);
    let g = MapGraph::nro_default();
    let mut fsm = BotFsm::new(FarmProfile::default());
    let mut st = SessionState::default();
    st.phase = ScreenPhase::InWorld;
    st.char_id = 123;
    st.hp = 500;
    // Receive server cmd=-105 (maxTime=10, type=1)
    let _ = rx::handle_packet(&Packet { cmd: -105, data: vec![0, 10, 1] }, &mut st, &w, 1_000);
    assert!(st.transport_pending);

    let (pkts, _) = fsm.tick(&mut st, &g, &w, 1_200);
    assert!(pkts.iter().any(|p| p.cmd == -105 && p.data.is_empty()));
}

#[test]
fn clan_join_member_handles_already_skip_solo_leader_and_leave_then_join() {
    // 1. Already in target clan -> joined, 0 packets
    let mut cj = ClanJoinMemberEngine::default();
    cj.configure("clan_join_member", 555, "BangVIP", "leave_and_join");
    let mut st = SessionState::default();
    st.char_name = "Acc1".into();
    st.clan_info_received = true;
    st.clan_id = 555;
    st.clan_name = "BangVIP".into();
    let (mut out, mut evs) = (Vec::new(), Vec::new());
    let _ = cj.tick(&st, 1_000, &mut out, &mut evs);
    assert!(out.is_empty());
    assert!(evs.iter().any(|e| matches!(e, BotEvent::Custom(k, v) if k == "clan_join_result" && v.starts_with("joined|555|"))));

    // 2. Different clan & toggle OFF -> skipped_has_clan
    let mut cj2 = ClanJoinMemberEngine::default();
    cj2.configure("clan_join_member", 555, "BangVIP", "keep_existing");
    st.clan_id = 111;
    st.clan_name = "BangCu".into();
    evs.clear();
    let _ = cj2.tick(&st, 1_000, &mut out, &mut evs);
    assert!(out.is_empty());
    assert!(evs.iter().any(|e| matches!(e, BotEvent::Custom(k, v) if k == "clan_join_result" && v.starts_with("skipped_has_clan|"))));

    // 3. Different clan, toggle ON, solo leader -> fail-fast err_solo_leader (no -55 sent)
    let mut cj3 = ClanJoinMemberEngine::default();
    cj3.configure("clan_join_member", 555, "BangVIP", "leave_and_join");
    st.clan_role = 0;
    st.clan_curr_member = 1;
    evs.clear();
    let _ = cj3.tick(&st, 1_000, &mut out, &mut evs);
    assert!(out.is_empty());
    assert!(evs.iter().any(|e| matches!(e, BotEvent::Custom(k, v) if k == "clan_join_result" && v.starts_with("err_solo_leader|"))));

    // 4. Different clan, toggle ON, normal member -> cmd=-55 leave -> clan_id=-1 -> cmd=-51 join -> joined!
    let mut cj4 = ClanJoinMemberEngine::default();
    cj4.configure("clan_join_member", 555, "BangVIP", "leave_and_join");
    st.clan_role = 2;
    st.clan_curr_member = 4;
    evs.clear();
    let _ = cj4.tick(&st, 1_000, &mut out, &mut evs);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].cmd, -55);
    assert!(out[0].data.is_empty());

    // Server confirms leave via -53 (clan_id = -1)
    st.clan_id = -1;
    st.clan_name.clear();
    out.clear();
    let _ = cj4.tick(&st, 2_000, &mut out, &mut evs);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].cmd, -51); // clanMessage(2, 555)
    assert!(evs.iter().any(|e| matches!(e, BotEvent::Custom(k, _) if k == "clan_request_sent")));

    // Leader accepts -> clan_id = 555
    st.clan_id = 555;
    st.clan_name = "BangVIP".into();
    out.clear();
    evs.clear();
    let _ = cj4.tick(&st, 3_000, &mut out, &mut evs);
    assert!(evs.iter().any(|e| matches!(e, BotEvent::Custom(k, v) if k == "clan_join_result" && v.starts_with("joined|555|"))));
}

#[test]
fn windt_nv19_prereq_guard_stat_hold_and_completion_gate() {
    let mut st = SessionState::default();
    st.task.task_id = 15;
    let mut evs = Vec::new();
    assert!(check_windt_prereq_violation(true, &st, 2_500, &mut evs).is_some());
    assert!(evs.iter().any(|e| matches!(e, BotEvent::Custom(k, _) if k == "windt_prereq_not_met")));

    st.task.task_id = 19;
    evs.clear();
    assert!(check_windt_prereq_violation(true, &st, 2_500, &mut evs).is_none());

    // Even if a stale target_task_id=18 is supplied, Win DT pipeline MUST NOT finish at NV #19 (Akkuman/Tambourine/Drum)!
    let mut prof = FarmProfile::default();
    prof.milestone_mode = "windt_nv17".into();
    prof.target_task_id = 18;
    prof.target_power = 0;
    prof.target_hp = 10_000;
    prof.target_ki = 1_000;
    prof.target_sd = 300;
    assert_eq!(prof.effective_target_task_id(), 20);
    assert!(!evaluate_milestone_reached(&prof, 8_135_400, 17, true, "tiêu diệt tambourine", ""));
    assert!(!evaluate_milestone_reached(&prof, 8_135_400, 18, true, "nhiệm vụ trung gian", ""));
    assert!(!evaluate_milestone_reached(&prof, 8_135_400, 19, true, "tiêu diệt akkuman", ""));
    assert!(evaluate_milestone_reached(&prof, 8_135_400, 20, true, "tới hành tinh nappa", ""));

    // Stat hold on NV #19 until HP 10k / KI 1k / SĐ 300 -> then release to fight Akkuman/Tambourine/Drum
    let gd = GroupDropEngine::new();
    assert!(gd.should_hold_quest_for_group_stats(&prof, 19, 1, 7_500_000, true, 5_000, 1_000, 300));
    assert!(!gd.should_hold_quest_for_group_stats(&prof, 19, 1, 7_500_000, true, 10_000, 1_000, 300));

    // Full BotFsm tick on real Super 3 NV#19.1 Akkuman account: MUST NOT emit MilestoneDone or RequestExit!
    let w = make_world_with_items(vec![]);
    let g = MapGraph::nro_default();
    let mut fsm = BotFsm::new(prof);
    let mut live_st = SessionState::default();
    live_st.phase = ScreenPhase::InWorld;
    live_st.char_id = 999;
    live_st.char_name = "windt19".into();
    live_st.gender = 2;
    live_st.map_id = 37;
    live_st.hp = 12_000;
    live_st.hp_max = 12_000;
    live_st.mp = 1_200;
    live_st.mp_max = 1_200;
    live_st.hp_goc = 10_000;
    live_st.mp_goc = 1_000;
    live_st.dam_goc = 300;
    live_st.power = 8_135_400;
    live_st.task.task_id = 19;
    live_st.task.index = 1;
    live_st.task.sub_names = vec!["Đạt 6.000.000 sức mạnh".into(), "Tiêu diệt Akkuman".into()];
    let (_pkts, tick_evs) = fsm.tick(&mut live_st, &g, &w, 5_000);
    assert!(
        !tick_evs.iter().any(|e| matches!(e, BotEvent::MilestoneDone(_) | BotEvent::RequestExit)),
        "Win DT must NOT exit on NV#19.1 Akkuman, got events: {:?}",
        tick_evs
    );

    // Win DT per-account override_map_id MUST beat stage2_farm_map_id, and NV#20.0 < 15M must NOT finish nv20_15m!
    let mut prof15m = FarmProfile::default();
    prof15m.milestone_mode = "windt_nv17".into();
    prof15m.target_task_id = 20;
    prof15m.target_power = 15_000_000;
    prof15m.stage2_use_stage1 = false;
    prof15m.stage2_farm_map_id = 19;
    let mut fsm15 = BotFsm::new(prof15m);
    fsm15.override_map_id = Some(37);
    let mut st20 = SessionState::default();
    st20.phase = ScreenPhase::InWorld;
    st20.char_id = 999;
    st20.char_name = "windt15m".into();
    st20.gender = 2;
    st20.map_id = 37;
    st20.hp = 12_000;
    st20.hp_max = 12_000;
    st20.mp = 1_200;
    st20.mp_max = 1_200;
    st20.hp_goc = 10_000;
    st20.mp_goc = 1_000;
    st20.dam_goc = 300;
    st20.task.task_id = 20;
    st20.task.index = 0;
    st20.task.sub_names = vec!["Đạt 15.000.000 sức mạnh".into()];
    st20.power = 9_503_175;
    assert_eq!(fsm15.resolve_grind_map(&st20), 37, "per-account WinDT map override must beat stage2_farm_map_id");
    let (_pkts2, evs_low) = fsm15.tick(&mut st20, &g, &w, 6_000);
    assert!(
        !evs_low.iter().any(|e| matches!(e, BotEvent::MilestoneDone(_) | BotEvent::RequestExit)),
        "Win DT 15M stage MUST NOT finish at 9.5M SM"
    );
    st20.is_loading_map = false;
    st20.power = 15_100_000;
    let (_pkts3, evs_done) = fsm15.tick(&mut st20, &g, &w, 7_000);
    assert!(
        evs_done.iter().any(|e| matches!(e, BotEvent::MilestoneDone(msg) if msg.contains("Win DT · NV#20 15M"))),
        "Win DT 15M stage must emit clean stage label upon reaching 15M SM, got: {:?}",
        evs_done
    );
}

#[test]
fn windt_group_auto_zone_escapes_broly_to_clean_high_zone_instead_of_freezing() {
    use crate::state::{OtherCharState, ZoneEntry};

    let mut prof = FarmProfile::default();
    prof.milestone_mode = "windt_nv17".into();
    prof.group_farm_enabled = true;
    prof.group_by_clan = true;
    prof.farm_map_id = 19;
    prof.farm_zone_id = -1;
    prof.zone_strategy = "empty".into();

    let w = make_world_with_items(vec![]);
    let g = MapGraph::nro_default();
    let mut fsm = BotFsm::new(prof);
    // QLTK sends group_farm_sync with zone_id=-1 (auto zone, zone_pinned=false)
    fsm.group_drop.apply_group_farm_sync(true, 19, -1, false, 343, 3, true, false);

    let mut st = SessionState::default();
    st.phase = ScreenPhase::InWorld;
    st.char_id = 777;
    st.char_name = "broly_escape".into();
    st.gender = 2;
    st.clan_id = 42;
    st.map_id = 19;
    st.zone_id = 7;
    st.map_entered_ms = 1_000;
    st.cx = 400;
    st.cy = 360;
    st.hp = 20_000;
    st.hp_max = 20_000;
    st.mp = 10_000;
    st.mp_max = 10_000;
    st.hp_goc = 20_000;
    st.mp_goc = 10_000;
    st.dam_goc = 300;
    st.power = 12_000_000;
    st.task.task_id = 19;
    st.task.index = 2;
    st.others.push(OtherCharState {
        char_id: -501,
        clan_id: -1,
        name: "Broly 2".into(),
        gender: 2,
        type_pk: 5,
        c_flag: 0,
        hp: 500_000,
        max_hp: 500_000,
        x: 420,
        y: 360,
        is_die: false,
    });

    // Tick 1: MUST send open_ui_zone (cmd=29) instead of returning None and freezing at hpm=0!
    let (pkts1, _evs1) = fsm.tick(&mut st, &g, &w, 10_000);
    assert!(
        pkts1.iter().any(|p| p.cmd == 29),
        "group_farm with zone_id=-1 MUST open zone list to escape Broly, got cmds: {:?}",
        pkts1.iter().map(|p| p.cmd).collect::<Vec<_>>()
    );

    // Server returns 30 zones (Super 3 M19 style): escaping from K7 MUST jump directly to clean K15+!
    st.zones = (0..30)
        .map(|z| ZoneEntry { zone_id: z, num_players: 0, max_players: 15 })
        .collect();
    st.zones_updated_ms = 10_200;
    let (pkts2, _evs2) = fsm.tick(&mut st, &g, &w, 10_500);
    let sw = pkts2.iter().find(|p| p.cmd == 21).expect("must send request_change_zone(cmd=21)");
    assert_eq!(sw.data.first().copied(), Some(15), "must jump out of K0..K14 Broly cluster to K15");
}

#[test]
fn home_repeat_visit_elevated_table_chicken_and_no_chicken_ttnl_never_leave_at_hp1() {
    use crate::state::ItemMapState;
    use crate::world::shared::{MapGrid, SkillMeta, T_TOP};

    let w = make_world_with_items(vec![]);
    {
        let mut m = w.meta.write().unwrap();
        m.skills.insert(
            80,
            SkillMeta {
                skill_id: 80,
                template_id: 8,
                point: 1,
                name: "Tái tạo năng lượng".into(),
                skill_type: 2,
                mana_use_type: 0,
                mana_use: 0,
                cooldown_ms: 0,
                dx: 0,
                dy: 0,
                max_fight: 0,
                damage: 0,
            },
        );
    }
    let g = MapGraph::nro_default();
    let mut prof = FarmProfile::default();
    prof.milestone_mode = "windt_nv17".into();
    prof.target_task_id = 20;
    prof.target_power = 15_000_000;
    prof.farm_map_id = 19;
    prof.auto_skill3 = true;
    prof.auto_harvest_pea = false;
    let mut fsm = BotFsm::new(prof);

    // Map 23 grid with floor at y=336 (gy=14 T_TOP)
    let tmw = 32u16;
    let tmh = 20u16;
    let mut types = vec![0i32; (tmw * tmh) as usize];
    for x in 0..tmw as usize {
        types[14 * tmw as usize + x] = T_TOP;
    }
    let grid = std::sync::Arc::new(MapGrid { tmw, tmh, maps: vec![0; (tmw * tmh) as usize] });

    let mut st = SessionState::default();
    st.phase = ScreenPhase::InWorld;
    st.char_id = 888;
    st.char_name = "esmwsv4".into();
    st.gender = 2; // Xayda -> home map 23
    st.map_id = 23;
    st.map_seq = 1;
    st.map_grid = Some(grid.clone());
    st.tile_types = types.clone();
    st.cx = 420;
    st.cy = 336;
    st.hp = 1;
    st.hp_max = 20_020;
    st.mp = 9_996;
    st.mp_max = 10_000;
    st.power = 13_893_195;
    st.task.task_id = 20;
    st.task.index = 0;
    st.skill_ids = vec![80];
    st.magic_tree.present = true;
    st.magic_tree.level = 1;

    // 1. Visit #1 with elevated table chicken (x=520, y=300 vs floor y=336 -> dy=36 <= 38 < 40)
    st.items = vec![ItemMapState { item_map_id: 0, template_id: 74, x: 520, y: 300, player_id: -1 }];
    let (p1, _) = fsm.tick(&mut st, &g, &w, 5_000);
    assert!(p1.iter().any(|p| p.cmd == -7), "Visit #1 must move along floor toward elevated table chicken");
    assert_eq!(st.cy, 336, "Must remain grounded at y=336 (not hover in air) when table dy=36<=38");
    let (p2, _) = fsm.tick(&mut st, &g, &w, 5_150);
    assert!(p2.iter().any(|p| p.cmd == -20), "Visit #1 must pick elevated table chicken from floor y=336");
    st.items.clear();
    st.hp = 20_020;
    st.mp = 10_000;

    // Leave Home -> Map 19: MUST reset home_entered_at_ms & home_chore timers!
    st.map_id = 19;
    st.map_seq = 2;
    let _ = fsm.tick(&mut st, &g, &w, 10_000);
    assert_eq!(fsm.survival.home_entered_at_ms, 0, "Leaving home MUST reset home_entered_at_ms");

    // 2. Visit #2 (10 minutes later after death): respawns at Map 23 with HP=1, chicken arrives 1s later!
    st.map_id = 23;
    st.map_seq = 3;
    st.cx = 420;
    st.cy = 336;
    st.hp = 1;
    st.mp = 9_996;
    st.items.clear();
    let _ = fsm.tick(&mut st, &g, &w, 610_000);
    assert_eq!(fsm.fsm_state, "BUFF", "Visit #2 MUST wait for delayed chicken instead of instant walk-out");
    assert!(!fsm.nav.is_busy(), "Must NOT start nav to Map 19 at HP=1 during 3.5s load wait");
    // Delayed chicken spawns at +1s -> walks & eats it!
    st.items = vec![ItemMapState { item_map_id: 0, template_id: 74, x: 450, y: 336, player_id: -1 }];
    let (p_eat, _) = fsm.tick(&mut st, &g, &w, 611_000);
    assert!(p_eat.iter().any(|p| p.cmd == -20), "Visit #2 must eat newly spawned chicken leg (cmd=-20)");

    // 3. Visit #3: NO chicken on home map at all (already eaten / cooldown) + HP=1/20020 + NO bean:
    //    After 3.5s load wait, Xayda MUST cast Home TTNL instead of walking out to Map 19 at HP=1!
    st.map_id = 19;
    st.map_seq = 4;
    let _ = fsm.tick(&mut st, &g, &w, 620_000);
    st.map_id = 23;
    st.map_seq = 5;
    st.hp = 1;
    st.mp = 9_996;
    st.items.clear();
    let _ = fsm.tick(&mut st, &g, &w, 630_000); // wait starts
    let (p_ttnl, _) = fsm.tick(&mut st, &g, &w, 634_000); // past 3.5s wait -> start Home TTNL!
    assert_eq!(fsm.fsm_state, "BUFF", "Must stay at Home charging TTNL instead of TRAVEL at HP=1");
    assert!(!fsm.nav.is_busy(), "Must NOT leave Home at HP=1 when TTNL is available");
    assert!(
        p_ttnl.iter().any(|p| p.cmd == -45 && p.data.first() == Some(&1)),
        "Must send TTNL start (cmd=-45 sub=1) at Home, got: {:?}",
        p_ttnl.iter().map(|p| p.cmd).collect::<Vec<_>>()
    );
    // Once HP recovers >= 90%, sends TTNL stop (sub=3) cleanly!
    st.hp = 19_000;
    st.mp = 10_000;
    let (p_stop, _) = fsm.tick(&mut st, &g, &w, 636_000);
    assert!(
        p_stop.iter().any(|p| p.cmd == -45 && p.data.first() == Some(&3)),
        "Must send TTNL stop (cmd=-45 sub=3) once Home HP/KI >= 90%"
    );

    // 4. Full HP/KI but low Stamina at Home -> MUST eat free chicken leg!
    st.map_id = 23;
    st.map_seq = 6;
    st.cx = 440;
    st.cy = 336;
    st.hp = 20_020;
    st.mp = 10_000;
    st.stamina = 300;
    st.max_stamina = 1_000;
    st.items = vec![ItemMapState { item_map_id: 1, template_id: 74, x: 450, y: 336, player_id: -1 }];
    let (p_stam, _) = fsm.tick(&mut st, &g, &w, 640_000);
    assert!(p_stam.iter().any(|p| p.cmd == -20), "Must eat free chicken leg when stamina < max_stamina");

    // 5. No chicken + no TTNL + bag bean (tpl=60) at HP=1 -> waits 3.5s then eats real bean tpl=60 (not hardcoded 13)!
    {
        let mut m = w.meta.write().unwrap();
        m.items.insert(60, crate::world::shared::ItemTemplateMeta { id: 60, item_type: 6, gender: 3, name: "Đậu thần cấp 2".into(), str_require: 0 });
    }
    st.skill_ids.clear();
    st.items.clear();
    st.map_seq = 7;
    st.hp = 1;
    st.mp = 1;
    st.hp_potion = 5;
    st.bag = vec![Some(crate::state::ItemSlot { template_id: 60, quantity: 5, index_ui: 0, options: vec![] })];
    let _ = fsm.tick(&mut st, &g, &w, 650_000);
    let (p_bean, _) = fsm.tick(&mut st, &g, &w, 654_000);
    let use_pkt = p_bean.iter().find(|p| p.cmd == -43).expect("must fall back to real bag bean when home has no chicken/TTNL");
    assert_eq!(use_pkt.data, vec![0, 1, 255, 0, 60], "must use real bean template 60");
}
