//! Mod PC-grade Maintenance Guard (`MaintenanceGuard.cs` 1-to-1 workflow for Up Zin)
//! + Zero-Stamina Auto-Off handler (shared SSOT across Tab 1 & Win DT Trạm 2–5).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::model::{now_unix_ms, AppSettings};
use crate::store::layout;

use super::watchdog::{is_in_time_window, parse_hhmm};
use super::Manager;

#[derive(Default)]
pub struct MaintGuardExtra {
    pub notice_shutdown_at_ms: i64,
    pub notice_raw_text: String,
    pub relogin_at_ms: i64,
    pub resume_tab1: HashMap<String, Option<String>>,
    pub resume_windt: HashMap<String, bool>,
}

/// Pure helper: subtract `lead_min` minutes from `"HH:MM"` modulo 24h (e.g. `"03:30"` - 5m -> `"03:25"`).
pub fn shift_hhmm_earlier(hhmm: &str, lead_min: i32) -> Option<String> {
    let base = parse_hhmm(hhmm)?;
    let shifted = (base - lead_min.clamp(0, 60)).rem_euclid(1440);
    Some(format!("{:02}:{:02}", shifted / 60, shifted % 60))
}

/// Pure helper: parse `"rem_secs|raw_text"` emitted by `swarm-rs` `maint_countdown` event.
pub fn parse_maint_countdown_payload(payload: &str) -> Option<(i32, &str)> {
    let (sec_str, rest) = payload.split_once('|')?;
    let secs = sec_str.trim().parse::<i32>().ok()?;
    if secs < 0 {
        return None;
    }
    Some((secs, rest.trim()))
}

impl Manager {
    /// Snapshot live maintenance banner fields for `DashboardSummary`.
    pub fn maint_summary_fields(&self) -> (i64, i64, i32, usize) {
        let now = now_unix_ms();
        let m = self.maint.lock().unwrap_or_else(|e| e.into_inner());
        let queued = m.guard.resume_tab1.len() + m.guard.resume_windt.len();
        if m.in_maintenance || m.dynamic_active {
            let rem = if m.guard.relogin_at_ms > now {
                ((m.guard.relogin_at_ms - now) / 1000) as i32
            } else {
                0
            };
            (0, m.guard.relogin_at_ms, rem, queued)
        } else if m.guard.notice_shutdown_at_ms > now {
            let rem = ((m.guard.notice_shutdown_at_ms - now) / 1000) as i32;
            (m.guard.notice_shutdown_at_ms, 0, rem, queued)
        } else {
            (0, 0, 0, queued)
        }
    }

    /// Receive server maintenance countdown notice from ANY Tab 1 or Win DT account.
    pub fn on_maint_countdown_notice(self: &Arc<Self>, username: &str, _server_id: &str, payload: &str) {
        let Some((rem_secs, raw_text)) = parse_maint_countdown_payload(payload) else {
            self.add_log("WARN", username, payload);
            return;
        };
        let now = now_unix_ms();
        let shutdown_at = now + (rem_secs as i64) * 1000;
        let cfg = self.store.get_settings();
        let exit_before_min = cfg.maint_exit_before_min.clamp(1, 60);
        let exit_before_secs = exit_before_min * 60;

        let is_new = {
            let mut m = self.maint.lock().unwrap_or_else(|e| e.into_inner());
            if m.in_maintenance {
                return;
            }
            let dup = m.guard.notice_shutdown_at_ms > 0
                && (m.guard.notice_shutdown_at_ms - shutdown_at).abs() < 25_000;
            if !dup || shutdown_at < m.guard.notice_shutdown_at_ms {
                m.guard.notice_shutdown_at_ms = shutdown_at;
                m.guard.notice_raw_text = raw_text.to_string();
            }
            !dup
        };

        if is_new {
            let mm = rem_secs / 60;
            let ss = rem_secs % 60;
            let msg = format!(
                "⏳ Server báo bảo trì sau {}p{:02}s ({}) — tự thoát trước {}p & vào lại sau {}p",
                mm, ss, raw_text, exit_before_min, cfg.maint_relogin_after_min
            );
            self.add_log("WARN", username, &msg);
            self.send_telegram_if_enabled(
                |c| c.maint_notify_telegram,
                "maint_notice_countdown",
                Duration::from_secs(600),
                &format!("<b>{}</b>\n{}", layout::notify_header_text(), msg),
            );
        }

        if rem_secs <= exit_before_secs {
            let mgr = self.clone();
            let reason = format!("Bảo trì sắp bắt đầu (còn {}s): {}", rem_secs, raw_text);
            let relogin_m = cfg.maint_relogin_after_min;
            tokio::spawn(async move {
                mgr.enter_maintenance_pause(reason, relogin_m, true).await;
            });
        } else {
            self.notify_ui();
        }
    }

