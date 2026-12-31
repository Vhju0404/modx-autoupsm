//! Unit & Contract tests for Win DT Stage 4 Clan Squad Grouping, Colors, Rotation, and WinDtConfig contracts.

use crate::manager::windt_stage4::{
    build_stage4_squads, sort_accounts_for_stage4_clans, windt_station_of,
};
use crate::model::{resolve_shared_drop_source, Account, AccountRow, AccountRuntime, FarmProfile, WinDtConfig};

fn mk_prof(name: &str, auto_drop: bool, ids: Vec<i32>, speed: i32) -> FarmProfile {
    FarmProfile {
        name: name.into(),
        auto_drop_items: auto_drop,
        drop_item_ids: ids,
        drop_speed_ms: speed,
        ..Default::default()
    }
}

fn mk_row(
    id: &str,
    server_id: &str,
    tid: i32,
    tidx: i32,
    clan_id: i32,
    clan_name: &str,
    stage_ov: &str,
    running: bool,
    map_id: i32,
) -> AccountRow {
    let mut a = Account::default();
    a.id = id.into();
    a.username = id.into();
    a.server_id = server_id.into();
    a.reached_task = tid;
    a.reached_task_index = tidx;
    a.last_clan_id = clan_id;
    a.last_clan_name = clan_name.into();
    a.windt_stage_override = stage_ov.into();
    let mut rt = AccountRuntime::default();
    rt.account_id = id.into();
    rt.running = running;
    rt.map_id = map_id;
    rt.task_id = tid;
    rt.task_index = tidx;
    rt.has_clan = clan_id > 0;
    rt.clan_id = clan_id;
    rt.clan_name = clan_name.into();
    AccountRow {
        account: a,
        runtime: rt,
        server_name: server_id.to_uppercase(),
        profile_name: String::new(),
        proxy_label: "Auto Pool".into(),
        proxy_status: "live".into(),
    }
}

#[test]
fn stage4_squads_group_same_clan_with_distinct_colors_and_separate_unknown() {
    let cfg = WinDtConfig::default();
    let rows = vec![
        // Still on NV #20.1 ĐHVT -> MUST NOT appear in Stage 4 squads!
        mk_row("still_dhvt", "super3", 20, 1, 10, "BangRong", "nv20_dhvt", false, 52),
        // Finished ĐHVT round 2 awaiting NV #20.2 report -> MUST appear with need_report_dhvt=1
        mk_row("a_rep", "super3", 20, 2, 10, "BangRong", "nv20_dhvt", false, 52),
        // Ready for DT (NV #21.1 Diệt Trung Úy Trắng) in BangRong (2 members)
        mk_row("a_1", "super3", 21, 1, 10, "BangRong", "nv20_dhvt", true, 59),
        mk_row("a_2", "super3", 21, 1, 10, "BangRong", "nv21_trung_uy", false, 27),
        // Different clan BangHo on same server (3 members: 1 farming 25M at 21.0, 1 ready at 21.1, 1 done NV #22)
        mk_row("b_0", "super3", 21, 0, 20, "BangHo", "nv21_trung_uy", false, 19),
        mk_row("b_1", "super3", 21, 1, 20, "BangHo", "nv21_trung_uy", false, 27),
        mk_row("b_2", "super3", 22, 0, 20, "BangHo", "nv21_trung_uy", false, 20),
        // Old completed NV #21 account with no clan persisted yet -> unknown bucket at bottom
        mk_row("u_1", "super3", 21, 1, 0, "", "nv20_dhvt", false, 0),
    ];

    let squads = build_stage4_squads(&cfg, &rows);
    assert_eq!(squads.len(), 3, "expected 2 known clans + 1 unknown bucket");
    assert_eq!(squads[0].clan_name, "BangRong");
    assert_eq!(squads[0].total, 3);
    assert_eq!(squads[0].need_report_dhvt, 1);
    assert_eq!(squads[0].need_25m_count, 0);
    assert_eq!(squads[0].ready_count, 2);
    assert_eq!(squads[0].in_camp_count, 1);
    assert!(squads[0].camp_open);

    assert_eq!(squads[1].clan_name, "BangHo");
    assert_eq!(squads[1].total, 3);
    assert_eq!(squads[1].need_25m_count, 1);
    assert_eq!(squads[1].ready_count, 1);
    assert_eq!(squads[1].done_count, 1);
    assert_ne!(squads[0].color_idx, squads[1].color_idx, "each clan must get a distinct color!");

    assert!(squads[2].unknown_clan, "unknown clan group must always sort last");
    assert_eq!(squads[2].account_ids, vec!["u_1".to_string()]);
}

