use std::collections::HashMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tokio::io::{self, AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::{oneshot, Mutex};

use crate::accounts::AccountCred;
use crate::bot::profile::FarmProfile;
use crate::proxy::ProxyConfig;
use crate::session::{run_farm_session, ServerEndpoint, SessionConfig};
use crate::world::graph::MapGraph;
use crate::world::shared::SharedWorld;

#[derive(Deserialize)]
#[serde(tag = "op")]
enum DaemonOp {
    #[serde(rename = "start")]
    Start {
        account_id: String,
        username: String,
        password: String,
        host: String,
        port: u16,
        #[serde(default)]
        proxy: String,
        #[serde(default)]
        hub_port: u16,
        #[serde(default = "neg_one")]
        map_id: i32,
        #[serde(default)]
        zone_mode: String,
        #[serde(default)]
        zone_id: i32,
        #[serde(default = "neg_one_i8")]
        preferred_gender: i8,
        #[serde(default)]
        server_id: String,
        #[serde(default)]
        auto_reg: bool,
        #[serde(default)]
        is_guest_user: bool,
        #[serde(default)]
        target_task_override: i32,
        #[serde(default)]
        target_power_override: i64,
        #[serde(default)]
        account_role: String,
        #[serde(default)]
        assigned_clan_id: i32,
        #[serde(default)]
        assigned_clan_name: String,
        #[serde(default)]
        clan_join_mode: String,
        #[serde(default)]
        launch_seq: u64,
        #[serde(default)]
        profile: FarmProfile,
    },
    #[serde(rename = "stop")]
    Stop {
        account_id: String,
        #[serde(default)]
        launch_seq: u64,
    },
    #[serde(rename = "shutdown")]
    Shutdown,
}

fn neg_one() -> i32 { -1 }
fn neg_one_i8() -> i8 { -1 }

#[derive(Serialize)]
struct DaemonEvent<'a> {
    ev: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pid: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    account_id: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    launch_seq: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<&'a str>,
}

async fn emit_stdout(out_mu: &Arc<Mutex<io::Stdout>>, ev: &DaemonEvent<'_>) {
    if let Ok(line) = serde_json::to_string(ev) {
        let mut w = out_mu.lock().await;
        let _ = w.write_all(format!("{}\n", line).as_bytes()).await;
        let _ = w.flush().await;
    }
}