    /// Proactively pause all Tab 1 + Win DT accounts, remembering every running tab for automatic relogin.
    pub async fn enter_maintenance_pause(
        self: &Arc<Self>,
        reason: String,
        relogin_after_min: i32,
        is_dynamic: bool,
    ) {
        let now = now_unix_ms();
        let tab1_snap: HashMap<String, Option<String>> = {
            let st = self.state.lock().unwrap_or_else(|e| e.into_inner());
            let mut map = HashMap::new();
            for (id, rt) in &st.runtimes {
                if rt.running || st.desired_running.contains(id) {
                    if matches!(rt.fsm_state.as_str(), "DONE" | "ERROR" | "OFFLINE") {
                        continue;
                    }
                    let mode = st
                        .launch_mode_override
                        .get(id)
                        .cloned()
                        .or_else(|| if self.wants_viewer(id) || self.viewers.is_open(id) { Some("visible".into()) } else { Some("headless".into()) });
                    map.insert(id.clone(), mode);
                }
            }
            map
        };
        let windt_snap: HashMap<String, bool> = {
            let live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            let mut map = HashMap::new();
            for (id, rt) in &live.runtimes {
                if rt.running || live.desired_running.contains(id) {
                    if matches!(rt.fsm_state.as_str(), "DONE" | "ERROR" | "OFFLINE") {
                        continue;
                    }
                    let vis = self.wants_viewer(id) || self.viewers.is_open(id) || !rt.headless;
                    map.insert(id.clone(), vis);
                }
            }
            map
        };

        let relogin_m = relogin_after_min.clamp(0, 240);
        let relogin_at = if relogin_m > 0 { now + (relogin_m as i64) * 60_000 } else { now + 60_000 };
        let already = {
            let mut m = self.maint.lock().unwrap_or_else(|e| e.into_inner());
            let was = m.in_maintenance;
            m.in_maintenance = true;
            if is_dynamic {
                m.dynamic_active = true;
                m.dynamic_until = Some(Instant::now() + Duration::from_secs(60));
            }
            m.reason = reason.clone();
            m.guard.notice_shutdown_at_ms = 0;
            m.guard.relogin_at_ms = relogin_at;
            m.last_probe_at = None;
            for (k, v) in tab1_snap {
                m.guard.resume_tab1.entry(k).or_insert(v);
            }
            for (k, v) in windt_snap {
                m.guard.resume_windt.entry(k).or_insert(v);
            }
            was
        };

        if !already {
            let wait_txt = format!("🌙 {}", reason);
            self.add_log("WARN", "SYSTEM", &format!("{} — tạm đóng tab & chờ tự vào lại sau {}p", wait_txt, relogin_m));
            self.send_telegram_if_enabled(
                |c| c.maint_notify_telegram,
                "maint_pause_active",
                Duration::from_secs(600),
                &format!("<b>{}</b>\n🌙 <b>Tạm nghỉ bảo trì</b>\n{}\nTự dò &amp; vào lại sau tối đa <b>{} phút</b>.", layout::notify_header_text(), reason, relogin_m),
            );
            self.stop_all_tabs_internal(&wait_txt, true).await;
            {
                let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
                let m = self.maint.lock().unwrap_or_else(|e| e.into_inner());
                for id in m.guard.resume_tab1.keys() {
                    let rt = st.runtimes.entry(id.clone()).or_default();
                    if !matches!(rt.fsm_state.as_str(), "DONE" | "ERROR" | "OFFLINE") {
                        rt.fsm_state = "MAINT".into();
                        rt.status_text = "🌙 Chờ hết bảo trì -> tự đăng nhập".into();
                    }
                }
            }
            {
                let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
                let m = self.maint.lock().unwrap_or_else(|e| e.into_inner());
                for id in m.guard.resume_windt.keys() {
                    let rt = live.runtimes.entry(id.clone()).or_default();
                    if !matches!(rt.fsm_state.as_str(), "DONE" | "ERROR" | "OFFLINE") {
                        rt.fsm_state = "MAINT".into();
                        rt.status_text = "🌙 Chờ hết bảo trì -> tự đăng nhập".into();
                    }
                }
            }
            self.notify_ui();
        }
    }

