//! Isolated Auto-Rotation & Watchdog Engine for Zone 3 — Tab "🏆 Setup Tới Win DT".
//! Completely decoupled from Tab 1 (`max_tabs`, `auto_running`, `auto_run_mode`, `launching`).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use crate::model::{now_unix_ms, Account, AccountRuntime};
use super::Manager;

/// Pure deterministic selector for the next Win DT auto-rotation batch.
/// Skips `done`, already running/launching, and `ERROR` rows, strictly bounded by `max_tabs`.
pub fn select_next_windt_rotation_batch(
    accounts: &[Account],
    runtimes: &HashMap<String, AccountRuntime>,
    launching: &HashSet<String>,
    max_tabs: usize,
    batch_cap: usize,
) -> Vec<String> {
    let active_running = runtimes.values().filter(|r| r.running).count();
    let active_launching = launching
        .iter()
        .filter(|id| !runtimes.get(*id).map(|r| r.running).unwrap_or(false))
        .count();
    let avail = max_tabs
        .saturating_sub(active_running + active_launching)
        .min(batch_cap.max(1));
    if avail == 0 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(avail);
    for acc in accounts {
        if out.len() >= avail {
            break;
        }
        if acc.done || launching.contains(&acc.id) {
            continue;
        }
        if let Some(rt) = runtimes.get(&acc.id) {
            if rt.running || rt.fsm_state == "ERROR" {
                continue;
            }
        }
        out.push(acc.id.clone());
    }
    out
}

impl Manager {
    pub fn set_windt_auto_running(&self, on: bool, mode: &str) {
        let clean = match mode.trim().to_ascii_lowercase().as_str() {
            "visible" => "visible",
            _ => "headless",
        };
        if on {
            self.clear_dynamic_maintenance();
        }
        {
            let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            live.auto_running = on;
            live.auto_run_mode = if on { clean.to_string() } else { String::new() };
            if on {
                live.manual_override.clear();
            }
        }
        self.add_log(
            "INFO",
            "WinDT",
            if on {
                if clean == "visible" {
                    "Bật Auto Xoay Vòng Win DT (Chạy Hiện)"
                } else {
                    "Bật Auto Xoay Vòng Win DT (Chạy Ẩn)"
                }
            } else {
                "Đã tạm dừng Auto Xoay Vòng Win DT"
            },
        );
        self.notify_ui();
    }

    pub fn set_windt_max_tabs(&self, max_tabs: i32) -> Result<i32, String> {
        let mut cfg = self.store.get_windt_config();
        cfg.max_tabs = max_tabs.clamp(1, 500);
        let saved = self.store.save_windt_config(cfg)?;
        self.notify_ui();
        Ok(saved.max_tabs)
    }

    /// Pause active Win DT tabs during scheduled/dynamic maintenance while preserving `auto_running`
    /// so Win DT automatically resumes once the server comes back online.
    pub async fn pause_windt_for_maintenance(self: &Arc<Self>, reason: &str) {
        let running_ids: Vec<String> = {
            let live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            live.runtimes
                .iter()
                .filter(|(_, rt)| rt.running)
                .map(|(id, _)| id.clone())
                .collect()
        };
        if running_ids.is_empty() {
            return;
        }
        self.stop_windt_accounts(&running_ids).await;
        {
            let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            for id in &running_ids {
                if let Some(rt) = live.runtimes.get_mut(id) {
                    if !matches!(rt.fsm_state.as_str(), "DONE" | "ERROR") {
                        rt.status_text = reason.to_string();
                    }
                }
            }
        }
        self.notify_ui();
    }