#[test]
fn stage4_rotation_sorter_keeps_same_clan_accounts_contiguous() {
    let mut cfg = WinDtConfig::default();
    cfg.target_stage = "nv21_trung_uy".into();
    let mk = |id: &str, cid: i32, cname: &str| {
        let mut a = Account::default();
        a.id = id.into();
        a.server_id = "super3".into();
        a.last_clan_id = cid;
        a.last_clan_name = cname.into();
        a
    };
    let interleaved = vec![
        mk("b1", 20, "BangHo"),
        mk("a1", 10, "BangRong"),
        mk("u1", 0, ""),
        mk("b2", 20, "BangHo"),
        mk("a2", 10, "BangRong"),
    ];
    let sorted = sort_accounts_for_stage4_clans(&cfg, &interleaved);
    let ids: Vec<&str> = sorted.iter().map(|a| a.id.as_str()).collect();
    assert_eq!(ids, vec!["a1", "a2", "b1", "b2", "u1"]);
}

#[test]
fn stage4_config_defaults_and_farm_profile_contract_zero_gems() {
    let raw = r#"{"target_stage":"nv21_trung_uy"}"#;
    let cfg = serde_json::from_str::<WinDtConfig>(raw).expect("parse legacy").normalized();
    assert_eq!(cfg.stage4_zone27, -1);
    assert_eq!(cfg.stage4_min_party, 2);
    assert_eq!(cfg.stage4_wait_party_sec, 25);
    assert!(!cfg.stage4_allow_gems, "Stage 4 MUST default to 0 gems!");

    let prof = cfg.to_farm_profile();
    assert_eq!(prof.target_task_id, 22);
    assert_eq!(prof.stage4_zone27, -1);
    assert_eq!(prof.stage4_min_party, 2);
    assert_eq!(prof.stage4_wait_party_sec, 25);
    assert!(!prof.stage4_allow_gems);
}

#[test]
fn legacy_windt_json_defaults_share_drop_true_and_inherits_tab1() {
    let raw = r#"{"auto_drop_items":false,"drop_item_ids":[],"drop_speed_ms":1000}"#;
    let cfg: WinDtConfig = serde_json::from_str(raw).expect("parse legacy windt_config");
    assert!(cfg.share_drop_with_tab1, "legacy config must default share_drop_with_tab1=true");
    let tab1 = vec![
        mk_prof("empty", false, vec![], 1000),
        mk_prof("cut", true, vec![18, 19, 20, 225], 800),
    ];
    let prof = cfg.to_farm_profile_with_profiles(&tab1);
    assert!(prof.auto_drop_items);
    assert_eq!(prof.drop_item_ids, vec![18, 19, 20, 225]);
    assert_eq!(prof.drop_speed_ms, 800);
    let src = resolve_shared_drop_source(&tab1);
    assert_eq!(src.profile_name, "cut");
    assert!(src.auto_drop_items);
    assert_eq!(src.drop_item_ids, vec![18, 19, 20, 225]);
}

#[test]
fn share_drop_off_uses_windt_custom_values_and_clamps_speed() {
    let mut cfg = WinDtConfig::default();
    cfg.share_drop_with_tab1 = false;
    cfg.auto_drop_items = true;
    cfg.drop_item_ids = vec![441, 442];
    cfg.drop_speed_ms = 100;
    let tab1 = vec![mk_prof("cut", true, vec![18, 19], 1200)];
    let prof = cfg.to_farm_profile_with_profiles(&tab1);
    assert!(prof.auto_drop_items);
    assert_eq!(prof.drop_item_ids, vec![441, 442]);
    assert_eq!(prof.drop_speed_ms, 300);
}

#[test]
fn share_drop_reflects_tab1_toggle_off_without_losing_ids() {
    let cfg = WinDtConfig::default();
    let tab1 = vec![mk_prof("cut", false, vec![18, 225], 1500)];
    let prof = cfg.to_farm_profile_with_profiles(&tab1);
    assert!(!prof.auto_drop_items);
    assert_eq!(prof.drop_item_ids, vec![18, 225]);
    assert_eq!(prof.drop_speed_ms, 1500);
}