    /// Mod PC "Đăng nhập khi bảo trì": when maintenance is active and `maint_login_on_maint` is ON,
    /// queue requested Tab 1 accounts to auto-login the second the server opens (and kick an immediate probe!).
    pub fn try_queue_tab1_for_maintenance(self: &Arc<Self>, ids: &[String], mode: &str) -> bool {
        let cfg = self.store.get_settings();
        if !cfg.maint_login_on_maint || ids.is_empty() {
            return false;
        }
        let queued = {
            let mut m = self.maint.lock().unwrap_or_else(|e| e.into_inner());
            if !m.in_maintenance && !m.dynamic_active {
                return false;
            }
            let mode_opt = if mode.is_empty() { None } else { Some(mode.to_string()) };
            for id in ids {
                m.guard.resume_tab1.insert(id.clone(), mode_opt.clone());
            }
            true
        };
        if queued {
            let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
            for id in ids {
                let rt = st.runtimes.entry(id.clone()).or_default();
                rt.account_id = id.clone();
                if !matches!(rt.fsm_state.as_str(), "DONE" | "ERROR") {
                    rt.fsm_state = "MAINT".into();
                    rt.status_text = "🌙 Đang bảo trì — tự đăng nhập ngay khi mở lại".into();
                }
            }
            drop(st);
            self.add_log("INFO", "SYSTEM", &format!("🌙 Đã xếp {} acc Tab 1 chờ tự đăng nhập sau bảo trì", ids.len()));
            self.notify_ui();
        }
        queued
    }

    /// Mod PC "Đăng nhập khi bảo trì" for Win DT (Trạm 2–5).
    pub fn try_queue_windt_for_maintenance(self: &Arc<Self>, ids: &[String], visible: bool) -> bool {
        let cfg = self.store.get_settings();
        if !cfg.maint_login_on_maint || ids.is_empty() {
            return false;
        }
        let queued = {
            let mut m = self.maint.lock().unwrap_or_else(|e| e.into_inner());
            if !m.in_maintenance && !m.dynamic_active {
                return false;
            }
            for id in ids {
                m.guard.resume_windt.insert(id.clone(), visible);
            }
            true
        };
        if queued {
            let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            for id in ids {
                let rt = live.runtimes.entry(id.clone()).or_default();
                rt.account_id = id.clone();
                if !matches!(rt.fsm_state.as_str(), "DONE" | "ERROR") {
                    rt.fsm_state = "MAINT".into();
                    rt.status_text = "🌙 Đang bảo trì — tự đăng nhập ngay khi mở lại".into();
                }
            }
            drop(live);
            self.add_log("INFO", "WinDT", &format!("🌙 Đã xếp {} acc Win DT chờ tự đăng nhập sau bảo trì", ids.len()));
            self.notify_ui();
        }
        queued
    }

