use std::path::Path;

use crate::bot::clan::ClanCoordinator;
use crate::bot::clan_create::ClanCreateEngine;
use crate::bot::combat_bounce::pick_safe_bounce_zone;
use crate::bot::daily::DailyEngine;
use crate::bot::fsm::BotEvent;
use crate::bot::potential::should_keep_for_box;
use crate::bot::profile::FarmProfile;
use crate::bot::skill_learn::SkillLearnEngine;
use crate::bot::survival::SurvivalEngine;
use crate::state::{ItemMapState, ItemOption, ItemSlot, SessionState};
use crate::world::shared::{ItemTemplateMeta, SharedWorld};
use crate::world::xmap::Navigator;

#[test]
fn daily_tidak_ada_misi_and_bare_tomorrow_do_not_exhaust_day() {
    let mut d = DailyEngine::default();
    let mut evs = Vec::new();

    // Indonesian "Kamu tidak ada misi" means no active quest, NOT daily quota exhausted!
    d.on_server_notice("Kamu tidak ada misi", 47, 10_000, &mut evs);
    assert!(!d.is_done_today(), "tidak ada misi must NOT mark daily done");
    assert!(evs.is_empty());

    // Bare "tomorrow" / "besok" in unrelated server news must NOT mark daily done!
    d.on_server_notice("Server event starts tomorrow!", 47, 11_000, &mut evs);
    assert!(!d.is_done_today(), "bare tomorrow must NOT mark daily done");
    d.on_server_notice("Event mulai besok jam 8!", 47, 12_000, &mut evs);
    assert!(!d.is_done_today(), "bare besok must NOT mark daily done");

    // Genuine exhaustion phrases MUST mark daily done!
    d.on_server_notice("Out of quests, come back tomorrow!", 47, 13_000, &mut evs);
    assert!(d.is_done_today(), "come back tomorrow MUST mark daily done");

    let mut d2 = DailyEngine::default();
    d2.on_server_notice("Misi harian habis, kembali besok!", 47, 14_000, &mut evs);
    assert!(d2.is_done_today(), "kembali besok MUST mark daily done");
}

#[test]
fn skill_learn_rejects_zero_master_pair_and_ignores_bare_learning_en_notice() {
    let mut sl = SkillLearnEngine::default();
    let mut evs = Vec::new();

    // (0, 0) Làng Aru from legacy JSON MUST NOT overwrite master_map/master_npc
    sl.apply_synced_learn_state(9_999_999_999_000, "Kame Lv2", 0, 0);
    assert_eq!(sl.learning_master_map, None);
    assert_eq!(sl.learning_master_npc, None);

    // Valid master pair (5, 13) Quy Lão MUST be accepted
    let mut sl2 = SkillLearnEngine::default();
    sl2.apply_synced_learn_state(9_999_999_999_000, "Kame Lv2", 5, 13);
    assert_eq!(sl2.learning_master_map, Some(5));
    assert_eq!(sl2.learning_master_npc, Some(13));

    // Bare EN word "learning" in unrelated notice must NOT arm a fake 120s cooldown
    let mut sl3 = SkillLearnEngine::default();
    sl3.on_server_notice("You need more potential for learning this skill", 5_000, &mut evs);
    assert_eq!(sl3.learn_ready_unix_ms, 0, "bare 'learning' must NOT fake learn_ready_unix_ms");

    // Actual "already learning" notice MUST set learn_ready_unix_ms
    sl3.on_server_notice("You are already learning another skill (5 minutes)", 6_000, &mut evs);
    assert!(sl3.learn_ready_unix_ms > 0, "already learning MUST set learn_ready_unix_ms");
}

