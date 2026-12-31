use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::model::Account;

static SEQ: AtomicU64 = AtomicU64::new(1);

fn temp_test_dir(tag: &str) -> PathBuf {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let p = std::env::temp_dir().join(format!(
        "modx_qltk_wdl_{}_{}_{}",
        tag,
        std::process::id(),
        n
    ));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).expect("create temp test dir");
    p
}

#[tokio::test]
async fn windt_telemetry_done_never_deadlocks_store_rwlock() {
    use crate::app::App;
    use crate::hub::TelemetryPayload;
    use std::time::Duration;

    let base = temp_test_dir("windt_done_no_deadlock");
    let app = App::new(base.clone()).expect("init app");
    app.store
        .save_windt_accounts(vec![Account {
            id: "wdt_dl1".into(),
            username: "dl_acc1".into(),
            server_id: "super3".into(),
            profile_id: "windt_profile".into(),
            reached_task: 20,
            reached_power: 14_900_000,
            done: false,
            ..Default::default()
        }])
        .unwrap();

    {
        let mut live = app.mgr.windt_state.lock().unwrap();
        live.desired_running.insert("wdt_dl1".into());
    }

    // Regression: previously `handle_windt_telemetry` called `store.get_windt_config()`
    // INSIDE `store.mutate_windt_accounts` -> guaranteed same-thread RwLock write->read deadlock!
    let mgr = app.mgr.clone();
    let res = tokio::time::timeout(
        Duration::from_secs(3),
        tokio::task::spawn_blocking(move || {
            mgr.handle_windt_telemetry(
                "wdt_dl1",
                TelemetryPayload {
                    char_name: "TestWinDT".into(),
                    gender: 0,
                    map_id: 27,
                    zone_id: 3,
                    power: 15_200_000,
                    task_id: 20,
                    task_index: 1,
                    fsm_state: "DONE".into(),
                    status_text: "Đạt 15M SM".into(),
                    ..Default::default()
                },
            );
        }),
    )
    .await;
    assert!(res.is_ok(), "handle_windt_telemetry(DONE) MUST NOT deadlock Store.inner");

    let acc = app.store.get_windt_account_by_id("wdt_dl1").unwrap();
    assert!(acc.done, "account must be marked done");
    assert_eq!(acc.reached_power, 15_200_000);
    assert!(
        acc.done_reason.contains("Hoàn thành"),
        "expected done_reason with stage label, got: {}",
        acc.done_reason
    );
    let snap = app.get_live_snapshot();
    assert_eq!(snap.windt.summary.done, 1);

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn windt_telemetry_throttles_small_power_writes_but_keeps_live_runtime() {
    use crate::app::App;
    use crate::hub::TelemetryPayload;

    let base = temp_test_dir("windt_power_throttle");
    let app = App::new(base.clone()).expect("init app");
    app.store
        .save_windt_accounts(vec![Account {
            id: "wdt_thr1".into(),
            username: "thr_acc1".into(),
            server_id: "super3".into(),
            profile_id: "windt_profile".into(),
            reached_task: 19,
            reached_power: 1_000_000,
            ..Default::default()
        }])
        .unwrap();
    {
        let mut live = app.mgr.windt_state.lock().unwrap();
        live.desired_running.insert("wdt_thr1".into());
    }

    app.mgr.handle_windt_telemetry(
        "wdt_thr1",
        TelemetryPayload {
            char_name: "ThrChar".into(),
            power: 1_005_000,
            task_id: 19,
            fsm_state: "FARM".into(),
            ..Default::default()
        },
    );
    assert_eq!(
        app.mgr.windt_state.lock().unwrap().runtimes["wdt_thr1"].power,
        1_005_000
    );
    assert_eq!(
        app.store.get_windt_account_by_id("wdt_thr1").unwrap().reached_power,
        1_000_000
    );

    app.mgr.handle_windt_telemetry(
        "wdt_thr1",
        TelemetryPayload {
            char_name: "ThrChar".into(),
            power: 1_300_000,
            task_id: 19,
            fsm_state: "FARM".into(),
            ..Default::default()
        },
    );
    assert_eq!(
        app.store.get_windt_account_by_id("wdt_thr1").unwrap().reached_power,
        1_300_000
    );

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn grid_layout_uniform_outer_cells_zero_overlap_for_30_windows() {
    use crate::viewer_proc::parse_window_sort_key;
    use crate::win32::util::{compute_grid_rects, compute_outer_window_size};
    use crate::win32::RECT;

    let (ow, oh) = compute_outer_window_size(180, 120);
    assert!(ow >= 188, "outer width must include window borders, got {}", ow);
    assert!(oh >= 145, "outer height must include titlebar, got {}", oh);

    let wa = RECT { left: 0, top: 0, right: 1920, bottom: 1032 };
    let rects = compute_grid_rects(wa, 30, ow, oh);
    assert_eq!(rects.len(), 30);
    for (i, &(x, y, w, h)) in rects.iter().enumerate() {
        assert_eq!((w, h), (ow, oh), "tile {} must have uniform outer size", i);
        assert!(x >= wa.left && x + w <= wa.right, "tile {} X out of work area: {}+{}", i, x, w);
        assert!(y >= wa.top && y + h <= wa.bottom, "tile {} Y out of work area: {}+{}", i, y, h);
    }
    for i in 0..rects.len() {
        for j in (i + 1)..rects.len() {
            let (ax, ay, aw, ah) = rects[i];
            let (bx, by, bw, bh) = rects[j];
            let overlap = ax < bx + bw && ax + aw > bx && ay < by + bh && ay + ah > by;
            assert!(
                !overlap,
                "tiles {} ({:?}) and {} ({:?}) MUST NOT overlap",
                i, rects[i], j, rects[j]
            );
        }
    }

    assert!(parse_window_sort_key("2 | a | SV1") < parse_window_sort_key("10 | b | SV1"));
    assert!(parse_window_sort_key("30 | a | SV1") < parse_window_sort_key("1 | b | SV1 | WinDT"));
    assert!(parse_window_sort_key("1 | a | SV1 | WinDT") < parse_window_sort_key("1 | b | SV1 | Học Skill"));
}

#[cfg(windows)]
#[test]
fn live_win32_arrange_grid_places_real_windows_without_overlap() {
    use crate::win32::util::{arrange_grid_with_options, compute_outer_window_size};
    use crate::win32::{
        to_wide_null, CreateWindowExW, DestroyWindow, GetModuleHandleW, GetWindowRect, ShowWindow,
        RECT,
    };

    let (ow, oh) = compute_outer_window_size(180, 120);
    let cls = to_wide_null("STATIC");
    let mut hwnds = Vec::new();
    unsafe {
        let h_inst = GetModuleHandleW(std::ptr::null());
        for i in 0..6 {
            let title = to_wide_null(&format!("{} | TestGrid | WinDT", i + 1));
            let h = CreateWindowExW(
                0,
                cls.as_ptr(),
                title.as_ptr(),
                0x00CF_0000,
                500,
                300,
                260,
                210,
                0,
                0,
                h_inst,
                std::ptr::null(),
            );
            assert_ne!(h, 0, "CreateWindowExW failed for test window {}", i);
            ShowWindow(h, 4);
            hwnds.push(h as usize);
        }

        arrange_grid_with_options(&hwnds, 180, 120, false);

        let mut placed = Vec::new();
        for &h in &hwnds {
            let mut rc = RECT::default();
            assert_ne!(GetWindowRect(h as isize, &mut rc), 0);
            placed.push((rc.left, rc.top, rc.right - rc.left, rc.bottom - rc.top));
        }

        for &h in &hwnds {
            DestroyWindow(h as isize);
        }

        assert_eq!(placed.len(), 6);
        for (i, &(x, y, w, h)) in placed.iter().enumerate() {
            assert_eq!(
                (w, h),
                (ow, oh),
                "window {} must snap to exact outer size {}x{}, got {}x{}",
                i, ow, oh, w, h
            );
            if i > 0 {
                let (px, py, pw, _) = placed[i - 1];
                assert!(
                    (y == py && x == px + pw) || y > py,
                    "window {} ({:?}) must follow window {} ({:?}) cleanly with 0 overlap",
                    i, placed[i], i - 1, placed[i - 1]
                );
            }
        }
    }
}

#[test]
fn relay_timeout_preserves_want_viewer_while_user_close_clears_it() {
    use crate::app::App;

    let base = temp_test_dir("relay_timeout_keep_want");
    let app = App::new(base.clone()).expect("init app");
    app.mgr.set_want_viewer("wdt_r1", true);
    app.mgr.set_want_viewer("wdt_r2", true);

    // Timeout before attach MUST preserve want_viewer so telemetry retries opening the window
    app.mgr.handle_relay_timeout("wdt_r1");
    assert!(
        app.mgr.wants_viewer("wdt_r1"),
        "relay_timeout must preserve want_viewer=true"
    );

    // Explicit detach (user clicked X, not reconnecting) MUST clear want_viewer
    app.mgr.handle_relay_detached("wdt_r2");
    assert!(
        !app.mgr.wants_viewer("wdt_r2"),
        "handle_relay_detached must clear want_viewer=false"
    );

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn windt_milestone_done_event_parses_exact_sm_so_restart_never_reopens_done() {
    use crate::app::App;
    use crate::hub::EventPayload;
    use crate::store::Store;

    let base = temp_test_dir("windt_milestone_exact_sm");
    let app = App::new(base.clone()).expect("init app");
    app.store
        .save_windt_accounts(vec![Account {
            id: "wdt_ms1".into(),
            username: "ms_acc1".into(),
            server_id: "super3".into(),
            profile_id: "windt_profile".into(),
            reached_task: 20,
            reached_power: 14_998_786,
            done: false,
            ..Default::default()
        }])
        .unwrap();
    {
        let mut live = app.mgr.windt_state.lock().unwrap();
        let rt = live.runtimes.entry("wdt_ms1".into()).or_default();
        rt.power = 14_998_786;
        rt.task_id = 20;
        rt.task_index = 0;
    }

    // Event arrives 1 tick ahead of telemetry with stale rt.power=14,998,786 but SM=15000414 in message
    let rt_tokio = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    rt_tokio.block_on(async {
        app.mgr.handle_windt_event(
            "wdt_ms1",
            &EventPayload {
                kind: "milestone_done".into(),
                message: "Đạt mốc Win DT · NV#20 15M — SM=15000414 | NV#20.1: Đại hội võ thuật (0/3)".into(),
                item: None,
            },
        );
    });

    let acc = app.store.get_windt_account_by_id("wdt_ms1").unwrap();
    assert!(acc.done);
    assert_eq!(acc.reached_power, 15_000_414);
    assert_eq!(acc.reached_task, 20);
    assert_eq!(acc.reached_task_index, 1);

    // Reload from disk: MUST stay done=true (never reopened by reconcile_windt_done_with_config_locked!)
    let reloaded = Store::new(base.join("data")).expect("reload store");
    let acc2 = reloaded.get_windt_account_by_id("wdt_ms1").unwrap();
    assert!(acc2.done, "reloaded account with SM=15000414 must stay done=true");
    assert_eq!(acc2.reached_power, 15_000_414);

    let _ = std::fs::remove_dir_all(&base);
}
