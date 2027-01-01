//! Async Tokio TCP NDJSON Hub (127.0.0.1:<SocketPort>) connecting:
//! 1. Rust `nro-swarm.exe` bot sessions (hello / telemetry / event / captcha / viewer_frame)
//! 2. Rust `nro-viewer.exe` live 2D viewer windows (viewer_hello / viewer_cmd)
//! Provides instant Treo Ngầm <-> Mở Có Hình / Soi Tab without disconnecting the game socket!

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, watch};

use crate::model::{null_default, LootItem, TrainStats};

#[derive(Debug, Clone, Deserialize)]
pub struct ClientMsg {
    #[serde(rename = "type", default, deserialize_with = "null_default")]
    pub msg_type: String,
    #[serde(default, deserialize_with = "null_default")]
    pub account_id: String,
    #[serde(default, deserialize_with = "null_default")]
    pub username: String,
    #[serde(default, deserialize_with = "null_default")]
    pub pid: u32,
    #[serde(default, deserialize_with = "null_default")]
    pub sig: String,
    #[serde(default)]
    pub payload: serde_json::Value,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct TelemetryPayload {
    #[serde(default, deserialize_with = "null_default")]
    pub char_name: String,
    #[serde(default, deserialize_with = "null_default")]
    pub gender: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub map_id: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub map_name: String,
    #[serde(default, deserialize_with = "null_default")]
    pub zone_id: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub zone_players: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub zone_max: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub cx: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub cy: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub in_private_map: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub ticket_remain: String,
    #[serde(default, deserialize_with = "null_default")]
    pub last_exp_sec: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub hits_per_min: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub total_hits: i64,
    #[serde(default, deserialize_with = "null_default")]
    pub pick_tx: i64,
    #[serde(default, deserialize_with = "null_default")]
    pub pick_ok: i64,
    #[serde(default, deserialize_with = "null_default")]
    pub reset_point_count: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub mob_blacklist_count: i64,
    #[serde(default, deserialize_with = "null_default")]
    pub target_mob: String,
    #[serde(default, deserialize_with = "null_default")]
    pub active_skill: String,
    #[serde(default, deserialize_with = "null_default")]
    pub hp: i64,
    #[serde(default, deserialize_with = "null_default")]
    pub hp_max: i64,
    #[serde(default, deserialize_with = "null_default")]
    pub mp: i64,
    #[serde(default, deserialize_with = "null_default")]
    pub mp_max: i64,
    #[serde(default, deserialize_with = "null_default")]
    pub power: i64,
    #[serde(default, deserialize_with = "null_default")]
    pub potential: i64,
    #[serde(default, deserialize_with = "null_default")]
    pub hp_goc: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub mp_goc: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub sd_goc: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub stamina: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub max_stamina: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub magic_tree_level: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub task_id: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub task_index: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub task_title: String,
    #[serde(default, deserialize_with = "null_default")]
    pub milestone_mode: String,
    #[serde(default, deserialize_with = "null_default")]
    pub target_power: i64,
    #[serde(default, deserialize_with = "null_default")]
    pub progress_pct: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub power_per_min: i64,
    #[serde(default, deserialize_with = "null_default")]
    pub has_clan: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub clan_id: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub clan_name: String,
    #[serde(default, deserialize_with = "null_default")]
    pub clan_curr: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub clan_max: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub clan_role: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub gold: i64,
    #[serde(default, deserialize_with = "null_default")]
    pub gem: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub gem_lock: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub tdlt_minutes: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub has_tdlt_active: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub charm_summary: String,
    #[serde(default, deserialize_with = "null_default")]
    pub charm_expiries: HashMap<String, i64>,
    #[serde(default, deserialize_with = "null_default")]
    pub skill_learn_ready_at: i64,
    #[serde(default, deserialize_with = "null_default")]
    pub skill_learn_label: String,
    #[serde(default, deserialize_with = "null_default")]
    pub skill_learn_master_map: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub skill_learn_master_npc: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub c_flag: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub has_lucky_grass: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub is_new_member: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub mam_remain: String,
    #[serde(default, deserialize_with = "null_default")]
    pub luck_percent: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub luck_detail: String,
    #[serde(default, deserialize_with = "null_default")]
    pub title_name: String,
    #[serde(default, deserialize_with = "null_default")]
    pub title_remain: String,
    #[serde(default, deserialize_with = "null_default")]
    pub title_expiry_ms: i64,
    #[serde(default, deserialize_with = "null_default")]
    pub bag_used: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub bag_max: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub box_used: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub box_max: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub sat_bag_count: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub sat_map_count: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub fsm_state: String,
    #[serde(default, deserialize_with = "null_default")]
    pub status_text: String,
    #[serde(default, deserialize_with = "null_default")]
    pub paused: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub black_screen: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub active_proxy: String,
    #[serde(default, deserialize_with = "null_default")]
    pub loot_ready: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub loot: Vec<LootItem>,
    #[serde(default, deserialize_with = "null_default")]
    pub accessories: Vec<crate::model::AccessoryTelemetryItem>,
    #[serde(default, deserialize_with = "null_default")]
    pub train_stats: TrainStats,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct EventPayload {
    #[serde(default, deserialize_with = "null_default")]
    pub kind: String,
    #[serde(default, deserialize_with = "null_default")]
    pub message: String,
    #[serde(default)]
    pub item: Option<LootItem>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct CaptchaPayload {
    #[serde(default, deserialize_with = "null_default")]
    pub request_id: String,
    #[serde(default, deserialize_with = "null_default")]
    pub image_b64: String,
    #[serde(default, deserialize_with = "null_default")]
    pub hint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerCmd {
    pub cmd: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<serde_json::Value>,
}

pub trait HubHandler: Send + Sync + 'static {
    fn validate_hello(&self, account_id: &str, username: &str, pid: u32, sig: &str) -> bool;
    fn on_hello(&self, account_id: &str, username: &str, pid: u32, sig: &str);
    fn on_telemetry(&self, account_id: &str, payload: TelemetryPayload);
    fn on_event(&self, account_id: &str, payload: EventPayload);
    fn on_captcha(&self, account_id: &str, payload: CaptchaPayload);
    fn on_disconnect(&self, account_id: &str);
}

struct ClientSlot {
    conn_id: u64,
    tx: mpsc::Sender<String>,
}

struct ViewerSlot {
    viewer_id: u64,
    tx: mpsc::Sender<String>,
}

struct HubState {
    next_id: u64,
    clients: HashMap<String, ClientSlot>,
    viewers: HashMap<String, Vec<ViewerSlot>>,
}

pub struct Hub {
    port: u16,
    state: Arc<Mutex<HubState>>,
    stop_tx: Mutex<Option<watch::Sender<bool>>>,
}

impl Hub {
    pub fn new(port: u16) -> Self {
        Self {
            port,
            state: Arc::new(Mutex::new(HubState {
                next_id: 1,
                clients: HashMap::new(),
                viewers: HashMap::new(),
            })),
            stop_tx: Mutex::new(None),
        }
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub async fn start(&self, handler: Arc<dyn HubHandler>) -> Result<(), String> {
        let addr = format!("127.0.0.1:{}", self.port);
        let listener = TcpListener::bind(&addr)
            .await
            .map_err(|e| format!("mở cổng Hub {} lỗi: {}", addr, e))?;
        let (tx, mut rx) = watch::channel(false);
        *self.stop_tx.lock().unwrap() = Some(tx);
        let state = self.state.clone();

        tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = rx.changed() => {
                        if *rx.borrow() { break; }
                    }
                    accept_res = listener.accept() => {
                        match accept_res {
                            Ok((stream, _)) => {
                                let _ = stream.set_nodelay(true);
                                let st_c = state.clone();
                                let h_c = handler.clone();
                                tokio::spawn(async move {
                                    serve_conn(stream, st_c, h_c).await;
                                });
                            }
                            Err(_) => break,
                        }
                    }
                }
            }
        });
        Ok(())
    }

