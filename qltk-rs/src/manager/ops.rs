//! Manager stop/restart/config-sync/window/proxy/logging/snapshot operations.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tokio::sync::Semaphore;

use crate::loot::{self, LootReport};
use crate::model::{
    now_unix_ms, Account, AccountRow, AccountRuntime, AppSettings, DashboardSummary, FarmProfile,
    LogEntry, LootHistoryEntry, LootItem, ProxyItem,
};
use crate::proxy;
use crate::store::layout;
use crate::win32::util;

use super::{Manager, MAX_LOG_ENTRIES};

impl Manager {
    pub async fn stop_accounts(self: &Arc<Self>, ids: &[String]) {
        let sem = Arc::new(Semaphore::new(32));
        let mut handles = Vec::with_capacity(ids.len());
        for id in ids {
            let mgr = self.clone();
            let sem_c = sem.clone();
            let aid = id.clone();
            handles.push(tokio::spawn(async move {
                let _p = sem_c.acquire().await.ok();
                mgr.stop_one_internal(&aid, "Người dùng đã dừng", false).await;
            }));
        }
        for h in handles {
            let _ = h.await;
        }
        self.notify_ui();
    }

    pub async fn stop_all_tabs(self: &Arc<Self>) {
        self.stop_all_tabs_internal("Đã dừng toàn bộ tab", false).await;
    }

    pub async fn stop_all_tabs_internal(self: &Arc<Self>, reason: &str, keep_desired: bool) {
        self.stop_all_challenge_dummies();
        if keep_desired {
            self.pause_windt_for_maintenance(reason).await;
            self.pause_skill_for_maintenance(reason).await;
        }
        let active_ids: Vec<String> = {
            let mut st = self.state.lock().unwrap();
            let mut set: HashSet<String> = st.runtimes.keys().cloned().collect();
            for id in st.launching.iter().chain(&st.start_batch_pending) {
                set.insert(id.clone());
            }
            if !keep_desired {
                st.desired_running.clear();
                st.launch_mode_override.clear();
                st.start_queue.clear();
                st.start_queue_set.clear();
            }
            set.into_iter().collect()
        };
        let sem = Arc::new(Semaphore::new(32));
        let mut handles = Vec::with_capacity(active_ids.len());
        let r_owned = reason.to_string();
        for id in active_ids {
            let mgr = self.clone();
            let sem_c = sem.clone();
            let r = r_owned.clone();
            handles.push(tokio::spawn(async move {
                let _p = sem_c.acquire().await.ok();
                mgr.stop_one_internal(&id, &r, keep_desired).await;
            }));
        }
        for h in handles {
            let _ = h.await;
        }
        self.notify_ui();
    }

    pub async fn stop_one_internal(&self, account_id: &str, reason: &str, keep_desired: bool) {
        {
            let mut st = self.state.lock().unwrap();
            let g = st.session_gen.entry(account_id.to_string()).or_insert(0);
            *g += 1;
            st.start_batch_pending.remove(account_id);
            if !keep_desired {
                st.desired_running.remove(account_id);
                st.launch_mode_override.remove(account_id);
                st.remove_from_queue_locked(account_id);
            }
        }
        if !keep_desired {
            self.clear_want_viewer(account_id);
        }
        let closed_viewer = self.viewers.close_viewer(account_id);
        let _ = self.hub.send_to(account_id, "exit", None);
        self.shards.stop_account(account_id);
        self.hub.disconnect(account_id);
        self.clear_account_accessories(account_id);
        if closed_viewer {
            self.auto_arrange_if_enabled(true);
        }
        {
            let mut st = self.state.lock().unwrap();
            if let Some(rt) = st.runtimes.get_mut(account_id) {
                rt.running = false;
                rt.connected = false;
                rt.pid = 0;
                rt.hwnd = 0;
                rt.launch_seq = 0;
                if !matches!(rt.fsm_state.as_str(), "DONE" | "ERROR" | "OFFLINE" | "MAINT") {
                    rt.fsm_state = "IDLE".into();
                    rt.status_text = reason.to_string();
                }
            }
        }
    }

