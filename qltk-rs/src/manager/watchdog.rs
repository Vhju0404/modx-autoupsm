use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;

use crate::model::{now_unix_ms, Account, TimeWindow};
use crate::proxy;
use super::Manager;

#[derive(Default)]
pub struct MaintState {
    pub in_maintenance: bool,
    pub outside_schedule: bool,
    pub dynamic_active: bool,
    pub reason: String,
    pub dynamic_until: Option<Instant>,
    pub last_probe_at: Option<Instant>,
    pub last_check_at: Option<Instant>,
    pub last_wake_at: Option<Instant>,
    pub probe_in_flight: bool,
}

/// Fixed Vietnam time (`UTC+7`, Asia/Ho_Chi_Minh) minutes since midnight —
/// NEVER depends on the host OS/VPS timezone (e.g. `+08:00`, `UTC`, `-05:00`).
pub(crate) fn vn_hhmm_minutes_from_unix_secs(unix_secs: i64) -> i32 {
    let vn_secs = (unix_secs + 7 * 3600).rem_euclid(86_400);
    (vn_secs / 60) as i32
}

fn current_vn_hhmm_minutes() -> i32 {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    vn_hhmm_minutes_from_unix_secs(secs)
}

fn parse_hhmm(s: &str) -> Option<i32> {
    let mut parts = s.trim().split(':');
    let h: i32 = parts.next()?.trim().parse().ok()?;
    let m: i32 = parts.next()?.trim().parse().ok()?;
    if (0..24).contains(&h) && (0..60).contains(&m) {
        Some(h * 60 + m)
    } else {
        None
    }
}

pub fn is_in_time_window(cur_min: i32, start: &str, end: &str) -> bool {
    let (Some(s), Some(e)) = (parse_hhmm(start), parse_hhmm(end)) else {
        return false;
    };
    if s == e {
        return false;
    }
    if s < e {
        cur_min >= s && cur_min < e
    } else {
        cur_min >= s || cur_min < e
    }
}

pub fn is_in_any_time_window(cur_min: i32, windows: &[TimeWindow]) -> bool {
    let valid: Vec<&TimeWindow> = windows
        .iter()
        .filter(|w| parse_hhmm(&w.start).is_some() && parse_hhmm(&w.end).is_some())
        .collect();
    if valid.is_empty() {
        return true;
    }
    valid.iter().any(|w| is_in_time_window(cur_min, &w.start, &w.end))
}

pub(crate) fn is_stuck_login_candidate(fsm_state: &str, status: &str) -> bool {
    if fsm_state != "LOGIN" {
        return false;
    }
    let low = status.to_lowercase();
    for ok_kw in [
        "bảo trì",
        "bao tri",
        "tạo nhân vật",
        "tạo nv",
        "createchar",
        "18+",
        "khai báo",
        "registerkyc",
        "cooldown",
        "tải dữ liệu",
        "đồng bộ",
        "tồn tại (21)",
        "chờ lượt",
        "chờ proxy",
        "kết nối",
        "server bận",
        "quá tải",
        "vui lòng chờ",
        "khởi động rust",
        "khởi động client rust",
        "phase=handshake",
        "phase=loggingin",
        "eof(",
        "notice=",
    ] {
        if low.contains(ok_kw) {
            return false;
        }
    }
    true
}

/// Real NRO cmd -27 handshake probe over an open TCP stream (direct or through proxy).
pub async fn probe_nro_handshake_on_stream(mut stream: TcpStream, dur: Duration) -> bool {
    let fut = async move {
        if stream.write_all(&[0xE5, 0x00, 0x00]).await.is_err() {
            return false;
        }
        let mut hdr = [0u8; 3];
        if stream.read_exact(&mut hdr).await.is_err() {
            return false;
        }
        if hdr[0] != 0xE5 {
            return false;
        }
        let body_len = u16::from_be_bytes([hdr[1], hdr[2]]) as usize;
        if !(2..=4096).contains(&body_len) {
            return false;
        }
        let mut body = vec![0u8; body_len];
        if stream.read_exact(&mut body).await.is_err() {
            return false;
        }
        let key_len = body[0] as usize;
        key_len >= 1 && key_len < body_len
    };
    timeout(dur, fut).await.unwrap_or(false)
}

