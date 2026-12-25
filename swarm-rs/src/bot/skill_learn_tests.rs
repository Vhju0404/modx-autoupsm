use std::collections::HashMap;

use crate::bot::profile::{FarmProfile, SkillLearnRule};
use crate::bot::skill_learn::*;
use crate::bot::survival::SurvivalEngine;
use crate::state::{MenuState, NpcState, SessionState, ShopItem};
use crate::world::graph::MapGraph;
use crate::world::shared::{ItemTemplateMeta, SharedWorld, SkillMeta};
use crate::world::xmap::Navigator;

#[test]
fn pure_catalog_plan_matcher_duration_and_master_selection() {
    let mut prof = FarmProfile::default();
    prof.auto_learn_skills = true;
    prof.auto_upgrade_punch_lv2 = true;
    prof.learn_skill_plan = vec![
        SkillLearnRule { skill_id: 7, target_level: 4 },
        SkillLearnRule { skill_id: 8, target_level: 3 }, // XD skill skipped for NM
        SkillLearnRule { skill_id: 19, target_level: 2 }, // Universal Khiên NL
    ];
    let plan_nm = build_effective_plan(&prof, 1);
    assert_eq!(
        plan_nm,
        vec![
            SkillLearnRule { skill_id: 7, target_level: 4 },
            SkillLearnRule { skill_id: 19, target_level: 2 },
            SkillLearnRule { skill_id: 2, target_level: 2 }, // auto_upgrade_punch_lv2 adds Demon lv2
        ]
    );

    let mut lvls = HashMap::new();
    lvls.insert(7, 1);
    lvls.insert(2, 1);
    let t1 = pick_next_learn_target(&plan_nm, &lvls, 500_000).unwrap();
    assert_eq!(t1, LearnTarget { skill_id: 7, next_level: 2, required_tn: 120_000, min_power: 0 });

    lvls.insert(7, 4);
    let t2 = pick_next_learn_target(&plan_nm, &lvls, 500_000).unwrap();
    assert_eq!(t2, LearnTarget { skill_id: 2, next_level: 2, required_tn: 10_000, min_power: 1 });

    // Non-contiguous TeaMobi Demon lv7 template (86) matches cleanly by name+lv
    assert!(match_skill_book_item("Sách đấm Demon lv7", 2, 7));
    assert!(!match_skill_book_item("Sách đấm Demon lv6", 2, 7));
    assert!(match_skill_book_item("Sách Trị thương lv2", 7, 2));
    assert!(match_skill_book_item("Sách Antomic lv2", 5, 2));
    assert!(match_skill_book_item("Sách Tái tạo năng lượng lv2", 8, 2));

    // Gem / Cấp tốc safety gate: MUST accept "Tái tạo năng lượng" & "Khiên năng lượng" (contains "nangluong", NOT currency "lượng")!
    assert!(is_safe_learn_confirm_chat("Con có muốn học kỹ năng Chiêu Antomic\nCần 20.000 tiềm năng và thời gian học là 5 phút "));
    assert!(is_safe_learn_confirm_chat("Con có muốn học kỹ năng Tái tạo năng lượng | Cần 120.000 tiềm năng và thời gian học là 30 phút "));
    assert!(is_safe_learn_confirm_chat("Con có muốn học kỹ năng Khiên năng lượng | Cần 10.000.000 tiềm năng và thời gian học là 1 ngày "));
    assert!(!is_safe_learn_confirm_chat("Con có muốn học Cấp tốc tốn 10 ngọc không?"));
    assert!(!is_safe_learn_confirm_chat("Con có muốn mua nhanh với 5 lượng không?"));
    assert_eq!(find_safe_confirm_index(&["Đồng ý".into(), "Từ chối".into()]), Some(0));
    assert_eq!(find_safe_confirm_index(&["Học\nCấp tốc\n10 ngọc".into(), "Đóng".into()]), None);

    // Duration parsing: exact (+12s) vs truncated remaining minutes (+65s)
    assert_eq!(parse_vietnamese_duration_ms("Ta sẽ dạy con kỹ năng Chiêu Antomic cấp 2 trong vòng 5 phút ", false), 312_000);
    assert_eq!(parse_vietnamese_duration_ms("Con đang học kỹ năng Chiêu Antomic cấp 2 Thời gian còn lại 1 phút ", true), 125_000);
    assert_eq!(parse_vietnamese_duration_ms("Thời gian còn lại 1 ngày 2 giờ 30 phút", true), (86_400 + 7_200 + 1_800 + 65) * 1_000);

    // Cross-planet shortest Master NPC: Namek on Trái Đất M4 goes to Quy Lão M5:13!
    let g = MapGraph::nro_default();
    assert_eq!(pick_nearest_master_npc(4, 1, &g), (5, 13));
    assert_eq!(pick_nearest_master_npc(12, 1, &g), (13, 14));
    assert_eq!(pick_nearest_master_npc(18, 2, &g), (20, 15));
}