    pub async fn restart_accounts(self: &Arc<Self>, ids: &[String]) {
        self.reset_circuit_breaker(ids);
        let sem = Arc::new(Semaphore::new(8));
        let mut handles = Vec::with_capacity(ids.len());
        for id in ids {
            let mgr = self.clone();
            let sem_c = sem.clone();
            let aid = id.clone();
            handles.push(tokio::spawn(async move {
                let _p = sem_c.acquire().await.ok();
                let was_vis = mgr.wants_viewer(&aid) || mgr.viewers.is_open(&aid);
                mgr.stop_one_internal(&aid, "Đang khởi động lại...", true).await;
                tokio::time::sleep(Duration::from_millis(800)).await;
                let mode = if was_vis { Some("visible") } else { None };
                let _ = mgr.start_one_internal(&aid, mode, false).await;
            }));
        }
        for h in handles {
            let _ = h.await;
        }
    }

    pub async fn restart_single_with_cooldown(
        self: &Arc<Self>,
        account_id: String,
        cooldown: Duration,
        status_msg: &str,
        count_circuit: bool,
    ) {
        let was_vis = self.wants_viewer(&account_id) || self.viewers.is_open(&account_id);
        self.stop_one_internal(&account_id, status_msg, true).await;
        if count_circuit {
            self.record_restart(&account_id);
            let cfg = self.store.get_settings();
            if self.state.lock().unwrap().is_circuit_open_locked(&account_id, cfg.max_restarts_10min) {
                let mut st = self.state.lock().unwrap();
                st.desired_running.remove(&account_id);
                let rt = st.runtimes.entry(account_id).or_default();
                rt.fsm_state = "ERROR".into();
                rt.status_text = "Ngắt mạch khởi động lại".into();
                return;
            }
        }
        tokio::time::sleep(cooldown).await;
        let still_ok = {
            let st = self.state.lock().unwrap();
            let m = self.maint.lock().unwrap();
            st.desired_running.contains(&account_id) && !m.in_maintenance && !m.outside_schedule
        };
        if still_ok {
            let mode = if was_vis { Some("visible") } else { None };
            let _ = self.start_one_internal(&account_id, mode, false).await;
        }
    }

    pub fn send_hot_command(self: &Arc<Self>, ids: &[String], cmd: &str, data: Option<serde_json::Value>) -> usize {
        if cmd == "toggle_black_screen" {
            let mut cnt = 0;
            for id in ids {
                if let Some(hidden) = self.viewers.toggle_hidden(id) {
                    if let Some(rt) = self.state.lock().unwrap().runtimes.get_mut(id) {
                        rt.black_screen = hidden;
                    }
                    cnt += 1;
                }
            }
            self.notify_ui();
            return cnt;
        }
        let mut sent = 0;
        for id in ids {
            if self.hub.send_to(id, cmd, data.clone()) {
                sent += 1;
            }
        }
        sent
    }

    pub fn push_profile_update(&self, prof: &FarmProfile) {
        let mut eff = prof.clone();
        self.apply_global_accessories(&mut eff);
        let Ok(pval) = serde_json::to_value(&eff) else { return };
        let accs = self.store.get_accounts();
        for a in accs {
            if a.profile_id == prof.id {
                let _ = self.hub.send_to(&a.id, "profile_update", Some(pval.clone()));
                self.reset_group_farm_sig(&a.id);
            }
        }
        self.tick_group_farm();
    }

    pub fn sync_account_updated(self: &Arc<Self>, old: &Account, new_acc: &Account) {
        if !old.username.eq_ignore_ascii_case(&new_acc.username) || old.server_id != new_acc.server_id {
            let mgr = self.clone();
            let aid = new_acc.id.clone();
            tokio::spawn(async move {
                mgr.stop_one_internal(&aid, "Đổi tài khoản / máy chủ", false).await;
                let mut st = mgr.state.lock().unwrap();
                st.runtimes.remove(&aid);
                st.known_loot_counts.remove(&aid);
            });
            return;
        }
        self.push_account_config_to_client(new_acc);
        self.reset_group_farm_sig(&new_acc.id);
        self.tick_group_farm();
    }

