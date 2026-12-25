//! Background TCP NDJSON client connecting `nro-viewer.exe` to QLTK Hub (`127.0.0.1:<hub_port>`).
//! Sends `viewer_hello` with FNV-1a signature, receives live `viewer_frame` snapshots,
//! tracks mob HP deltas for floating damage popups, and forwards interactive/asset commands.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize)]
pub struct ViewerWaypoint {
    #[serde(default)]
    pub min_x: i16,
    #[serde(default)]
    pub min_y: i16,
    #[serde(default)]
    pub max_x: i16,
    #[serde(default)]
    pub max_y: i16,
    #[serde(default)]
    pub name: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ViewerMob {
    #[serde(default)]
    pub id: u8,
    #[serde(default)]
    pub tpl: i16,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub x: i16,
    #[serde(default)]
    pub y: i16,
    #[serde(default)]
    pub hp: i64,
    #[serde(default)]
    pub max_hp: i64,
    #[serde(default)]
    pub status: i8,
    #[serde(default)]
    pub is_boss: bool,
    #[serde(default)]
    pub is_die: bool,
    #[serde(default)]
    pub fly: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ViewerNpc {
    #[serde(default)]
    pub id: i8,
    #[serde(default)]
    pub name: String,
    #[serde(default = "neg_one")]
    pub head: i16,
    #[serde(default = "neg_one")]
    pub body: i16,
    #[serde(default = "neg_one")]
    pub leg: i16,
    #[serde(default)]
    pub x: i16,
    #[serde(default)]
    pub y: i16,
    #[serde(default)]
    pub status: i8,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ViewerOther {
    #[serde(default)]
    pub id: i32,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub gender: i8,
    #[serde(default = "neg_one")]
    pub head: i16,
    #[serde(default = "neg_one")]
    pub body: i16,
    #[serde(default = "neg_one")]
    pub leg: i16,
    #[serde(default = "neg_one")]
    pub bag: i16,
    #[serde(default)]
    pub x: i16,
    #[serde(default)]
    pub y: i16,
    #[serde(default)]
    pub hp: i64,
    #[serde(default)]
    pub max_hp: i64,
    #[serde(default)]
    pub c_flag: i8,
    #[serde(default)]
    pub is_die: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ViewerItem {
    #[serde(default)]
    pub id: i16,
    #[serde(default)]
    pub tpl: i16,
    #[serde(default = "neg_one")]
    pub icon_id: i16,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub x: i16,
    #[serde(default)]
    pub y: i16,
}

fn neg_one() -> i16 {
    -1
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ViewerFramePayload {
    #[serde(default)]
    pub map_id: u16,
    #[serde(default)]
    pub map_name: String,
    #[serde(default)]
    pub zone_id: i8,
    #[serde(default)]
    pub tile_id: i8,
    #[serde(default)]
    pub bg_id: i8,
    #[serde(default)]
    pub tmw: u16,
    #[serde(default)]
    pub tmh: u16,
    #[serde(default)]
    pub map_seq: u64,
    #[serde(default)]
    pub tiles_b64: Option<String>,
    #[serde(default)]
    pub tile_types_b64: Option<String>,
    #[serde(default)]
    pub waypoints: Option<Vec<ViewerWaypoint>>,
    #[serde(default)]
    pub char_id: i32,
    #[serde(default)]
    pub char_name: String,
    #[serde(default)]
    pub gender: i8,
    #[serde(default = "neg_one")]
    pub head: i16,
    #[serde(default = "neg_one")]
    pub body_part: i16,
    #[serde(default = "neg_one")]
    pub leg_part: i16,
    #[serde(default = "neg_one")]
    pub bag_id: i16,
    #[serde(default)]
    pub cx: i16,
    #[serde(default)]
    pub cy: i16,
    #[serde(default)]
    pub cdir: i8,
    #[serde(default)]
    pub hp: i64,
    #[serde(default)]
    pub hp_max: i64,
    #[serde(default)]
    pub mp: i64,
    #[serde(default)]
    pub mp_max: i64,
    #[serde(default)]
    pub power: i64,
    #[serde(default)]
    pub potential: i64,
    #[serde(default)]
    pub gold: i64,
    #[serde(default)]
    pub gem: i32,
    #[serde(default)]
    pub c_flag: i8,
    #[serde(default)]
    pub is_die: bool,
    #[serde(default)]
    pub task_id: i16,
    #[serde(default)]
    pub task_index: i8,
    #[serde(default)]
    pub task_title: String,
    #[serde(default)]
    pub fsm_state: String,
    #[serde(default)]
    pub status_text: String,
    #[serde(default)]
    pub paused: bool,
    #[serde(default)]
    pub eco_mode: String,
    #[serde(default)]
    pub active_skill: String,
    #[serde(default)]
    pub target_mob_id: Option<u8>,
    #[serde(default)]
    pub hits_per_min: i32,
    #[serde(default)]
    pub total_hits: u64,
    #[serde(default)]
    pub tdlt_minutes: i32,
    #[serde(default)]
    pub has_tdlt_active: bool,
    #[serde(default)]
    pub last_attack_ms: i64,
    #[serde(default)]
    pub now_ms: i64,
    #[serde(default)]
    pub popup_text: Option<String>,
    #[serde(default)]
    pub menu_options: Vec<String>,
    #[serde(default)]
    pub menu_npc_id: i16,
    #[serde(default)]
    pub mobs: Vec<ViewerMob>,
    #[serde(default)]
    pub npcs: Vec<ViewerNpc>,
    #[serde(default)]
    pub others: Vec<ViewerOther>,
    #[serde(default)]
    pub items: Vec<ViewerItem>,
}

#[derive(Deserialize)]
struct ViewerFrameEnvelope {
    #[serde(rename = "type", default)]
    msg_type: String,
    #[serde(default)]
    username: String,
    payload: Option<ViewerFramePayload>,
}

#[derive(Debug, Clone)]
pub struct PendingDmgEvent {
    pub x: i32,
    pub y: i32,
    pub delta: i64,
    pub is_kill: bool,
}

pub struct ViewerModel {
    pub connected: bool,
    pub username: String,
    pub frame: Option<ViewerFramePayload>,
    pub tiles: Vec<u8>,
    pub tile_types: Vec<i32>,
    pub tmw: u16,
    pub tmh: u16,
    pub waypoints: Vec<ViewerWaypoint>,
    pub last_map_seq: u64,
    pub eco_override: Option<String>,
    pub mob_hp_prev: HashMap<u8, i64>,
    pub pending_dmg: Vec<PendingDmgEvent>,
    pub last_rx_at: Instant,
}

impl Default for ViewerModel {
    fn default() -> Self {
        Self {
            connected: false,
            username: String::new(),
            frame: None,
            tiles: Vec::new(),
            tile_types: Vec::new(),
            tmw: 0,
            tmh: 0,
            waypoints: Vec::new(),
            last_map_seq: 0,
            eco_override: None,
            mob_hp_prev: HashMap::new(),
            pending_dmg: Vec::new(),
            last_rx_at: Instant::now(),
        }
    }
}

pub struct ViewerWire {
    pub model: Arc<Mutex<ViewerModel>>,
    pub seq: Arc<AtomicU64>,
    pub stop_flag: Arc<AtomicBool>,
    cmd_tx: Mutex<mpsc::Sender<String>>,
}

#[derive(Serialize)]
struct OutCmd<'a> {
    cmd: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    data: Option<serde_json::Value>,
}

pub fn compute_session_sig(account_id: &str) -> String {
    let s = format!("MOD X:H TEAM:HX9#2026!HTEAM@MODX:C:{}", account_id.trim());
    let mut h: u64 = 14695981039346656037u64;
    for &b in s.as_bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(1099511628211u64);
    }
    format!("{:016x}", h)
}

impl ViewerWire {
    pub fn start(account_id: String, hub_port: u16, initial_eco: String) -> Arc<Self> {
        let mut init_model = ViewerModel::default();
        if !initial_eco.is_empty() {
            init_model.eco_override = Some(initial_eco);
        }
        let model = Arc::new(Mutex::new(init_model));
        let seq = Arc::new(AtomicU64::new(1));
        let stop_flag = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel::<String>();

        let wire = Arc::new(Self {
            model: model.clone(),
            seq: seq.clone(),
            stop_flag: stop_flag.clone(),
            cmd_tx: Mutex::new(tx),
        });

        let rx_shared = Arc::new(Mutex::new(rx));
        let _ = std::thread::Builder::new()
            .name("viewer-wire".into())
            .spawn(move || {
                wire_loop(account_id, hub_port, model, seq, stop_flag, rx_shared);
            });

        wire
    }

    pub fn send_cmd(&self, cmd: &str, data: Option<serde_json::Value>) {
        if let Ok(line) = serde_json::to_string(&OutCmd { cmd, data }) {
            if let Ok(g) = self.cmd_tx.lock() {
                let _ = g.send(line);
            }
        }
    }

    pub fn send_req_assets(&self, mobs: &[i16], icons: &[i32]) {
        if mobs.is_empty() && icons.is_empty() {
            return;
        }
        self.send_cmd(
            "viewer_req_assets",
            Some(serde_json::json!({ "mobs": mobs, "icons": icons })),
        );
    }

    pub fn stop(&self) {
        self.stop_flag.store(true, Ordering::SeqCst);
    }
}

fn wire_loop(
    account_id: String,
    hub_port: u16,
    model: Arc<Mutex<ViewerModel>>,
    seq: Arc<AtomicU64>,
    stop_flag: Arc<AtomicBool>,
    rx_shared: Arc<Mutex<mpsc::Receiver<String>>>,
) {
    let sig = compute_session_sig(&account_id);
    let addr = format!("127.0.0.1:{}", hub_port);

    while !stop_flag.load(Ordering::Relaxed) {
        let stream = match TcpStream::connect(&addr) {
            Ok(s) => s,
            Err(_) => {
                if let Ok(mut g) = model.lock() {
                    g.connected = false;
                }
                seq.fetch_add(1, Ordering::Relaxed);
                std::thread::sleep(Duration::from_millis(800));
                continue;
            }
        };
        let _ = stream.set_nodelay(true);
        let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));

        let mut writer = match stream.try_clone() {
            Ok(w) => w,
            Err(_) => {
                std::thread::sleep(Duration::from_millis(500));
                continue;
            }
        };

        let hello = serde_json::json!({
            "type": "viewer_hello",
            "account_id": account_id,
            "sig": sig,
        });
        if writeln!(writer, "{}", hello).is_err() {
            std::thread::sleep(Duration::from_millis(600));
            continue;
        }
        let _ = writer.flush();

        if let Ok(mut g) = model.lock() {
            g.connected = true;
        }
        seq.fetch_add(1, Ordering::Relaxed);

        let mut reader = BufReader::with_capacity(64 * 1024, stream);
        let mut line = String::new();
        let mut last_reattach = Instant::now();
        while !stop_flag.load(Ordering::Relaxed) {
            if let Ok(rx) = rx_shared.lock() {
                while let Ok(cmd_line) = rx.try_recv() {
                    if writeln!(writer, "{}", cmd_line).is_err() {
                        break;
                    }
                    let _ = writer.flush();
                }
            }

            // Re-assert `viewer_attach` every 2.5s if no frame has arrived yet (handles reconnect/burst edge cases)
            if last_reattach.elapsed() >= Duration::from_millis(2500) {
                let need_frame = model.lock().map(|g| g.frame.is_none()).unwrap_or(false);
                if need_frame {
                    last_reattach = Instant::now();
                    let _ = writeln!(writer, r#"{{"cmd":"viewer_attach"}}"#);
                    let _ = writer.flush();
                } else {
                    last_reattach = Instant::now();
                }
            }

            match reader.read_line(&mut line) {
                Ok(0) => break,
                Ok(_) => {
                    let trimmed = line.trim();
                    if !trimmed.is_empty() {
                        if let Ok(env) = serde_json::from_str::<ViewerFrameEnvelope>(trimmed) {
                            if env.msg_type == "viewer_frame" {
                                if let Some(p) = env.payload {
                                    apply_frame(&model, &env.username, p);
                                    seq.fetch_add(1, Ordering::Relaxed);
                                }
                            }
                        }
                    }
                    line.clear();
                }
                Err(e)
                    if e.kind() == std::io::ErrorKind::WouldBlock
                        || e.kind() == std::io::ErrorKind::TimedOut =>
                {
                    // Preserve any partial bytes already buffered in `line` across read_timeout!
                    continue;
                }
                Err(_) => break,
            }
        }

        if let Ok(mut g) = model.lock() {
            g.connected = false;
        }
        seq.fetch_add(1, Ordering::Relaxed);
        if !stop_flag.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(700));
        }
    }
}

