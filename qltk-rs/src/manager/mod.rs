pub mod captcha_charm;
pub mod challenge;
pub mod challenge_pool;
pub mod clan;
pub mod clan_aux;
pub mod events;
pub mod group_farm;
pub mod ops;
pub mod watchdog;

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tokio::sync::{watch, Mutex as AsyncMutex, Semaphore};

use crate::hub::Hub;
use crate::model::{now_unix_ms, Account, AccountRuntime, AppSettings, LogEntry};
use crate::notify::TelegramClient;
use crate::shard_pool::{ShardPool, SwarmLaunchSpec};
use crate::store::{layout, Store};
use crate::viewer_proc::ViewerManager;

use self::captcha_charm::CaptchaGateState;
use self::challenge::ChallengeCoordinator;
use self::clan::ClanState;
use self::events::ManagerHubBridge;
use self::group_farm::GroupFarmEngine;
use self::watchdog::MaintState;

const MAX_LOG_ENTRIES: usize = 500;
const SAME_IP_LAUNCH_GAP_MS: i64 = 1200;

pub type NotifyUiCb = Arc<dyn Fn() + Send + Sync>;

pub struct ManagerState {
    pub runtimes: HashMap<String, AccountRuntime>,
    pub desired_running: HashSet<String>,
    pub launching: HashSet<String>,
    pub start_batch_pending: HashSet<String>,
    pub session_gen: HashMap<String, u64>,
    pub launch_mode_override: HashMap<String, String>,
    pub start_queue: VecDeque<String>,
    pub start_queue_set: HashSet<String>,
    pub leader_ids: HashSet<String>,
    pub next_launch_seq: u64,
    pub auto_running: bool,
    pub auto_run_mode: String,

    pub sticky_sessions: HashMap<String, String>,
    pub same_ip_last_launch: HashMap<String, i64>,
    pub restart_times: HashMap<String, Vec<i64>>,
    pub fatal_errors: HashMap<String, String>,
    pub ip_limit_retries: HashMap<String, u32>,
    pub data_sync_soft_reopens: HashMap<String, u32>,
    pub known_loot_counts: HashMap<String, HashMap<String, usize>>,
    pub stuck_login_since: HashMap<String, i64>,
    pub spread_bucket_cd: HashMap<String, i64>,
    pub spread_acc_cd: HashMap<String, i64>,
    pub last_ram_sample_at: Option<Instant>,
    pub logs: VecDeque<LogEntry>,
}

impl Default for ManagerState {
    fn default() -> Self {
        Self {
            runtimes: HashMap::new(),
            desired_running: HashSet::new(),
            launching: HashSet::new(),
            start_batch_pending: HashSet::new(),
            session_gen: HashMap::new(),
            launch_mode_override: HashMap::new(),
            start_queue: VecDeque::new(),
            start_queue_set: HashSet::new(),
            leader_ids: HashSet::new(),
            next_launch_seq: 1,
            auto_running: false,
            auto_run_mode: String::new(),
            sticky_sessions: HashMap::new(),
            same_ip_last_launch: HashMap::new(),
            restart_times: HashMap::new(),
            fatal_errors: HashMap::new(),
            ip_limit_retries: HashMap::new(),
            data_sync_soft_reopens: HashMap::new(),
            known_loot_counts: HashMap::new(),
            stuck_login_since: HashMap::new(),
            spread_bucket_cd: HashMap::new(),
            spread_acc_cd: HashMap::new(),
            last_ram_sample_at: None,
            logs: VecDeque::with_capacity(MAX_LOG_ENTRIES),
        }
    }
}

impl ManagerState {
    pub fn running_count_locked(&self) -> usize {
        let mut set: HashSet<&str> = HashSet::new();
        for (id, rt) in &self.runtimes {
            if rt.running && !self.leader_ids.contains(id) {
                set.insert(id.as_str());
            }
        }
        for id in &self.launching {
            if !self.leader_ids.contains(id) {
                set.insert(id.as_str());
            }
        }
        set.len()
    }

    pub fn active_slots_locked(&self) -> usize {
        let mut set: HashSet<&str> = HashSet::new();
        for (id, rt) in &self.runtimes {
            if rt.running && !self.leader_ids.contains(id) {
                set.insert(id.as_str());
            }
        }
        for id in self.launching.iter().chain(&self.desired_running).chain(&self.start_batch_pending) {
            if !self.leader_ids.contains(id) {
                set.insert(id.as_str());
            }
        }
        set.len()
    }