    pub fn close(&self) {
        if let Some(tx) = self.stop_tx.lock().unwrap().take() {
            let _ = tx.send(true);
        }
        let mut g = self.state.lock().unwrap();
        g.clients.clear();
        g.viewers.clear();
    }

    pub fn send_to(&self, account_id: &str, cmd: &str, data: Option<serde_json::Value>) -> bool {
        let msg = ServerCmd { cmd: cmd.to_string(), data };
        let Ok(line) = serde_json::to_string(&msg) else { return false };
        let tx = self.state.lock().unwrap().clients.get(account_id).map(|c| c.tx.clone());
        if let Some(tx) = tx {
            tx.try_send(line).is_ok()
        } else {
            false
        }
    }

    pub fn broadcast(&self, cmd: &str, data: Option<serde_json::Value>) {
        let msg = ServerCmd { cmd: cmd.to_string(), data };
        let Ok(line) = serde_json::to_string(&msg) else { return };
        let txs: Vec<mpsc::Sender<String>> = self
            .state
            .lock()
            .unwrap()
            .clients
            .values()
            .map(|c| c.tx.clone())
            .collect();
        for tx in txs {
            let _ = tx.try_send(line.clone());
        }
    }

    pub fn is_connected(&self, account_id: &str) -> bool {
        self.state.lock().unwrap().clients.contains_key(account_id)
    }