    pub fn sync_accounts_bulk_assigned(&self, ids: &[String]) {
        for id in ids {
            if let Some(acc) = self.store.get_account_by_id(id) {
                self.push_account_config_to_client(&acc);
                self.reset_group_farm_sig(id);
            }
        }
        self.tick_group_farm();
    }

    fn push_account_config_to_client(&self, acc: &Account) {
        let prof = self.store.get_profile_by_id(&acc.profile_id).unwrap_or_default();
        let zm = if acc.zone_mode.is_empty() || acc.zone_mode == "profile" { &prof.zone_strategy } else { &acc.zone_mode };
        let zid = if acc.zone_mode.is_empty() || acc.zone_mode == "profile" { prof.fixed_zone_id } else { acc.zone_id };
        let _ = self.hub.send_to(
            &acc.id,
            "account_update",
            Some(serde_json::json!({
                "map_id": acc.map_id,
                "zone_mode": zm,
                "zone_id": zid,
                "is_guest_user": acc.is_guest_user,
                "target_task_override": acc.target_task_override,
                "target_power_override": acc.target_power_override,
            })),
        );
    }

    pub async fn purge_accounts(self: &Arc<Self>, ids: &[String]) {
        self.stop_accounts(ids).await;
        let mut st = self.state.lock().unwrap();
        for id in ids {
            st.runtimes.remove(id);
            st.desired_running.remove(id);
            st.launching.remove(id);
            st.start_batch_pending.remove(id);
            st.fatal_errors.remove(id);
            st.restart_times.remove(id);
            st.known_loot_counts.remove(id);
            st.sticky_sessions.remove(id);
            st.remove_from_queue_locked(id);
        }
    }

    pub fn set_privacy_mode(&self, on: bool) {
        let accs = self.store.get_accounts();
        let servers: HashMap<String, String> = self.store.get_servers().into_iter().map(|s| (s.id, s.name)).collect();
        for a in accs {
            let sv_name = servers.get(&a.server_id).cloned().unwrap_or_else(|| a.server_id.clone());
            let title = self.build_window_title(&a, &sv_name, on);
            self.viewers.set_title(&a.id, &title);
        }
        for a in self.store.get_windt_accounts() {
            let sv_name = servers.get(&a.server_id).cloned().unwrap_or_else(|| a.server_id.clone());
            let title = self.build_windt_window_title(&a, &sv_name, on, false);
            self.viewers.set_title(&a.id, &title);
        }
        for a in self.store.get_skill_accounts() {
            let sv_name = servers.get(&a.server_id).cloned().unwrap_or_else(|| a.server_id.clone());
            let title = self.build_skill_window_title(&a, &sv_name, on, false);
            self.viewers.set_title(&a.id, &title);
        }
        self.hub.broadcast("set_privacy", Some(serde_json::json!({ "enabled": on })));
        self.notify_ui();
    }

    pub fn arrange_all_windows(&self) {
        self.arrange_all_windows_opts(true);
    }

