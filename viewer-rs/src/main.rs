#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod assets;
mod cpx;
mod fb;
mod renderer;
mod win32_view;
mod wire;

use std::path::PathBuf;
use std::time::Duration;

use crate::assets::AssetCache;
use crate::renderer::{render_viewer, CameraState, FrameBuffer};
use crate::wire::ViewerWire;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut account_id = String::new();
    let mut hub_port: u16 = 0;
    let mut title = String::from("MOD X · NRO Live Viewer (Full Rust)");
    let mut assets_dir = PathBuf::from("assets");
    let mut width: i32 = 480;
    let mut height: i32 = 300;
    let mut eco = String::from("lite");
    let mut smoke = false;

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
            "--width" if i + 1 < args.len() => {
                width = args[i + 1].parse::<i32>().unwrap_or(480);
                i += 1;
            }
            "--height" if i + 1 < args.len() => {
                height = args[i + 1].parse::<i32>().unwrap_or(300);
                i += 1;
            }
            "--eco" if i + 1 < args.len() => {
                eco = args[i + 1].clone();
                i += 1;
            }
            "--smoke" => {
                smoke = true;
            }
            _ => {}
        }
        i += 1;
    }

    if !assets_dir.is_dir() {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                let cand = dir.join("assets");
                if cand.is_dir() {
                    assets_dir = cand;
                }
            }
        }
    }

    let mut assets = AssetCache::new(&assets_dir);
    if smoke {
        let mut fb = FrameBuffer::new(width.max(240) as usize, height.max(160) as usize);
        let mut cam = CameraState::default();
        let tiles_loaded = assets.get_tileset(1).len();
        let bg_loaded = assets.get_bg_layers(0).len();
        if hub_port > 0 && !account_id.is_empty() {
            let wire = ViewerWire::start(account_id, hub_port, eco);
            std::thread::sleep(Duration::from_millis(400));
            let model = wire.model.lock().unwrap();
            let labels = render_viewer(&mut fb, &model, &mut assets, &mut cam);
            println!(
                "VIEWER_SMOKE_OK tiles={} bg={} connected={} has_frame={} labels={}",
                tiles_loaded,
                bg_loaded,
                model.connected,
                model.frame.is_some(),
                labels.len()
            );
            wire.stop();
        } else {
            let model = wire::ViewerModel::default();
            let labels = render_viewer(&mut fb, &model, &mut assets, &mut cam);
            println!(
                "VIEWER_SMOKE_OK tiles={} bg={} labels={}",
                tiles_loaded,
                bg_loaded,
                labels.len()
            );
        }
        return;
    }

    if account_id.is_empty() || hub_port == 0 {
        return;
    }

    let wire = ViewerWire::start(account_id, hub_port, eco);
    win32_view::run_viewer_window(&title, width, height, wire, assets);
}
