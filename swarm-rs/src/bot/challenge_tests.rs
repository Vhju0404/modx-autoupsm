use super::*;

#[test]
fn detects_nv16_challenge_step_and_excludes_karin() {
    assert!(is_challenge_quest_step(16, 0, "thachdauthang10nguoi"));
    assert!(!is_challenge_quest_step(16, 1, "baocaovoi"));
    assert!(!is_challenge_quest_step(10, 0, "thachdauthanmeokarin"));
    assert!(is_challenge_quest_step(99, 0, "thachdauthang10nguoi"));
}

#[test]
fn strips_clan_brackets_and_dollar_from_char_name() {
    assert_eq!(clean_char_name("[rrk] hero02"), "hero02");
    assert_eq!(clean_char_name("$hero03"), "hero03");
    assert_eq!(clean_char_name(" [abc] $hero01 "), "hero01");
}

#[test]
fn picks_high_empty_village_zone_first() {
    let zones = vec![
        ZoneEntry { zone_id: 0, num_players: 0, max_players: 15 },
        ZoneEntry { zone_id: 1, num_players: 3, max_players: 15 },
        ZoneEntry { zone_id: 5, num_players: 0, max_players: 15 },
        ZoneEntry { zone_id: 12, num_players: 0, max_players: 15 },
    ];
    assert_eq!(pick_empty_village_zone(&zones), Some(12));
}

#[test]
fn pvp_dummy_disables_home_bean_and_revives_fast() {
    let mut eng = ChallengeEngine::default();
    eng.configure_pvp_dummy(true, 2);
    assert!(eng.is_target_role());
    assert!(eng.no_home_bean_active());
    let world = SharedWorld::load(std::path::Path::new("nonexistent"));
    let mut quest = QuestEngine::default();
    let mut nav = Navigator::default();
    let mut st = SessionState::default();
    st.is_die = true;
    st.hp = 0;
    let mut out = Vec::new();
    let mut evs = Vec::new();
    let _ = eng.tick_target(&mut st, &mut quest, &world, &mut nav, 1000, &mut out, &mut evs);
    assert!(out.is_empty()); // waits 650ms before return_town
    let _ = eng.tick_target(&mut st, &mut quest, &world, &mut nav, 1700, &mut out, &mut evs);
    assert!(out.iter().any(|p| p.cmd == -15));
}

#[test]
fn hunter_approaches_within_24px_sends_select_skill_and_resyncs_on_whiff() {
    let mut eng = ChallengeEngine::default();
    let world = SharedWorld::load(std::path::Path::new("nonexistent"));
    let mut nav = Navigator::default();
    eng.apply_assign("hunter", 14, 12, vec!["biasj8".into()], true, &mut nav);

    let mut st = SessionState::default();
    st.map_id = 14;
    st.zone_id = 12;
    st.c_flag = 8;
    st.cx = 468;
    st.cy = 408;
    st.cdir = 1;
    st.task.task_id = 16;
    st.task.index = 0;
    st.others.push(OtherCharState {
        char_id: 777,
        clan_id: 0,
        name: "biasj8".into(),
        gender: 2,
        type_pk: 0,
        x: 420,
        y: 408,
        hp: 100,
        max_hp: 100,
        c_flag: 8,
        is_die: false,
    });
    let prof = FarmProfile::default();
    let mut out = Vec::new();
    let mut evs = Vec::new();

    // At 48px distance (468 vs 420), hunter MUST approach closer instead of whiffing!
    let _ = eng.tick_hunter(&mut st, &prof, &world, &mut nav, 1000, &mut out, &mut evs);
    assert!((st.cx - 420).abs() <= 24, "expected hunter to move within 24px, cx={}", st.cx);
    assert!(!out.iter().any(|p| p.cmd == -60), "must not attack from 48px away before moving closer");
}

#[test]
fn pvp_dummy_waits_zone_settle_and_stand_x_before_ready_and_heartbeats_pos() {
    let mut eng = ChallengeEngine::default();
    eng.configure_pvp_dummy(true, 2);
    let world = SharedWorld::load(std::path::Path::new("nonexistent"));
    let mut quest = QuestEngine::default();
    let mut nav = Navigator::default();
    let mut st = SessionState::default();
    st.task.task_id = 1;
    st.gender = 2;
    st.map_id = 14;
    st.zone_id = 0;
    st.map_entered_ms = 10_000;
    st.zones = vec![ZoneEntry { zone_id: 13, num_players: 0, max_players: 15 }];
    st.zones_updated_ms = 10_500;
    st.char_name = "biatest".into();
    st.cx = 684;
    st.cy = 408;
    st.hp = 100;

    let mut out = Vec::new();
    let mut evs = Vec::new();
    // Before 1800ms settle, MUST NOT request zone switch (prevents ghost zone!)
    let _ = eng.tick_target(&mut st, &mut quest, &world, &mut nav, 10_900, &mut out, &mut evs);
    assert!(!out.iter().any(|p| p.cmd == 21), "must wait 1800ms settle before switching zone");
    // After 1800ms settle, requests zone 13
    let _ = eng.tick_target(&mut st, &mut quest, &world, &mut nav, 12_000, &mut out, &mut evs);
    assert!(out.iter().any(|p| p.cmd == 21));

    // Now in K13 with Black Flag at door x=684: MUST walk to stand_x (420) BEFORE emitting challenge_dummy_ready!
    st.zone_id = 13;
    st.c_flag = 8;
    out.clear();
    evs.clear();
    let _ = eng.tick_target(&mut st, &mut quest, &world, &mut nav, 13_000, &mut out, &mut evs);
    assert!(evs.is_empty(), "must NOT emit challenge_dummy_ready while still walking at cx={}", st.cx);
    let _ = eng.tick_target(&mut st, &mut quest, &world, &mut nav, 13_200, &mut out, &mut evs);
    assert!(evs.is_empty(), "must NOT emit challenge_dummy_ready at mid-hop cx={}", st.cx);
    let _ = eng.tick_target(&mut st, &mut quest, &world, &mut nav, 13_400, &mut out, &mut evs);
    assert!((st.cx - 420).abs() <= 48);
    assert!(evs.is_empty(), "must wait 450ms settle after reaching stand_x");

    // After 450ms settle at 420, emits challenge_dummy_ready!
    let _ = eng.tick_target(&mut st, &mut quest, &world, &mut nav, 14_000, &mut out, &mut evs);
    assert!(evs.iter().any(|e| matches!(e, BotEvent::Custom(k, _) if k == "challenge_dummy_ready")));

    // 4s later, emits a +-4px char_move heartbeat so any hunter with stale position resyncs!
    out.clear();
    let _ = eng.tick_target(&mut st, &mut quest, &world, &mut nav, 18_100, &mut out, &mut evs);
    assert!(out.iter().any(|p| p.cmd == -7), "expected periodic char_move position heartbeat");
}