    /// Coalesce bursty auto-arrange triggers (e.g. 30 simultaneous relay windows opening)
    /// into serialized `spawn_blocking` passes so Win32 `SetWindowPos` calls NEVER race
    /// each other and NEVER block Tokio HTTP/SSE worker threads.
    pub fn request_debounced_arrange(&self, force: bool, bring_to_front: bool, delay_ms: u64) {
        use std::sync::atomic::Ordering;
        if force {
            self.arrange_force.store(true, Ordering::SeqCst);
        }
        if bring_to_front {
            self.arrange_front.store(true, Ordering::SeqCst);
        }
        let handle = tokio::runtime::Handle::try_current()
            .ok()
            .or_else(|| self.rt_handle.lock().unwrap_or_else(|e| e.into_inner()).clone());
        let mgr_opt = self
            .self_weak
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .and_then(|w| w.upgrade());
        let (Some(handle), Some(mgr)) = (handle, mgr_opt) else {
            let f = self.arrange_force.swap(false, Ordering::SeqCst);
            let front = self.arrange_front.swap(false, Ordering::SeqCst);
            if front {
                self.arrange_all_windows_opts(true);
            } else {
                self.auto_arrange_if_enabled_blocking(f);
            }
            return;
        };
        self.arrange_dirty.store(true, Ordering::SeqCst);
        if self.arrange_worker_running.swap(true, Ordering::SeqCst) {
            return;
        }
        handle.spawn(async move {
            const MAX_COALESCE_PASSES: usize = 12;
            if delay_ms > 0 {
                tokio::time::sleep(Duration::from_millis(delay_ms)).await;
            }
            for pass in 0..MAX_COALESCE_PASSES {
                mgr.arrange_dirty.store(false, Ordering::SeqCst);
                let f = mgr.arrange_force.swap(false, Ordering::SeqCst);
                let front = mgr.arrange_front.swap(false, Ordering::SeqCst);
                let m2 = mgr.clone();
                let _ = tokio::task::spawn_blocking(move || {
                    if front {
                        m2.arrange_all_windows_opts(true);
                    } else {
                        m2.auto_arrange_if_enabled_blocking(f);
                    }
                })
                .await;
                if !mgr.arrange_dirty.load(Ordering::SeqCst) {
                    mgr.arrange_worker_running.store(false, Ordering::SeqCst);
                    if !mgr.arrange_dirty.load(Ordering::SeqCst)
                        || mgr.arrange_worker_running.swap(true, Ordering::SeqCst)
                    {
                        return;
                    }
                }
                if pass + 1 < MAX_COALESCE_PASSES {
                    tokio::time::sleep(Duration::from_millis(140)).await;
                }
            }
            mgr.arrange_worker_running.store(false, Ordering::SeqCst);
        });
    }

    pub fn auto_arrange_if_enabled(&self, force: bool) {
        if !self.store.get_settings().auto_arrange_grid {
            return;
        }
        self.request_debounced_arrange(force, false, if force { 180 } else { 0 });
    }

    pub(crate) fn auto_arrange_if_enabled_blocking(&self, force: bool) {
        let cfg = self.store.get_settings();
        if !cfg.auto_arrange_grid {
            return;
        }
        let _guard = self.arrange_lock.lock().unwrap_or_else(|e| e.into_inner());
        let Some(hwnds) = self.viewers.take_hwnds_if_layout_changed(force) else {
            return;
        };
        util::arrange_grid_with_options(
            &hwnds,
            cfg.window_width.clamp(160, 2560),
            cfg.window_height.clamp(120, 1440),
            false,
        );
    }

    pub fn arrange_all_windows_opts(&self, bring_to_front: bool) {
        let cfg = self.store.get_settings();
        let _guard = self.arrange_lock.lock().unwrap_or_else(|e| e.into_inner());
        let Some(hwnds) = self.viewers.take_hwnds_if_layout_changed(true) else {
            return;
        };
        util::arrange_grid_with_options(
            &hwnds,
            cfg.window_width.clamp(160, 2560),
            cfg.window_height.clamp(120, 1440),
            bring_to_front,
        );
    }

    pub fn resize_all_visible_windows(&self, w: i32, h: i32) {
        let cw = w.clamp(160, 2560);
        let ch = h.clamp(120, 1440);
        let _guard = self.arrange_lock.lock().unwrap_or_else(|e| e.into_inner());
        self.viewers.resize_all(cw, ch);
        if let Some(hwnds) = self.viewers.take_hwnds_if_layout_changed(true) {
            util::arrange_grid_with_options(&hwnds, cw, ch, true);
        }
    }

    pub fn focus_account_window(self: &Arc<Self>, id: &str) {
        if !self.viewers.focus_or_show(id) && self.shards.is_account_active(id) {
            let mgr = self.clone();
            let aid = id.to_string();
            tokio::spawn(async move {
                mgr.peek_account(&aid).await;
            });
        }
    }

