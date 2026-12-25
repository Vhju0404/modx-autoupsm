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
    let mut out = Vec::new();
    tick_auto_equip(&st, &w, true, false, false, false, 5_000, &mut last_ms, &mut out);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].cmd, -43); // type 24 -> useItem(0, 1, 3, -1)
    assert_eq!(out[0].data[0], 0);

    // Type 23 -> getItem(4, idx)
    st.bag = vec![Some(ItemSlot { index_ui: 4, template_id: 349, quantity: 1, options: vec![] })];
    out.clear();
    tick_auto_equip(&st, &w, true, false, false, false, 8_000, &mut last_ms, &mut out);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].cmd, -40); // getItem(BAG_BODY=4, 4)
    assert_eq!(out[0].data, vec![4, 4]);

    // Already equipped in slot 9 -> does nothing
    st.body[9] = Some(ItemSlot { index_ui: 9, template_id: 396, quantity: 1, options: vec![] });
    out.clear();
    tick_auto_equip(&st, &w, true, false, false, false, 11_000, &mut last_ms, &mut out);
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
}