    /// Supervisor 2s maintenance step: handles countdown exit, daily VN schedule (with lead-time),
    /// timed auto-relogin, and 20s server-port early-relogin probes across Tab 1 + Win DT servers.
    /// Returns `true` when maintenance is currently holding all tabs paused.
    pub async fn tick_maint_guard_supervisor(self: &Arc<Self>, cfg: &AppSettings, cur_vn_min: i32) -> bool {
        let now = now_unix_ms();
        let exit_before_min = cfg.maint_exit_before_min.clamp(1, 60);

        // A. Countdown from live server broadcast -> proactive exit before shutdown
        let trigger_countdown: Option<String> = {
            let mut m = self.maint.lock().unwrap_or_else(|e| e.into_inner());
            if !m.in_maintenance && m.guard.notice_shutdown_at_ms > 0 {
                let rem_ms = m.guard.notice_shutdown_at_ms - now;
                if rem_ms < -180_000 {
                    m.guard.notice_shutdown_at_ms = 0;
                    m.guard.notice_raw_text.clear();
                    None
                } else if rem_ms <= (exit_before_min as i64) * 60_000 {
                    let rem_s = (rem_ms / 1000).max(0);
                    Some(format!("Thoát sớm trước bảo trì (còn {}s): {}", rem_s, m.guard.notice_raw_text))
                } else {
                    None
                }
            } else {
                None
            }
        };
        if let Some(reason) = trigger_countdown {
            self.enter_maintenance_pause(reason, cfg.maint_relogin_after_min, true).await;
            return true;
        }

        // B. Daily scheduled VN maintenance window (with proactive `maint_exit_before_min` lead time!)
        if cfg.maintenance_enabled {
            let lead_start = shift_hhmm_earlier(&cfg.maintenance_start, exit_before_min)
                .unwrap_or_else(|| cfg.maintenance_start.clone());
            if is_in_time_window(cur_vn_min, &lead_start, &cfg.maintenance_end) {
                let reason = format!(
                    "Bảo trì định kỳ VN ({}–{}, thoát sớm {}p)",
                    cfg.maintenance_start, cfg.maintenance_end, exit_before_min
                );
                self.enter_maintenance_pause(reason, cfg.maint_relogin_after_min, false).await;
                return true;
            }
        }

        // C. Currently paused for maintenance -> check timer expiry OR 20s server probe
        let (active, timer_due, should_probe) = {
            let mut m = self.maint.lock().unwrap_or_else(|e| e.into_inner());
            if !m.in_maintenance && !m.dynamic_active {
                (false, false, false)
            } else {
                let due = m.guard.relogin_at_ms > 0 && now >= m.guard.relogin_at_ms;
                let ready_probe = cfg.maint_auto_probe_relogin
                    && m.dynamic_until.map(|u| Instant::now() >= u).unwrap_or(true)
                    && m.last_probe_at.map(|t| t.elapsed() >= Duration::from_secs(20)).unwrap_or(true)
                    && !m.probe_in_flight;
                if !due && ready_probe {
                    m.probe_in_flight = true;
                    m.last_probe_at = Some(Instant::now());
                }
                (true, due, !due && ready_probe)
            }
        };
        if !active {
            return false;
        }
        if timer_due {
            let alive = self.probe_any_active_server_port().await;
            if alive || !cfg.maint_auto_probe_relogin {
                self.resume_after_maintenance(false).await;
                return false;
            }
            let mut m = self.maint.lock().unwrap_or_else(|e| e.into_inner());
            m.guard.relogin_at_ms = now + 60_000;
            return true;
        }
        if should_probe {
            let mgr = self.clone();
            tokio::spawn(async move {
                let alive = mgr.probe_any_active_server_port().await;
                mgr.maint.lock().unwrap_or_else(|e| e.into_inner()).probe_in_flight = false;
                if alive {
                    mgr.resume_after_maintenance(false).await;
                }
            });
        }
        true
    }

    /// Exit maintenance state (automatically when server opens, or manually via `[▶ Vào lại ngay]`)
    /// and re-login all previously active / maintenance-queued Tab 1 + Win DT accounts.
    pub async fn resume_after_maintenance(self: &Arc<Self>, manual_force: bool) {
        let (tab1_resume, windt_resume) = {
            let mut m = self.maint.lock().unwrap_or_else(|e| e.into_inner());
            m.in_maintenance = false;
            m.dynamic_active = false;
            m.dynamic_until = None;
            m.last_probe_at = None;
            m.probe_in_flight = false;
            m.reason.clear();
            m.guard.notice_shutdown_at_ms = 0;
            m.guard.notice_raw_text.clear();
            m.guard.relogin_at_ms = 0;
            m.last_wake_at = Some(Instant::now());
            (
                std::mem::take(&mut m.guard.resume_tab1),
                std::mem::take(&mut m.guard.resume_windt),
            )
        };
        let total = tab1_resume.len() + windt_resume.len();
        let why = if manual_force { "Người dùng bấm Vào lại ngay" } else { "Server NRO đã mở lại" };
        self.add_log("INFO", "SYSTEM", &format!("✅ {} — mở lại {} acc đang chờ!", why, total));
        self.send_telegram_if_enabled(
            |c| c.maint_notify_telegram,
            "maint_resume_ok",
            Duration::from_secs(300),
            &format!("<b>{}</b>\n✅ <b>{}</b> — tự động đăng nhập lại <b>{}</b> acc!", layout::notify_header_text(), why, total),
        );

        // Reset MAINT state labels so auto-rotation & manual starts run cleanly
        {
            let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
            for rt in st.runtimes.values_mut() {
                if rt.fsm_state == "MAINT" {
                    rt.fsm_state = "IDLE".into();
                    rt.status_text = "Server đã mở lại — chuẩn bị đăng nhập...".into();
                }
            }
        }
        {
            let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            for rt in live.runtimes.values_mut() {
                if rt.fsm_state == "MAINT" {
                    rt.fsm_state = "IDLE".into();
                    rt.status_text = "Server đã mở lại — chuẩn bị đăng nhập...".into();
                }
            }
        }
        self.notify_ui();

        if !tab1_resume.is_empty() {
            let mut vis_ids = Vec::new();
            let mut hl_ids = Vec::new();
            let mut def_ids = Vec::new();
            for (id, mode) in tab1_resume {
                match mode.as_deref() {
                    Some("visible") => vis_ids.push(id),
                    Some("headless") => hl_ids.push(id),
                    _ => def_ids.push(id),
                }
            }
            if !hl_ids.is_empty() { self.start_headless(&hl_ids).await; }
            if !vis_ids.is_empty() { self.start_visible(&vis_ids).await; }
            if !def_ids.is_empty() { self.start_accounts(&def_ids).await; }
        }
        if !windt_resume.is_empty() {
            let mut w_vis = Vec::new();
            let mut w_hl = Vec::new();
            for (id, vis) in windt_resume {
                if vis { w_vis.push(id); } else { w_hl.push(id); }
            }
            if !w_hl.is_empty() { let _ = self.start_windt_accounts_ex(&w_hl, false, true).await; }
            if !w_vis.is_empty() { let _ = self.start_windt_accounts_ex(&w_vis, true, true).await; }
        }
    }