/// Long-lived Win32 IOCP daemon controlled by Go QLTK via STDIN/STDOUT NDJSON.
/// Automatically stops every active session when STDIN hits EOF (Go QLTK exits).
/// Isolates `SharedWorld` per `(host, port)` so VN / Super / EN (`u1`) / ID (`naga`) servers never poison each other's static tables!
pub async fn run_daemon(world: Arc<SharedWorld>, graph: Arc<MapGraph>) {
    let stdout = Arc::new(Mutex::new(io::stdout()));
    let active: Arc<Mutex<HashMap<String, (u64, u64, oneshot::Sender<()>)>>> = Arc::new(Mutex::new(HashMap::new()));
    let mut next_gen: u64 = 0;
    let mut worlds_by_server: HashMap<(String, u16), Arc<SharedWorld>> = HashMap::new();
    let assets_res_dir = world.assets_res_dir.clone();

    emit_stdout(
        &stdout,
        &DaemonEvent {
            ev: "ready",
            pid: Some(std::process::id()),
            account_id: None,
            launch_seq: None,
            reason: None,
        },
    )
    .await;

    let mut lines = BufReader::new(io::stdin()).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let op = match serde_json::from_str::<DaemonOp>(trimmed) {
            Ok(v) => v,
            Err(e) => {
                let msg = format!("bad daemon json: {}", e);
                eprintln!("[daemon] {}", msg);
                emit_stdout(
                    &stdout,
                    &DaemonEvent {
                        ev: "error",
                        pid: None,
                        account_id: None,
                        launch_seq: None,
                        reason: Some(&msg),
                    },
                )
                .await;
                continue;
            }
        };
        match op {
            DaemonOp::Start {
                account_id,
                username,
                password,
                host,
                port,
                proxy,
                hub_port,
                map_id,
                zone_mode,
                zone_id,
                preferred_gender,
                server_id,
                auto_reg,
                is_guest_user,
                target_task_override,
                target_power_override,
                account_role,
                assigned_clan_id,
                assigned_clan_name,
                clan_join_mode,
                launch_seq,
                profile,
            } => {
                // Cancel any prior task for the same account_id
                if let Some((_, _, prev)) = active.lock().await.remove(&account_id) {
                    let _ = prev.send(());
                }
                let seq_opt = if launch_seq > 0 { Some(launch_seq) } else { None };
                // Fail-closed proxy (Luật 9): chuỗi proxy không hợp lệ CẤM rơi về kết nối IP thật!
                let base_proxy = match ProxyConfig::parse(&proxy) {
                    Ok(p) => p,
                    Err(e) => {
                        let reason = format!("FatalAuth(Proxy không hợp lệ: {})", e);
                        eprintln!("[daemon] {}: {}", account_id, reason);
                        emit_stdout(
                            &stdout,
                            &DaemonEvent {
                                ev: "stopped",
                                pid: None,
                                account_id: Some(&account_id),
                                launch_seq: seq_opt,
                                reason: Some(&reason),
                            },
                        )
                        .await;
                        continue;
                    }
                };
                let ep_id = if server_id.trim().is_empty() { host.clone() } else { server_id };
                let cfg = SessionConfig {
                    account_id: account_id.clone(),
                    cred: AccountCred { username, password },
                    server: ServerEndpoint { id: ep_id, host, port },
                    base_proxy,
                    preferred_gender: if preferred_gender >= 0 { preferred_gender } else { profile.preferred_gender },
                    char_name_prefix: profile.char_name_prefix.clone(),
                    skip_if_exists: false,
                    hold_in_world_secs: 0,
                    hub_port,
                    override_map_id: if map_id >= 0 { Some(map_id as u16) } else { None },
                    override_zone_mode: if zone_mode.is_empty() { profile.zone_strategy.clone() } else { zone_mode },
                    override_zone_id: zone_id as i8,
                    farm_max_secs: 0, // run 24/7 until milestone or stop
                    auto_reg,
                    is_guest_user,
                    target_task_override,
                    target_power_override,
                    account_role,
                    assigned_clan_id,
                    assigned_clan_name,
                    clan_join_mode,
                };
                next_gen = next_gen.wrapping_add(1).max(1);
                let my_gen = next_gen;
                let (stop_tx, stop_rx) = oneshot::channel();
                active.lock().await.insert(account_id.clone(), (my_gen, launch_seq, stop_tx));
                emit_stdout(
                    &stdout,
                    &DaemonEvent {
                        ev: "started",
                        pid: None,
                        account_id: Some(&account_id),
                        launch_seq: seq_opt,
                        reason: None,
                    },
                )
                .await;

                let server_key = (cfg.server.host.to_ascii_lowercase(), cfg.server.port);
                let w = worlds_by_server
                    .entry(server_key)
                    .or_insert_with(|| SharedWorld::load(&assets_res_dir))
                    .clone();
                let g = graph.clone();
                let out_ref = stdout.clone();
                let act_ref = active.clone();
                let aid = account_id.clone();
                tokio::spawn(async move {
                    let outcome = run_farm_session(&cfg, w, g, profile, Some(stop_rx), false).await;
                    let is_current = {
                        let mut map = act_ref.lock().await;
                        if map.get(&aid).map(|(gen_id, _, _)| *gen_id) == Some(my_gen) {
                            map.remove(&aid);
                            true
                        } else {
                            false
                        }
                    };
                    if is_current {
                        let reason = format!("{:?}", outcome);
                        emit_stdout(
                            &out_ref,
                            &DaemonEvent {
                                ev: "stopped",
                                pid: None,
                                account_id: Some(&aid),
                                launch_seq: seq_opt,
                                reason: Some(&reason),
                            },
                        )
                        .await;
                    }
                });
            }
            DaemonOp::Stop { account_id, launch_seq } => {
                let mut map = active.lock().await;
                let should_stop = match map.get(&account_id) {
                    Some((_, cur_seq, _)) => launch_seq == 0 || *cur_seq == 0 || *cur_seq == launch_seq,
                    None => false,
                };
                if should_stop {
                    if let Some((_, _, tx)) = map.remove(&account_id) {
                        let _ = tx.send(());
                    }
                }
            }
            DaemonOp::Shutdown => break,
        }
    }

    // Cancel all active sessions cleanly before exit
    let mut map = active.lock().await;
    for (_, (_, _, tx)) in map.drain() {
        let _ = tx.send(());
    }
}
