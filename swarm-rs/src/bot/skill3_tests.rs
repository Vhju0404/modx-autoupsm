use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use crate::bot::profile::FarmProfile;
use crate::bot::skill3::*;
use crate::state::{ItemSlot, OtherCharState, SessionState};
use crate::world::shared::{ItemTemplateMeta, SharedWorld, SkillMeta};

fn make_world_with_skill3() -> Arc<SharedWorld> {
    let w = SharedWorld::load(Path::new("nonexistent"));
    {
        let mut m = w.meta.write().unwrap();
        m.skills.insert(70, SkillMeta {
            skill_id: 70, template_id: SKILL_TRI_THUONG, point: 1, name: "Trị thương".into(),
            skill_type: 2, mana_use_type: 1, mana_use: 10, cooldown_ms: 10_000,
            dx: 100, dy: 100, max_fight: 1, damage: 100,
        });
        m.skills.insert(71, SkillMeta {
            skill_id: 71, template_id: SKILL_TRI_THUONG, point: 2, name: "Trị thương".into(),
            skill_type: 2, mana_use_type: 1, mana_use: 35, cooldown_ms: 32_000,
            dx: 105, dy: 105, max_fight: 5, damage: 55,
        });
        m.skills.insert(80, SkillMeta {
            skill_id: 80, template_id: SKILL_TTNL, point: 1, name: "Tái tạo năng lượng".into(),
            skill_type: 3, mana_use_type: 0, mana_use: 0, cooldown_ms: 30_000,
            dx: 0, dy: 0, max_fight: 1, damage: 10,
        });
        m.items.insert(300, ItemTemplateMeta {
            id: 300, item_type: 7, gender: 2, name: "Tái tạo năng lượng lv1".into(), str_require: 100_000,
        });
        m.items.insert(301, ItemTemplateMeta {
            id: 301, item_type: 7, gender: 0, name: "Thái Dương Hạ San lv1".into(), str_require: 100_000,
        });
    }
    w
}

#[test]
fn td_is_skipped_while_xd_and_nm_learn_attach_and_cast() {
    assert_eq!(allowed_skill3_id(0), None);
    assert_eq!(allowed_skill3_id(1), Some(SKILL_TRI_THUONG));
    assert_eq!(allowed_skill3_id(2), Some(SKILL_TTNL));
    assert!(is_skill3_confirm_text("Bạn có chắc muốn dùng Tái tạo năng lượng lv1 ?", true, 2));
    assert!(is_skill3_confirm_text("Bạn có chắc muốn dùng Trị thương lv1 ?", true, 1));
    assert!(!is_skill3_confirm_text("Bạn có chắc muốn dùng Thái Dương Hạ San lv1 ?", true, 0));
    assert!(!is_skill3_confirm_text("Bạn có chắc muốn dùng Tái tạo năng lượng lv1 ?", false, 2));

    let world = make_world_with_skill3();
    let prof = FarmProfile::default();

    let mut td = SessionState::default();
    td.gender = 0;
    td.power = 500_000;
    td.bag.push(Some(ItemSlot { template_id: 301, quantity: 1, index_ui: 0, options: vec![] }));
    let mut eng_td = Skill3Engine::default();
    let mut pkts = Vec::new();
    let mut evs = Vec::new();
    eng_td.tick_learn_and_attach(&mut td, &prof, &world, 5_000, &mut pkts, &mut evs);
    assert!(pkts.is_empty(), "TD must never learn Skill 3");

    let mut xd = SessionState::default();
    xd.gender = 2;
    xd.power = 500_000;
    xd.map_id = 18;
    xd.hp = 250;
    xd.hp_max = 1000;
    xd.mp = 800;
    xd.mp_max = 1000;
    xd.key_skill = [4, -1, -1, -1, -1, -1, -1, -1, -1, -1];
    xd.key_skill_loaded = true;
    xd.bag.push(Some(ItemSlot { template_id: 300, quantity: 1, index_ui: 2, options: vec![] }));
    let mut eng = Skill3Engine::default();
    eng.tick_learn_and_attach(&mut xd, &prof, &world, 5_000, &mut pkts, &mut evs);
    assert!(pkts.iter().any(|p| p.cmd == -43 && p.data == vec![0, 1, 2]));
    pkts.clear();

    xd.pending_item_confirm = Some((0, 1, 2, "Bạn có chắc muốn dùng Tái tạo năng lượng lv1 ?".into()));
    eng.tick_learn_and_attach(&mut xd, &prof, &world, 5_500, &mut pkts, &mut evs);
    assert!(pkts.iter().any(|p| p.cmd == -43 && p.data == vec![3, 1, 2]));
    pkts.clear();

    xd.bag.clear();
    xd.skill_ids.push(80);
    eng.tick_learn_and_attach(&mut xd, &prof, &world, 6_000, &mut pkts, &mut evs);
    assert_eq!(xd.key_skill[2], SKILL_TTNL);
    assert!(pkts.iter().any(|p| p.cmd == -113 && p.data.len() == 10 && p.data[2] == 8));
    pkts.clear();

    assert!(eng.tick_support(&mut xd, &prof, &world, false, false, 7_000, &mut pkts).is_some());
    assert!(pkts.iter().any(|p| p.cmd == 34));
    assert!(pkts.iter().any(|p| p.cmd == -45 && p.data == vec![1]));
    pkts.clear();

    assert!(eng.tick_support(&mut xd, &prof, &world, false, false, 8_100, &mut pkts).is_some());
    assert!(pkts.iter().any(|p| p.cmd == -45 && p.data == vec![2]));
    pkts.clear();

    xd.hp = 960;
    xd.mp = 960;
    assert!(eng.tick_support(&mut xd, &prof, &world, false, false, 9_000, &mut pkts).is_some());
    assert!(pkts.iter().any(|p| p.cmd == -45 && p.data == vec![3]));
    assert!(!eng.charging_ttnl);

    let mut nm = SessionState::default();
    nm.char_id = 12345;
    nm.gender = 1;
    nm.map_id = 12;
    nm.hp = 500;
    nm.hp_max = 1000;
    nm.mp = 800;
    nm.mp_max = 1000;
    nm.skill_ids.push(70);
    let mut eng_nm = Skill3Engine::default();
    pkts.clear();
    assert!(eng_nm.tick_support(&mut nm, &prof, &world, false, false, 10_000, &mut pkts).is_some());
    assert!(pkts.iter().any(|p| p.cmd == 34 && p.data == vec![0, 7]));
    assert!(!pkts.iter().any(|p| p.cmd == -60), "must wait 500ms before cmd -60");
    pkts.clear();

    assert!(eng_nm.tick_support(&mut nm, &prof, &world, false, false, 10_600, &mut pkts).is_some());
    let heal_pkt = pkts.iter().find(|p| p.cmd == -60).expect("must emit cmd -60 self heal");
    assert_eq!(heal_pkt.data.len(), 4);
    assert_eq!(heal_pkt.data, 12345i32.to_be_bytes().to_vec());
}