impl Manager {
    pub fn spawn_supervisor_loop(self: &Arc<Self>) {
        let mgr = self.clone();
        let mut stop_rx = self.stop_rx.clone();
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(Duration::from_secs(2));
            loop {
                tokio::select! {
                    _ = stop_rx.changed() => {
                        if *stop_rx.borrow() { break; }
                    }
                    _ = ticker.tick() => {
                        mgr.tick_supervisor().await;
                    }
                }
            }
        });
    }

    async fn tick_supervisor(self: &Arc<Self>) {
        if !crate::store::layout::runtime_integrity_ok() {
            self.stop_all_tabs_internal("Lỗi toàn vẹn nhị phân", false).await;
            return;
        }
        let _ = tokio::task::spawn_blocking(crate::win32::util::close_crash_dialogs).await;

        let cfg = self.store.get_settings();
        let cur_min = current_vn_hhmm_minutes();

        // 1. Custom schedule windows
        if cfg.schedule_enabled {
            let inside = is_in_any_time_window(cur_min, &cfg.schedule_windows);
            let transitioned_out = {
                let mut m = self.maint.lock().unwrap();
                let was_out = m.outside_schedule;
                m.outside_schedule = !inside;
                if !inside {
                    m.reason = "Nghỉ ngoài khung giờ chơi".into();
                } else if was_out && !m.in_maintenance {
                    m.reason.clear();
                }
                !inside && !was_out
            };
            if transitioned_out {
                self.stop_all_tabs_internal("Nghỉ ngoài khung giờ chơi", true).await;
                self.notify_ui();
            }
            if !inside {
                return;
            }
        } else {
            let mut m = self.maint.lock().unwrap();
            if m.outside_schedule {
                m.outside_schedule = false;
                if !m.in_maintenance { m.reason.clear(); }
            }
        }

        // 2. Scheduled & Dynamic Smart Maintenance
        let in_sched_maint = cfg.maintenance_enabled
            && is_in_time_window(cur_min, &cfg.maintenance_start, &cfg.maintenance_end);
        if in_sched_maint {
            let entered = {
                let mut m = self.maint.lock().unwrap();
                let was = m.in_maintenance;
                m.in_maintenance = true;
                m.reason = format!("Bảo trì định kỳ ({} - {})", cfg.maintenance_start, cfg.maintenance_end);
                !was
            };
            if entered {
                self.stop_all_tabs_internal("Nghỉ bảo trì định kỳ", true).await;
                self.notify_ui();
            }
            return;
        }

        let should_probe_wake = {
            let mut m = self.maint.lock().unwrap();
            if m.in_maintenance || m.dynamic_active {
                let ready_time = m.dynamic_until.map(|u| Instant::now() >= u).unwrap_or(true);
                let interval_ok = m.last_probe_at.map(|t| t.elapsed() >= Duration::from_secs(20)).unwrap_or(true);
                if ready_time && interval_ok && !m.probe_in_flight {
                    m.probe_in_flight = true;
                    m.last_probe_at = Some(Instant::now());
                    true
                } else {
                    false
                }
            } else {
                false
            }
        };
        if should_probe_wake {
            let mgr = self.clone();
            tokio::spawn(async move {
                let alive = mgr.probe_any_server_port().await;
                let mut m = mgr.maint.lock().unwrap();
                m.probe_in_flight = false;
                if alive {
                    m.in_maintenance = false;
                    m.dynamic_active = false;
                    m.dynamic_until = None;
                    m.reason.clear();
                    m.last_wake_at = Some(Instant::now());
                    drop(m);
                    mgr.add_log("INFO", "SYSTEM", "Server NRO đã mở lại — Watchdog tự động mở lại dàn acc!");
                    mgr.notify_ui();
                }
            });
        }
        if self.maint.lock().unwrap().in_maintenance {
            return;
        }

        // 3. Watchdog + RAM sampling (every 3s)
        let now = now_unix_ms();
        let startup_timeout_ms = if cfg.startup_timeout_sec >= 20 {
            (cfg.startup_timeout_sec as i64) * 1000
        } else {
            45_000
        };
        let sample_ram = {
            let mut st = self.state.lock().unwrap();
            let ok = st.last_ram_sample_at.map(|t| t.elapsed() >= Duration::from_secs(3)).unwrap_or(true);
            if ok { st.last_ram_sample_at = Some(Instant::now()); }
            ok
        };
        let swarm_total_kb = if sample_ram { self.shards.total_memory_kb() } else { -1 };
        let swarm_active_cnt = self.shards.total_active().max(1) as i32;

        let valid_acc_ids: HashSet<String> = self.store.get_accounts().into_iter().map(|a| a.id).collect();
        let mut dead_or_hung: Vec<(String, &'static str)> = Vec::new();
        let mut exited_unexpectedly: Vec<String> = Vec::new();

        {
            let mut st = self.state.lock().unwrap();
            st.runtimes.retain(|k, _| valid_acc_ids.contains(k));
            let rt_keys: Vec<String> = st.runtimes.keys().cloned().collect();
            for id in rt_keys {
                let client_pid = self.viewers.get_pid(&id);
                let alive = self.shards.is_account_active(&id) || client_pid > 0;
                let is_desired = st.desired_running.contains(&id);
                let is_launching = st.launching.contains(&id);
                let rt = st.runtimes.get_mut(&id).unwrap();
                if !rt.running {
                    continue;
                }
                if sample_ram {
                    let swarm_on = self.shards.is_account_active(&id);
                    if swarm_on && swarm_total_kb >= 0 {
                        let share = swarm_total_kb / swarm_active_cnt;
                        rt.swarm_total_kb = swarm_total_kb;
                        if client_pid > 0 {
                            let (_priv_kb, ws_kb) = crate::win32::util::get_process_memory_kb(client_pid);
                            rt.ram_kb = ws_kb + share;
                            rt.ram_mb = (ws_kb + 512) / 1024;
                        } else {
                            rt.ram_kb = share;
                            rt.ram_mb = 0;
                        }
                    } else if client_pid > 0 {
                        let (_priv_kb, ws_kb) = crate::win32::util::get_process_memory_kb(client_pid);
                        rt.swarm_total_kb = 0;
                        rt.ram_kb = ws_kb;
                        rt.ram_mb = (ws_kb + 512) / 1024;
                    }
                }
                if !alive && !is_launching {
                    rt.running = false;
                    rt.connected = false;
                    rt.pid = 0;
                    rt.launch_seq = 0;
                    if !matches!(rt.fsm_state.as_str(), "DONE" | "ERROR") {
                        rt.fsm_state = "IDLE".into();
                        rt.status_text = "Tab vừa thoát — Watchdog chuẩn bị mở lại...".into();
                    }
                    if is_desired {
                        exited_unexpectedly.push(id.clone());
                    }
                    continue;
                }
                if !rt.connected && rt.started_at > 0 && now - rt.started_at > startup_timeout_ms {
                    dead_or_hung.push((id.clone(), "Quá thời gian khởi động (Watchdog restart)"));
                    continue;
                }
                if rt.connected && rt.last_heartbeat > 0 && now - rt.last_heartbeat > 75_000 {
                    dead_or_hung.push((id.clone(), "Mất tín hiệu >75s (Watchdog restart)"));
                    continue;
                }
                if rt.connected && is_stuck_login_candidate(&rt.fsm_state, &rt.status_text) {
                    let stuck_since = st.stuck_login_since.entry(id.clone()).or_insert(now);
                    if now - *stuck_since >= 150_000 {
                        dead_or_hung.push((id.clone(), "Kẹt màn hình đăng nhập >150s"));
                    }
                } else {
                    st.stuck_login_since.remove(&id);
                }
            }
        }

        for id in exited_unexpectedly {
            self.record_restart(&id);
        }
        if !dead_or_hung.is_empty() {
            let acc_names: HashMap<String, String> = self
                .store
                .get_accounts()
                .into_iter()
                .map(|a| (a.id, a.username))
                .collect();
            for (id, reason) in dead_or_hung {
                if let Some(uname) = acc_names.get(&id) {
                    self.add_log("WARN", uname, &format!("[WATCHDOG] {}", reason));
                }
                self.record_restart(&id);
                self.stop_one_internal(&id, reason, true).await;
            }
            self.trigger_server_maintenance_probe_async();
        }

        // 3b. Sweep any running Tab 1 account already at/past NV #16 (done -> stop immediately & move to Win DT!)
        let finished_running: Vec<(Account, i64, i32)> = {
            let accs = self.store.get_accounts();
            let profs: HashMap<String, crate::model::FarmProfile> = self
                .store
                .get_profiles()
                .into_iter()
                .map(|p| (p.id.clone(), p))
                .collect();
            let st = self.state.lock().unwrap();
            let mut hits = Vec::new();
            for acc in accs {
                let Some(rt) = st.runtimes.get(&acc.id) else { continue };
                if !rt.running && !st.desired_running.contains(&acc.id) { continue; }
                let Some(prof) = profs.get(&acc.profile_id) else { continue };
                if super::group_farm::is_tab1_pipeline_finished(&acc, prof, rt.task_id) {
                    hits.push((acc, rt.power.max(0), rt.task_id));
                }
            }
            hits
        };
        for (acc, pow, tid) in finished_running {
            let eff_pow = pow.max(acc.reached_power);
            let eff_task = tid.max(acc.reached_task);
            if !acc.done {
                let _ = self.store.mark_account_milestone_done(
                    &acc.id,
                    "Đã xong NV #16 -> tự chuyển Win DT",
                    eff_pow,
                    eff_task,
                );
            }
            if eff_task >= 17 {
                self.feed_completed_tab1_to_windt(&acc, eff_pow, eff_task);
            }
            self.stop_one_internal(&acc.id, "Đã đạt mốc -> chuyển sang Win DT", false).await;
        }

        // 4. Group Farm + Solo Zone Spread + Continuous Auto-Arrange whenever windows open/close
        self.tick_group_farm();
        self.spread_crowded_own_zones(now);
        self.auto_arrange_if_enabled(false);

        // 5. Watchdog 24/7 Per-IP Batch Reopen (no global 1-tab/3s bottleneck — GEMINI.md Rule #8.2!)
        let max_tabs = self.effective_max_tabs(&cfg);
        let reopen_batch: Vec<String> = {
            let mut st = self.state.lock().unwrap();
            let running = st.running_count_locked();
            let avail = max_tabs.saturating_sub(running).min(8);
            let mut picks = Vec::new();
            if avail > 0 {
                let accs = self.store.get_accounts();
                for acc in accs {
                    if picks.len() >= avail { break; }
                    if !st.desired_running.contains(&acc.id) { continue; }
                    if self.check_and_finalize_tab1_done_before_start(&acc) || st.fatal_errors.contains_key(&acc.id) {
                        st.desired_running.remove(&acc.id);
                        continue;
                    }
                    if st.launching.contains(&acc.id) || st.start_batch_pending.contains(&acc.id) {
                        continue;
                    }
                    if st.runtimes.get(&acc.id).map(|r| r.running).unwrap_or(false) {
                        continue;
                    }
                    if st.is_circuit_open_locked(&acc.id, cfg.max_restarts_10min) {
                        st.desired_running.remove(&acc.id);
                        let rt = st.runtimes.entry(acc.id.clone()).or_default();
                        rt.fsm_state = "ERROR".into();
                        rt.status_text = format!("Ngắt mạch: khởi động lại quá {} lần / 10 phút", cfg.max_restarts_10min.max(5));
                        continue;
                    }
                    st.start_batch_pending.insert(acc.id.clone());
                    picks.push(acc.id);
                }
            }
            picks
        };
        for id in reopen_batch {
            let mgr = self.clone();
            tokio::spawn(async move {
                let _ = mgr.start_one_internal(&id, None, false).await;
            });
        }

        // 6. FIFO Start Queue Drain
        let queue_batch: Vec<String> = {
            let mut st = self.state.lock().unwrap();
            let mut batch = Vec::new();
            while batch.len() < 8 && st.active_slots_locked() + batch.len() < max_tabs {
                let Some(id) = st.pop_queue_locked() else { break };
                st.start_batch_pending.insert(id.clone());
                batch.push(id);
            }
            batch
        };
        if !queue_batch.is_empty() {
            self.reset_circuit_breaker(&queue_batch);
            for id in queue_batch {
                let mgr = self.clone();
                tokio::spawn(async move {
                    let _ = mgr.start_one_internal(&id, None, false).await;
                });
            }
        }

        // 7. Clan Coordinator + Aux Helpers + Challenge Watchdog
        self.tick_clan_coordinator();

        // 7b. Auto-recover transient circuit-breaker ERRORs once their 10-minute window expires
        // so stale red warnings clear automatically even when all max_tabs slots are busy farming.
        self.recover_expired_circuit_breakers(cfg.max_restarts_10min);

        // 8. AutoRunning Rotation
        let auto_batch: Vec<(String, Option<String>)> = {
            let mut st = self.state.lock().unwrap();
            let mut batch = Vec::new();
            if st.auto_running {
                let avail = max_tabs.saturating_sub(st.active_slots_locked()).min(8);
                if avail > 0 {
                    let mode_opt = if st.auto_run_mode.is_empty() { None } else { Some(st.auto_run_mode.clone()) };
                    let accs = self.store.get_accounts();
                    for acc in accs {
                        if batch.len() >= avail { break; }
                        if self.check_and_finalize_tab1_done_before_start(&acc)
                            || matches!(acc.account_role.as_str(), "clan_leader" | "gold_mule")
                            || st.fatal_errors.contains_key(&acc.id)
                            || st.desired_running.contains(&acc.id)
                            || st.launching.contains(&acc.id)
                            || st.start_batch_pending.contains(&acc.id)
                            || st.runtimes.get(&acc.id).map(|r| r.running).unwrap_or(false)
                            || st.is_circuit_open_locked(&acc.id, cfg.max_restarts_10min)
                        {
                            continue;
                        }
                        st.start_batch_pending.insert(acc.id.clone());
                        batch.push((acc.id, mode_opt.clone()));
                    }
                }
            }
            batch
        };
        for (id, mode_opt) in auto_batch {
            let mgr = self.clone();
            tokio::spawn(async move {
                let _ = mgr.start_one_internal(&id, mode_opt.as_deref(), false).await;
            });
        }

        // 9. Isolated Zone 3 (Setup Tới Win DT) & Zone 4 (Auto Học Skill) Watchdogs
        self.tick_windt_supervisor().await;
        self.tick_skill_supervisor().await;
    }

    pub(crate) fn recover_expired_circuit_breakers(&self, max_restarts_10min: i32) -> usize {
        let mut recovered = 0usize;
        {
            let mut st = self.state.lock().unwrap();
            let cand_ids: Vec<String> = st
                .runtimes
                .iter()
                .filter(|(id, rt)| {
                    !rt.running
                        && rt.fsm_state == "ERROR"
                        && rt.last_error.is_empty()
                        && rt.status_text.contains("Ngắt mạch")
                        && !st.fatal_errors.contains_key(*id)
                })
                .map(|(id, _)| id.clone())
                .collect();

            for id in cand_ids {
                if !st.is_circuit_open_locked(&id, max_restarts_10min) {
                    if let Some(rt) = st.runtimes.get_mut(&id) {
                        rt.fsm_state = "IDLE".into();
                        rt.status_text = "Hết ngắt mạch — sẵn sàng tự chạy lại".into();
                    }
                    st.ip_limit_retries.remove(&id);
                    st.data_sync_soft_reopens.remove(&id);
                    st.stuck_login_since.remove(&id);
                    recovered += 1;
                }
            }
        }
        if recovered > 0 {
            self.notify_ui();
        }
        recovered
    }

    fn spread_crowded_own_zones(&self, now: i64) {
        let accounts = self.store.get_accounts();
        let profiles: HashMap<String, crate::model::FarmProfile> = self.store.get_profiles().into_iter().map(|p| (p.id.clone(), p)).collect();
        let runtimes = self.state.lock().unwrap().runtimes.clone();

        let mut buckets: HashMap<(String, i32, i32), Vec<String>> = HashMap::new();
        for acc in &accounts {
            if matches!(acc.account_role.as_str(), "clan_leader" | "gold_mule") { continue; }
            let Some(prof) = profiles.get(&acc.profile_id) else { continue };
            if prof.group_farm_enabled { continue; }
            let zm = if acc.zone_mode.is_empty() || acc.zone_mode == "profile" { &prof.zone_strategy } else { &acc.zone_mode };
            if zm == "fixed" { continue; }
            let Some(rt) = runtimes.get(&acc.id) else { continue };
            if !rt.running || !rt.connected || rt.paused || rt.in_private_map || rt.zone_id < 0 { continue; }
            if !matches!(rt.fsm_state.as_str(), "FARM" | "QUEST") { continue; }
            if rt.map_id < 0 || matches!(rt.map_id, 21..=26 | 39..=47 | 84) { continue; }
            if now - rt.started_at < 18_000 { continue; }
            buckets.entry((acc.server_id.clone(), rt.map_id, rt.zone_id)).or_default().push(acc.id.clone());
        }

        let mut to_switch = Vec::new();
        {
            let mut st = self.state.lock().unwrap();
            for ((sv, mid, zid), mut ids) in buckets {
                if ids.len() <= 3 { continue; }
                let bkey = format!("{}:{}:{}", sv, mid, zid);
                if now - st.spread_bucket_cd.get(&bkey).copied().unwrap_or(0) < 12_000 { continue; }
                ids.sort();
                if let Some(pick) = ids.into_iter().rev().find(|id| now - st.spread_acc_cd.get(id).copied().unwrap_or(0) >= 25_000) {
                    st.spread_bucket_cd.insert(bkey, now);
                    st.spread_acc_cd.insert(pick.clone(), now);
                    to_switch.push(pick);
                }
            }
        }
        for aid in to_switch {
            let _ = self.hub.send_to(&aid, "switch_zone", Some(serde_json::json!({ "zone_id": -1 })));
        }
    }

    pub fn trigger_server_maintenance_probe_async(self: &Arc<Self>) {
        let now = now_unix_ms();
        let live_in_world = {
            let st = self.state.lock().unwrap();
            st.runtimes
                .values()
                .filter(|r| r.running && r.connected && !r.char_name.is_empty() && now - r.last_heartbeat <= 20_000)
                .count()
        };
        if live_in_world >= 3 {
            return;
        }
        let should_run = {
            let mut m = self.maint.lock().unwrap();
            if m.probe_in_flight || m.in_maintenance {
                false
            } else if m.last_check_at.map(|t| t.elapsed() < Duration::from_secs(12)).unwrap_or(false) {
                false
            } else {
                m.probe_in_flight = true;
                m.last_check_at = Some(Instant::now());
                true
            }
        };
        if !should_run {
            return;
        }
        let mgr = self.clone();
        tokio::spawn(async move {
            let ok = mgr.probe_any_server_port().await;
            if ok {
                mgr.maint.lock().unwrap().probe_in_flight = false;
                return;
            }
            {
                let mut m = mgr.maint.lock().unwrap();
                m.probe_in_flight = false;
                m.dynamic_active = true;
                m.in_maintenance = true;
                m.reason = "Phát hiện Server NRO đang bảo trì / mất kết nối".into();
                m.dynamic_until = Some(Instant::now() + Duration::from_secs(60));
                m.last_probe_at = None;
            }
            {
                let mut st = mgr.state.lock().unwrap();
                st.restart_times.clear();
                st.data_sync_soft_reopens.clear();
            }
            mgr.add_log("WARN", "SYSTEM", "Server NRO không phản hồi (-27) — tạm dừng chờ bảo trì 60s");
            mgr.stop_all_tabs_internal("Server NRO đang bảo trì...", true).await;
            mgr.notify_ui();
        });
    }

    pub fn handle_server_maintenance_event(self: &Arc<Self>, username: &str, server_id: &str, message: &str) {
        let imminent = message.to_ascii_lowercase().starts_with("imminent|");
        self.add_log("WARN", username, &format!("Thông báo bảo trì: {}", message));
        if !imminent {
            let mgr = self.clone();
            let sv_id = server_id.to_string();
            let msg_txt = message.to_string();
            tokio::spawn(async move {
                let alive = if let Some(s) = mgr.store.get_server_by_id(&sv_id) {
                    mgr.probe_server_host(s.host, if s.port > 0 { s.port as u16 } else { 14445 }).await
                } else {
                    mgr.probe_any_server_port().await
                };
                if alive {
                    mgr.add_log("INFO", "SYSTEM", &format!("Server {} vẫn mở (-27 OK) — bỏ qua báo giả bảo trì", sv_id));
                    return;
                }
                let already = {
                    let mut m = mgr.maint.lock().unwrap();
                    let was = m.dynamic_active;
                    m.dynamic_active = true; m.in_maintenance = true;
                    m.reason = format!("Server bảo trì: {}", msg_txt);
                    m.dynamic_until = Some(Instant::now() + Duration::from_secs(45));
                    m.last_probe_at = None;
                    was
                };
                if !already { mgr.stop_all_tabs_internal("Tạm dừng chờ Server bảo trì...", true).await; }
                mgr.notify_ui();
            });
            return;
        }
        let already_maint = {
            let mut m = self.maint.lock().unwrap();
            let was = m.dynamic_active;
            m.dynamic_active = true; m.in_maintenance = true;
            m.reason = format!("Server bảo trì (≤1p): {}", message);
            m.dynamic_until = Some(Instant::now() + Duration::from_secs(90));
            m.last_probe_at = None;
            was
        };
        if !already_maint {
            let mgr = self.clone();
            tokio::spawn(async move { mgr.stop_all_tabs_internal("Tạm dừng chờ Server bảo trì...", true).await; });
        }
        self.notify_ui();
    }

    pub fn clear_dynamic_maintenance(&self) {
        let mut m = self.maint.lock().unwrap();
        if m.dynamic_active {
            m.dynamic_active = false;
            m.in_maintenance = false;
            m.dynamic_until = None;
            m.last_probe_at = None;
            m.reason.clear();
        }
    }

    pub async fn probe_server_host(&self, host: String, port: u16) -> bool {
        let proxies = self.store.get_proxies();
        let mut handles = Vec::new();
        let (dh, dp) = (host.clone(), port);
        handles.push(tokio::spawn(async move {
            if let Ok(stream) = crate::fresh_dns::connect_direct_fresh(&dh, dp, Duration::from_millis(3200)).await {
                return probe_nro_handshake_on_stream(stream, Duration::from_millis(3200)).await;
            }
            false
        }));
        for p in proxies.into_iter().filter(|p| p.status != "die").take(4) {
            let (th, tp) = (host.clone(), port);
            handles.push(tokio::spawn(async move {
                if let Ok(stream) = proxy::dial_target(&p, &th, tp, Duration::from_millis(4500)).await {
                    return probe_nro_handshake_on_stream(stream, Duration::from_millis(4500)).await;
                }
                false
            }));
        }
        for h in handles {
            if matches!(h.await, Ok(true)) {
                return true;
            }
        }
        false
    }

    pub async fn probe_any_server_port(&self) -> bool {
        let servers = self.store.get_servers();
        let srv_map: HashMap<String, (String, u16)> = servers
            .iter()
            .map(|s| (s.id.clone(), (s.host.clone(), if s.port > 0 { s.port as u16 } else { 14445 })))
            .collect();
        // Probe the ACTUAL server(s) the user's accounts are running on (e.g. Super 3:17001), NOT hardcoded Vũ trụ 1!
        let mut targets: Vec<(String, u16)> = Vec::new();
        let mut seen: HashSet<(String, u16)> = HashSet::new();
        let desired_ids: HashSet<String> = self.state.lock().unwrap().desired_running.clone();
        let accs = self.store.get_accounts();
        for pass in 0..2 {
            for a in &accs {
                if pass == 0 && !desired_ids.contains(&a.id) { continue; }
                if let Some(ep) = srv_map.get(&a.server_id) {
                    if seen.insert(ep.clone()) {
                        targets.push(ep.clone());
                        if targets.len() >= 3 { break; }
                    }
                }
            }
            if !targets.is_empty() { break; }
        }
        if targets.is_empty() {
            if let Some(s) = servers.first() {
                targets.push((s.host.clone(), if s.port > 0 { s.port as u16 } else { 14445 }));
            } else {
                targets.push(("dragon6.teamobi.com".into(), 14445));
            }
        }
        for (h, p) in targets {
            if self.probe_server_host(h, p).await {
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod vn_clock_tests {
    use super::{is_in_time_window, vn_hhmm_minutes_from_unix_secs};

    #[test]
    fn vn_clock_is_strictly_utc_plus_7_and_matches_0330_to_0400_window() {
        // 2026-12-23 20:12:00 UTC == 04:12 +08:00 == 03:12 VN (MUST NOT be in 03:30-04:00!)
        let m_0312 = vn_hhmm_minutes_from_unix_secs(20 * 3600 + 12 * 60);
        assert_eq!(m_0312, 3 * 60 + 12);
        assert!(!is_in_time_window(m_0312, "03:30", "04:00"));
        // 2026-12-23 20:35:00 UTC == 04:35 +08:00 == 03:35 VN (INSIDE 03:30-04:00)
        let m_0335 = vn_hhmm_minutes_from_unix_secs(20 * 3600 + 35 * 60);
        assert_eq!(m_0335, 3 * 60 + 35);
        assert!(is_in_time_window(m_0335, "03:30", "04:00"));
        // 2026-12-23 21:00:00 UTC == 05:00 +08:00 == 04:00 VN (OUTSIDE 03:30-04:00)
        let m_0400 = vn_hhmm_minutes_from_unix_secs(21 * 3600);
        assert_eq!(m_0400, 4 * 60);
        assert!(!is_in_time_window(m_0400, "03:30", "04:00"));
    }
}
