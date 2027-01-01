//! Sharded `nro-swarm.exe --daemon` process pool (GEMINI.md Rule #8.2):
//! - Max 40 accounts per shard process -> crash in 1 shard NEVER kills other shards.
//! - Captures stderr + exit code into rotating `logs/swarm_shard_<N>.log`.

use std::collections::{HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Deserialize;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{ChildStdin, Command};
use tokio::sync::{mpsc, watch};

use crate::model::{Account, FarmProfile, ServerConfig};
use crate::proxy::format_proxy_uri;
use crate::win32::util;

pub const MAX_ACCS_PER_SHARD: usize = 40;
const MAX_SHARD_LOG_BYTES: u64 = 2 * 1024 * 1024;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone)]
pub struct SwarmLaunchSpec {
    pub account: Account,
    pub server: ServerConfig,
    pub profile: FarmProfile,
    pub proxy_str: String,
    pub proxy_type: String,
    pub hub_port: u16,
    pub clan_join_mode: String,
}

#[derive(Deserialize)]
struct DaemonEventMsg {
    #[serde(default)]
    ev: String,
    #[serde(default)]
    account_id: String,
    #[serde(default)]
    reason: String,
}

struct ShardEntry {
    shard_id: usize,
    pid: u32,
    stdin_tx: mpsc::Sender<String>,
    active: HashSet<String>,
    ready_rx: watch::Receiver<bool>,
}

struct PoolInner {
    shards: HashMap<usize, ShardEntry>,
    acc_to_shard: HashMap<String, usize>,
    next_shard_id: usize,
}

pub type OnSwarmExitCb = Arc<dyn Fn(String, String) + Send + Sync>;

pub struct ShardPool {
    base_dir: PathBuf,
    logs_dir: PathBuf,
    shop_cache_path: PathBuf,
    on_exit: OnSwarmExitCb,
    inner: Arc<Mutex<PoolInner>>,
}

impl ShardPool {
    pub fn new(base_dir: PathBuf, shop_cache_path: PathBuf, on_exit: OnSwarmExitCb) -> Self {
        let logs_dir = base_dir.join("logs");
        let _ = fs::create_dir_all(&logs_dir);
        Self {
            base_dir,
            logs_dir,
            shop_cache_path,
            on_exit,
            inner: Arc::new(Mutex::new(PoolInner {
                shards: HashMap::new(),
                acc_to_shard: HashMap::new(),
                next_shard_id: 1,
            })),
        }
    }

    pub fn resolve_swarm_exe(&self) -> (PathBuf, PathBuf) {
        let exe = self.base_dir.join("game").join("nro-swarm.exe");
        let res = self.base_dir.join("game").join("assets").join("files").join("res");
        (exe, res)
    }

    pub fn is_available(&self) -> bool {
        self.resolve_swarm_exe().0.is_file()
    }

    pub fn is_account_active(&self, account_id: &str) -> bool {
        let g = self.inner.lock().unwrap();
        if let Some(&sid) = g.acc_to_shard.get(account_id) {
            if let Some(sh) = g.shards.get(&sid) {
                return sh.active.contains(account_id) && util::is_process_alive(sh.pid);
            }
        }
        false
    }

    pub fn is_swarm_pid(&self, pid: u32) -> bool {
        if pid == 0 { return false; }
        self.inner.lock().unwrap().shards.values().any(|s| s.pid == pid)
    }

    pub fn total_active(&self) -> usize {
        self.inner.lock().unwrap().acc_to_shard.len()
    }

    pub fn shard_pids_with_counts(&self) -> Vec<(u32, usize)> {
        self.inner
            .lock()
            .unwrap()
            .shards
            .values()
            .map(|s| (s.pid, s.active.len()))
            .collect()
    }

    pub fn total_memory_kb(&self) -> i32 {
        let pids: Vec<u32> = self.inner.lock().unwrap().shards.values().map(|s| s.pid).collect();
        pids.into_iter().map(|p| util::get_process_memory_kb(p).0).sum()
    }