#[test]
fn hunter_waits_zone_settle_and_recovers_from_ghost_zone() {
    let mut eng = ChallengeEngine::default();
    let world = SharedWorld::load(std::path::Path::new("nonexistent"));
    let mut nav = Navigator::default();
    eng.apply_assign("hunter", 14, 14, vec!["biatest".into()], true, &mut nav);

    let mut st = SessionState::default();
    st.map_id = 14;
    st.zone_id = 0;
    st.map_entered_ms = 20_000;
    st.c_flag = 8;
    st.task.task_id = 16;
    st.task.index = 0;
    let prof = FarmProfile::default();
    let mut out = Vec::new();
    let mut evs = Vec::new();

    // Must wait 1800ms after entering Map 14 before switching to K14
    let _ = eng.tick_hunter(&mut st, &prof, &world, &mut nav, 20_800, &mut out, &mut evs);
    assert!(!out.iter().any(|p| p.cmd == 21));
    let _ = eng.tick_hunter(&mut st, &prof, &world, &mut nav, 22_000, &mut out, &mut evs);
    assert!(out.iter().any(|p| p.cmd == 21));

    // Now in K14 with zp=0 (ghost zone): 18s -> finish_load_map (-39), 28s -> bounce zone (21)
    st.zone_id = 14;
    out.clear();
    let _ = eng.tick_hunter(&mut st, &prof, &world, &mut nav, 25_000, &mut out, &mut evs);
    assert!(!out.iter().any(|p| p.cmd == -39 || p.cmd == 21));
    let _ = eng.tick_hunter(&mut st, &prof, &world, &mut nav, 43_500, &mut out, &mut evs);
    assert!(out.iter().any(|p| p.cmd == -39), "expected finish_load_map resync at 18s empty zone");
    out.clear();
    let _ = eng.tick_hunter(&mut st, &prof, &world, &mut nav, 53_500, &mut out, &mut evs);
    assert!(out.iter().any(|p| p.cmd == 21), "expected ghost-zone bounce at 28s empty zone");
}

#[test]
fn parallel_dummies_avoid_colliding_zones() {
    let zones = vec![
        ZoneEntry { zone_id: 0, num_players: 2, max_players: 15 },
        ZoneEntry { zone_id: 12, num_players: 0, max_players: 15 },
        ZoneEntry { zone_id: 13, num_players: 0, max_players: 15 },
        ZoneEntry { zone_id: 14, num_players: 0, max_players: 15 },
    ];
    let mut avoid = HashSet::new();
    assert_eq!(pick_empty_village_zone_excluding(&zones, &avoid), Some(14));
    avoid.insert(14);
    assert_eq!(pick_empty_village_zone_excluding(&zones, &avoid), Some(13));
    avoid.insert(13);
    assert_eq!(pick_empty_village_zone_excluding(&zones, &avoid), Some(12));

    let mut eng = ChallengeEngine::default();
    eng.configure_pvp_dummy(true, 2);
    let mut nav = Navigator::default();
    eng.picked_target_zone = 14;
    eng.apply_assign_with_avoid("target", 14, -1, vec![], vec![14], true, &mut nav);
    assert_eq!(eng.picked_target_zone, -1, "colliding zone must force re-pick");
}

#[test]
fn pvp_dummy_exits_training_map_to_home_before_tutorial_zero() {
    let mut eng = ChallengeEngine::default();
    eng.configure_pvp_dummy(true, 2);
    let mut quest = QuestEngine::default();
    let mut nav = Navigator::default();
    let world = SharedWorld::load(std::path::Path::new("__nonexistent__"));
    let mut st = SessionState::default();
    st.gender = 2;
    st.hp = 200;
    st.hp_max = 200;
    st.map_id = 41; // Vách núi Kakarot (training map)
    st.task.task_id = 0;
    st.task.index = 0;

    let mut out = Vec::new();
    let mut evs = Vec::new();
    let msg = eng.tick_target(&mut st, &mut quest, &world, &mut nav, 5_000, &mut out, &mut evs);
    assert!(msg.is_some());
    assert_eq!(nav.target_map, Some(23), "fresh -101 Xayda dummy on Map 41 MUST navigate to Home Map 23");
}
