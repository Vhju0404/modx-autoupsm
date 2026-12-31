#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![allow(non_snake_case)]

pub mod account_parser;
pub mod app;
pub mod captcha;
pub mod fresh_dns;
pub mod hub;
pub mod loot;
pub mod manager;
pub mod model;
pub mod notify;
pub mod proxy;
pub mod shard_pool;
pub mod store;
pub mod updater;
pub mod viewer_proc;
pub mod win32;
pub mod winhttp;

#[cfg(test)]
mod cross_tests;
#[cfg(test)]
mod v320_qltk_tests;
#[cfg(test)]
mod windt_stage4_tests;
#[cfg(test)]
mod window_deadlock_tests;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use crate::app::http_server::start_http_server;
use crate::app::App;
use crate::store::layout::{tray_tooltip_text, APP_ICON_BYTES};
use crate::win32::dashboard::{
    close_native_dashboard, show_native_dashboard, start_native_dashboard, NativeDashboardConfig,
};
use crate::win32::tray::{request_tray_quit, run_tray_loop, TrayCallbacks};
use crate::win32::util::{acquire_single_instance, open_app_window, release_single_instance};

pub fn resolve_base_dir() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            if dir.join("game").is_dir() || dir.join("data").is_dir() {
                return dir.to_path_buf();
            }
            // During dev: target/release/ModX_HTeam_AutoUpSM.exe -> repo root
            if let Some(p1) = dir.parent() {
                if let Some(p2) = p1.parent() {
                    if p2.join("game").is_dir() || p2.join("data").is_dir() {
                        return p2.to_path_buf();
                    }
                }
            }
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

fn read_saved_ui_port(base_dir: &Path) -> u16 {
    let p = base_dir.join("data").join("settings.json");
    if let Ok(bytes) = std::fs::read(p) {
        if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&bytes) {
            if let Some(port) = v.get("ui_port").and_then(|x| x.as_u64()) {
                if (1024..=65535).contains(&port) {
                    return port as u16;
                }
            }
        }
    }
    20279
}