    /// Dedicated 2-second supervisor tick for Zone 3 (`Setup Tới Win DT`):
    /// 1. Watchdog cleanup for exited or silent (`>75s`) Win DT tabs.
    /// 2. Auto-rotation filling idle slots up to `windt_config.max_tabs`.
    /// 3. Continuous Win DT clan/group farm sync.
    pub async fn tick_windt_supervisor(self: &Arc<Self>) {
        let app_cfg = self.store.get_settings();
        let wcfg = self.store.get_windt_config();
        let now = now_unix_ms();
        let startup_timeout_ms = if app_cfg.startup_timeout_sec >= 20 {
            (app_cfg.startup_timeout_sec as i64) * 1000
        } else {
            45_000
        };

        let valid_ids: HashSet<String> = self
            .store
            .get_windt_accounts()
            .into_iter()
            .map(|a| a.id)
            .collect();
        let mut stale_ids: Vec<(String, &'static str)> = Vec::new();
        let mut ui_dirty = false;

        {
            let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            live.runtimes.retain(|k, _| valid_ids.contains(k));
            let keys: Vec<String> = live.runtimes.keys().cloned().collect();
            for id in keys {
                let alive = self.shards.is_account_active(&id) || self.viewers.is_open(&id);
                let is_launching = live.launching.contains(&id);
                let rt = live.runtimes.get_mut(&id).unwrap();
                if !rt.running {
                    continue;
                }
                if !alive && !is_launching {
                    rt.running = false;
                    rt.connected = false;
                    if !matches!(rt.fsm_state.as_str(), "DONE" | "ERROR") {
                        rt.fsm_state = "IDLE".into();
                        rt.status_text = "Tab Win DT đã đóng".into();
                    }
                    ui_dirty = true;
                    continue;
                }
                if !rt.connected && rt.started_at > 0 && now - rt.started_at > startup_timeout_ms {
                    stale_ids.push((id.clone(), "Quá thời gian khởi động Win DT"));
                } else if rt.connected && rt.last_heartbeat > 0 && now - rt.last_heartbeat > 75_000 {
                    stale_ids.push((id.clone(), "Mất tín hiệu Win DT >75s"));
                }
            }
        }

        if !stale_ids.is_empty() {
            let stop_ids: Vec<String> = stale_ids.iter().map(|(id, _)| id.clone()).collect();
            for (id, reason) in &stale_ids {
                let uname = self
                    .store
                    .get_windt_account_by_id(id)
                    .map(|a| a.username)
                    .unwrap_or_else(|| id.clone());
                self.add_log("WARN", &uname, &format!("[Win DT Watchdog] {}", reason));
            }
            self.stop_windt_accounts(&stop_ids).await;
            ui_dirty = true;
        }

        self.tick_windt_group_farm();

        // Integrated ĐHVT smart sleep/wake for Stage 3/4 accounts at NV #20.1 when `dhvt_wait_mode == "sleep"`
        let now_secs = now / 1000;
        let sleep_mode = wcfg.is_dhvt_stage() && wcfg.dhvt_wait_mode == "sleep";
        let mut to_sleep: Vec<(String, super::windt_dhvt::DhvtSlotDecision)> = Vec::new();
        let mut skip_launch: HashSet<String> = HashSet::new();
        if sleep_mode {
            let accs = self.store.get_windt_accounts();
            let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            for acc in &accs {
                if acc.done { continue; }
                let rt_snap = live.runtimes.get(&acc.id).cloned();
                if !super::windt_dhvt::is_account_at_nv20_dhvt(acc, rt_snap.as_ref()) {
                    continue;
                }
                let is_manual = live.manual_override.contains(&acc.id);
                let live_reg = rt_snap.as_ref().map(|r| r.dhvt_registered_slot.as_str()).unwrap_or("");
                let in_ring = rt_snap.as_ref().map(|r| r.dhvt_in_ring || r.map_id == 51).unwrap_or(false);
                let is_running = rt_snap.as_ref().map(|r| r.running).unwrap_or(false);
                let dec = super::windt_dhvt::evaluate_windt_dhvt_slot(
                    &wcfg, acc, live_reg, in_ring, is_running, now_secs,
                );
                if !dec.should_be_online {
                    skip_launch.insert(acc.id.clone());
                    let grace_due = live.sleep_grace_until.get(&acc.id).map(|&t| now >= t).unwrap_or(false);
                    if is_running && !is_manual && (live.auto_running || grace_due) {
                        live.sleep_grace_until.remove(&acc.id);
                        to_sleep.push((acc.id.clone(), dec));
                    } else if !is_running && live.auto_running {
                        let rt = live.runtimes.entry(acc.id.clone()).or_default();
                        rt.account_id = acc.id.clone();
                        rt.sleeping = true;
                        rt.next_wake_at = dec.next_wake_at_ms;
                        rt.next_wake_slot = dec.next_wake_label.clone();
                        if !matches!(rt.fsm_state.as_str(), "DONE" | "ERROR") {
                            rt.fsm_state = "SLEEP".into();
                            rt.status_text = dec.reason.clone();
                        }
                        ui_dirty = true;
                    }
                } else if let Some(rt) = live.runtimes.get_mut(&acc.id) {
                    if rt.sleeping {
                        rt.sleeping = false;
                        rt.next_wake_at = 0;
                        rt.next_wake_slot.clear();
                        ui_dirty = true;
                    }
                }
            }
        }
        if !to_sleep.is_empty() {
            let stop_ids: Vec<String> = to_sleep.iter().map(|(id, _)| id.clone()).collect();
            self.stop_windt_accounts(&stop_ids).await;
            {
                let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
                for (id, dec) in to_sleep {
                    if let Some(rt) = live.runtimes.get_mut(&id) {
                        rt.sleeping = true;
                        rt.next_wake_at = dec.next_wake_at_ms;
                        rt.next_wake_slot = dec.next_wake_label;
                        rt.fsm_state = "SLEEP".into();
                        rt.status_text = dec.reason;
                    }
                }
            }
            ui_dirty = true;
        }

        // Auto-rotation: fill up to `wcfg.max_tabs` while `auto_running` is ON (skip sleeping NV#20.1 accs).
        let (batch, visible) = {
            let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            if !live.auto_running {
                (Vec::new(), false)
            } else {
                let accs: Vec<Account> = self
                    .store
                    .get_windt_accounts()
                    .into_iter()
                    .filter(|a| !skip_launch.contains(&a.id))
                    .collect();
                let picks = select_next_windt_rotation_batch(
                    &accs,
                    &live.runtimes,
                    &live.launching,
                    wcfg.max_tabs.clamp(1, 500) as usize,
                    6,
                );
                for id in &picks {
                    live.launching.insert(id.clone());
                }
                (picks, live.auto_run_mode == "visible")
            }
        };

        if !batch.is_empty() {
            let mgr = self.clone();
            tokio::spawn(async move {
                mgr.start_windt_accounts_ex(&batch, visible, false).await;
                {
                    let mut live = mgr.windt_state.lock().unwrap_or_else(|e| e.into_inner());
                    for id in &batch {
                        live.launching.remove(id);
                    }
                }
                if visible {
                    tokio::time::sleep(Duration::from_millis(800)).await;
                    mgr.auto_arrange_if_enabled(true);
                }
            });
            ui_dirty = true;
        }

        if ui_dirty {
            self.notify_ui();
        }
    }
}