    pub fn enqueue_locked(&mut self, id: &str, max_tabs: usize) {
        if self.start_queue_set.insert(id.to_string()) {
            self.start_queue.push_back(id.to_string());
        }
        let rt = self.runtimes.entry(id.to_string()).or_default();
        rt.account_id = id.to_string();
        if !rt.running {
            rt.fsm_state = "IDLE".into();
            rt.status_text = format!("⏳ Chờ luồng (tối đa {} tab)...", max_tabs);
        }
    }

    pub fn remove_from_queue_locked(&mut self, id: &str) {
        if self.start_queue_set.remove(id) {
            self.start_queue.retain(|x| x != id);
        }
    }

    pub fn pop_queue_locked(&mut self) -> Option<String> {
        let id = self.start_queue.pop_front()?;
        self.start_queue_set.remove(&id);
        Some(id)
    }

    pub fn is_circuit_open_locked(&mut self, id: &str, limit: i32) -> bool {
        let max_n = if limit > 0 { limit as usize } else { 5 };
        let cutoff = now_unix_ms() - 600_000;
        let list = self.restart_times.entry(id.to_string()).or_default();
        list.retain(|&t| t >= cutoff);
        list.len() >= max_n
    }
}

pub struct Manager {
    pub store: Arc<Store>,
    pub hub: Arc<Hub>,
    pub shards: Arc<ShardPool>,
    pub viewers: Arc<ViewerManager>,
    pub telegram: Arc<TelegramClient>,
    pub state: Mutex<ManagerState>,
    pub maint: Mutex<MaintState>,
    pub captcha_gate: Mutex<CaptchaGateState>,
    pub clan_state: Mutex<ClanState>,
    pub clan_coord_lock: AsyncMutex<()>,
    pub group_farm: Mutex<GroupFarmEngine>,
    pub challenge: Mutex<ChallengeCoordinator>,
    pub on_ui_change: NotifyUiCb,
    stop_tx: watch::Sender<bool>,
    pub stop_rx: watch::Receiver<bool>,
}

impl Manager {
    pub fn new(base_dir: PathBuf, store: Arc<Store>, on_ui_change: NotifyUiCb) -> Arc<Self> {
        let cfg = store.get_settings();
        let hub = Arc::new(Hub::new(cfg.socket_port as u16));
        let (stop_tx, stop_rx) = watch::channel(false);

        // Two-step Arc init so ShardPool's exit callback holds a Weak<Manager>
        let weak_slot: Arc<Mutex<Option<std::sync::Weak<Manager>>>> = Arc::new(Mutex::new(None));
        let weak_cb = weak_slot.clone();
        let on_swarm_exit = Arc::new(move |aid: String, reason: String| {
            if let Some(m) = weak_cb.lock().unwrap().as_ref().and_then(|w| w.upgrade()) {
                m.handle_swarm_account_exit(&aid, &reason);
            }
        });

        let shards = Arc::new(ShardPool::new(base_dir.clone(), on_swarm_exit));
        let viewers = Arc::new(ViewerManager::new(base_dir));

        let mgr = Arc::new(Self {
            store,
            hub,
            shards,
            viewers,
            telegram: Arc::new(TelegramClient::new()),
            state: Mutex::new(ManagerState::default()),
            maint: Mutex::new(MaintState::default()),
            captcha_gate: Mutex::new(CaptchaGateState::default()),
            clan_state: Mutex::new(ClanState::default()),
            clan_coord_lock: AsyncMutex::new(()),
            group_farm: Mutex::new(GroupFarmEngine::default()),
            challenge: Mutex::new(ChallengeCoordinator::default()),
            on_ui_change,
            stop_tx,
            stop_rx,
        });
        *weak_slot.lock().unwrap() = Some(Arc::downgrade(&mgr));
        mgr
    }

    pub async fn start(self: &Arc<Self>) -> Result<(), String> {
        let bridge = Arc::new(ManagerHubBridge { mgr: self.clone() });
        self.hub.start(bridge).await?;
        self.spawn_supervisor_loop();
        Ok(())
    }

    pub async fn stop(self: &Arc<Self>) {
        self.set_auto_running_with_mode(false, "");
        self.stop_all_tabs().await;
        self.viewers.close_all();
        self.shards.shutdown();
        let _ = self.stop_tx.send(true);
        self.hub.close();
    }

    pub fn notify_ui(&self) {
        (self.on_ui_change)();
    }

    pub fn effective_max_tabs(&self, cfg: &AppSettings) -> usize {
        let cap = if self.shards.is_available() { 2000 } else { 100 };
        let n = if cfg.max_tabs <= 0 { 5 } else { cfg.max_tabs as usize };
        n.min(cap)
    }