    pub async fn start_account(&self, spec: SwarmLaunchSpec) -> Result<u32, String> {
        let (exe, res_dir) = self.resolve_swarm_exe();
        if !exe.is_file() {
            return Err(format!("không tìm thấy file game {}", exe.display()));
        }

        // Remove from any previous shard first
        self.stop_account(&spec.account.id);

        let (shard_id, pid, stdin_tx, mut ready_rx) = self.acquire_or_spawn_shard(&exe, &res_dir)?;

        // Wait up to 4s for shard ready
        if !*ready_rx.borrow() {
            let _ = tokio::time::timeout(Duration::from_secs(4), ready_rx.changed()).await;
        }

        let zone_mode = if spec.account.zone_mode.is_empty() || spec.account.zone_mode == "profile" {
            spec.profile.zone_strategy.clone()
        } else {
            spec.account.zone_mode.clone()
        };
        let zone_id = if spec.account.zone_mode.is_empty() || spec.account.zone_mode == "profile" {
            spec.profile.fixed_zone_id
        } else {
            spec.account.zone_id
        };

        let req = serde_json::json!({
            "op": "start",
            "account_id": spec.account.id,
            "username": spec.account.username,
            "password": spec.account.password,
            "server_id": spec.server.id,
            "host": spec.server.host,
            "port": spec.server.port,
            "proxy": format_proxy_uri(&spec.proxy_str, &spec.proxy_type),
            "hub_port": spec.hub_port,
            "map_id": spec.account.map_id,
            "zone_mode": zone_mode,
            "zone_id": zone_id,
            "preferred_gender": spec.account.preferred_gender,
            "auto_reg": spec.account.pending_reg,
            "is_guest_user": spec.account.is_guest_user,
            "target_task_override": spec.account.target_task_override,
            "target_power_override": spec.account.target_power_override,
            "account_role": spec.account.account_role,
            "assigned_clan_id": spec.account.assigned_clan_id,
            "assigned_clan_name": spec.account.assigned_clan_name,
            "clan_join_mode": spec.clan_join_mode,
            "charm_expiries": spec.account.charm_expiries,
            "profile": spec.profile,
        });
        let line = serde_json::to_string(&req).map_err(|e| e.to_string())?;

        stdin_tx
            .send(line)
            .await
            .map_err(|_| format!("ghi lệnh tới swarm shard#{} thất bại", shard_id))?;

        let mut g = self.inner.lock().unwrap();
        if let Some(sh) = g.shards.get_mut(&shard_id) {
            sh.active.insert(spec.account.id.clone());
            g.acc_to_shard.insert(spec.account.id, shard_id);
            Ok(pid)
        } else {
            Err(format!("swarm shard#{} vừa thoát đột ngột", shard_id))
        }
    }

    pub fn stop_account(&self, account_id: &str) {
        let tx = {
            let mut g = self.inner.lock().unwrap();
            let sid = match g.acc_to_shard.remove(account_id) {
                Some(s) => s,
                None => return,
            };
            if let Some(sh) = g.shards.get_mut(&sid) {
                sh.active.remove(account_id);
                Some(sh.stdin_tx.clone())
            } else {
                None
            }
        };
        if let Some(tx) = tx {
            let req = serde_json::json!({ "op": "stop", "account_id": account_id }).to_string();
            let _ = tx.try_send(req);
        }
    }