    pub fn resolve_proxy_for_account(&self, acc: &Account, cfg: &AppSettings) -> (String, String, String) {
        let proxies = self.store.get_proxies();
        let chosen: Option<ProxyItem> = if !acc.custom_proxy.trim().is_empty() {
            proxy::parse_line(&acc.custom_proxy, "http").ok()
        } else if acc.proxy_id == "home" {
            None
        } else if !acc.proxy_id.is_empty() && acc.proxy_id != "auto" && acc.proxy_id != "custom" {
            proxies
                .iter()
                .find(|p| p.id == acc.proxy_id && (p.status != "die" || !cfg.auto_rotate_proxy))
                .cloned()
        } else {
            let live: Vec<ProxyItem> = proxies.into_iter().filter(|p| p.status != "die").collect();
            if live.is_empty() {
                None
            } else {
                let all_accs = self.store.get_accounts();
                let idx = all_accs.iter().position(|a| a.id == acc.id).unwrap_or_else(|| {
                    acc.id.bytes().fold(0usize, |h, b| h.wrapping_mul(31).wrapping_add(b as usize))
                });
                let per = cfg.max_acc_per_proxy.max(1) as usize;
                Some(live[(idx / per) % live.len()].clone())
            }
        };
        let Some(mut item) = chosen else {
            return ("home".into(), "http".into(), "Direct".into());
        };
        if proxy::is_sticky_template(&item.username) {
            let sid = {
                let mut st = self.state.lock().unwrap();
                st.sticky_sessions
                    .entry(acc.id.clone())
                    .or_insert_with(proxy::new_session_id)
                    .clone()
            };
            item = proxy::with_sticky_session(item, &sid);
        }
        let label = proxy::sticky_label(&item);
        (proxy::format_for_client(&item), item.r#type, label)
    }

    pub fn rotate_sticky_session_if_supported(&self, acc: &Account) -> bool {
        let cfg = self.store.get_settings();
        let (pstr, ptype, _) = self.resolve_proxy_for_account(acc, &cfg);
        if pstr == "home" {
            return false;
        }
        if let Ok(item) = proxy::parse_line(&pstr, &ptype) {
            if proxy::is_sticky_template(&item.username) {
                self.state.lock().unwrap().sticky_sessions.insert(acc.id.clone(), proxy::new_session_id());
                return true;
            }
        }
        false
    }

    pub fn add_log(&self, level: &str, account: &str, message: &str) {
        let secs = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) + 7 * 3600;
        let h = (secs / 3600) % 24;
        let m = (secs / 60) % 60;
        let s = secs % 60;
        let entry = LogEntry {
            time: format!("{:02}:{:02}:{:02}", h, m, s),
            level: level.to_string(),
            account: account.to_string(),
            message: message.to_string(),
            timestamp: now_unix_ms(),
        };
        let mut st = self.state.lock().unwrap();
        st.logs.push_front(entry);
        while st.logs.len() > MAX_LOG_ENTRIES {
            st.logs.pop_back();
        }
    }

    pub fn get_logs(&self) -> Vec<LogEntry> {
        self.state.lock().unwrap().logs.iter().cloned().collect()
    }

    pub fn clear_logs(&self) {
        self.state.lock().unwrap().logs.clear();
        self.notify_ui();
    }

    pub fn test_telegram(&self) -> Result<(), String> {
        let cfg = self.store.get_settings();
        let html = format!("<b>{}</b>\n✅ Kết nối Telegram thành công (Full Rust v3.1)!", layout::notify_header_text());
        self.telegram.send(&cfg.telegram_bot_token, &cfg.telegram_chat_id, "", Duration::ZERO, &html)
    }

    pub fn get_account_rows(&self) -> Vec<AccountRow> {
        self.get_snapshot_parts().0
    }