#[test]
fn ttnl_stops_on_server_cancel_stall_and_runs_in_safe_village() {
    let world = make_world_with_skill3();
    let prof = FarmProfile::default();
    let mut eng = Skill3Engine::default();
    let mut xd = SessionState::default();
    xd.gender = 2;
    xd.map_id = 14;
    xd.hp = 10;
    xd.hp_max = 460;
    xd.mp = 200;
    xd.mp_max = 400;
    xd.skill_ids.push(80);

    let mut pkts = Vec::new();
    // Pass 15b: Under Bùa Bất tử, 20% HP (92/460) skips TTNL (keeps fighting!), while <= 5% / 1 HP triggers TTNL so attacks never deal 0 dmg!
    xd.hp = 92;
    assert!(eng.tick_support(&mut xd, &prof, &world, true, true, 9_000, &mut pkts).is_none());
    xd.hp = 1;
    assert!(eng.tick_support(&mut xd, &prof, &world, true, true, 9_500, &mut pkts).is_some());
    eng.charging_ttnl = false; xd.is_charge = false; xd.skill_last_use_ms.clear(); pkts.clear();
    xd.hp = 10;
    assert!(eng.tick_support(&mut xd, &prof, &world, true, false, 10_000, &mut pkts).is_some());
    assert!(eng.charging_ttnl && xd.is_charge);
    pkts.clear();

    xd.is_charge = false;
    assert!(eng.tick_support(&mut xd, &prof, &world, false, false, 10_500, &mut pkts).is_none());
    assert!(!eng.charging_ttnl);
    pkts.clear();

    xd.skill_last_use_ms.clear();
    assert!(eng.tick_support(&mut xd, &prof, &world, false, false, 12_000, &mut pkts).is_some());
    assert!(eng.charging_ttnl);
    pkts.clear();
    assert!(eng.tick_support(&mut xd, &prof, &world, false, false, 14_700, &mut pkts).is_none());
    assert!(!eng.charging_ttnl);
    assert!(pkts.iter().any(|p| p.cmd == -45 && p.data == vec![3]));
    assert!(eng.last_ttnl_stop_ms >= 18_700);

    let mut st_tdlt = SessionState::default();
    st_tdlt.bag.push(Some(ItemSlot {
        template_id: 521, quantity: 1, index_ui: 0,
        options: vec![crate::state::ItemOption { id: 9, param: 0 }],
    }));
    assert_eq!(crate::bot::survival::SurvivalEngine::bag_tdlt_minutes(&st_tdlt), 0);
    assert!(crate::bot::quest_catalog::should_use_combat(14, 1, 1, 20, "danhbonheoxaydamelaytruyen"));
}