    pub fn set_auto_running_with_mode(&self, on: bool, mode: &str) {
        let clean = match mode.trim().to_ascii_lowercase().as_str() {
            "headless" => "headless",
            "visible" => "visible",
            _ => "",
        };
        {
            let mut st = self.state.lock().unwrap();
            st.auto_running = on;
            st.auto_run_mode = if on { clean.to_string() } else { String::new() };
        }
        self.notify_ui();
    }

    pub fn on_max_tabs_changed(&self) {
        self.notify_ui();
    }

    pub fn reset_circuit_breaker(&self, ids: &[String]) {
        let mut st = self.state.lock().unwrap();
        for id in ids {
            st.restart_times.remove(id);
            st.fatal_errors.remove(id);
            st.ip_limit_retries.remove(id);
            st.data_sync_soft_reopens.remove(id);
        }
    }

    pub fn record_restart(&self, id: &str) {
        let mut st = self.state.lock().unwrap();
        let now = now_unix_ms();
        let list = st.restart_times.entry(id.to_string()).or_default();
        list.push(now);
        list.retain(|&t| t >= now - 600_000);
        if let Some(rt) = st.runtimes.get_mut(id) {
            rt.restart_count += 1;
        }
    }

    fn plan_batch_start(&self, ids: &[String], mode: &str) -> Vec<String> {
        let cfg = self.store.get_settings();
        let max_tabs = self.effective_max_tabs(&cfg);
        let accs: HashMap<String, Account> = self.store.get_accounts().into_iter().map(|a| (a.id.clone(), a)).collect();

        let mut st = self.state.lock().unwrap();
        let avail = max_tabs.saturating_sub(st.active_slots_locked());
        let mut allocated = 0usize;
        let mut immediate = Vec::new();

        for id in ids {
            let Some(acc) = accs.get(id) else { continue };
            if acc.done {
                st.desired_running.remove(id);
                st.remove_from_queue_locked(id);
                let rt = st.runtimes.entry(id.clone()).or_default();
                rt.account_id = id.clone();
                rt.fsm_state = "DONE".into();
                continue;
            }
            if !mode.is_empty() {
                st.launch_mode_override.insert(id.clone(), mode.to_string());
            } else {
                st.launch_mode_override.remove(id);
            }
            let running = st.runtimes.get(id).map(|r| r.running).unwrap_or(false);
            let slotted = running
                || st.launching.contains(id)
                || st.desired_running.contains(id)
                || st.start_batch_pending.contains(id);
            if slotted {
                if !mode.is_empty() || !running {
                    immediate.push(id.clone());
                }
            } else if allocated < avail {
                allocated += 1;
                st.start_batch_pending.insert(id.clone());
                let rt = st.runtimes.entry(id.clone()).or_default();
                rt.account_id = id.clone();
                rt.fsm_state = "LOGIN".into();
                rt.status_text = "⏳ Chuẩn bị mở tab...".into();
                immediate.push(id.clone());
            } else {
                st.enqueue_locked(id, max_tabs);
            }
        }
        immediate
    }

    pub async fn start_accounts(self: &Arc<Self>, ids: &[String]) {
        let immediate = self.plan_batch_start(ids, "");
        self.notify_ui();
        self.launch_parallel(immediate, None, false).await;
    }

    pub async fn start_headless(self: &Arc<Self>, ids: &[String]) {
        self.reset_circuit_breaker(ids);
        // Close any open viewers so they cleanly become headless without reconnecting!
        for id in ids {
            self.viewers.close_viewer(id);
        }
        let immediate = self.plan_batch_start(ids, "headless");
        self.notify_ui();
        self.launch_parallel(immediate, Some("headless"), false).await;
    }