fn apply_frame(model: &Arc<Mutex<ViewerModel>>, username: &str, p: ViewerFramePayload) {
    let Ok(mut g) = model.lock() else { return };
    if !username.is_empty() {
        g.username = username.to_string();
    }
    g.last_rx_at = Instant::now();

    if let Some(b64) = p.tiles_b64.as_ref() {
        if let Ok(raw) = base64::engine::general_purpose::STANDARD.decode(b64) {
            g.tiles = raw;
            g.tmw = p.tmw;
            g.tmh = p.tmh;
            g.last_map_seq = p.map_seq;
            g.mob_hp_prev.clear();
        }
    }
    if let Some(b64) = p.tile_types_b64.as_ref() {
        if let Ok(raw) = base64::engine::general_purpose::STANDARD.decode(b64) {
            let mut out = Vec::with_capacity(raw.len() / 4);
            for chunk in raw.chunks_exact(4) {
                out.push(i32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
            }
            g.tile_types = out;
        }
    }
    if let Some(wps) = p.waypoints.as_ref() {
        g.waypoints = wps.clone();
    }

    for m in &p.mobs {
        if let Some(&prev_hp) = g.mob_hp_prev.get(&m.id) {
            if prev_hp > m.hp && m.hp >= 0 {
                let delta = prev_hp - m.hp;
                if g.pending_dmg.len() < 32 {
                    g.pending_dmg.push(PendingDmgEvent {
                        x: m.x as i32,
                        y: (m.y as i32).saturating_sub(24),
                        delta,
                        is_kill: m.hp == 0 || m.is_die,
                    });
                }
            }
        }
        g.mob_hp_prev.insert(m.id, m.hp);
    }

    g.frame = Some(p);
}