    pub fn shutdown(&self) {
        let shards: Vec<(u32, mpsc::Sender<String>)> = {
            let mut g = self.inner.lock().unwrap();
            g.acc_to_shard.clear();
            g.shards.drain().map(|(_, s)| (s.pid, s.stdin_tx)).collect()
        };
        for (pid, tx) in shards {
            let _ = tx.try_send(r#"{"op":"shutdown"}"#.to_string());
            drop(tx);
            if pid > 0 {
                std::thread::spawn(move || {
                    for _ in 0..12 {
                        if !util::is_process_alive(pid) {
                            return;
                        }
                        std::thread::sleep(Duration::from_millis(50));
                    }
                    util::kill_process(pid);
                });
            }
        }
    }

    fn acquire_or_spawn_shard(
        &self,
        exe: &Path,
        res_dir: &Path,
    ) -> Result<(usize, u32, mpsc::Sender<String>, watch::Receiver<bool>), String> {
        // Pick least-loaded alive shard with capacity < MAX_ACCS_PER_SHARD
        {
            let g = self.inner.lock().unwrap();
            let mut best: Option<(usize, usize, u32, mpsc::Sender<String>, watch::Receiver<bool>)> = None;
            for sh in g.shards.values() {
                if sh.active.len() < MAX_ACCS_PER_SHARD && util::is_process_alive(sh.pid) {
                    if best.as_ref().map(|b| sh.active.len() < b.1).unwrap_or(true) {
                        best = Some((sh.shard_id, sh.active.len(), sh.pid, sh.stdin_tx.clone(), sh.ready_rx.clone()));
                    }
                }
            }
            if let Some((sid, _, pid, tx, rx)) = best {
                return Ok((sid, pid, tx, rx));
            }
        }

        let shard_id = {
            let mut g = self.inner.lock().unwrap();
            let id = g.next_shard_id;
            g.next_shard_id += 1;
            id
        };

        let mut cmd = Command::new(exe);
        cmd.arg("--daemon")
            .arg("--assets")
            .arg(res_dir)
            .env("NRO_SHOP_CACHE_PATH", &self.shop_cache_path)
            .current_dir(exe.parent().unwrap_or(&self.base_dir))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("khởi chạy nro-swarm shard#{} lỗi: {}", shard_id, e))?;
        let pid = child.id().unwrap_or(0);
        let stdin: ChildStdin = child.stdin.take().ok_or("không lấy được stdin shard")?;
        let stdout = child.stdout.take().ok_or("không lấy được stdout shard")?;
        let stderr = child.stderr.take().ok_or("không lấy được stderr shard")?;

        let (stdin_tx, mut stdin_rx) = mpsc::channel::<String>(128);
        let (ready_tx, ready_rx) = watch::channel(false);

        let log_path = self.logs_dir.join(format!("swarm_shard_{}.log", shard_id));
        append_shard_log(&log_path, &format!("=== shard#{} pid={} started at {} ===", shard_id, pid, unix_ts_str()));

        // Writer task
        tokio::spawn(async move {
            let mut w = stdin;
            while let Some(line) = stdin_rx.recv().await {
                if w.write_all(line.as_bytes()).await.is_err() { break; }
                if w.write_all(b"\n").await.is_err() { break; }
                if w.flush().await.is_err() { break; }
            }
        });

        // Stderr logger task
        let err_log_path = log_path.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stderr).lines();
            while let Ok(Some(l)) = lines.next_line().await {
                append_shard_log(&err_log_path, &l);
            }
        });

        // Stdout reader + exit supervisor task
        let inner_ref = self.inner.clone();
        let on_exit = self.on_exit.clone();
        let exit_log_path = log_path;
        tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let t = line.trim();
                if t.is_empty() { continue; }
                let Ok(ev) = serde_json::from_str::<DaemonEventMsg>(t) else { continue };
                match ev.ev.as_str() {
                    "ready" => {
                        let _ = ready_tx.send(true);
                    }
                    "stopped" => {
                        let was_active = {
                            let mut g = inner_ref.lock().unwrap();
                            let removed = g
                                .shards
                                .get_mut(&shard_id)
                                .map(|s| s.active.remove(&ev.account_id))
                                .unwrap_or(false);
                            if g.acc_to_shard.get(&ev.account_id) == Some(&shard_id) {
                                g.acc_to_shard.remove(&ev.account_id);
                            }
                            removed
                        };
                        if was_active {
                            (on_exit)(ev.account_id, ev.reason);
                        }
                    }
                    _ => {}
                }
            }
            let _ = ready_tx.send(true);
            let status_str = match child.wait().await {
                Ok(st) => format!("{}", st),
                Err(e) => format!("wait_err: {}", e),
            };
            append_shard_log(
                &exit_log_path,
                &format!("=== shard#{} pid={} exited ({}) at {} ===", shard_id, pid, status_str, unix_ts_str()),
            );

            let orphaned: Vec<String> = {
                let mut g = inner_ref.lock().unwrap();
                let mut list = Vec::new();
                if let Some(sh) = g.shards.remove(&shard_id) {
                    for aid in sh.active {
                        if g.acc_to_shard.get(&aid) == Some(&shard_id) {
                            g.acc_to_shard.remove(&aid);
                        }
                        list.push(aid);
                    }
                }
                list
            };
            let reason = format!("swarm shard#{} exited ({})", shard_id, status_str);
            for aid in orphaned {
                (on_exit)(aid, reason.clone());
            }
        });

        {
            let mut g = self.inner.lock().unwrap();
            g.shards.insert(
                shard_id,
                ShardEntry {
                    shard_id,
                    pid,
                    stdin_tx: stdin_tx.clone(),
                    active: HashSet::new(),
                    ready_rx: ready_rx.clone(),
                },
            );
        }

        Ok((shard_id, pid, stdin_tx, ready_rx))
    }
}

fn append_shard_log(path: &Path, line: &str) {
    if let Ok(meta) = fs::metadata(path) {
        if meta.len() >= MAX_SHARD_LOG_BYTES {
            let bak = path.with_extension("log.old");
            let _ = fs::remove_file(&bak);
            let _ = fs::rename(path, &bak);
        }
    }
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{}", line);
    }
}

fn unix_ts_str() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{}", secs)
}