    pub async fn start_visible(self: &Arc<Self>, ids: &[String]) {
        self.reset_circuit_breaker(ids);
        let immediate = self.plan_batch_start(ids, "visible");
        self.notify_ui();
        self.launch_parallel(immediate, Some("visible"), false).await;
        let cfg = self.store.get_settings();
        if cfg.auto_arrange_grid {
            let mgr = self.clone();
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(650)).await;
                mgr.arrange_all_windows_opts(true);
            });
        }
    }

    /// Instant "Soi Tab": attaches live Rust `nro-viewer.exe` to an already-running headless account
    /// WITHOUT disconnecting or relogging! If stopped, starts it + opens viewer.
    pub async fn peek_account(self: &Arc<Self>, id: &str) {
        self.reset_circuit_breaker(&[id.to_string()]);
        let already_alive = self.shards.is_account_active(id);
        if already_alive {
            let _ = self.open_viewer_for_account(id, true);
            self.notify_ui();
            return;
        }
        let immediate = self.plan_batch_start(&[id.to_string()], "visible");
        self.notify_ui();
        self.launch_parallel(immediate, Some("visible"), true).await;
    }

    async fn launch_parallel(self: &Arc<Self>, ids: Vec<String>, force_mode: Option<&str>, is_peek: bool) {
        let sem = Arc::new(Semaphore::new(8));
        let mut handles = Vec::with_capacity(ids.len());
        let mode_owned = force_mode.map(|s| s.to_string());
        for id in ids {
            let mgr = self.clone();
            let sem_c = sem.clone();
            let mo = mode_owned.clone();
            handles.push(tokio::spawn(async move {
                let _p = sem_c.acquire().await.ok();
                let _ = mgr.start_one_internal(&id, mo.as_deref(), is_peek).await;
            }));
        }
        for h in handles {
            let _ = h.await;
        }
    }

    pub async fn start_one_internal(
        self: &Arc<Self>,
        account_id: &str,
        force_mode: Option<&str>,
        is_peek: bool,
    ) -> Result<(), String> {
        if !layout::runtime_integrity_ok() {
            return Err("Lỗi toàn vẹn nhị phân".into());
        }
        let Some(acc) = self.store.get_account_by_id(account_id) else {
            self.state.lock().unwrap().start_batch_pending.remove(account_id);
            return Err("không tìm thấy tài khoản".into());
        };
        if acc.done {
            self.state.lock().unwrap().start_batch_pending.remove(account_id);
            return Ok(());
        }
        let server = self.store.get_server_by_id(&acc.server_id).ok_or("chưa cấu hình máy chủ")?;
        let prof = self.store.get_profile_by_id(&acc.profile_id).unwrap_or_default();
        let cfg = self.store.get_settings();
        let clan_cfg = self.store.get_clan_config();

        // Check desired mode: headless vs visible (viewer attached)
        let want_visible = {
            let st = self.state.lock().unwrap();
            let eff_mode = force_mode
                .map(|s| s.to_string())
                .or_else(|| st.launch_mode_override.get(account_id).cloned())
                .unwrap_or_else(|| if st.auto_running { st.auto_run_mode.clone() } else { String::new() });
            match eff_mode.as_str() {
                "visible" => true,
                "headless" => false,
                _ => {
                    if matches!(acc.account_role.as_str(), "clan_leader" | "gold_mule") {
                        !clan_cfg.leader_headless
                    } else {
                        !prof.headless_mode && !prof.black_screen_vps
                    }
                }
            }
        };

        // If already running in Rust swarm, instant toggle viewer without restarting!
        if self.shards.is_account_active(account_id) {
            self.state.lock().unwrap().start_batch_pending.remove(account_id);
            if want_visible {
                let _ = self.open_viewer_for_account(account_id, is_peek);
            } else {
                self.viewers.close_viewer(account_id);
            }
            self.notify_ui();
            return Ok(());
        }

        // Acquire launching lock & generation token (`session_gen` anti-race invariant!)
        let my_gen = {
            let mut st = self.state.lock().unwrap();
            st.start_batch_pending.remove(account_id);
            if !st.launching.insert(account_id.to_string()) {
                return Ok(());
            }
            st.desired_running.insert(account_id.to_string());
            if matches!(acc.account_role.as_str(), "clan_leader" | "gold_mule") {
                st.leader_ids.insert(account_id.to_string());
            } else {
                st.leader_ids.remove(account_id);
            }
            let g = st.session_gen.entry(account_id.to_string()).or_insert(0);
            *g += 1;
            let gen = *g;
            let seq = st.next_launch_seq;
            st.next_launch_seq += 1;
            let rt = st.runtimes.entry(account_id.to_string()).or_default();
            rt.account_id = account_id.to_string();
            rt.running = true;
            rt.connected = false;
            rt.started_at = now_unix_ms();
            rt.launch_seq = seq;
            rt.last_heartbeat = rt.started_at;
            rt.fsm_state = "LOGIN".into();
            rt.status_text = "Đang khởi động Rust Engine...".into();
            rt.headless = !want_visible;
            gen
        };

        // Per-IP launch pacing (NEVER blocks accounts on different proxies!)
        let (proxy_str, proxy_type, proxy_label) = self.resolve_proxy_for_account(&acc, &cfg);
        let ip_key = if proxy_str.is_empty() || proxy_str == "home" {
            "home".to_string()
        } else {
            proxy_str.clone()
        };
        let wait_ms = {
            let mut st = self.state.lock().unwrap();
            let now = now_unix_ms();
            let prev = st.same_ip_last_launch.get(&ip_key).copied().unwrap_or(0);
            let next_slot = (prev + SAME_IP_LAUNCH_GAP_MS).max(now);
            st.same_ip_last_launch.insert(ip_key, next_slot);
            (next_slot - now).max(0) as u64
        };
        if wait_ms > 0 {
            tokio::time::sleep(Duration::from_millis(wait_ms)).await;
        }

        // Re-check `desired_running && session_gen == my_gen` right BEFORE spawning!
        let still_valid = {
            let st = self.state.lock().unwrap();
            st.desired_running.contains(account_id)
                && st.session_gen.get(account_id).copied() == Some(my_gen)
                && !self.maint.lock().unwrap().in_maintenance
                && !self.maint.lock().unwrap().outside_schedule
        };
        if !still_valid {
            let mut st = self.state.lock().unwrap();
            st.launching.remove(account_id);
            if st.session_gen.get(account_id).copied() == Some(my_gen) {
                if let Some(rt) = st.runtimes.get_mut(account_id) {
                    rt.running = false;
                    rt.fsm_state = "IDLE".into();
                    rt.status_text = "Đã hủy mở tab".into();
                }
            }
            return Ok(());
        }

        let spec = SwarmLaunchSpec {
            account: acc.clone(),
            server,
            profile: prof,
            proxy_str,
            proxy_type,
            hub_port: self.hub.port(),
            clan_join_mode: self.resolve_clan_join_mode(&acc),
        };

        let spawn_res = self.shards.start_account(spec).await;

        // Re-check `desired_running && session_gen == my_gen` right AFTER spawning!
        let post_valid = {
            let mut st = self.state.lock().unwrap();
            st.launching.remove(account_id);
            let ok = st.desired_running.contains(account_id)
                && st.session_gen.get(account_id).copied() == Some(my_gen);
            if ok {
                if let Ok(pid) = spawn_res {
                    if let Some(rt) = st.runtimes.get_mut(account_id) {
                        rt.running = true;
                        rt.pid = pid;
                        rt.active_proxy = proxy_label;
                        rt.headless = !want_visible;
                    }
                } else if let Err(ref e) = spawn_res {
                    if e.contains("không tìm thấy file game") {
                        st.desired_running.remove(account_id);
                    }
                    if let Some(rt) = st.runtimes.get_mut(account_id) {
                        rt.running = false;
                        rt.fsm_state = "ERROR".into();
                        rt.status_text = e.clone();
                        rt.last_error = e.clone();
                    }
                }
            }
            ok
        };

        if !post_valid {
            self.shards.stop_account(account_id);
            return Ok(());
        }

        match spawn_res {
            Ok(_) => {
                if want_visible {
                    let _ = self.open_viewer_for_account(account_id, is_peek);
                }
                self.notify_ui();
                Ok(())
            }
            Err(e) => {
                self.add_log("ERROR", &acc.username, &e);
                self.notify_ui();
                Err(e)
            }
        }
    }

    pub fn open_viewer_for_account(self: &Arc<Self>, account_id: &str, is_peek: bool) -> Result<u32, String> {
        let acc = self.store.get_account_by_id(account_id).ok_or("không tìm thấy acc")?;
        let sv_name = self.store.get_server_by_id(&acc.server_id).map(|s| s.name).unwrap_or_else(|| acc.server_id.clone());
        let cfg = self.store.get_settings();
        let title = self.build_window_title(&acc, &sv_name, cfg.privacy_mode);
        let eco = "lite";
        let mgr_weak = Arc::downgrade(self);
        let on_closed = Arc::new(move |aid: String, _was_peek: bool| {
            // Closing the viewer window seamlessly returns the tab to headless SLL without stopping the bot!
            if let Some(m) = mgr_weak.upgrade() {
                {
                    let mut st = m.state.lock().unwrap();
                    if let Some(rt) = st.runtimes.get_mut(&aid) {
                        rt.headless = true;
                        rt.hwnd = 0;
                    }
                }
                m.notify_ui();
            }
        });
        let pid = self.viewers.open_viewer(
            account_id,
            &title,
            self.hub.port(),
            cfg.window_width,
            cfg.window_height,
            eco,
            is_peek,
            on_closed,
        )?;
        {
            let mut st = self.state.lock().unwrap();
            if let Some(rt) = st.runtimes.get_mut(account_id) {
                rt.headless = false;
            }
        }
        Ok(pid)
    }

    pub fn build_window_title(&self, acc: &Account, server_name: &str, privacy: bool) -> String {
        let label = if privacy {
            "Acc ***".to_string()
        } else {
            acc.username.clone()
        };
        format!("{} | {} | {}", layout::window_title_prefix(), label, server_name)
    }
}