#[test]
fn namek_team_heal_prioritizes_revive_aoe_cluster_and_pk_flag_safety() {
    let backoff = HashMap::new();
    let cands = vec![
        HealCandidate { char_id: 201, name: "Boss".into(), clan_id: -1, c_flag: 8, type_pk: 5, x: 100, y: 300, hp: 10, hp_max: 1000, is_die: false },
        HealCandidate { char_id: 202, name: "$Pet".into(), clan_id: 77, c_flag: 8, type_pk: 0, x: 100, y: 300, hp: 10, hp_max: 1000, is_die: false },
        HealCandidate { char_id: 203, name: "EnemyFlag".into(), clan_id: 77, c_flag: 2, type_pk: 0, x: 100, y: 300, hp: 0, hp_max: 1000, is_die: true },
        HealCandidate { char_id: 204, name: "AllyLowSolo".into(), clan_id: 77, c_flag: 8, type_pk: 0, x: 110, y: 300, hp: 350, hp_max: 1000, is_die: false },
        HealCandidate { char_id: 205, name: "AllyClusterA".into(), clan_id: 77, c_flag: 8, type_pk: 0, x: 300, y: 300, hp: 400, hp_max: 1000, is_die: false },
        HealCandidate { char_id: 206, name: "AllyClusterB".into(), clan_id: 77, c_flag: 8, type_pk: 0, x: 320, y: 300, hp: 420, hp_max: 1000, is_die: false },
        HealCandidate { char_id: 207, name: "AllyClusterC".into(), clan_id: 77, c_flag: 8, type_pk: 0, x: 340, y: 300, hp: 430, hp_max: 1000, is_die: false },
    ];

    // Lv1 (single-target): chooses closest/lowest AllyLowSolo (204), rejects Boss/Pet/EnemyFlag
    assert_eq!(
        pick_namek_heal_target(100, 77, 8, 100, 300, 900, 1000, 900, 1000, 1, 100, true, true, true, 30, 55, &cands, &backoff, 5_000),
        Some(204)
    );
    // Lv2+ (AOE): cluster bonus (+90 for 2 neighbors) picks AllyClusterA (205) over solo (204)!
    assert_eq!(
        pick_namek_heal_target(100, 77, 8, 100, 300, 900, 1000, 900, 1000, 2, 105, true, true, true, 30, 55, &cands, &backoff, 5_000),
        Some(205)
    );
    // Dead ally revive beats everything!
    let mut with_dead = cands.clone();
    with_dead.push(HealCandidate { char_id: 208, name: "AllyDead".into(), clan_id: 77, c_flag: 8, type_pk: 0, x: 420, y: 300, hp: 0, hp_max: 1000, is_die: true });
    assert_eq!(
        pick_namek_heal_target(100, 77, 8, 100, 300, 900, 1000, 900, 1000, 2, 105, true, true, true, 30, 55, &with_dead, &backoff, 5_000),
        Some(208)
    );

    // End-to-end Namek engine approaches out-of-range dead ally then emits exact 4-byte cmd -60 (208)
    let world = make_world_with_skill3();
    let mut prof = FarmProfile::default();
    prof.auto_skill3 = true;
    prof.nm_heal_team = true;
    prof.group_farm_enabled = true;
    let mut nm = SessionState::default();
    nm.char_id = 100;
    nm.clan_id = 77;
    nm.c_flag = 8;
    nm.gender = 1;
    nm.map_id = 37;
    nm.cx = 100;
    nm.cy = 300;
    nm.hp = 900;
    nm.hp_max = 1000;
    nm.mp = 900;
    nm.mp_max = 1000;
    nm.skill_ids.push(71);
    nm.others.push(OtherCharState {
        char_id: 208, clan_id: 77, name: "AllyDead".into(), gender: 2, type_pk: 0, c_flag: 8,
        hp: 0, max_hp: 1000, x: 350, y: 300, is_die: true,
    });
    let mut eng = Skill3Engine::default();
    let mut pkts = Vec::new();
    // Tick 1..N: move closer to AllyDead via bounded hops (never raw uncapped teleport > 96px)
    let mut now = 10_000i64;
    let mut moved_any = false;
    let mut armed = false;
    for _ in 0..8 {
        pkts.clear();
        let prev_x = nm.cx;
        assert!(eng.tick_support(&mut nm, &prof, &world, false, false, now, &mut pkts).is_some());
        assert!((nm.cx - prev_x).abs() <= 96, "namek ally approach must use bounded hops, jumped {}", (nm.cx - prev_x).abs());
        if pkts.iter().any(|p| p.cmd == -7) {
            moved_any = true;
        }
        if pkts.iter().any(|p| p.cmd == 34 && p.data == vec![0, 7]) {
            armed = true;
            break;
        }
        now += 250;
    }
    assert!(moved_any, "must move within dx/dy before healing ally");
    assert!(armed, "must arm select_skill(7) after reaching ally range");
    pkts.clear();
    // After 500ms arm delay -> fire exact 4-byte cmd -60 targeting AllyDead (208)!
    assert!(eng.tick_support(&mut nm, &prof, &world, false, false, now + 600, &mut pkts).is_some());
    let hpkt = pkts.iter().find(|p| p.cmd == -60).expect("must send cmd -60 ally revive");
    assert_eq!(hpkt.data, 208i32.to_be_bytes().to_vec());

    // Never heal non-clan stranger under black flag (flag=8) and respect separate punch/blast book toggles!
    let stranger = HealCandidate { char_id: 299, name: "Stranger".into(), clan_id: 99, c_flag: 8, type_pk: 0, x: 105, y: 300, hp: 0, hp_max: 1000, is_die: true };
    assert!(!is_friendly_heal_candidate(100, 77, 8, true, &stranger));
    assert!(!is_friendly_heal_candidate(100, 0, 8, true, &stranger));
    assert!(!crate::bot::potential::should_auto_use_bag_skill_book(false, false, "Sách đấm Galick lv3"));
    assert!(!crate::bot::potential::should_use_bag_skill_book_for_level(true, false, "Sách đấm Galick lv3", 1));
    assert!(crate::bot::potential::should_use_bag_skill_book_for_level(true, false, "Sách đấm Galick lv3", 2));
    assert!(!crate::bot::potential::should_use_bag_skill_book_for_level(true, false, "Sách đấm Galick lv2", 2));
    assert!(!crate::bot::potential::should_auto_use_bag_skill_book(true, false, "Sách Antomic lv1"));
    assert!(crate::bot::potential::should_use_bag_skill_book_for_level(false, true, "Sách Antomic lv1", 0));
    assert!(crate::bot::combat_helper::is_safe_town_or_npc_map(13));
    assert!(crate::bot::combat_helper::is_safe_town_or_npc_map(5));
    assert!(!crate::bot::combat_helper::is_safe_town_or_npc_map(37));
    assert!(!crate::bot::combat::should_run_zone_watchdog(14, 13, 22, false));
    assert!(crate::bot::combat::should_run_zone_watchdog(1, 14, 23, false));
    assert!(crate::bot::combat::should_run_zone_watchdog(14, 37, 23, false));
}

