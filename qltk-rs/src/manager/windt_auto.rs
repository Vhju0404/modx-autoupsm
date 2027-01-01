//! Isolated Auto-Rotation & Watchdog Engine for Zone 3 — Tab "🏆 Setup Tới Win DT".
//! Completely decoupled from Tab 1 (`max_tabs`, `auto_running`, `auto_run_mode`, `launching`).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::model::{now_unix_ms, Account, AccountRuntime};
use super::Manager;

pub fn parse_milestone_power_and_task(msg: &str) -> (i64, i32, i32) {
    let mut pow = 0i64;
    if let Some(pos) = msg.find("SM=") {
        let digits: String = msg[pos + 3..]
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        if let Ok(v) = digits.parse::<i64>() {
            pow = v;
        }
    }
    let mut tid = 0i32;
    let mut tidx = 0i32;
    if let Some(pos) = msg.rfind("NV#") {
        let rest = &msg[pos + 3..];
        let t_str: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        if let Ok(t) = t_str.parse::<i32>() {
            tid = t;
            let after = &rest[t_str.len()..];
            if let Some(after_dot) = after.strip_prefix('.') {
                let idx_str: String = after_dot.chars().take_while(|c| c.is_ascii_digit()).collect();
                if let Ok(ix) = idx_str.parse::<i32>() {
                    tidx = ix;
                }
            }
        }
    }
    (pow, tid, tidx)
}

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
            if rt.running || matches!(rt.fsm_state.as_str(), "ERROR" | "OFFLINE" | "MAINT") {
                continue;
            }
        }
        out.push(acc.id.clone());
    }
    out
}