#[test]
fn legacy_windt_json_defaults_stage2_shared_and_disables_inline_skill_learn() {
    let raw = r#"{"target_stage":"nv20_15m","auto_learn_skills":true,"learn_skill_plan":[{"skill_id":5,"target_level":3}]}"#;
    let cfg: WinDtConfig = serde_json::from_str::<WinDtConfig>(raw).expect("parse legacy").normalized();
    assert!(cfg.stage2_use_stage1);
    assert_eq!(cfg.stage2_target_hp, 20_000);
    assert_eq!(cfg.stage2_target_ki, 2_000);
    assert_eq!(cfg.stage2_target_sd, 500);
    let prof = cfg.to_farm_profile();
    assert!(!prof.auto_learn_skills);
    assert!(prof.learn_skill_plan.is_empty());
    assert!(prof.stage2_use_stage1);
}

#[test]
fn stage2_custom_fields_propagate_into_farm_profile() {
    let mut cfg = WinDtConfig::default();
    cfg.stage2_use_stage1 = false;
    cfg.stage2_farm_map_id = 19;
    cfg.stage2_farm_zone_id = 4;
    cfg.stage2_target_hp = 25_000;
    cfg.stage2_target_ki = 2_500;
    cfg.stage2_target_sd = 600;
    let prof = cfg.normalized().to_farm_profile();
    assert!(!prof.stage2_use_stage1);
    assert_eq!(prof.stage2_farm_map_id, 19);
    assert_eq!(prof.stage2_farm_zone_id, 4);
    assert_eq!(prof.stage2_target_hp, 25_000);
    assert_eq!(prof.stage2_target_ki, 2_500);
    assert_eq!(prof.stage2_target_sd, 600);
}

#[test]
fn conveyor_4_station_classifier_partitions_all_progress_cleanly() {
    let mut cfg = WinDtConfig::default();
    cfg.target_stage = "nv20_15m".into();

    let mut r_nv19 = mk_row("s2_a", "super3", 19, 2, 10, "B", "", false, 19);
    r_nv19.account.reached_power = 8_000_000;
    r_nv19.runtime.power = 8_000_000;
    assert_eq!(windt_station_of(&cfg, &r_nv19.account, Some(&r_nv19.runtime)), 2);

    let mut r_20_low = mk_row("s2_b", "super3", 20, 0, 10, "B", "", false, 19);
    r_20_low.account.reached_power = 12_500_000;
    r_20_low.runtime.power = 12_500_000;
    assert_eq!(windt_station_of(&cfg, &r_20_low.account, Some(&r_20_low.runtime)), 2);

    // Reaching 15M SM on NV #20.0 auto-flows straight into Station 3 (Auto ĐHVT)!
    let mut r_20_15m = mk_row("s3_a", "super3", 20, 0, 10, "B", "", false, 19);
    r_20_15m.account.reached_power = 15_200_000;
    r_20_15m.runtime.power = 15_200_000;
    assert_eq!(windt_station_of(&cfg, &r_20_15m.account, Some(&r_20_15m.runtime)), 3);

    let r_dhvt = mk_row("s3_b", "super3", 20, 1, 10, "B", "nv20_dhvt", false, 52);
    assert_eq!(windt_station_of(&cfg, &r_dhvt.account, Some(&r_dhvt.runtime)), 3);

    // Winning ĐHVT (NV #20.2 report / NV #21.0 up 25M / NV #21.1 DT / NV #22 done) flows into Station 4!
    let r_20_2 = mk_row("s4_rep", "super3", 20, 2, 10, "B", "nv20_dhvt", false, 52);
    let r_21_0 = mk_row("s4_25m", "super3", 21, 0, 10, "B", "nv20_dhvt", false, 38);
    let r_21_1 = mk_row("s4_dt", "super3", 21, 1, 10, "B", "nv21_trung_uy", false, 27);
    let r_22 = mk_row("s4_done", "super3", 22, 0, 10, "B", "nv21_trung_uy", false, 20);
    for r in [&r_20_2, &r_21_0, &r_21_1, &r_22] {
        assert_eq!(windt_station_of(&cfg, &r.account, Some(&r.runtime)), 4);
    }
}