    pub fn has_viewers(&self, account_id: &str) -> bool {
        self.state
            .lock()
            .unwrap()
            .viewers
            .get(account_id)
            .map(|v| !v.is_empty())
            .unwrap_or(false)
    }

    pub fn disconnect(&self, account_id: &str) {
        let _ = self.state.lock().unwrap().clients.remove(account_id);
    }

    pub fn notify_viewers_line(&self, account_id: &str, line: &str) {
        let txs: Vec<mpsc::Sender<String>> = self
            .state
            .lock()
            .unwrap()
            .viewers
            .get(account_id)
            .map(|v| v.iter().map(|s| s.tx.clone()).collect())
            .unwrap_or_default();
        for tx in txs {
            let _ = tx.try_send(line.to_string());
        }
    }
}

async fn serve_conn(stream: TcpStream, state: Arc<Mutex<HubState>>, handler: Arc<dyn HubHandler>) {
    let (rd, mut wr) = stream.into_split();
    let mut lines = BufReader::with_capacity(8 * 1024, rd).lines();
    let first = match lines.next_line().await {
        Ok(Some(l)) if !l.trim().is_empty() => l,
        _ => return,
    };
    let first_msg: ClientMsg = match serde_json::from_str(&first) {
        Ok(m) => m,
        Err(_) => return,
    };
    if first_msg.account_id.is_empty() {
        return;
    }

    // Branch A: Live 2D Rust Viewer attachment (`nro-viewer.exe`)
    if first_msg.msg_type == "viewer_hello" {
        serve_viewer_conn(first_msg, lines, wr, state).await;
        return;
    }

    // Branch B: Bot session (`nro-swarm.exe`)
    if first_msg.msg_type != "hello" {
        return;
    }
    if !handler.validate_hello(
        &first_msg.account_id,
        &first_msg.username,
        first_msg.pid,
        &first_msg.sig,
    ) {
        return;
    }

    let account_id = first_msg.account_id.clone();
    let (out_tx, mut out_rx) = mpsc::channel::<String>(64);
    let (conn_id, already_has_viewer) = {
        let mut g = state.lock().unwrap();
        let cid = g.next_id;
        g.next_id += 1;
        g.clients.insert(account_id.clone(), ClientSlot { conn_id: cid, tx: out_tx.clone() });
        let has_v = g.viewers.get(&account_id).map(|v| !v.is_empty()).unwrap_or(false);
        (cid, has_v)
    };

    let writer_task = tokio::spawn(async move {
        while let Some(line) = out_rx.recv().await {
            if wr.write_all(line.as_bytes()).await.is_err() {
                break;
            }
            if wr.write_all(b"\n").await.is_err() {
                break;
            }
        }
        let _ = wr.shutdown().await;
    });

    handler.on_hello(&account_id, &first_msg.username, first_msg.pid, &first_msg.sig);
    if already_has_viewer {
        let _ = out_tx.try_send(r#"{"cmd":"viewer_attach"}"#.to_string());
    }

    while let Ok(Some(line)) = lines.next_line().await {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        // Fast path for live viewer frames (relay raw line directly to attached viewers!)
        if trimmed.contains(r#""type":"viewer_frame""#) {
            let txs: Vec<mpsc::Sender<String>> = state
                .lock()
                .unwrap()
                .viewers
                .get(&account_id)
                .map(|v| v.iter().map(|s| s.tx.clone()).collect())
                .unwrap_or_default();
            for vtx in txs {
                let _ = vtx.try_send(trimmed.to_string());
            }
            continue;
        }
        let Ok(msg) = serde_json::from_str::<ClientMsg>(trimmed) else {
            continue;
        };
        match msg.msg_type.as_str() {
            "telemetry" => {
                if let Ok(tp) = serde_json::from_value::<TelemetryPayload>(msg.payload) {
                    handler.on_telemetry(&account_id, tp);
                }
            }
            "event" => {
                if let Ok(ep) = serde_json::from_value::<EventPayload>(msg.payload) {
                    handler.on_event(&account_id, ep);
                }
            }
            "captcha" => {
                if let Ok(cp) = serde_json::from_value::<CaptchaPayload>(msg.payload) {
                    handler.on_captcha(&account_id, cp);
                }
            }
            _ => {}
        }
    }

    writer_task.abort();
    let should_fire_disc = {
        let mut g = state.lock().unwrap();
        if g.clients.get(&account_id).map(|c| c.conn_id) == Some(conn_id) {
            g.clients.remove(&account_id);
            true
        } else {
            false
        }
    };
    if should_fire_disc {
        handler.on_disconnect(&account_id);
    }
}

async fn serve_viewer_conn(
    hello: ClientMsg,
    mut lines: tokio::io::Lines<BufReader<tokio::net::tcp::OwnedReadHalf>>,
    mut wr: tokio::net::tcp::OwnedWriteHalf,
    state: Arc<Mutex<HubState>>,
) {
    let account_id = hello.account_id;
    let expected_sig = crate::store::layout::compute_session_sig(&account_id);
    if !hello.sig.eq_ignore_ascii_case(&expected_sig) {
        return;
    }

    let (vtx, mut vrx) = mpsc::channel::<String>(16);
    let (viewer_id, bot_tx) = {
        let mut g = state.lock().unwrap();
        let vid = g.next_id;
        g.next_id += 1;
        g.viewers.entry(account_id.clone()).or_default().push(ViewerSlot { viewer_id: vid, tx: vtx });
        let btx = g.clients.get(&account_id).map(|c| c.tx.clone());
        (vid, btx)
    };

    if let Some(btx) = bot_tx {
        let _ = btx.try_send(r#"{"cmd":"viewer_attach"}"#.to_string());
    }

    let writer_task = tokio::spawn(async move {
        while let Some(line) = vrx.recv().await {
            if wr.write_all(line.as_bytes()).await.is_err() {
                break;
            }
            if wr.write_all(b"\n").await.is_err() {
                break;
            }
        }
        let _ = wr.shutdown().await;
    });

    while let Ok(Some(line)) = lines.next_line().await {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        // Viewer sends raw ServerCmd JSON lines (`{"cmd":..., "data":...}`) forwarded to the bot session!
        if let Ok(scmd) = serde_json::from_str::<ServerCmd>(trimmed) {
            let allowed = matches!(
                scmd.cmd.as_str(),
                "pause"
                    | "resume"
                    | "switch_zone"
                    | "reset_xmap"
                    | "set_flag"
                    | "set_eco_mode"
                    | "viewer_click_move"
                    | "viewer_click_npc"
                    | "viewer_menu"
                    | "viewer_attach"
                    | "viewer_req_assets"
            );
            if allowed {
                if let Ok(fwd) = serde_json::to_string(&scmd) {
                    let btx = state.lock().unwrap().clients.get(&account_id).map(|c| c.tx.clone());
                    if let Some(btx) = btx {
                        let _ = btx.try_send(fwd);
                    }
                }
            }
        }
    }

    writer_task.abort();
    let detach_bot_tx = {
        let mut g = state.lock().unwrap();
        let mut now_empty = false;
        if let Some(list) = g.viewers.get_mut(&account_id) {
            list.retain(|s| s.viewer_id != viewer_id);
            if list.is_empty() {
                g.viewers.remove(&account_id);
                now_empty = true;
            }
        }
        if now_empty {
            g.clients.get(&account_id).map(|c| c.tx.clone())
        } else {
            None
        }
    };
    if let Some(btx) = detach_bot_tx {
        let _ = btx.try_send(r#"{"cmd":"viewer_detach"}"#.to_string());
    }
}