    pub fn get_snapshot_parts(&self) -> (Vec<AccountRow>, DashboardSummary, LootReport) {
        let accounts = self.store.get_accounts();
        let servers: HashMap<String, String> = self.store.get_servers().into_iter().map(|s| (s.id, s.name)).collect();
        let profiles: HashMap<String, FarmProfile> = self.store.get_profiles().into_iter().map(|p| (p.id.clone(), p)).collect();
        let proxies = self.store.get_proxies();
        let proxy_map: HashMap<String, &ProxyItem> = proxies.iter().map(|p| (p.id.clone(), p)).collect();
        let cfg = self.store.get_settings();

        let (runtimes, auto_running, auto_run_mode) = {
            let st = self.state.lock().unwrap();
            (st.runtimes.clone(), st.auto_running, st.auto_run_mode.clone())
        };
        let maint = self.maint.lock().unwrap();
        let (in_maint, out_sched, maint_reason) = (maint.in_maintenance, maint.outside_schedule, maint.reason.clone());
        drop(maint);
        let (maint_notice_at_ms, maint_relogin_at_ms, maint_countdown_secs, maint_queued_count) =
            self.maint_summary_fields();

        let mut rows = Vec::with_capacity(accounts.len());
        let mut running_tabs = 0usize;
        let mut done_accounts = 0usize;
        let mut warning_accounts = 0usize;
        let mut moc1_count = 0usize;
        let mut moc2_count = 0usize;
        let mut moc3_count = 0usize;
        let mut progress_sum = 0i64;
        let mut progress_n = 0i64;
        let mut total_power_rate = 0i64;

        for mut acc in accounts {
            if matches!(acc.account_role.as_str(), "clan_leader" | "gold_mule") {
                continue;
            }
            acc.password.clear();
            acc.password_enc.clear();

            let sv_name = servers.get(&acc.server_id).cloned().unwrap_or_else(|| acc.server_id.clone());
            let prof = profiles.get(&acc.profile_id);
            let prof_name = prof.map(|p| p.name.clone()).unwrap_or_else(|| acc.profile_id.clone());
            let mut rt = runtimes.get(&acc.id).cloned().unwrap_or_else(|| AccountRuntime {
                account_id: acc.id.clone(),
                map_id: -1,
                zone_id: -1,
                fsm_state: if acc.done { "DONE".into() } else { "IDLE".into() },
                status_text: if acc.done { acc.done_reason.clone() } else { String::new() },
                char_name: acc.last_char_name.clone(),
                planet: acc.last_planet.clone(),
                power: acc.reached_power,
                task_id: acc.reached_task,
                ..Default::default()
            });
            if rt.running {
                if rt.hwnd == 0 {
                    rt.hwnd = self.viewers.get_hwnd(&acc.id);
                }
                running_tabs += 1;
                total_power_rate += rt.power_per_min;
            }
            if acc.done {
                done_accounts += 1;
                rt.progress_pct = 100;
            }
            if rt.fsm_state == "ERROR" {
                warning_accounts += 1;
            }
            if let Some(p) = prof {
                match p.milestone_mode.as_str() {
                    "moc_1_karin" => moc1_count += 1,
                    "moc_2_clan" => moc2_count += 1,
                    "moc_3_map12k" | "moc_3_1m5" => moc3_count += 1,
                    _ => {}
                }
            }
            progress_sum += rt.progress_pct as i64;
            progress_n += 1;

            let (proxy_label, proxy_status) = if !acc.custom_proxy.is_empty() {
                ("Riêng".into(), "live".into())
            } else if acc.proxy_id == "home" {
                ("Direct".into(), "live".into())
            } else if let Some(p) = proxy_map.get(&acc.proxy_id) {
                (proxy::sticky_label(p), p.status.clone())
            } else if !rt.active_proxy.is_empty() {
                (rt.active_proxy.clone(), "live".into())
            } else {
                ("Auto".into(), "unknown".into())
            };

            rows.push(AccountRow {
                account: acc,
                runtime: rt,
                server_name: sv_name,
                profile_name: prof_name,
                proxy_label,
                proxy_status,
            });
        }

        let report = loot::build_report(&rows);
        let live_proxies = proxies.iter().filter(|p| p.status == "live").count();
        let swarm_active = self.shards.total_active();
        let swarm_ram_kb = rows.iter().map(|r| r.runtime.swarm_total_kb).max().unwrap_or(0);

        let sum = DashboardSummary {
            auto_running,
            auto_run_mode,
            in_maintenance: in_maint,
            outside_schedule: out_sched,
            maint_reason,
            maint_notice_at_ms,
            maint_relogin_at_ms,
            maint_countdown_secs,
            maint_queued_count,
            ui_port: cfg.ui_port,
            sync_locked: false,
            privacy_mode: cfg.privacy_mode,
            total_accounts: rows.len(),
            running_tabs,
            swarm_active,
            swarm_ram_kb,
            max_tabs: self.effective_max_tabs(&cfg) as i32,
            done_accounts,
            warning_accounts,
            moc1_count,
            moc2_count,
            moc3_count,
            avg_progress_pct: if progress_n > 0 { (progress_sum / progress_n) as i32 } else { 0 },
            total_power_rate,
            total_skh_items: report.total_skh,
            total_star_items: report.total_stars,
            complete_sets: report.total_complete_sets,
            live_proxies,
            total_proxies: proxies.len(),
            server_timestamp: now_unix_ms(),
        };

        (rows, sum, report)
    }