#[test]
fn clan_create_single_pickup_emits_gold_picked_and_keeps_attempt_suffix() {
    // Attempt suffix MUST be preserved even when prefix is longer than 15 chars
    let name = ClanCreateEngine::build_clan_name("VeryLongClanPrefixName", "char", 12);
    assert!(name.len() <= 15, "clan name '{}' exceeds 15 chars", name);
    assert!(name.ends_with("12"), "clan name '{}' lost attempt suffix", name);

    let world = SharedWorld::load(Path::new("nonexistent"));
    let mut cc = ClanCreateEngine::default();
    cc.configure_role("clone");
    cc.apply_create_assign("gold_mule", 10_000, "HT", true, false, 0, true, false, true, false);
    cc.apply_gold_pump_assign_receiver(42, 7, 10_000);
    cc.apply_gold_pump_dropped(42, 7, 300, 336);

    let mut st = SessionState::default();
    st.char_name = "FounderGold".into();
    st.map_id = 42;
    st.zone_id = 7;
    st.cx = 300;
    st.cy = 336;
    st.xu = 500;
    st.items.push(ItemMapState {
        item_map_id: 99,
        template_id: 76,
        x: 300,
        y: 336,
        player_id: -1,
    });

    let prof = FarmProfile::default();
    let mut nav = Navigator::default();
    let mut clan = ClanCoordinator::default();
    let mut out = Vec::new();
    let mut evs = Vec::new();

    // First tick initiates pick and captures rec_gold_before_pick = 500
    let _ = cc.tick_founder(&mut st, &prof, &world, &mut nav, &mut clan, 2_000, &mut out, &mut evs);

    // Single pickup jumps xu straight past create_gold_need (10_000)
    st.xu = 15_000;
    out.clear();
    evs.clear();
    let _ = cc.tick_founder(&mut st, &prof, &world, &mut nav, &mut clan, 2_500, &mut out, &mut evs);
    assert!(
        evs.iter().any(|e| matches!(e, BotEvent::Custom(k, v) if k == "gold_picked" && v == "15000")),
        "tick_founder MUST emit gold_picked BEFORE resetting receiver pump, got {:?}",
        evs
    );
}

#[test]
fn bounce_zone_handles_single_zone_and_large_zone_len_safely() {
    let prof = FarmProfile::default();
    assert_eq!(pick_safe_bounce_zone(&prof, false, 1, &[], 1, 0, 1), None);
    let large = pick_safe_bounce_zone(&prof, false, 1, &[], 1, 2, 200);
    assert_eq!(large, Some(3), "zone_len=200 must clamp cleanly without i8 overflow");
}

#[test]
fn should_keep_for_box_uses_exact_skh_set_match() {
    let world = SharedWorld::load(Path::new("nonexistent"));
    {
        let mut m = world.meta.write().unwrap();
        m.items.insert(
            10,
            ItemTemplateMeta {
                id: 10,
                item_type: 0,
                gender: 2,
                name: "Áo vải thô".into(),
                str_require: 0,
            },
        );
    }
    let slot_cadic_m = ItemSlot {
        template_id: 10,
        quantity: 1,
        index_ui: 0,
        options: vec![ItemOption { id: 247, param: 0 }], // Cadic M
    };
    let slot_cadic = ItemSlot {
        template_id: 10,
        quantity: 1,
        index_ui: 1,
        options: vec![ItemOption { id: 134, param: 0 }], // Cadic
    };
    let sets = vec!["Cadic".to_string()];
    assert!(
        !should_keep_for_box(&slot_cadic_m, &world, false, &sets, 0),
        "Cadic M must NOT match filter ['Cadic']"
    );
    assert!(
        should_keep_for_box(&slot_cadic, &world, false, &sets, 0),
        "Cadic MUST match filter ['Cadic']"
    );
}

#[test]
fn tdlt_extract_minutes_returns_zero_without_opt_1_or_9() {
    let expired = ItemSlot {
        template_id: 521,
        quantity: 1,
        index_ui: 0,
        options: vec![ItemOption { id: 30, param: 1 }],
    };
    assert_eq!(SurvivalEngine::extract_tdlt_item_minutes(&expired), 0);

    let active = ItemSlot {
        template_id: 521,
        quantity: 1,
        index_ui: 0,
        options: vec![ItemOption { id: 9, param: 45 }],
    };
    assert_eq!(SurvivalEngine::extract_tdlt_item_minutes(&active), 45);
}
