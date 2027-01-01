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
        charm_expiries: HashMap<String, i64>,
        #[serde(default)]
        profile: FarmProfile,
    },
    #[serde(rename = "stop")]
    Stop { account_id: String },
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
pub async fn run_daemon(world: Arc<SharedWorld>, graph: Arc<MapGraph>) {
    let stdout = Arc::new(Mutex::new(io::stdout()));
    let active: Arc<Mutex<HashMap<String, (u64, oneshot::Sender<()>)>>> = Arc::new(Mutex::new(HashMap::new()));
    let mut next_gen: u64 = 1;

    emit_stdout(
        &stdout,
        &DaemonEvent {
            ev: "ready",
            pid: Some(std::process::id()),
            account_id: None,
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
                charm_expiries,
                profile,
            } => {
                // Cancel any prior task for the same account_id
                if let Some((_, prev)) = active.lock().await.remove(&account_id) {
                    let _ = prev.send(());
                }
                let base_proxy = if proxy.trim().is_empty() || proxy.trim().eq_ignore_ascii_case("home") || proxy.trim().eq_ignore_ascii_case("direct") {
                    ProxyConfig::direct()
                } else {
                    match ProxyConfig::parse(&proxy) {
                        Ok(p) => p,
                        Err(e) => {
                            let reason = format!("proxy error: {}", e);
                            eprintln!("[daemon] {} fail-closed: {}", account_id, reason);
                            emit_stdout(
                                &stdout,
                                &DaemonEvent {
                                    ev: "stopped",
                                    pid: None,
                                    account_id: Some(&account_id),
                                    reason: Some(&reason),
                                },
                            )
                            .await;
                            continue;
                        }
                    }
                };
                let ep_id = if server_id.trim().is_empty() { host.clone() } else { server_id };
                let initial_charm_expiries: HashMap<i32, i64> = charm_expiries
                    .into_iter()
                    .filter_map(|(k, v)| k.parse::<i32>().ok().map(|id| (id, v)))
                    .collect();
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
                    initial_charm_expiries,
                };
                let my_gen = next_gen;
                next_gen = next_gen.wrapping_add(1);
                let (stop_tx, stop_rx) = oneshot::channel();
                active.lock().await.insert(account_id.clone(), (my_gen, stop_tx));
                emit_stdout(
                    &stdout,
                    &DaemonEvent {
                        ev: "started",
                        pid: None,
                        account_id: Some(&account_id),
                        reason: None,
                    },
                )
                .await;

                let w = world.clone();
                let g = graph.clone();
                let out_ref = stdout.clone();
                let act_ref = active.clone();
                let aid = account_id.clone();
                tokio::spawn(async move {
                    let outcome = run_farm_session(&cfg, w, g, profile, Some(stop_rx), false).await;
                    {
                        let mut guard = act_ref.lock().await;
                        if guard.get(&aid).map(|(gen, _)| *gen) == Some(my_gen) {
                            guard.remove(&aid);
                        }
                    }
                    let reason = format!("{:?}", outcome);
                    emit_stdout(
                        &out_ref,
                        &DaemonEvent {
                            ev: "stopped",
                            pid: None,
                            account_id: Some(&aid),
                            reason: Some(&reason),
                        },
                    )
                    .await;
                });
            }
            DaemonOp::Stop { account_id } => {
                if let Some((_, tx)) = active.lock().await.remove(&account_id) {
                    let _ = tx.send(());
                }
            }
            DaemonOp::Shutdown => break,
        }
    }

    // Cancel all active sessions cleanly before exit
    let mut map = active.lock().await;
    for (_, (_, tx)) in map.drain() {
        let _ = tx.send(());
    }
}