fn install_panic_hook(base_dir: &Path) {
    let log_dir = base_dir.join("logs");
    let _ = std::fs::create_dir_all(&log_dir);
    let panic_path = log_dir.join("qltk_panic.log");
    std::panic::set_hook(Box::new(move |info| {
        let msg = format!(
            "[{}] PANIC: {}\n",
            crate::model::now_unix_ms(),
            info
        );
        let _ = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&panic_path)
            .and_then(|mut f| std::io::Write::write_all(&mut f, msg.as_bytes()));
    }));
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut minimized = false;
    let mut open_web_on_start = false;
    let mut custom_base_dir: Option<PathBuf> = None;
    let mut custom_port: Option<u16> = None;
    let mut smoke_only = false;

    let mut i = 0;
    while i < args.len() {
        let a = args[i].trim().to_ascii_lowercase();
        if a == "--minimized" || a == "-minimized" || a == "--tray" {
            minimized = true;
        } else if a == "--web" || a == "-web" {
            open_web_on_start = true;
        } else if a == "--smoke" {
            smoke_only = true;
        } else if a == "--base-dir" && i + 1 < args.len() {
            custom_base_dir = Some(PathBuf::from(&args[i + 1]));
            i += 1;
        } else if a == "--port" && i + 1 < args.len() {
            if let Ok(p) = args[i + 1].parse::<u16>() {
                custom_port = Some(p);
            }
            i += 1;
        }
        i += 1;
    }

    let base_dir = custom_base_dir.clone().unwrap_or_else(resolve_base_dir);
    install_panic_hook(&base_dir);

    let preferred_port = custom_port.unwrap_or_else(|| read_saved_ui_port(&base_dir));

    // Only enforce global single-instance mutex when running in default base_dir mode
    let h_mutex = if custom_base_dir.is_none() && !smoke_only {
        let (h, acquired) = acquire_single_instance(r"Local\ModXHTeamAutoUpSM_Instance");
        if !acquired {
            if !minimized {
                open_app_window(&format!("http://127.0.0.1:{}", preferred_port));
            }
            return;
        }
        h
    } else {
        0
    };

    let workers = std::thread::available_parallelism()
        .map(|n| n.get().clamp(6, 12))
        .unwrap_or(6);
    let rt = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .worker_threads(workers)
        .thread_name("qltk-tokio")
        .build()
    {
        Ok(r) => Arc::new(r),
        Err(e) => {
            eprintln!("Tokio runtime init failed: {}", e);
            release_single_instance(h_mutex);
            return;
        }
    };

    let app = match App::new(base_dir.clone()) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("App init failed: {}", e);
            release_single_instance(h_mutex);
            return;
        }
    };

    if let Err(e) = rt.block_on(app.startup()) {
        eprintln!("App startup failed: {}", e);
        release_single_instance(h_mutex);
        return;
    }

    let icon_path = app.store.runtime_dir().join("app.ico");
    if !APP_ICON_BYTES.is_empty() {
        let _ = std::fs::write(&icon_path, APP_ICON_BYTES);
    }

    let ui_port = custom_port.unwrap_or_else(|| {
        let p = app.store.get_settings().ui_port;
        if (1024..=65535).contains(&p) {
            p as u16
        } else {
            20279
        }
    });

    let actual_port = match rt.block_on(start_http_server(app.clone(), ui_port)) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("{}", e);
            rt.block_on(app.shutdown());
            release_single_instance(h_mutex);
            return;
        }
    };

    if smoke_only {
        // Quick self-verify mode: verify bootstrap + hub + HTTP bind then exit cleanly
        let boot = app.get_bootstrap();
        println!(
            "SMOKE_OK port={} accounts={} profiles={} servers={}",
            actual_port,
            boot.rows.len(),
            boot.profiles.len(),
            boot.servers.len()
        );
        rt.block_on(app.shutdown());
        release_single_instance(h_mutex);
        return;
    }

    let ui_url = format!("http://127.0.0.1:{}", actual_port);

    // Handle Ctrl+C gracefully
    rt.spawn(async {
        if tokio::signal::ctrl_c().await.is_ok() {
            request_tray_quit();
        }
    });

    // Launch Native Win32 Dashboard
    let app_snap = app.clone();
    let app_sv = app.clone();
    let rt_sv = rt.clone();
    let app_sh = app.clone();
    let rt_sh = rt.clone();
    let app_st = app.clone();
    let rt_st = rt.clone();
    let app_ar = app.clone();
    let rt_ar = rt.clone();
    let app_fl = app.clone();
    let rt_fl = rt.clone();
    let app_ec = app.clone();
    let rt_ec = rt.clone();
    let app_pk = app.clone();
    let rt_pk = rt.clone();
    let url_dash = ui_url.clone();

    start_native_dashboard(NativeDashboardConfig {
        title: "MOD X · H TEAM — Auto Up SM (Full Rust Win32 · Siêu Nhẹ)".to_string(),
        icon_path: icon_path.to_string_lossy().to_string(),
        start_minimized: minimized || open_web_on_start,
        get_snapshot: Arc::new(move || app_snap.build_native_dashboard_snapshot()),
        on_start_visible: Arc::new(move |ids| {
            let a = app_sv.clone();
            rt_sv.spawn(async move {
                a.mgr.start_visible(&ids).await;
            });
        }),
        on_start_headless: Arc::new(move |ids| {
            let a = app_sh.clone();
            rt_sh.spawn(async move {
                a.mgr.start_headless(&ids).await;
            });
        }),
        on_stop: Arc::new(move |ids| {
            let a = app_st.clone();
            rt_st.spawn(async move {
                a.mgr.stop_accounts(&ids).await;
            });
        }),
        on_arrange: Arc::new(move || {
            let a = app_ar.clone();
            rt_ar.spawn_blocking(move || {
                a.mgr.arrange_all_windows();
            });
        }),
        on_set_flag: Arc::new(move |ids, flag| {
            let a = app_fl.clone();
            rt_fl.spawn(async move {
                a.api_send_hot_command(&ids, "set_flag", &flag.to_string());
            });
        }),
        on_set_eco: Arc::new(move |ids, mode| {
            let a = app_ec.clone();
            rt_ec.spawn(async move {
                a.api_send_hot_command(&ids, "set_eco_mode", &mode);
            });
        }),
        on_peek_or_focus: Arc::new(move |id| {
            let a = app_pk.clone();
            rt_pk.spawn(async move {
                a.peek_or_focus_account(&id).await;
            });
        }),
        on_open_web_ui: Arc::new(move || {
            open_app_window(&url_dash);
        }),
    });

    if open_web_on_start && !minimized {
        let url_open = ui_url.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(220));
            open_app_window(&url_open);
        });
    }

    let url_tray = ui_url.clone();
    let app_stop = app.clone();
    let rt_stop = rt.clone();
    let app_upd = app.clone();
    let rt_upd = rt.clone();
    let app_quit = app.clone();
    let rt_quit = rt.clone();

    // Background startup update check (non-blocking, caches metadata for Web QLTK & logs if newer v3+ exists)
    let app_bg_upd = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(1600));
        let st = crate::updater::check_update_status(&app_bg_upd.base_dir);
        if st.has_update {
            app_bg_upd.mgr.add_log(
                "info",
                "Updater",
                &format!(
                    "🚀 Đã có bản cập nhật mới {} (đang dùng {}) — bấm ⬆ Cập nhật hoặc chạy update.exe (giữ nguyên 100% data)!",
                    st.latest_tag, st.current_version
                ),
            );
        }
        *app_bg_upd.cached_update.lock().unwrap_or_else(|e| e.into_inner()) = Some(st);
    });

    run_tray_loop(TrayCallbacks {
        tooltip: tray_tooltip_text(actual_port as i32),
        open_ui_label: "Mở Bảng QLTK Full Rust (~8MB RAM)".to_string(),
        icon_path: icon_path.to_string_lossy().to_string(),
        on_open_ui: Arc::new(show_native_dashboard),
        on_open_web_ui: Some(Arc::new(move || open_app_window(&url_tray))),
        on_check_update: Some(Arc::new(move || {
            let a = app_upd.clone();
            let r = rt_upd.clone();
            std::thread::spawn(move || {
                let st = crate::updater::check_update_status(&a.base_dir);
                *a.cached_update.lock().unwrap_or_else(|e| e.into_inner()) = Some(st.clone());
                if st.has_update && st.has_updater_exe {
                    r.block_on(async {
                        a.mgr.set_auto_running_with_mode(false, "");
                        a.mgr.stop_all_tabs().await;
                    });
                    if crate::updater::spawn_updater_detached(&a.base_dir, &st.download_url, &st.latest_tag).is_ok() {
                        request_tray_quit();
                    }
                }
            });
        })),
        on_stop_all: Arc::new(move || {
            let a = app_stop.clone();
            rt_stop.spawn(async move {
                a.mgr.set_auto_running_with_mode(false, "");
                a.mgr.stop_all_tabs().await;
            });
        }),
        on_quit: Arc::new(move || {
            close_native_dashboard();
            rt_quit.block_on(app_quit.shutdown());
        }),
    });

    release_single_instance(h_mutex);
}