    pub(crate) fn on_new_skh_dropped(&self, acc: &Account, item: LootItem) {
        let sv_name = self.store.get_server_by_id(&acc.server_id).map(|s| s.name).unwrap_or_else(|| acc.server_id.clone());
        let entry = LootHistoryEntry {
            id: format!("lh_{}_{}", acc.id, now_unix_ms()),
            account_id: acc.id.clone(),
            username: acc.username.clone(),
            server_name: sv_name.clone(),
            item: item.clone(),
            found_at: now_unix_ms(),
        };
        let _ = self.store.append_loot_history(entry);
        self.add_log("LOOT", &acc.username, &format!("Rớt SKH: {} [{} · {}]", item.name, item.set_name, item.slot));
        self.send_telegram_if_enabled(
            |c| c.notify_on_skh,
            "",
            Duration::ZERO,
            &format!(
                "<b>{}</b>\n🔥 RỚT SKH: <b>{}</b> ({} · {})\nAcc: <code>{}</code> ({})",
                layout::notify_header_text(),
                item.name,
                item.set_name,
                item.slot,
                acc.username,
                sv_name
            ),
        );
    }

    pub(crate) fn schedule_stop_after_done(self: &Arc<Self>, account_id: String) {
        let mgr = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(1800)).await;
            mgr.stop_one_internal(&account_id, "Đã hoàn thành mốc", false).await;
        });
    }

    pub fn send_telegram_if_enabled<F>(&self, pred: F, dedup_key: &str, cooldown: Duration, html: &str)
    where
        F: FnOnce(&AppSettings) -> bool,
    {
        let cfg = self.store.get_settings();
        if !cfg.telegram_enabled || !pred(&cfg) || cfg.telegram_bot_token.trim().is_empty() || cfg.telegram_chat_id.trim().is_empty() {
            return;
        }
        let tg = self.telegram.clone();
        let tok = cfg.telegram_bot_token;
        let cid = cfg.telegram_chat_id;
        let dk = dedup_key.to_string();
        let msg = html.to_string();
        tokio::task::spawn_blocking(move || {
            let _ = tg.send(&tok, &cid, &dk, cooldown, &msg);
        });
    }

    pub fn account_stt(&self, account_id: &str) -> Option<usize> {
        let accs = self.store.get_accounts();
        let mut idx = 0usize;
        for a in &accs {
            if a.account_role == "clan_leader" || a.account_role == "gold_mule" {
                continue;
            }
            idx += 1;
            if a.id == account_id {
                return Some(idx);
            }
        }
        accs.iter().position(|a| a.id == account_id).map(|i| i + 1)
    }

    pub fn build_window_title(&self, acc: &Account, server_name: &str, privacy: bool) -> String {
        let label = if privacy {
            "Acc ***".to_string()
        } else {
            acc.username.clone()
        };
        if let Some(stt) = self.account_stt(&acc.id) {
            format!("{} | {} | {} | {}", stt, label, server_name, layout::window_title_prefix())
        } else {
            format!("{} | {} | {}", label, server_name, layout::window_title_prefix())
        }
    }
}