impl Manager {
    /// Idempotent SSOT stage-completion handler shared by both `handle_windt_telemetry(fsm_state=="DONE")`
    /// and `handle_windt_event("milestone_done")`.
    /// - When `wcfg.auto_advance_stage` is ON and a next stage exists below `auto_advance_max_stage`,
    ///   promotes the account in `store` (`done = false`, `windt_stage_override = next`, clears stale overrides),
    ///   never double-promotes on paired telemetry+event messages, and seamlessly hands off to either
    ///   live `profile_update` (`stand_home`/`keep_farming`), auto-rotation/ĐHVT sleep, or manual auto-restart!
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn complete_or_advance_windt_stage(
        self: &Arc<Self>,
        account_id: &str,
        uname: &str,
        pow: i64,
        tid: i32,
        tidx: i32,
        reason: &str,
        from_event: bool,
    ) {
        let wcfg = self.store.get_windt_config();
        // Guard: if this account is currently borrowed into Stage 5, NEVER overwrite its native
        // Station 2/3/4 `done` flag or advance its native stage — simply finish its Stage 5 borrow!
        if self.is_windt_s5_borrowed(account_id) {
            if from_event {
                self.add_log("LOOT", uname, &format!("[Trạm 5 · Up ké] Đạt mốc SM Trạm 5 — trả về mốc gốc ({})", reason));
                let mgr = self.clone();
                let aid = account_id.to_string();
                tokio::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_millis(800)).await;
                    mgr.stop_windt_s5_borrowed_clean(&[aid]).await;
                });
            }
            self.notify_ui();
            return;
        }
        let mut promoted: Option<(&'static str, &'static str)> = None;
        let mut marked_done = false;
        let mut acc_after: Option<Account> = None;

        let _ = self.store.mutate_windt_accounts(|list| {
            let Some(a) = list.iter_mut().find(|x| x.id == account_id) else {
                return false;
            };
            let mut dirty = false;
            if pow > a.reached_power {
                a.reached_power = pow;
                dirty = true;
            }
            if tid > a.reached_task || (tid == a.reached_task && tidx > a.reached_task_index) {
                a.reached_task = tid;
                a.reached_task_index = tidx;
                dirty = true;
            }
            if let Some(pair) = wcfg.try_advance_account_stage(a, false) {
                promoted = Some(pair);
                acc_after = Some(a.clone());
                return true;
            }
            // Idempotency guard: if paired telemetry/event already promoted this account 1ms earlier
            // onto a higher unfinished stage, NEVER overwrite it back to `done = true`!
            if wcfg.auto_advance_stage && (a.reached_task > 0 || a.reached_power > 0) && !wcfg.is_account_goal_met(a) {
                return dirty;
            }
            if !a.done || (from_event && !reason.is_empty() && a.done_reason != reason) {
                let lbl = crate::model::WinDtConfig::stage_label_for(wcfg.effective_stage_for_account(Some(a)));
                a.done = true;
                a.done_reason = if !reason.is_empty() {
                    reason.to_string()
                } else {
                    format!("Hoàn thành {}", lbl)
                };
                marked_done = true;
                dirty = true;
            } else if a.done {
                marked_done = true;
            }
            dirty
        });

        if let Some((from_st, to_st)) = promoted {
            let from_lbl = crate::model::WinDtConfig::stage_short_label(from_st);
            let to_lbl = crate::model::WinDtConfig::stage_short_label(to_st);
            self.add_log("LOOT", uname, &format!("[Win DT] ⚡ Xong {} → tự chuyển sang {}!", from_lbl, to_lbl));
            let keep_live = matches!(wcfg.on_milestone_done.as_str(), "stand_home" | "keep_farming");
            let (was_headless, was_manual, auto_on, auto_st) = {
                let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
                let auto_on = live.auto_running;
                let auto_st = live.auto_run_station;
                let was_manual = live.manual_override.contains(account_id);
                live.last_group_sig.remove(account_id);
                if !keep_live {
                    live.desired_running.remove(account_id);
                }
                let rt = live.runtimes.entry(account_id.to_string()).or_default();
                let was_hl = rt.headless;
                rt.fsm_state = if keep_live { "TRAVEL".into() } else { "IDLE".into() };
                rt.status_text = format!("⚡ Tự chuyển sang {}...", to_lbl);
                (was_hl, was_manual, auto_on, auto_st)
            };
            if keep_live {
                self.push_windt_account_update(account_id);
            } else {
                let s5_auto_fed = to_st == "free_farm" && wcfg.stage5_auto_start_fed && (!auto_on || auto_st != 5);
                let (should_manual_restart, arm_dhvt_sleep) = if s5_auto_fed || (was_manual && !auto_on) {
                    if let Some(a) = acc_after.as_ref() {
                        if wcfg.dhvt_wait_mode == "sleep"
                            && wcfg.is_dhvt_stage_for_account(Some(a))
                            && super::windt_dhvt::is_account_at_nv20_dhvt(a, None)
                        {
                            let dec = super::windt_dhvt::evaluate_windt_dhvt_slot(
                                &wcfg, a, "", false, false, now_unix_ms() / 1000,
                            );
                            if dec.should_be_online {
                                (true, None)
                            } else {
                                (false, Some(dec))
                            }
                        } else {
                            (true, None)
                        }
                    } else {
                        (false, None)
                    }
                } else {
                    (false, None)
                };
                let mgr = self.clone();
                let aid = account_id.to_string();
                tokio::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_millis(1200)).await;
                    if let Some(dec) = arm_dhvt_sleep {
                        mgr.stop_windt_accounts_for_sleep(vec![(aid.clone(), dec)]).await;
                        let mut live = mgr.windt_state.lock().unwrap_or_else(|e| e.into_inner());
                        live.dhvt_scheduled.insert(aid, !was_headless);
                    } else {
                        mgr.stop_windt_accounts(&[aid.clone()]).await;
                        if should_manual_restart {
                            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                            mgr.start_windt_accounts_ex(&[aid], !was_headless, true).await;
                        }
                    }
                });
            }
            self.notify_ui();
            return;
        }

        if marked_done {
            {
                let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
                live.desired_running.remove(account_id);
                let rt = live.runtimes.entry(account_id.to_string()).or_default();
                rt.fsm_state = "DONE".into();
                if !reason.is_empty() {
                    rt.status_text = reason.to_string();
                }
            }
            if from_event {
                self.add_log("LOOT", uname, &format!("[Win DT] Xong mốc: {}", reason));
                let mgr = self.clone();
                let aid = account_id.to_string();
                tokio::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_millis(1200)).await;
                    mgr.stop_windt_accounts(&[aid]).await;
                });
            }
            self.notify_ui();
        }
    }

    pub fn set_windt_auto_running(self: &Arc<Self>, on: bool, mode: &str) {
        let _ = self.set_windt_auto_running_station(on, mode, 0);
    }

    pub fn set_windt_auto_running_station(
        self: &Arc<Self>,
        on: bool,
        mode: &str,
        station: u8,
    ) -> super::windt_stage5_ops::SetWinDtAutoResult {
        let clean = match mode.trim().to_ascii_lowercase().as_str() {
            "visible" => "visible",
            _ => "headless",
        };
        let st_scope = if matches!(station, 2 | 3 | 4 | 5) { station } else { 0 };
        let wcfg = self.store.get_windt_config();
        let max_tabs = wcfg.max_tabs.clamp(1, 500) as usize;
        if on {
            self.clear_dynamic_maintenance();
            if st_scope > 0 {
                self.ensure_station_accounts_promoted(st_scope);
            }
            if st_scope != 5 {
                let _ = self.reclaim_ids_for_native_station(&[], st_scope);
            }
        }
        let now_secs = now_unix_ms() / 1000;
        let all_accs = self.store.get_windt_accounts();
        let (eligible, total_running) = {
            let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            live.auto_running = on;
            live.auto_run_mode = if on { clean.to_string() } else { String::new() };
            live.auto_run_station = if on { st_scope } else { 0 };
            if on {
                live.manual_override.clear();
                if st_scope == 5 {
                    live.s5.scan_only.clear();
                    live.s5.scan_queue.clear();
                }
                // Revive previously errored accounts in this station so manual Xoay always retries cleanly
                for a in &all_accs {
                    let st = super::windt_stage4::windt_station_of(&wcfg, a, live.runtimes.get(&a.id));
                    let in_scope = if st_scope == 0 {
                        st != 5
                    } else if st_scope == 5 {
                        st == 5 || wcfg.drop_extra.stage5_borrow_all_idle
                    } else {
                        st == st_scope
                    };
                    let not_done = if st_scope == 5 && st != 5 {
                        !super::windt_stage5_borrow::is_s5_borrow_goal_met(&wcfg, a, live.runtimes.get(&a.id))
                    } else {
                        !a.done
                    };
                    if in_scope && not_done {
                        if let Some(rt) = live.runtimes.get_mut(&a.id) {
                            if !rt.running && matches!(rt.fsm_state.as_str(), "ERROR" | "OFFLINE") {
                                rt.fsm_state = "IDLE".into();
                                rt.last_error.clear();
                                rt.status_text = if st == 5 { "Sẵn sàng (Up Tự Do)".into() } else { "Sẵn sàng (thử lại)".into() };
                            }
                        }
                    }
                }
            }
            let elig = all_accs
                .iter()
                .filter(|a| {
                    let rt = live.runtimes.get(&a.id);
                    let st = super::windt_stage4::windt_station_of(&wcfg, a, rt);
                    let running = rt.map(|r| r.running).unwrap_or(false);
                    if running { return false; }
                    if st_scope == 5 {
                        if st == 5 {
                            !a.done
                        } else {
                            wcfg.drop_extra.stage5_borrow_all_idle
                                && super::windt_stage5_borrow::can_borrow_for_stage5_now(&wcfg, a, rt, &live, now_secs).is_ok()
                        }
                    } else {
                        let in_scope = if st_scope == 0 { st != 5 } else { st == st_scope };
                        in_scope && !a.done
                    }
                })
                .count();
            let running = live.runtimes.values().filter(|r| r.running).count();
            (elig, running)
        };
        let capped = on && eligible > 0 && total_running >= max_tabs;
        let scope_lbl = match st_scope {
            2 => "Trạm 2 · 15M",
            3 => "Trạm 3 · ĐHVT",
            4 => "Trạm 4 · Trung Úy DT",
            5 => "Trạm 5 · Up Tự Do",
            _ => "Xuyên Trạm 2→4",
        };
        self.add_log(
            if capped { "WARN" } else { "INFO" },
            "WinDT",
            &if on {
                if eligible == 0 {
                    format!("Bật Xoay {} — hiện chưa có acc chờ chạy ở trạm này", scope_lbl)
                } else if capped {
                    format!(
                        "⚠ Bật Xoay {} nhưng đang đầy trần Luồng ({}/{}) — tăng ô Luồng hoặc dừng bớt tab!",
                        scope_lbl, total_running, max_tabs
                    )
                } else {
                    format!(
                        "Bật Auto Xoay Vòng {} ({}, {} acc sẵn sàng)",
                        scope_lbl,
                        if clean == "visible" { "Chạy Hiện" } else { "Chạy Ẩn" },
                        eligible
                    )
                }
            } else {
                "Đã tạm dừng Auto Xoay Vòng Win DT".into()
            },
        );
        self.notify_ui();
        if on && eligible > 0 && !capped {
            let mgr = self.clone();
            tokio::spawn(async move {
                mgr.tick_windt_supervisor().await;
            });
        }
        super::windt_stage5_ops::SetWinDtAutoResult {
            ok: on,
            eligible,
            total_running,
            max_tabs,
            capped,
        }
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
                    if !matches!(rt.fsm_state.as_str(), "DONE" | "ERROR" | "OFFLINE") {
                        rt.fsm_state = "MAINT".into();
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
        self.tick_windt_stage4_clans();
        self.tick_windt_stage5_farm();
        self.tick_windt_stage5_scan_queue().await;
        let (s4_skip_launch, s4_sleep_dirty) = self.evaluate_and_apply_stage4_sleep(now).await;
        ui_dirty |= s4_sleep_dirty;

        // Integrated ĐHVT smart sleep/wake for Stage 3/4 accounts at NV #20.1 when `dhvt_wait_mode == "sleep"`.
        // Covers BOTH Auto-Rotation (`auto_running`) AND individually armed Station 3 accounts (`dhvt_scheduled`),
        // preventing accounts from idling online at Map 52 outside tournament windows!
        let now_secs = now / 1000;
        let all_accs = self.store.get_windt_accounts();
        let sleep_mode = wcfg.dhvt_wait_mode == "sleep"
            && (wcfg.is_dhvt_stage() || all_accs.iter().any(|a| wcfg.is_dhvt_stage_for_account(Some(a))));
        let mut to_sleep: Vec<(String, super::windt_dhvt::DhvtSlotDecision)> = Vec::new();
        let mut wake_scheduled: Vec<(String, bool)> = Vec::new();
        let mut yield_dhvt_from_s5: Vec<String> = Vec::new();
        let mut skip_launch: HashSet<String> = s4_skip_launch;
        if sleep_mode {
            let max_tabs_cap = wcfg.max_tabs.clamp(1, 500) as usize;
            let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            let mut active_slots = live.runtimes.values().filter(|r| r.running).count()
                + live.launching.iter().filter(|id| !live.runtimes.get(*id).map(|r| r.running).unwrap_or(false)).count();
            for acc in &all_accs {
                if acc.done || !wcfg.is_dhvt_stage_for_account(Some(acc)) { continue; }
                let rt_snap = live.runtimes.get(&acc.id).cloned();
                if !super::windt_dhvt::is_account_at_nv20_dhvt(acc, rt_snap.as_ref()) {
                    continue;
                }
                let is_manual = live.manual_override.contains(&acc.id);
                let is_s5_bor = live.s5.borrowed_active.contains(&acc.id);
                let sched_vis = live.dhvt_scheduled.get(&acc.id).copied();
                let is_managed = (live.auto_running && live.auto_run_station != 5) || sched_vis.is_some();
                let live_reg = rt_snap.as_ref().map(|r| r.dhvt_registered_slot.as_str()).unwrap_or("");
                let in_ring = rt_snap.as_ref().map(|r| r.dhvt_in_ring || r.map_id == 51).unwrap_or(false);
                let is_running = rt_snap.as_ref().map(|r| r.running).unwrap_or(false);
                let is_err = rt_snap.as_ref().map(|r| r.fsm_state == "ERROR").unwrap_or(false);
                let dec = super::windt_dhvt::evaluate_windt_dhvt_slot(
                    &wcfg, acc, live_reg, in_ring, is_running, now_secs,
                );
                if !dec.should_be_online {
                    skip_launch.insert(acc.id.clone());
                    let grace_due = live.sleep_grace_until.get(&acc.id).map(|&t| now >= t).unwrap_or(false);
                    if is_running && !is_s5_bor && !is_manual && (is_managed || grace_due) {
                        live.sleep_grace_until.remove(&acc.id);
                        to_sleep.push((acc.id.clone(), dec));
                    } else if is_running && is_s5_bor {
                        if let Some(rt) = live.runtimes.get_mut(&acc.id) {
                            rt.next_wake_at = dec.next_wake_at_ms;
                            rt.next_wake_slot = dec.next_wake_label.clone();
                        }
                    } else if !is_running && is_managed && !is_err {
                        let rt = live.runtimes.entry(acc.id.clone()).or_default();
                        rt.account_id = acc.id.clone();
                        let changed = !rt.sleeping
                            || rt.fsm_state != "SLEEP"
                            || rt.next_wake_at != dec.next_wake_at_ms
                            || rt.status_text != dec.reason;
                        if changed {
                            rt.sleeping = true;
                            rt.next_wake_at = dec.next_wake_at_ms;
                            rt.next_wake_slot = dec.next_wake_label.clone();
                            if !matches!(rt.fsm_state.as_str(), "DONE" | "ERROR") {
                                rt.fsm_state = "SLEEP".into();
                                rt.status_text = dec.reason.clone();
                            }
                            ui_dirty = true;
                        }
                    }
                } else {
                    if let Some(rt) = live.runtimes.get_mut(&acc.id) {
                        if rt.sleeping {
                            rt.sleeping = false;
                            rt.next_wake_at = 0;
                            rt.next_wake_slot.clear();
                            ui_dirty = true;
                        }
                    }
                    // Preempt borrowed Stage 5 account immediately when its ĐHVT pre-wake window opens!
                    if is_running && is_s5_bor && (sched_vis.is_some() || (live.auto_running && matches!(live.auto_run_station, 0 | 3))) {
                        yield_dhvt_from_s5.push(acc.id.clone());
                    } else if !(live.auto_running && live.auto_run_station != 5)
                        && !is_running
                        && !is_err
                        && !live.launching.contains(&acc.id)
                        && wake_scheduled.len() < 6
                        && active_slots < max_tabs_cap
                    {
                        if let Some(vis) = sched_vis {
                            live.launching.insert(acc.id.clone());
                            wake_scheduled.push((acc.id.clone(), vis));
                            active_slots += 1;
                        }
                    }
                }
            }
        } else {
            // User switched away from `sleep` mode (e.g. `map52`/`farm`): clear stale SLEEP states and wake scheduled accs.
            let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            let drained: Vec<(String, bool)> = live.dhvt_scheduled.drain().collect();
            for (id, vis) in drained {
                let running = live.runtimes.get(&id).map(|r| r.running).unwrap_or(false);
                if !running && !live.launching.contains(&id) {
                    live.launching.insert(id.clone());
                    wake_scheduled.push((id, vis));
                }
            }
            for rt in live.runtimes.values_mut() {
                if rt.sleeping {
                    rt.sleeping = false;
                    rt.next_wake_at = 0;
                    rt.next_wake_slot.clear();
                    if rt.fsm_state == "SLEEP" {
                        rt.fsm_state = "IDLE".into();
                        rt.status_text = "Đã thoát chế độ ngủ hẹn giờ".into();
                    }
                    ui_dirty = true;
                }
            }
        }
        for id in yield_dhvt_from_s5 {
            self.yield_s5_borrowed_to_native(&id, "Tới khung ĐHVT — tự ngưng Trạm 5, chuyển thẳng Trạm 3 (0ms)", false);
            ui_dirty = true;
        }
        if !to_sleep.is_empty() {
            // If Stage 5 Borrow-All is enabled for this ĐHVT account, seamlessly return it to Stage 5
            // farming while keeping `dhvt_scheduled` armed for the next tournament!
            let mut still_sleep = Vec::with_capacity(to_sleep.len());
            for (id, dec) in to_sleep {
                let vis = {
                    let live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
                    live.dhvt_scheduled.get(&id).copied()
                        .or_else(|| live.runtimes.get(&id).map(|r| !r.headless))
                        .unwrap_or(false)
                };
                if self.reborrow_to_stage5_live(&id, &format!("Xong khung ĐHVT -> tự quay lại up ké Trạm 5 (nhường {})", dec.next_wake_label)) {
                    let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
                    live.dhvt_scheduled.insert(id, vis);
                } else {
                    still_sleep.push((id, dec));
                }
            }
            if !still_sleep.is_empty() {
                self.stop_windt_accounts_for_sleep(still_sleep).await;
            }
            ui_dirty = true;
        }
        if !wake_scheduled.is_empty() {
            let mgr = self.clone();
            tokio::spawn(async move {
                let mut any_vis = false;
                for (id, vis) in &wake_scheduled {
                    any_vis |= *vis;
                    mgr.start_windt_accounts_ex(&[id.clone()], *vis, false).await;
                    let mut live = mgr.windt_state.lock().unwrap_or_else(|e| e.into_inner());
                    live.launching.remove(id);
                }
                if any_vis {
                    mgr.request_debounced_arrange(true, false, 600);
                }
            });
            ui_dirty = true;
        }

        // Auto-rotation: fill up to `wcfg.max_tabs` while `auto_running` is ON (skip sleeping NV#20.1 accs
        // on native runs, include idle/sleeping 2/3/4 accs when `st_scope == 5 && stage5_borrow_all_idle`,
        // and keep same-clan Stage 4 squads grouped!).
        let (batch, visible) = {
            let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            if !live.auto_running {
                (Vec::new(), false)
            } else {
                let st_scope = live.auto_run_station;
                let mut eligible_raw: Vec<Account> = self
                    .store
                    .get_windt_accounts()
                    .into_iter()
                    .filter(|a| {
                        let rt = live.runtimes.get(&a.id);
                        let st = super::windt_stage4::windt_station_of(&wcfg, a, rt);
                        if st_scope == 5 {
                            if st == 5 {
                                !a.done
                            } else {
                                wcfg.drop_extra.stage5_borrow_all_idle
                                    && super::windt_stage5_borrow::can_borrow_for_stage5_now(&wcfg, a, rt, &live, now_secs).is_ok()
                            }
                        } else {
                            !skip_launch.contains(&a.id)
                                && if st_scope == 0 { st != 5 } else { st == st_scope }
                        }
                    })
                    .collect();
                if st_scope == 5 {
                    // Prioritize native Station 5 accounts first, then borrowed idle accounts; reset temp `done`
                    // in-memory so `select_next_windt_rotation_batch` picks completed Stage 4 accounts too!
                    eligible_raw.sort_by_key(|a| {
                        let st = super::windt_stage4::windt_station_of(&wcfg, a, live.runtimes.get(&a.id));
                        if st == 5 { 0u8 } else { 1u8 }
                    });
                    for a in &mut eligible_raw {
                        if super::windt_stage4::windt_station_of(&wcfg, a, live.runtimes.get(&a.id)) != 5 {
                            a.done = false;
                        }
                    }
                }
                let eligible_accs = super::windt_stage4::sort_accounts_for_stage4_clans(&wcfg, &eligible_raw);
                let picks = select_next_windt_rotation_batch(
                    &eligible_accs,
                    &live.runtimes,
                    &live.launching,
                    wcfg.max_tabs.clamp(1, 500) as usize,
                    6,
                );
                let vis = live.auto_run_mode == "visible";
                for id in &picks {
                    live.launching.insert(id.clone());
                    if st_scope == 5 {
                        if let Some(a) = eligible_accs.iter().find(|x| &x.id == id) {
                            if super::windt_stage4::windt_station_of(&wcfg, a, live.runtimes.get(id)) != 5 {
                                live.s5.borrowed_active.insert(id.clone());
                                live.s5.borrowed_return.insert(id.clone());
                                live.s5.borrowed_visible.insert(id.clone(), vis);
                            }
                        }
                    }
                }
                (picks, vis)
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
                        if !live.runtimes.get(id).map(|r| r.running).unwrap_or(false) {
                            live.s5.borrowed_active.remove(id);
                        }
                    }
                }
                if visible {
                    mgr.request_debounced_arrange(true, false, 600);
                }
            });
            ui_dirty = true;
        }

        if ui_dirty {
            self.notify_ui();
        }
    }
}