    /// Probe actual active server ports from BOTH Tab 1 (`accounts`) AND Win DT (`windt_accounts`).
    pub async fn probe_any_active_server_port(&self) -> bool {
        let servers = self.store.get_servers();
        let srv_map: HashMap<String, (String, u16)> = servers
            .iter()
            .map(|s| (s.id.clone(), (s.host.clone(), if s.port > 0 { s.port as u16 } else { 14445 })))
            .collect();
        let mut targets: Vec<(String, u16)> = Vec::new();
        let mut seen: HashSet<(String, u16)> = HashSet::new();

        let (t1_pri, wdt_pri) = {
            let st = self.state.lock().unwrap_or_else(|e| e.into_inner());
            let live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            let m = self.maint.lock().unwrap_or_else(|e| e.into_inner());
            let mut a: HashSet<String> = st.desired_running.clone();
            a.extend(m.guard.resume_tab1.keys().cloned());
            let mut b: HashSet<String> = live.desired_running.clone();
            b.extend(m.guard.resume_windt.keys().cloned());
            (a, b)
        };
        let t1_accs = self.store.get_accounts();
        let wdt_accs = self.store.get_windt_accounts();

        for pass in 0..2 {
            for a in t1_accs.iter().chain(wdt_accs.iter()) {
                let is_pri = t1_pri.contains(&a.id) || wdt_pri.contains(&a.id);
                if pass == 0 && !is_pri { continue; }
                if let Some(ep) = srv_map.get(&a.server_id) {
                    if seen.insert(ep.clone()) {
                        targets.push(ep.clone());
                        if targets.len() >= 4 { break; }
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

    /// Clean SSOT handler for `zero_stamina_stop` across Tab 1 & Win DT (Trạm 2–5):
    /// stops the account cleanly as `OFFLINE` (never `ERROR`, never auto-restarted by watchdog/rotation).
    pub fn handle_zero_stamina_stop(self: &Arc<Self>, account_id: &str, msg: &str) {
        let reason = if msg.trim().is_empty() { "Hết thể lực -> tự động Off" } else { msg.trim() };
        if super::windt::is_windt_session_id(account_id) {
            let uname = self
                .store
                .get_windt_account_by_id(account_id)
                .map(|a| a.username)
                .unwrap_or_else(|| account_id.to_string());
            self.add_log("INFO", &uname, &format!("[Win DT] 🔋 {}", reason));
            {
                let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
                live.desired_running.remove(account_id);
                live.manual_override.remove(account_id);
                live.launching.remove(account_id);
                let rt = live.runtimes.entry(account_id.to_string()).or_default();
                rt.running = false;
                rt.connected = false;
                rt.fsm_state = "OFFLINE".into();
                rt.status_text = reason.to_string();
            }
            let mgr = self.clone();
            let aid = account_id.to_string();
            tokio::spawn(async move { mgr.stop_windt_accounts(&[aid]).await; });
            self.notify_ui();
        } else {
            let uname = self
                .store
                .get_account_by_id(account_id)
                .map(|a| a.username)
                .unwrap_or_else(|| account_id.to_string());
            self.add_log("INFO", &uname, &format!("🔋 {}", reason));
            {
                let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
                st.desired_running.remove(account_id);
                st.start_batch_pending.remove(account_id);
                st.remove_from_queue_locked(account_id);
                let rt = st.runtimes.entry(account_id.to_string()).or_default();
                rt.running = false;
                rt.connected = false;
                rt.fsm_state = "OFFLINE".into();
                rt.status_text = reason.to_string();
            }
            let mgr = self.clone();
            let aid = account_id.to_string();
            let r = reason.to_string();
            tokio::spawn(async move { mgr.stop_one_internal(&aid, &r, false).await; });
            self.notify_ui();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shift_hhmm_earlier_handles_normal_and_midnight_wrap() {
        assert_eq!(shift_hhmm_earlier("03:30", 5).as_deref(), Some("03:25"));
        assert_eq!(shift_hhmm_earlier("00:03", 10).as_deref(), Some("23:53"));
        assert_eq!(shift_hhmm_earlier("bad", 5), None);
    }

    #[test]
    fn parse_maint_countdown_payload_parses_seconds_and_text() {
        assert_eq!(
            parse_maint_countdown_payload("900|Server sẽ bảo trì sau 15 phút"),
            Some((900, "Server sẽ bảo trì sau 15 phút"))
        );
        assert_eq!(parse_maint_countdown_payload("invalid"), None);
    }

    #[test]
    fn windt_charm_persistence_and_maint_queue_and_zero_stamina_offline_work_end_to_end() {
        let tmp = std::env::temp_dir().join(format!("upsm_m5_test_{}", now_unix_ms()));
        let store = std::sync::Arc::new(crate::store::Store::new(tmp.clone()).unwrap());
        let mut wacc = crate::model::Account::default();
        wacc.id = "wdt_test_1".into();
        wacc.username = "u_s5_test".into();
        wacc.server_id = "super3".into();
        wacc.windt_stage_override = "free_farm".into();
        store.save_windt_accounts(vec![wacc]).unwrap();

        let mgr = Manager::new(tmp.clone(), store.clone(), std::sync::Arc::new(|| {}));
        // 1. Persist charm expiry to windt_accounts.json and verify it survives Store reload!
        let exp = now_unix_ms() + 3_600_000;
        let mut map = HashMap::new();
        map.insert("213".to_string(), exp);
        map.insert("218".to_string(), exp);
        mgr.persist_charm_expiries_if_changed("wdt_test_1", &map);

        let reloaded = crate::store::Store::new(tmp.clone()).unwrap();
        let saved = reloaded.get_windt_account_by_id("wdt_test_1").unwrap();
        assert_eq!(saved.charm_expiries.get("213").copied(), Some(exp));
        assert_eq!(saved.charm_expiries.get("218").copied(), Some(exp));

        // 2. Maintenance active + maint_login_on_maint -> queues Win DT account as MAINT
        {
            let mut m = mgr.maint.lock().unwrap();
            m.in_maintenance = true;
            m.dynamic_active = true;
            m.reason = "Test bảo trì".into();
        }
        assert!(mgr.try_queue_windt_for_maintenance(&["wdt_test_1".into()], false));
        let (_, _, _, queued) = mgr.maint_summary_fields();
        assert_eq!(queued, 1);
        assert_eq!(
            mgr.windt_state.lock().unwrap().runtimes.get("wdt_test_1").unwrap().fsm_state,
            "MAINT"
        );

        // 3. Zero-stamina OFFLINE is skipped by rotation selector
        {
            let mut live = mgr.windt_state.lock().unwrap();
            live.runtimes.get_mut("wdt_test_1").unwrap().fsm_state = "OFFLINE".into();
            let picks = crate::manager::windt_auto::select_next_windt_rotation_batch(
                &store.get_windt_accounts(),
                &live.runtimes,
                &live.launching,
                10,
                6,
            );
            assert!(picks.is_empty(), "OFFLINE account must not be auto-restarted by rotation");
        }

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
