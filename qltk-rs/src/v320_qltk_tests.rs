//! Cross-layer QLTK tests for v3.2.0-beta: 3-zone storage isolation, auto-feed dedup,
//! Tab 2 leader reservation cap, and Win DT config defaults.

use std::path::PathBuf;

use crate::manager::clan_join::compute_leader_remaining_slots;
use crate::model::{Account, ClanJoinLeader, ClanJoinMember, WinDtConfig};
use crate::store::Store;

fn temp_data_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "modx_upsm_v320_{}_{}",
        tag,
        crate::model::now_unix_ms()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[test]
fn three_zones_remain_strictly_isolated_and_autofeed_deduplicates() {
    let dir = temp_data_dir("isolation");
    let store = Store::new(dir.clone()).expect("init temp store");

    // Zone 1 account
    let tab1_acc = Account {
        id: "acc_1".into(),
        username: "User777888".into(),
        password: String::new(),
        is_guest_user: true,
        server_id: "super3".into(),
        proxy_id: "auto".into(),
        ..Default::default()
    };
    store.save_accounts(vec![tab1_acc.clone()]).unwrap();

    // Zone 2 leader + member (MUST NOT appear in Tab 1 accounts or Zone 3 windt!)
    store
        .save_cj_leaders(vec![ClanJoinLeader {
            id: "cjL_1".into(),
            username: "leader01@gmail.com".into(),
            password: "secret".into(),
            server_id: "super3".into(),
            quota: 4,
            ..Default::default()
        }])
        .unwrap();
    store
        .save_cj_members(vec![ClanJoinMember {
            id: "cjM_1".into(),
            username: "User111222".into(),
            is_guest_user: true,
            server_id: "super3".into(),
            status: "pending".into(),
            ..Default::default()
        }])
        .unwrap();

    // Auto-feed from Tab 1 into Zone 3 -> writes ONLY to data/windt_accounts.json, deduplicates user@sv
    let fed1 = store
        .feed_account_from_tab1(&tab1_acc, 4_200_000, 17, "wdt_1".into())
        .unwrap();
    assert!(fed1.is_some());
    let fed_dup = store
        .feed_account_from_tab1(&tab1_acc, 4_500_000, 17, "wdt_2".into())
        .unwrap();
    assert!(fed_dup.is_none());

    // Verify zero cross-contamination across reload from disk!
    drop(store);
    let reloaded = Store::new(dir.clone()).expect("reload temp store");
    assert_eq!(reloaded.get_accounts().len(), 1);
    assert_eq!(reloaded.get_cj_leaders().len(), 1);
    assert_eq!(reloaded.get_cj_leaders()[0].password, "secret");
    assert_eq!(reloaded.get_cj_members().len(), 1);
    assert_eq!(reloaded.get_windt_accounts().len(), 1);
    assert!(reloaded.get_windt_accounts()[0].is_guest_user);
    assert_eq!(reloaded.get_windt_accounts()[0].reached_task, 17);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn clan_join_leader_slot_cap_and_windt_default_profile_invariants() {
    // Hard reservation cap: min(quota - joined, max_member - curr_member)
    assert_eq!(compute_leader_remaining_slots(5, 2, 3, 10), 3);
    assert_eq!(compute_leader_remaining_slots(5, 2, 9, 10), 1);
    assert_eq!(compute_leader_remaining_slots(5, 5, 3, 10), 0);
    assert_eq!(compute_leader_remaining_slots(5, 0, 10, 10), 0);

    // Win DT untouched default -> 10k HP / 1k KI / 300 SĐ, NV #19 stop gate (completes on task 20), 0 forced target power
    let cfg = WinDtConfig::default().normalized();
    let prof = cfg.to_farm_profile();
    assert_eq!(prof.milestone_mode, "windt_nv17");
    assert_eq!(prof.target_task_id, 20);
    assert_eq!(prof.target_power, 0);
    assert_eq!((prof.target_hp, prof.target_ki, prof.target_sd), (10_000, 1_000, 300));
}

#[test]
fn window_titles_lead_with_one_based_stt_for_tab1_and_windt() {
    use std::sync::Arc;
    use crate::manager::Manager;

    let base = temp_data_dir("win_title_stt");
    let store = Arc::new(Store::new(base.join("data")).expect("init store"));
    let ldr = Account { id: "ldr_1".into(), username: "boss".into(), account_role: "clan_leader".into(), ..Default::default() };
    let a1 = Account { id: "acc_a".into(), username: "cloneA".into(), ..Default::default() };
    let a2 = Account { id: "acc_b".into(), username: "cloneB".into(), ..Default::default() };
    store.save_accounts(vec![ldr, a1.clone(), a2.clone()]).unwrap();

    let w1 = Account { id: "wdt_1".into(), username: "winA".into(), ..Default::default() };
    let w2 = Account { id: "wdt_2".into(), username: "winB".into(), ..Default::default() };
    store.save_windt_accounts(vec![w1.clone(), w2.clone()]).unwrap();

    let mgr = Manager::new(base.clone(), store, Arc::new(|| {}));
    // Tab 1 skips clan_leader so STT matches Dàn Clone row #1, #2
    assert!(mgr.build_window_title(&a1, "Super 3", false).starts_with("1 | cloneA | Super 3 | "));
    assert!(mgr.build_window_title(&a2, "Super 3", true).starts_with("2 | Acc *** | Super 3 | "));
    // Tab Win DT leads with 1, 2
    assert_eq!(mgr.build_windt_window_title(&w1, "Super 3", false, false), "1 | winA | Super 3 | WinDT");
    assert_eq!(mgr.build_windt_window_title(&w2, "Super 3", true, true), "2 | Acc *** | Super 3 | WinDT [SOI]");

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn tab1_nv19_persists_progress_marks_done_blocks_relog_and_feeds_windt() {
    use std::sync::Arc;
    use crate::manager::Manager;
    use crate::model::FarmProfile;

    let base = temp_data_dir("tab1_nv19_handoff");
    let store = Arc::new(Store::new(base.join("data")).expect("init store"));
    let prof = FarmProfile {
        id: "prof_moc3".into(),
        name: "Moc 3".into(),
        milestone_mode: "moc_3_map12k".into(),
        target_task_id: 17,
        target_power: 0,
        on_milestone_done: "stop_rotate".into(),
        ..Default::default()
    };
    store.save_profile(prof).unwrap();
    let acc = Account {
        id: "acc_nv19".into(),
        username: "clone_nv19".into(),
        server_id: "super3".into(),
        profile_id: "prof_moc3".into(),
        done: false,
        reached_task: 0,
        reached_power: 0,
        ..Default::default()
    };
    store.save_accounts(vec![acc]).unwrap();

    // Telemetry observes NV #19 before DONE event -> must persist reached_task immediately to disk
    store.persist_account_progress_if_higher("acc_nv19", 7_598_261, 19);
    let updated = store.get_account_by_id("acc_nv19").unwrap();
    assert_eq!(updated.reached_task, 19);
    assert_eq!(updated.reached_power, 7_598_261);

    // Before Tab 1 can re-log this account, guard marks done=true, feeds Win DT, and returns true (blocked)
    let mgr = Manager::new(base.clone(), store.clone(), Arc::new(|| {}));
    assert!(mgr.check_and_finalize_tab1_done_before_start(&updated));

    // Reload from disk -> done=true persisted & Win DT auto-fed!
    drop(mgr);
    drop(store);
    let reloaded = Store::new(base.join("data")).expect("reload store");
    let acc_after = reloaded.get_account_by_id("acc_nv19").unwrap();
    assert!(acc_after.done);
    assert_eq!(acc_after.reached_task, 19);
    let wdt = reloaded.get_windt_accounts();
    assert_eq!(wdt.len(), 1);
    assert_eq!(wdt[0].username, "clone_nv19");
    assert_eq!(wdt[0].reached_task, 19);

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn window_sort_key_orders_stt_ascending_tab1_then_windt() {
    use crate::viewer_proc::parse_window_sort_key;

    let mut titles = vec![
        "9 | c9 | Super 3 | MODX-SM",
        "2 | w2 | Super 3 | WinDT",
        "4 | c4 | Super 3 | MODX-SM",
        "10 | c10 | Super 3 | MODX-SM",
        "1 | c1 | Super 3 | MODX-SM",
        "1 | w1 | Super 3 | WinDT",
        "2 | c2 | Super 3 | MODX-SM",
    ];
    titles.sort_by_key(|t| parse_window_sort_key(t));
    assert_eq!(
        titles,
        vec![
            "1 | c1 | Super 3 | MODX-SM",
            "2 | c2 | Super 3 | MODX-SM",
            "4 | c4 | Super 3 | MODX-SM",
            "9 | c9 | Super 3 | MODX-SM",
            "10 | c10 | Super 3 | MODX-SM",
            "1 | w1 | Super 3 | WinDT",
            "2 | w2 | Super 3 | WinDT",
        ]
    );
}

#[test]
fn login_heartbeat_keeps_connected_true_so_watchdog_never_false_kills() {
    use std::sync::Arc;
    use crate::hub::EventPayload;
    use crate::manager::Manager;

    let base = temp_data_dir("login_hb_watchdog");
    let store = Arc::new(Store::new(base.join("data")).expect("init store"));
    let acc = Account {
        id: "acc_hb".into(),
        username: "0900000011".into(),
        server_id: "super3".into(),
        ..Default::default()
    };
    store.save_accounts(vec![acc]).unwrap();
    let mgr = Manager::new(base.clone(), store, Arc::new(|| {}));
    {
        let mut st = mgr.state.lock().unwrap();
        let rt = st.runtimes.entry("acc_hb".into()).or_default();
        rt.running = true;
        rt.connected = true;
        rt.fsm_state = "FARM".into();
        rt.status_text = "Đang đánh quái".into();
    }

    // 1. Empty idle keepalive heartbeat must NOT flip connected=false or overwrite FARM state!
    mgr.handle_event("acc_hb", EventPayload { kind: "login_heartbeat".into(), message: String::new(), item: None });
    {
        let st = mgr.state.lock().unwrap();
        let rt = st.runtimes.get("acc_hb").unwrap();
        assert!(rt.connected, "empty login_heartbeat must keep connected=true");
        assert_eq!(rt.fsm_state, "FARM");
    }

    // 2. Active pre-world cooldown heartbeat updates status to LOGIN while KEEPING connected=true!
    mgr.handle_event("acc_hb", EventPayload {
        kind: "login_heartbeat".into(),
        message: "Chờ cooldown vào game (28s)...".into(),
        item: None,
    });
    {
        let st = mgr.state.lock().unwrap();
        let rt = st.runtimes.get("acc_hb").unwrap();
        assert!(rt.connected, "preworld login_heartbeat must keep connected=true to prevent 45s startup kill");
        assert_eq!(rt.fsm_state, "LOGIN");
        assert_eq!(rt.status_text, "Chờ cooldown vào game (28s)...");
    }
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn windt_stages_optional_sm_toggle_and_rotation_batch_selection() {
    use std::collections::{HashMap, HashSet};
    use crate::manager::windt_auto::select_next_windt_rotation_batch;
    use crate::model::AccountRuntime;

    // 1. Default: target_stage=nv19_done, target_power_enabled=false -> ignores stray target_power!
    let mut cfg = WinDtConfig::default().normalized();
    assert_eq!(cfg.max_tabs, 10);
    assert_eq!(cfg.target_stage, "nv19_done");
    assert!(!cfg.target_power_enabled);
    cfg.target_power = 50_000_000;
    assert_eq!(cfg.effective_goal(), (20, 0), "unchecked SM toggle MUST NOT enforce target_power");

    // 2. Tick target_power_enabled -> enforces target_power!
    cfg.target_power_enabled = true;
    assert_eq!(cfg.effective_goal(), (20, 50_000_000));

    // 3. Stage nv20_15m -> requires task 20 + >= 15M SM even with optional SM toggle off
    cfg.target_stage = "nv20_15m".into();
    cfg.target_power_enabled = false;
    assert_eq!(cfg.effective_goal(), (20, 15_000_000));
    cfg.target_power_enabled = true;
    cfg.target_power = 25_000_000;
    assert_eq!(cfg.effective_goal(), (20, 25_000_000));

    // 4. Stage nv20_dhvt -> task 21 (after winning DHVT Round 2)
    cfg.target_stage = "nv20_dhvt".into();
    cfg.target_power_enabled = false;
    assert_eq!(cfg.effective_goal(), (21, 0));

    // 5. Stage nv21_trung_uy -> task 22 (after killing Trung Úy Trắng in Doanh Trại -> Nappa)
    cfg.target_stage = "nv21_trung_uy".into();
    cfg.target_power_enabled = false;
    assert_eq!(cfg.effective_goal(), (22, 0));
    let prof = cfg.to_farm_profile();
    assert_eq!(prof.target_task_id, 22);
    assert_eq!(prof.target_power, 0);

    // 5. Auto-rotation batch strictly respects max_tabs and skips done/running/launching/ERROR
    let accs = vec![
        Account { id: "w1".into(), done: true, ..Default::default() },
        Account { id: "w2".into(), done: false, ..Default::default() },
        Account { id: "w3".into(), done: false, ..Default::default() },
        Account { id: "w4".into(), done: false, ..Default::default() },
        Account { id: "w5".into(), done: false, ..Default::default() },
        Account { id: "w6".into(), done: false, ..Default::default() },
    ];
    let mut rts = HashMap::new();
    rts.insert("w2".into(), AccountRuntime { running: true, fsm_state: "FARM".into(), ..Default::default() });
    rts.insert("w3".into(), AccountRuntime { running: false, fsm_state: "ERROR".into(), ..Default::default() });
    let mut launching = HashSet::new();
    launching.insert("w4".into());
    // max_tabs = 3, already 1 running (w2) + 1 launching (w4) -> 1 slot left -> picks w5 only!
    let batch = select_next_windt_rotation_batch(&accs, &rts, &launching, 3, 6);
    assert_eq!(batch, vec!["w5".to_string()]);
}

#[test]
fn relay_viewer_state_preserves_want_on_reconnect_and_clears_on_user_close() {
    use std::sync::Arc;
    use crate::hub::TelemetryPayload;
    use crate::manager::Manager;

    let base = temp_data_dir("relay_state");
    let store = Arc::new(Store::new(base.join("data")).expect("init store"));
    let a1 = Account { id: "acc_1".into(), username: "hero1".into(), ..Default::default() };
    let w1 = Account { id: "wdt_1".into(), username: "win1".into(), ..Default::default() };
    let s1 = Account { id: "skl_1".into(), username: "skl1".into(), ..Default::default() };
    store.save_accounts(vec![a1]).unwrap();
    store.save_windt_accounts(vec![w1]).unwrap();
    store.save_skill_accounts(vec![s1]).unwrap();

    let mgr = Manager::new(base.clone(), store, Arc::new(|| {}));
    for id in ["acc_1", "wdt_1", "skl_1"] {
        mgr.set_want_viewer(id, true);
        assert!(mgr.wants_viewer(id));
    }

    // 1) Transient reconnect: mark_relay_reconnecting MUST preserve want_viewer across relay_detached!
    mgr.mark_relay_reconnecting("acc_1");
    mgr.handle_relay_detached("acc_1");
    assert!(mgr.wants_viewer("acc_1"), "want_viewer MUST survive transient reconnect detach");

    // 2) User clicking X (no reconnecting grace): handle_relay_detached MUST clear want_viewer and flip headless=true
    mgr.state.lock().unwrap().runtimes.insert("acc_1".into(), crate::model::AccountRuntime { running: true, headless: false, ..Default::default() });
    mgr.windt_state.lock().unwrap().runtimes.insert("wdt_1".into(), crate::model::AccountRuntime { running: true, headless: false, ..Default::default() });
    mgr.skill_state.lock().unwrap().runtimes.insert("skl_1".into(), crate::model::AccountRuntime { running: true, headless: false, ..Default::default() });

    mgr.handle_relay_detached("wdt_1");
    mgr.handle_relay_detached("skl_1");
    assert!(!mgr.wants_viewer("wdt_1"));
    assert!(!mgr.wants_viewer("skl_1"));
    assert!(mgr.windt_state.lock().unwrap().runtimes["wdt_1"].headless);
    assert!(mgr.skill_state.lock().unwrap().runtimes["skl_1"].headless);

    // 3) TelemetryPayload.train_stats deserializes full CombatAnalytics + mob_breakdown cleanly
    let raw = serde_json::json!({
        "char_name": "npa7pro",
        "map_id": 27,
        "zone_id": 5,
        "train_stats": {
            "elapsed_sec": 146,
            "gained_power": 7399,
            "gained_gold": 62,
            "mobs_killed": 104,
            "mobs_per_min": 42.7,
            "mob_lasthits": 106,
            "lasthits_per_min": 43.6,
            "one_shot_kills": 14,
            "one_shot_pct": 13.2,
            "recent_5m_ack_pct": 85.0,
            "effective_cd_ms": 600,
            "mob_breakdown": [
                { "template_id": 7, "name": "Heo rừng", "touches": 75, "lasthits": 73, "hits": 131, "hits_per_mob": 1.8 }
            ]
        }
    });
    let tp: TelemetryPayload = serde_json::from_value(raw).expect("decode telemetry with train_stats");
    assert_eq!(tp.train_stats.mobs_killed, 104);
    assert_eq!(tp.train_stats.mob_lasthits, 106);
    assert_eq!(tp.train_stats.one_shot_kills, 14);
    assert_eq!(tp.train_stats.effective_cd_ms, 600);
    assert_eq!(tp.train_stats.mob_breakdown.len(), 1);
    assert_eq!(tp.train_stats.mob_breakdown[0].name, "Heo rừng");

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn windt_per_account_stage_overrides_and_stale_done_reconciliation() {
    let dir = temp_data_dir("windt_assign_reconcile");
    let store = Store::new(dir.clone()).expect("init store");

    // 1. Seed accounts finished under Stage 1 (NV #20.0 @ 9.5M SM) and one >= 15M SM
    let a_low = Account {
        id: "wdt_low".into(),
        username: "u_low".into(),
        server_id: "super3".into(),
        profile_id: "windt_profile".into(),
        reached_task: 20,
        reached_task_index: 0,
        reached_power: 9_503_175,
        done: true,
        done_reason: "Đạt mốc windt_nv17 — SM=9503175".into(),
        ..Default::default()
    };
    let a_high = Account {
        id: "wdt_high".into(),
        username: "u_high".into(),
        server_id: "super3".into(),
        profile_id: "windt_profile".into(),
        reached_task: 20,
        reached_task_index: 1,
        reached_power: 16_000_000,
        done: true,
        done_reason: "Hoàn thành NV #20.0 (15M)".into(),
        ..Default::default()
    };
    let a_pin_s1 = Account {
        id: "wdt_s1".into(),
        username: "u_s1".into(),
        server_id: "super3".into(),
        profile_id: "windt_profile".into(),
        windt_stage_override: "nv19_done".into(),
        reached_task: 20,
        reached_power: 9_000_000,
        done: true,
        done_reason: "Xong NV#19".into(),
        map_id: 19,
        zone_mode: "fixed".into(),
        zone_id: 7,
        ..Default::default()
    };
    store.save_windt_accounts(vec![a_low, a_high, a_pin_s1]).unwrap();

    // 2. Upgrade global Win DT stage to Stage 2 (nv20_15m) -> reconcile MUST re-open a_low (<15M),
    //    keep a_high (>=15M) done, and keep a_pin_s1 (pinned to Stage 1) done!
    let mut cfg = WinDtConfig::default();
    cfg.target_stage = "nv20_15m".into();
    cfg.target_power_enabled = true;
    cfg.target_power = 15_000_000;
    let saved = store.save_windt_config(cfg).unwrap();
    let (reopened, promoted) = store.reconcile_windt_done_flags(&saved).unwrap();
    assert_eq!((reopened, promoted), (1, 0), "only wdt_low (<15M) should reopen");

    let low_after = store.get_windt_account_by_id("wdt_low").unwrap();
    assert!(!low_after.done && low_after.done_reason.is_empty());
    assert!(store.get_windt_account_by_id("wdt_high").unwrap().done);
    let pin_after = store.get_windt_account_by_id("wdt_s1").unwrap();
    assert!(pin_after.done, "account pinned to nv19_done must stay done even when global is 15M");

    // 3. Per-account profile resolution: stage override, custom SM, map, fixed zone, ĐHVT role
    let prof_pin = saved.to_farm_profile_for_account(&[], Some(&pin_after));
    assert_eq!(prof_pin.target_task_id, 20);
    assert_eq!(prof_pin.target_power, 0);
    assert_eq!(prof_pin.farm_map_id, 19);
    assert_eq!(prof_pin.zone_strategy, "fixed");
    assert_eq!(prof_pin.fixed_zone_id, 7);

    let mut dhvt_acc = low_after.clone();
    dhvt_acc.windt_stage_override = "nv20_dhvt".into();
    dhvt_acc.target_power_override = 20_000_000;
    dhvt_acc.dhvt_role = "feeder".into();
    let prof_dhvt = saved.to_farm_profile_for_account(&[], Some(&dhvt_acc));
    assert_eq!(prof_dhvt.target_task_id, 21);
    assert_eq!(prof_dhvt.target_power, 20_000_000);
    assert_eq!(prof_dhvt.dhvt_role, "feeder");
    assert!(saved.is_dhvt_stage_for_account(Some(&dhvt_acc)));
    assert!(!saved.is_dhvt_stage_for_account(Some(&pin_after)));

    // 4. Reload from disk with a stale done=true @ 8.9M under nv20_15m MUST auto-reconcile on load!
    store.mutate_windt_accounts(|list| {
        if let Some(a) = list.iter_mut().find(|x| x.id == "wdt_low") {
            a.done = true;
            a.done_reason = "stale".into();
            return true;
        }
        false
    }).unwrap();
    drop(store);
    let reloaded = Store::new(dir.clone()).expect("reload store");
    let low_reloaded = reloaded.get_windt_account_by_id("wdt_low").unwrap();
    assert!(!low_reloaded.done, "Store::load_windt_locked must auto-reopen stale done accounts");

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn windt_bulk_assign_and_update_rpc_reopen_and_persist() {
    use crate::app::App;

    let base = temp_data_dir("windt_rpc_bulk");
    let app = App::new(base.clone()).expect("init app");
    app.store.save_windt_accounts(vec![Account {
        id: "wdt_rpc1".into(),
        username: "rpc_acc1".into(),
        server_id: "super3".into(),
        profile_id: "windt_profile".into(),
        reached_task: 20,
        reached_power: 12_000_000,
        done: true,
        done_reason: "old done".into(),
        ..Default::default()
    }]).unwrap();

    // Assign Stage 3 ĐHVT + 25M SM + feeder role + Map 27 + fixed zone 4 via BulkAssignWinDtAccounts
    let res = app
        .dispatch_v320_api(
            "BulkAssignWinDtAccounts",
            &[serde_json::json!({
                "ids": ["wdt_rpc1"],
                "set_stage": true,
                "windt_stage_override": "nv20_dhvt",
                "set_target_power": true,
                "target_power_override": 25000000,
                "set_dhvt_role": true,
                "dhvt_role": "feeder",
                "set_map": true,
                "map_id": 27,
                "set_zone": true,
                "zone_mode": "fixed",
                "zone_id": 4,
                "set_tag": true,
                "tag": "Lo-DHVT"
            })],
        )
        .await
        .expect("BulkAssignWinDtAccounts ok")
        .expect("result json");
    assert_eq!(res["updated"], 1);
    assert_eq!(res["reopened"], 1);

    let got = app.store.get_windt_account_by_id("wdt_rpc1").unwrap();
    assert_eq!(got.windt_stage_override, "nv20_dhvt");
    assert_eq!(got.target_power_override, 25_000_000);
    assert_eq!(got.dhvt_role, "feeder");
    assert_eq!(got.map_id, 27);
    assert_eq!(got.zone_mode, "fixed");
    assert_eq!(got.zone_id, 4);
    assert_eq!(got.tag, "Lo-DHVT");
    assert!(!got.done, "upgrading stage/SM via BulkAssign must reopen stale done");

    // UpdateWinDtAccount clears override back to inherit global + sets custom proxy fail-closed validation
    let mut upd = got.clone();
    upd.windt_stage_override = "nv19_done".into();
    upd.target_power_override = 0;
    upd.dhvt_role = "fighter".into();
    app.dispatch_v320_api("UpdateWinDtAccount", &[serde_json::to_value(&upd).unwrap()])
        .await
        .expect("UpdateWinDtAccount ok");
    let got2 = app.store.get_windt_account_by_id("wdt_rpc1").unwrap();
    assert_eq!(got2.windt_stage_override, "nv19_done");
    assert_eq!(got2.dhvt_role, "fighter");

    let _ = std::fs::remove_dir_all(&base);
}

#[tokio::test]
async fn windt_auto_advance_stage_retroactive_live_idempotent_and_cap_guard() {
    use crate::app::App;
    use crate::hub::{EventPayload, TelemetryPayload};
    use crate::manager::windt_dhvt::is_account_at_nv20_dhvt;

    let base = temp_data_dir("windt_auto_adv");
    let app = App::new(base.clone()).expect("init app");
    app.store.save_windt_accounts(vec![
        // A: Mirrors 167 real accounts DONE at Stage 2 (nv20_15m, pow_ov=15M, task=20.0, 15.2M SM)
        Account {
            id: "wdt_a".into(), username: "acc_a".into(), server_id: "super3".into(),
            profile_id: "windt_profile".into(), windt_stage_override: "nv20_15m".into(),
            target_power_override: 15_000_000, reached_task: 20, reached_task_index: 0,
            reached_power: 15_200_000, done: true, done_reason: "Xong 15M".into(), ..Default::default()
        },
        // B: Done at Stage 1 with 9M SM -> must advance 1 step to Stage 2 (NOT skip to Stage 3!)
        Account {
            id: "wdt_b".into(), username: "acc_b".into(), server_id: "super3".into(),
            profile_id: "windt_profile".into(), windt_stage_override: "nv19_done".into(),
            reached_task: 20, reached_power: 9_000_000, done: true, ..Default::default()
        },
        // C: Done at Stage 1 with 16.5M SM -> multi-hop straight to Stage 3 ĐHVT
        Account {
            id: "wdt_c".into(), username: "acc_c".into(), server_id: "super3".into(),
            profile_id: "windt_profile".into(), windt_stage_override: "nv19_done".into(),
            reached_task: 20, reached_power: 16_500_000, done: true, ..Default::default()
        },
        // D: Already finished Stage 3 ĐHVT (NV#21) -> hits cap nv20_dhvt, stays done=true!
        Account {
            id: "wdt_d".into(), username: "acc_d".into(), server_id: "super3".into(),
            profile_id: "windt_profile".into(), windt_stage_override: "nv20_dhvt".into(),
            reached_task: 21, reached_power: 19_000_000, done: true, ..Default::default()
        },
        // E: Still farming Stage 2 (12M SM, NV#19) -> untouched until live completion
        Account {
            id: "wdt_e".into(), username: "acc_e".into(), server_id: "super3".into(),
            profile_id: "windt_profile".into(), windt_stage_override: "nv20_15m".into(),
            target_power_override: 15_000_000, reached_task: 19, reached_power: 12_000_000,
            done: false, ..Default::default()
        },
    ]).unwrap();

    // 1. Toggle auto_advance_stage ON via SaveWinDtConfig (cap = nv20_dhvt) -> retroactive promotion!
    let mut cfg = app.store.get_windt_config();
    cfg.target_stage = "nv20_15m".into();
    cfg.auto_advance_stage = true;
    cfg.auto_advance_max_stage = "nv20_dhvt".into();
    app.dispatch_v320_api("SaveWinDtConfig", &[serde_json::to_value(&cfg).unwrap()])
        .await
        .expect("SaveWinDtConfig ok");

    let a = app.store.get_windt_account_by_id("wdt_a").unwrap();
    assert_eq!(a.windt_stage_override, "nv20_dhvt");
    assert_eq!(a.target_power_override, 0);
    assert!(!a.done, "Stage 2 done acc must be promoted to Stage 3 and reopened");
    assert!(is_account_at_nv20_dhvt(&a, None), "20.0 >= 15M must qualify for smart ĐHVT sleep immediately");

    let b = app.store.get_windt_account_by_id("wdt_b").unwrap();
    assert_eq!(b.windt_stage_override, "nv20_15m");
    assert!(!b.done);

    let c = app.store.get_windt_account_by_id("wdt_c").unwrap();
    assert_eq!(c.windt_stage_override, "nv20_dhvt");
    assert!(!c.done);

    let d = app.store.get_windt_account_by_id("wdt_d").unwrap();
    assert_eq!(d.windt_stage_override, "nv20_dhvt");
    assert!(d.done, "Account at cap nv20_dhvt with NV#21 must stay DONE");

    let e0 = app.store.get_windt_account_by_id("wdt_e").unwrap();
    assert_eq!(e0.windt_stage_override, "nv20_15m");
    assert!(!e0.done);

    // 2. Live paired completion: telemetry(DONE) followed immediately by milestone_done event!
    {
        let mut live = app.mgr.windt_state.lock().unwrap();
        live.desired_running.insert("wdt_e".into());
    }
    let mut tele = TelemetryPayload::default();
    tele.char_name = "acc_e_char".into();
    tele.gender = 2;
    tele.power = 15_100_000;
    tele.task_id = 20;
    tele.task_index = 1;
    tele.fsm_state = "DONE".into();
    app.mgr.handle_windt_telemetry("wdt_e", tele);
    app.mgr.handle_windt_event(
        "wdt_e",
        &EventPayload {
            kind: "milestone_done".into(),
            message: "Đạt mốc Win DT · NV#20 15M — SM=15100000 | NV#20.1: ĐHVT".into(),
            item: None,
        },
    );
    let e1 = app.store.get_windt_account_by_id("wdt_e").unwrap();
    assert_eq!(e1.windt_stage_override, "nv20_dhvt", "Live completion must promote Stage 2 -> Stage 3 once");
    assert_eq!(e1.target_power_override, 0);
    assert!(!e1.done, "Paired milestone_done event must NOT overwrite promoted acc back to done=true");

    // 3. When acc_e later finishes Stage 3 (NV#21) -> hits cap nv20_dhvt and marks done=true!
    app.mgr.handle_windt_event(
        "wdt_e",
        &EventPayload {
            kind: "milestone_done".into(),
            message: "Đạt mốc Win DT · NV#20 ĐHVT — SM=18500000 | NV#21.0: Trung Úy Trắng".into(),
            item: None,
        },
    );
    let e2 = app.store.get_windt_account_by_id("wdt_e").unwrap();
    assert!(e2.done, "Completing cap stage nv20_dhvt must mark done=true");
    assert_eq!(e2.reached_task, 21);

    // 4. Reload from disk confirms full persistence
    let reloaded = Store::new(base.join("data")).expect("reload store");
    let rcfg = reloaded.get_windt_config();
    assert!(rcfg.auto_advance_stage);
    assert_eq!(rcfg.auto_advance_max_stage, "nv20_dhvt");
    assert_eq!(reloaded.get_windt_account_by_id("wdt_a").unwrap().windt_stage_override, "nv20_dhvt");

    let _ = std::fs::remove_dir_all(&base);
}