#[test]
fn skill3_book_retry_escalates_cooldown_and_logs_once() {
    assert_eq!(skill3_book_retry_cooldown_ms(1), 25_000);
    assert_eq!(skill3_book_retry_cooldown_ms(2), 120_000);
    assert_eq!(skill3_book_retry_cooldown_ms(3), 300_000);
    assert!(is_skill3_confirm_text("Bạn có muốn học Trị thương lv1 không?", true, 1));
    assert!(is_skill3_confirm_text("Sử dụng sách Tái tạo năng lượng lv1?", true, 2));

    let world = make_world_with_skill3();
    let prof = FarmProfile::default();
    let mut xd = SessionState::default();
    xd.gender = 2;
    xd.power = 500_000;
    xd.bag.push(Some(ItemSlot { template_id: 300, quantity: 1, index_ui: 0, options: vec![] }));
    let mut eng = Skill3Engine::default();
    let mut pkts = Vec::new();
    let mut evs = Vec::new();

    // Attempt 1 at t=5_000 -> emits use_item + logs once; blocked until 30_000
    eng.tick_learn_and_attach(&mut xd, &prof, &world, 5_000, &mut pkts, &mut evs);
    assert_eq!(pkts.len(), 1);
    assert_eq!(evs.len(), 1);
    pkts.clear();
    evs.clear();

    // Attempt 2 at t=31_000 -> emits use_item silently (0 log spam), cooldown 120s (until 151_000)
    eng.tick_learn_and_attach(&mut xd, &prof, &world, 31_000, &mut pkts, &mut evs);
    assert_eq!(pkts.len(), 1);
    assert!(evs.is_empty(), "retry must not spam QuestInfo log every attempt");
    pkts.clear();

    // Still on 120s backoff at t=100_000
    eng.tick_learn_and_attach(&mut xd, &prof, &world, 100_000, &mut pkts, &mut evs);
    assert!(pkts.is_empty());

    // Attempt 3 at t=152_000 -> fires silently and escalates to 300s backoff (until 452_000)
    eng.tick_learn_and_attach(&mut xd, &prof, &world, 152_000, &mut pkts, &mut evs);
    assert_eq!(pkts.len(), 1);
    assert!(evs.is_empty());
    pkts.clear();
    eng.tick_learn_and_attach(&mut xd, &prof, &world, 400_000, &mut pkts, &mut evs);
    assert!(pkts.is_empty());
}
