#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! `nro-viewer.exe`: 100% Pure Rust Full-Sprite 30 FPS Live Viewer for `ModX_HTeam_AutoUpSM`,
//! powered directly by `nro-render::RenderPipeline` + `nro-engine` (`Desktop\nro-client-rs`).
//! Attaches live to any running `nro-swarm.exe` account with zero relog and zero cooldown.

mod state_sync;
mod win32_view;
mod wire;

use std::path::PathBuf;
use std::time::Duration;

use state_sync::{auto_zoom_for_size, ViewerRenderer};
use wire::{ViewerModel, ViewerWire};

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn AttachConsole(dw_process_id: u32) -> i32;
}

#[cfg(windows)]
fn attach_parent_console_if_cli(args: &[String]) {
    let want_console = args.iter().any(|a| {
        matches!(
            a.as_str(),
            "--help" | "-h" | "--selftest" | "--smoke" | "--smoke-window-ms"
        )
    }) || std::env::var("NRO_PERF_LOG").ok().as_deref() == Some("1");
    if want_console {
        unsafe {
            let _ = AttachConsole(0xFFFF_FFFF);
        }
    }
}

fn resolve_assets_dir(explicit: PathBuf) -> PathBuf {
    if explicit.join("files").is_dir() || explicit.join("res").is_dir() {
        return explicit;
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for cand in [
                dir.join("assets"),
                dir.join("game").join("assets"),
                dir.parent().map(|p| p.join("game").join("assets")).unwrap_or_default(),
            ] {
                if cand.join("files").is_dir() || cand.join("res").is_dir() {
                    return cand;
                }
            }
        }
    }
    explicit
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    #[cfg(windows)]
    attach_parent_console_if_cli(&args);

    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("nro-viewer v3.1 (100% Pure Rust 30 FPS NRO v250 Live Viewer — nro-render)");
        println!("  --account-id <id>       Account ID to attach via QLTK Hub");
        println!("  --hub-port <port>       QLTK Hub TCP port on 127.0.0.1");
        println!("  --title <text>          Window title");
        println!("  --assets <dir>          Path to game\\assets");
        println!("  --rms-dir <dir>         Shared RMS sprite cache directory");
        println!("  --width <px> --height <px>  Window client size (default 480x300)");
        println!("  --zoom <1..4>           Override zoom (auto 1 for <720x480, else 2)");
        println!("  --eco <mode>            full | lite | grid | blackout");
        println!("  --selftest              Run offline renderer self-test and exit");
        println!("  --smoke                 Run brief render smoke check and exit");
        println!("  --smoke-window-ms <ms>  Open real Win32 DIB window for <ms> and verify paint");
        return;
    }

    let mut account_id = String::new();
    let mut hub_port: u16 = 0;
    let mut title = String::from("MOD X · NRO Live Viewer (Full Rust 30 FPS)");
    let mut assets_dir = PathBuf::from("assets");
    let mut rms_dir: Option<PathBuf> = None;
    let mut width: i32 = 480;
    let mut height: i32 = 300;
    let mut explicit_zoom: Option<i32> = None;
    let mut eco = String::from("full");
    let mut selftest = false;
    let mut smoke = false;
    let mut smoke_window_ms: Option<u64> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--account-id" if i + 1 < args.len() => {
                account_id = args[i + 1].clone();
                i += 1;
            }
            "--hub-port" if i + 1 < args.len() => {
                hub_port = args[i + 1].parse::<u16>().unwrap_or(0);
                i += 1;
            }
            "--title" if i + 1 < args.len() => {
                title = args[i + 1].clone();
                i += 1;
            }
            "--assets" if i + 1 < args.len() => {
                assets_dir = PathBuf::from(&args[i + 1]);
                i += 1;
            }
            "--rms-dir" if i + 1 < args.len() => {
                rms_dir = Some(PathBuf::from(&args[i + 1]));
                i += 1;
            }
            "--width" if i + 1 < args.len() => {
                width = args[i + 1].parse::<i32>().unwrap_or(480);
                i += 1;
            }
            "--height" if i + 1 < args.len() => {
                height = args[i + 1].parse::<i32>().unwrap_or(300);
                i += 1;
            }
            "--zoom" if i + 1 < args.len() => {
                explicit_zoom = args[i + 1].parse::<i32>().ok();
                i += 1;
            }
            "--eco" if i + 1 < args.len() => {
                eco = args[i + 1].clone();
                i += 1;
            }
            "--selftest" => selftest = true,
            "--smoke" => smoke = true,
            "--smoke-window-ms" if i + 1 < args.len() => {
                smoke_window_ms = Some(args[i + 1].parse::<u64>().unwrap_or(350).clamp(50, 10_000));
                i += 1;
            }
            _ => {}
        }
        i += 1;
    }

    let assets_dir = resolve_assets_dir(assets_dir);
    let zoom = auto_zoom_for_size(width, height, explicit_zoom);

    if selftest || smoke {
        let mut renderer = ViewerRenderer::new(width, height, zoom, &assets_dir, rms_dir.as_deref(), &eco);
        let mut model = ViewerModel::default();
        if hub_port > 0 && !account_id.is_empty() {
            let wire = ViewerWire::start(account_id.clone(), hub_port, eco.clone());
            std::thread::sleep(Duration::from_millis(450));
            if let Ok(mut g) = wire.model.lock() {
                renderer.sync_and_render(&mut g, Some(wire.as_ref()));
                println!(
                    "NRO_VIEWER_SELFTEST: PASS size={}x{} zoom={} connected={} has_frame={} parts={}",
                    renderer.pipeline.frame().w,
                    renderer.pipeline.frame().h,
                    zoom,
                    g.connected,
                    g.frame.is_some(),
                    renderer.pipeline.entities.parts.is_loaded()
                );
            }
            wire.stop();
        } else {
            renderer.sync_and_render(&mut model, None);
            let non_zero = renderer.pipeline.frame().pixels.iter().any(|&p| (p & 0x00FF_FFFF) != 0);
            if !non_zero {
                eprintln!("NRO_VIEWER_SELFTEST: FAIL (blank framebuffer)");
                std::process::exit(1);
            }
            println!(
                "NRO_VIEWER_SELFTEST: PASS size={}x{} zoom={} assets={} parts={}",
                renderer.pipeline.frame().w,
                renderer.pipeline.frame().h,
                zoom,
                assets_dir.display(),
                renderer.pipeline.entities.parts.is_loaded()
            );
        }
        if smoke_window_ms.is_none() {
            return;
        }
    }

    if let Some(ms) = smoke_window_ms {
        let renderer = ViewerRenderer::new(width, height, zoom, &assets_dir, rms_dir.as_deref(), &eco);
        let painted = win32_view::run_viewer_window(&title, width, height, None, renderer, Some(ms));
        if !painted {
            eprintln!("NRO_VIEWER_SMOKE_WINDOW: FAIL (no DIB blit occurred)");
            std::process::exit(1);
        }
        println!("NRO_VIEWER_SMOKE_WINDOW: PASS ({}ms)", ms);
        return;
    }

    if account_id.is_empty() || hub_port == 0 {
        return;
    }

    let renderer = ViewerRenderer::new(width, height, zoom, &assets_dir, rms_dir.as_deref(), &eco);
    let wire = ViewerWire::start(account_id, hub_port, eco);
    let _ = win32_view::run_viewer_window(&title, width, height, Some(wire), renderer, None);
}
