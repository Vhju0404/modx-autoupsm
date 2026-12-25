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
        username: "0202013011".into(),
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