#[test]
fn full_lifecycle_buy_confirm_never_captoc_and_claim() {
    let world = SharedWorld::load(std::path::Path::new("nonexistent"));
    {
        let mut m = world.meta.write().unwrap();
        m.skills.insert(35, SkillMeta {
            skill_id: 35, template_id: 8, point: 1, name: "Tái tạo năng lượng".into(),
            skill_type: 2, mana_use_type: 0, mana_use: 15, cooldown_ms: 1000,
            dx: 200, dy: 100, max_fight: 1, damage: 120,
        });
        m.items.insert(123, ItemTemplateMeta {
            id: 123, item_type: 7, gender: 2, name: "Sách Tái tạo năng lượng lv2".into(), str_require: 0,
        });
    }
    let graph = MapGraph::nro_default();
    let mut prof = FarmProfile::default();
    prof.auto_learn_skills = true;
    prof.learn_skill_mode = "prioritize_skill".into();
    prof.learn_skill_plan = vec![SkillLearnRule { skill_id: 8, target_level: 3 }];

    let mut st = SessionState::default();
    st.gender = 2;
    st.map_id = 20;
    st.cx = 300;
    st.cy = 336;
    st.hp = 500;
    st.hp_max = 500;
    st.task.task_id = 12;
    st.power = 500_000;
    st.potential = 200_000;
    st.skill_ids.push(35);
    st.npcs.push(NpcState { template_id: 15, status: 0, x: 320, y: 336 });

    let mut eng = SkillLearnEngine::default();
    let mut surv = SurvivalEngine::default();
    let mut nav = Navigator::default();
    let mut out = Vec::new();
    let mut evs = Vec::new();

    assert!(eng.should_reserve_potential_at(&st, &prof, &world, 10_000));

    // Step 1: open NPC 15
    assert!(eng.tick_learn_skills_at(&mut st, &prof, &mut surv, &graph, &world, &mut nav, 10_000, 10_000, &mut out, &mut evs).is_some());
    assert!(out.iter().any(|p| p.cmd == 33));
    out.clear();

    // Step 2: menu -> select "Học Kỹ năng"
    st.menu = Some(MenuState {
        npc_id: 15, chat: "Ta là Vua Vegeta".into(),
        options: vec!["Nhiệm vụ".into(), "Học Kỹ năng".into()],
        sub_options: vec![], is_magic_tree: false, use_cmd22: false,
    });
    assert!(eng.tick_learn_skills_at(&mut st, &prof, &mut surv, &graph, &world, &mut nav, 11_000, 11_000, &mut out, &mut evs).is_some());
    assert!(out.iter().any(|p| p.cmd == 32 && p.data == vec![0, 15, 1]));
    out.clear();

    // Step 3: skill shop open -> buy_item(3, 123, 0) for TTNL Lv2 (step-by-step Lv1 -> Lv2, NOT skipping to Lv3!)
    st.shop_open = true;
    st.shop_type = 1;
    st.shop_items.push(ShopItem { template_id: 123, buy_coin: 0, buy_gold: 0, power_require: 120_000, options: vec![], ..Default::default() });
    assert!(eng.tick_learn_skills_at(&mut st, &prof, &mut surv, &graph, &world, &mut nav, 12_000, 12_000, &mut out, &mut evs).is_some());
    assert!(out.iter().any(|p| p.cmd == 6 && p.data[0] == 3));
    out.clear();

    // Step 4: confirm cmd=32 "Đồng ý" for "Tái tạo năng lượng" (MUST NOT be rejected by "luong"!)
    st.shop_open = false;
    st.menu = Some(MenuState {
        npc_id: 15,
        chat: "Con có muốn học kỹ năng Tái tạo năng lượng\nCần 120.000 tiềm năng và thời gian học là 5 phút ".into(),
        options: vec!["Đồng ý".into(), "Từ chối".into()],
        sub_options: vec![], is_magic_tree: false, use_cmd22: false,
    });
    assert!(eng.tick_learn_skills_at(&mut st, &prof, &mut surv, &graph, &world, &mut nav, 12_500, 12_500, &mut out, &mut evs).is_some());
    assert!(out.iter().any(|p| p.cmd == 32 && p.data == vec![0, 15, 0]));
    out.clear();

    // Step 5: cmd=38 start wall-clock timer + label -> exits session to return to farm!
    st.popup_text = Some((15, "Ta sẽ dạy con kỹ năng Tái tạo năng lượng cấp 2 trong vòng 5 phút ".into()));
    assert!(eng.tick_learn_skills_at(&mut st, &prof, &mut surv, &graph, &world, &mut nav, 13_000, 13_000, &mut out, &mut evs).is_none());
    assert_eq!(eng.learn_ready_unix_ms, 13_000 + 312_000);
    assert_eq!(eng.learning_skill_label, "TTNL Lv2");
    assert!(!eng.active_session);

    // Step 6: if reopened early with "Học Cấp tốc 10 ngọc", NEVER click it!
    eng.learn_ready_unix_ms = 20_000;
    st.menu = Some(MenuState {
        npc_id: 15,
        chat: "Con đang học kỹ năng Tái tạo năng lượng cấp 2 Thời gian còn lại 2 phút ".into(),
        options: vec!["Nhiệm vụ".into(), "Học\nCấp tốc\n10 ngọc".into()],
        sub_options: vec![], is_magic_tree: false, use_cmd22: false,
    });
    assert!(eng.tick_learn_skills_at(&mut st, &prof, &mut surv, &graph, &world, &mut nav, 20_500, 20_500, &mut out, &mut evs).is_none());
    assert!(out.is_empty(), "MUST NEVER click Học Cấp tốc!");
    assert_eq!(eng.learn_ready_unix_ms, 20_500 + 185_000);

    // Step 7: timer expires -> Quy Lao event menu -> click "Nói chuyện" -> claim popup clears timer!
    let ready = eng.learn_ready_unix_ms;
    assert!(eng.tick_learn_skills_at(&mut st, &prof, &mut surv, &graph, &world, &mut nav, ready, ready, &mut out, &mut evs).is_some());
    assert!(out.iter().any(|p| p.cmd == 33));
    out.clear();
    st.menu = Some(MenuState {
        npc_id: 13, chat: "Con muốn hỏi gì nào?".into(),
        options: vec!["Nói\nchuyện".into(), "Đổi điểm sự kiện".into()],
        sub_options: vec![], is_magic_tree: false, use_cmd22: false,
    });
    assert!(eng.tick_learn_skills_at(&mut st, &prof, &mut surv, &graph, &world, &mut nav, ready + 500, ready + 500, &mut out, &mut evs).is_some());
    assert!(out.iter().any(|p| p.cmd == 32 && p.data == vec![0, 13, 0]), "Quy Lao needClaim must click Nói chuyện first!");
    assert_eq!(eng.learn_ready_unix_ms, ready, "must keep learn_ready_unix_ms until claim popup arrives");
    out.clear();
    st.popup_text = Some((15, "Chúc mừng con đã học thành công kỹ năng Tái tạo năng lượng cấp 2".into()));
    assert!(eng.tick_learn_skills_at(&mut st, &prof, &mut surv, &graph, &world, &mut nav, ready + 1_000, ready + 1_000, &mut out, &mut evs).is_some());
    assert_eq!(eng.learn_ready_unix_ms, 0);
    assert!(eng.learning_skill_label.is_empty());
}
