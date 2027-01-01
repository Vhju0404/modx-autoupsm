//! Stage 5 Idle-Borrow & Native-Station Preemption (`ControlLease`: Native Station 2/3/4 > Stage 5 Borrow).
//! Allows Stage 5 ("Up Tự Do") to farm ALL idle/sleeping accounts from Stations 2, 3 (ĐHVT), and 4 (DT)
//! WITHOUT mutating their persisted `windt_stage_override` or losing their ĐHVT / DT schedules:
//! - While borrowed: runs pure `free_farm` profile (`0%` NV/ĐHVT/DT hijack, never marks native `done = true`).
//! - The instant its native station activates (ĐHVT pre-wake at 21:58/16:58, Stage 4 DT 04:05 VN reset or 2nd
//!   clanmate ready, or user manually starting/rotating Station 2/3/4): immediately yields out of Stage 5 and
//!   hot-switches `profile_update` (0ms relog) straight back to its native station!
//! - Once ĐHVT/DT finishes and re-enters `SLEEP`, seamlessly re-borrows back to Stage 5 if enabled.

use std::collections::HashSet;
use std::sync::Arc;

use crate::model::{now_unix_ms, Account, AccountRuntime, WinDtConfig};

use super::windt::WinDtLiveState;
use super::windt_dhvt::{evaluate_windt_dhvt_slot, is_account_at_nv20_dhvt};
use super::windt_stage4::{is_camp_map, windt_station_of};
use super::windt_stage5_ops::StartWinDtReport;
use super::Manager;

pub fn station_short_vi(station: u8) -> &'static str {
    match station {
        2 => "Trạm 2 · 15M",
        3 => "Trạm 3 · ĐHVT",
        4 => "Trạm 4 · DT",
        5 => "Thuần Trạm 5",
        _ => "WinDT",
    }
}

/// True when a borrowed account has already reached Stage 5's own SM stop target (`stage5_target_power > 0`).
/// Deliberately ignores native Station 2/3/4 `acc.done` so completed Stage 4 accounts can still farm Stage 5!
pub fn is_s5_borrow_goal_met(cfg: &WinDtConfig, acc: &Account, rt: Option<&AccountRuntime>) -> bool {
    let pow_ov = acc.target_power_override;
    let goal = if pow_ov > 0 { pow_ov } else { cfg.stage5_target_power.max(0) };
    if goal <= 0 {
        return false;
    }
    let cur_pow = rt.map(|r| r.power).unwrap_or(0).max(acc.reached_power);
    cur_pow >= goal
}

/// Pure SSOT eligibility gate deciding whether a native Station 2/3/4 account can be borrowed into Stage 5 right now.
pub fn can_borrow_for_stage5_now(
    cfg: &WinDtConfig,
    acc: &Account,
    rt: Option<&AccountRuntime>,
    live: &WinDtLiveState,
    now_secs: i64,
) -> Result<(), &'static str> {
    let native = windt_station_of(cfg, acc, rt);
    if native == 5 {
        return Ok(());
    }
    if is_s5_borrow_goal_met(cfg, acc, rt) {
        return Err("Đã đạt mốc SM Trạm 5");
    }
    let is_borrowed = live.s5.borrowed_active.contains(&acc.id);
    if let Some(r) = rt {
        if r.running && !is_borrowed {
            return Err("Đang chạy mốc gốc");
        }
        if is_camp_map(r.map_id) && r.running {
            return Err("Đang trong Doanh Trại");
        }
        if r.fsm_state == "OFFLINE" {
            return Err("Hết thể lực (OFF)");
        }
    }
    // If armed for ĐHVT sleep/wake (or auto-rotating ĐHVT) AND we are currently inside an active ĐHVT window,
    // native Station 3 has strict priority!
    if native == 3 && !acc.done && is_account_at_nv20_dhvt(acc, rt) {
        let dhvt_armed = live.dhvt_scheduled.contains_key(&acc.id)
            || (live.auto_running && matches!(live.auto_run_station, 0 | 3));
        if dhvt_armed {
            let live_reg = rt.map(|r| r.dhvt_registered_slot.as_str()).unwrap_or("");
            let in_ring = rt.map(|r| r.dhvt_in_ring || r.map_id == 51).unwrap_or(false);
            let is_run = rt.map(|r| r.running).unwrap_or(false);
            let dec = evaluate_windt_dhvt_slot(cfg, acc, live_reg, in_ring, is_run, now_secs);
            if dec.should_be_online {
                return Err("Đang khung ĐHVT (Trạm 3 ưu tiên)");
            }
        }
    }
    Ok(())
}

/// Decorate `rt.s5_borrow` (`native_station`, `s5_borrowed`, `s5_yield_reason`) for `get_windt_snapshot`.
pub fn decorate_windt_row_borrow_state(
    cfg: &WinDtConfig,
    acc: &Account,
    rt: &mut AccountRuntime,
    live: &WinDtLiveState,
    now_secs: i64,
) {
    let native = windt_station_of(cfg, acc, Some(rt));
    let borrowed = native != 5 && live.s5.borrowed_active.contains(&acc.id);
    rt.s5_borrow.native_station = native;
    rt.s5_borrow.s5_borrowed = borrowed;
    if native == 5 {
        rt.s5_borrow.s5_yield_reason.clear();
        return;
    }
    if borrowed {
        if native == 3 && is_account_at_nv20_dhvt(acc, Some(rt)) {
            let dec = evaluate_windt_dhvt_slot(cfg, acc, &rt.dhvt_registered_slot, false, false, now_secs);
            if !dec.next_wake_label.is_empty() {
                rt.next_wake_at = dec.next_wake_at_ms;
                rt.next_wake_slot = dec.next_wake_label.clone();
                rt.s5_borrow.s5_yield_reason = format!("Up ké Tr.5 · nhường {}", dec.next_wake_label);
                return;
            }
        }
        if native == 4 {
            let cid = if rt.clan_id > 0 { rt.clan_id } else { acc.last_clan_id };
            if let Some(rec) = live.s4_clan_sleep.get(&(acc.server_id.clone(), cid)) {
                rt.s5_borrow.s5_yield_reason = if rec.solo_wait {
                    "Up ké Tr.5 · chờ đủ đồng đội DT".into()
                } else {
                    "Up ké Tr.5 · nhường khi DT mở 04:05 VN".into()
                };
                return;
            }
        }
        rt.s5_borrow.s5_yield_reason = "Đang up ké Tr.5 (tự nhường khi mốc gốc chạy)".into();
        return;
    }
    if rt.running {
        rt.s5_borrow.s5_yield_reason = format!("Đang chạy {}", station_short_vi(native));
    } else if rt.sleeping && !rt.next_wake_slot.is_empty() {
        rt.s5_borrow.s5_yield_reason = format!("Ngủ chờ {} · rảnh up ké", rt.next_wake_slot);
    } else if native == 4 && crate::model::is_stage4_trung_uy_done(rt.task_id.max(acc.reached_task), if rt.task_id > 0 { rt.task_index } else { acc.reached_task_index }) {
        rt.s5_borrow.s5_yield_reason = "Đã xong Tr.Úy · rảnh up ké Tr.5".into();
    } else {
        rt.s5_borrow.s5_yield_reason = "Rảnh · sẵn sàng up ké Tr.5".into();
    }
}

impl Manager {
    pub fn is_windt_s5_borrowed(&self, account_id: &str) -> bool {
        self.windt_state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .s5
            .borrowed_active
            .contains(account_id)
    }

    /// Immediately evict a borrowed account out of Stage 5 and hand control back to its native station
    /// (hot-pushing `group_farm_sync(off)` + native `profile_update` in 0ms when live!).
    /// Returns `true` if the account was already running live and hot-switched without needing relog.
    pub fn yield_s5_borrowed_to_native(&self, account_id: &str, reason: &str, clear_return: bool) -> bool {
        let (was_borrowed, is_running, native_st) = {
            let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            let wb = live.s5.borrowed_active.remove(account_id);
            if clear_return {
                live.s5.borrowed_return.remove(account_id);
            }
            if !wb {
                return false;
            }
            live.s5.solo_zones.remove(account_id);
            live.manual_override.remove(account_id);
            live.last_group_sig.remove(account_id);
            live.s4_last_sync_sig.remove(account_id);
            let run = live.runtimes.get(account_id).map(|r| r.running).unwrap_or(false);
            if let Some(rt) = live.runtimes.get_mut(account_id) {
                rt.s5_borrow.s5_borrowed = false;
                if run {
                    rt.status_text = format!("⚡ {}", reason);
                }
            }
            let wcfg = self.store.get_windt_config();
            let nst = self
                .store
                .get_windt_account_by_id(account_id)
                .map(|a| windt_station_of(&wcfg, &a, live.runtimes.get(account_id)))
                .unwrap_or(0);
            (wb, run, nst)
        };
        if !was_borrowed {
            return false;
        }
        let uname = self
            .store
            .get_windt_account_by_id(account_id)
            .map(|a| a.username)
            .unwrap_or_else(|| account_id.to_string());
        self.add_log(
            "INFO",
            &uname,
            &format!("[Trạm 5 → {}] {}", station_short_vi(native_st), reason),
        );
        if is_running {
            let _ = self.hub.send_to(
                account_id,
                "group_farm_sync",
                Some(serde_json::json!({
                    "enabled": false, "map_id": -1, "zone_id": -1,
                    "zone_pinned": false, "sat_turn": false,
                    "sat_item_id": 343, "sat_target": 3, "hold_quest": false,
                    "avoid_zones": [],
                })),
            );
            self.push_windt_account_update(account_id);
        }
        self.notify_ui();
        is_running
    }

    /// Seamless 0ms return from native Station 3/4 back into Stage 5 borrow when native slot enters sleep
    /// (preserves `dhvt_scheduled` / `s4_scheduled` so next ĐHVT/DT window still wakes on time!).
    pub fn reborrow_to_stage5_live(&self, account_id: &str, reason: &str) -> bool {
        let wcfg = self.store.get_windt_config();
        if !wcfg.drop_extra.stage5_borrow_all_idle {
            return false;
        }
        let Some(acc) = self.store.get_windt_account_by_id(account_id) else {
            return false;
        };
        let activated = {
            let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            let rt_snap = live.runtimes.get(account_id).cloned();
            let running = rt_snap.as_ref().map(|r| r.running).unwrap_or(false);
            if !running || is_s5_borrow_goal_met(&wcfg, &acc, rt_snap.as_ref()) {
                return false;
            }
            let want_return = live.s5.borrowed_return.contains(account_id)
                || (live.auto_running && live.auto_run_station == 5);
            if !want_return {
                return false;
            }
            live.s5.borrowed_active.insert(account_id.to_string());
            live.s5.borrowed_return.insert(account_id.to_string());
            live.last_group_sig.remove(account_id);
            live.s4_last_sync_sig.remove(account_id);
            live.sleep_grace_until.remove(account_id);
            if let Some(rt) = live.runtimes.get_mut(account_id) {
                rt.sleeping = false;
                rt.s5_borrow.s5_borrowed = true;
                rt.status_text = format!("⚡ {}", reason);
            }
            true
        };
        if !activated {
            return false;
        }
        self.add_log("INFO", &acc.username, &format!("[Trạm 5 · Up ké] {}", reason));
        self.push_windt_account_update(account_id);
        self.tick_windt_stage5_farm();
        self.notify_ui();
        true
    }

    /// Reclaim any borrowed accounts in `ids` (or matching native `station`) before starting a native station.
    pub fn reclaim_ids_for_native_station(&self, ids: &[String], station: u8) -> HashSet<String> {
        let mut hot_switched: HashSet<String> = HashSet::new();
        let req_set: HashSet<&str> = ids.iter().map(|s| s.as_str()).collect();
        let wcfg = self.store.get_windt_config();
        let all_accs = self.store.get_windt_accounts();
        let targets: Vec<String> = {
            let live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            all_accs
                .iter()
                .filter(|a| live.s5.borrowed_active.contains(&a.id))
                .filter(|a| {
                    if !req_set.is_empty() {
                        req_set.contains(a.id.as_str())
                    } else if station > 0 {
                        windt_station_of(&wcfg, a, live.runtimes.get(&a.id)) == station
                    } else {
                        true
                    }
                })
                .map(|a| a.id.clone())
                .collect()
        };
        let reason = format!("Nhường quyền về {} (bấm chạy mốc gốc)", station_short_vi(station));
        for id in targets {
            if self.yield_s5_borrowed_to_native(&id, &reason, true) {
                hot_switched.insert(id);
            }
        }
        hot_switched
    }

    /// Stop Stage 5 borrowed accounts WITHOUT destroying their armed `dhvt_scheduled` / `s4_scheduled` timers!
    pub async fn stop_windt_s5_borrowed_clean(self: &Arc<Self>, ids: &[String]) {
        if ids.is_empty() {
            return;
        }
        let wcfg = self.store.get_windt_config();
        let now_secs = now_unix_ms() / 1000;
        let saved: Vec<(String, Option<bool>, Option<bool>)> = {
            let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            ids.iter()
                .map(|id| {
                    live.s5.borrowed_active.remove(id);
                    live.s5.borrowed_return.remove(id);
                    (
                        id.clone(),
                        live.dhvt_scheduled.get(id).copied(),
                        live.s4_scheduled.get(id).copied(),
                    )
                })
                .collect()
        };
        self.stop_windt_accounts(ids).await;
        {
            let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            for (id, dhvt_vis, s4_vis) in saved {
                if let Some(v) = dhvt_vis {
                    live.dhvt_scheduled.insert(id.clone(), v);
                    if let Some(acc) = self.store.get_windt_account_by_id(&id) {
                        if is_account_at_nv20_dhvt(&acc, live.runtimes.get(&id)) {
                            let dec = evaluate_windt_dhvt_slot(&wcfg, &acc, "", false, false, now_secs);
                            if !dec.should_be_online {
                                let rt = live.runtimes.entry(id.clone()).or_default();
                                rt.sleeping = true;
                                rt.next_wake_at = dec.next_wake_at_ms;
                                rt.next_wake_slot = dec.next_wake_label;
                                rt.fsm_state = "SLEEP".into();
                                rt.status_text = dec.reason;
                            }
                        }
                    }
                }
                if let Some(v) = s4_vis {
                    live.s4_scheduled.insert(id.clone(), v);
                }
            }
        }
        self.notify_ui();
    }

    /// Cleanly release all borrowed accounts when user turns OFF `stage5_borrow_all_idle`.
    pub async fn stop_s5_borrowed_on_disable(self: &Arc<Self>) {
        let borrowed_ids: Vec<String> = {
            let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            live.s5.borrowed_return.clear();
            live.s5.borrowed_active.iter().cloned().collect()
        };
        if !borrowed_ids.is_empty() {
            self.stop_windt_s5_borrowed_clean(&borrowed_ids).await;
            self.add_log(
                "INFO",
                "Trạm 5",
                &format!("⏹ Đã tắt Gộp All Acc Rảnh — trả {} acc mượn về mốc gốc", borrowed_ids.len()),
            );
        }
    }

    /// Dedicated Station 5 launcher supporting BOTH native Stage 5 accounts AND idle-borrowed Stations 2/3/4
    /// (NEVER mutates `windt_stage_override` of Stations 2/3/4!).
    pub async fn start_stage5_station_accounts(
        self: &Arc<Self>,
        ids: &[String],
        visible: bool,
    ) -> Result<StartWinDtReport, String> {
        let wcfg = self.store.get_windt_config();
        let mut rep = StartWinDtReport {
            max_tabs: wcfg.max_tabs.clamp(1, 500) as usize,
            ..Default::default()
        };
        if ids.is_empty() {
            return Ok(rep);
        }
        let now_secs = now_unix_ms() / 1000;
        let id_set: HashSet<&str> = ids.iter().map(|s| s.as_str()).collect();
        let mut native_s5_ids: Vec<String> = Vec::new();
        let mut borrow_ids: Vec<String> = Vec::new();
        let mut skipped_native_busy = 0usize;

        {
            let live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            for acc in self.store.get_windt_accounts() {
                if !id_set.contains(acc.id.as_str()) {
                    continue;
                }
                let rt = live.runtimes.get(&acc.id);
                let native = windt_station_of(&wcfg, &acc, rt);
                if native == 5 {
                    native_s5_ids.push(acc.id.clone());
                } else {
                    match can_borrow_for_stage5_now(&wcfg, &acc, rt, &live, now_secs) {
                        Ok(()) => borrow_ids.push(acc.id.clone()),
                        Err(_) => skipped_native_busy += 1,
                    }
                }
            }
        }

        // Only clear `done` / ensure `free_farm` on NATIVE Stage 5 accounts — NEVER overwrite Stations 2/3/4!
        if !native_s5_ids.is_empty() {
            let nset: HashSet<&str> = native_s5_ids.iter().map(|s| s.as_str()).collect();
            self.store.mutate_windt_accounts(|list| {
                let mut dirty = false;
                for a in list.iter_mut() {
                    if !nset.contains(a.id.as_str()) { continue; }
                    if a.windt_stage_override != "free_farm" {
                        a.windt_stage_override = "free_farm".into();
                        a.target_task_override = 0;
                        a.target_power_override = 0;
                        dirty = true;
                    }
                    if a.done {
                        a.done = false;
                        a.done_reason.clear();
                        dirty = true;
                    }
                }
                dirty
            })?;
        }

        let mut launch_ids: Vec<String> = Vec::with_capacity(native_s5_ids.len() + borrow_ids.len());
        launch_ids.extend(native_s5_ids);
        launch_ids.extend(borrow_ids.iter().cloned());

        {
            let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            for id in &borrow_ids {
                live.s5.borrowed_active.insert(id.clone());
                live.s5.borrowed_return.insert(id.clone());
                live.s5.borrowed_visible.insert(id.clone(), visible);
            }
            for id in &launch_ids {
                live.s5.scan_only.remove(id);
                live.s5.scan_queue.retain(|x| x != id);
                if let Some(rt) = live.runtimes.get_mut(id) {
                    if !rt.running && matches!(rt.fsm_state.as_str(), "DONE" | "ERROR" | "SLEEP") {
                        rt.sleeping = false;
                        rt.fsm_state = "IDLE".into();
                        rt.last_error.clear();
                    }
                }
            }
        }
        for id in &launch_ids {
            self.push_windt_account_update(id);
        }
        if !launch_ids.is_empty() {
            rep = self.start_windt_accounts(&launch_ids, visible).await;
            // Roll back `borrowed_active` for any borrowed ID that didn't actually start (e.g. capped by max_tabs)!
            let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            for id in &borrow_ids {
                let running = live.runtimes.get(id).map(|r| r.running).unwrap_or(false);
                if !running {
                    live.s5.borrowed_active.remove(id);
                }
            }
        }
        rep.skipped_native_busy = skipped_native_busy;
        self.notify_ui();
        Ok(rep)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Account;

    #[test]
    fn borrow_preserves_native_override_and_yields_during_active_dhvt_window() {
        let mut cfg = WinDtConfig::default();
        cfg.target_stage = "nv20_15m".into();
        cfg.dhvt_tournament_types = vec![4]; // Ngoại hạng 12/17/22/23h
        cfg.dhvt_wait_mode = "sleep".into();
        cfg.dhvt_wake_before_min = 2;
        cfg.drop_extra.stage5_borrow_all_idle = true;

        let mut acc3 = Account {
            id: "wdt_dhvt_1".into(),
            windt_stage_override: "nv20_dhvt".into(),
            reached_task: 20,
            reached_task_index: 1,
            reached_power: 16_000_000,
            ..Default::default()
        };
        let mut live = WinDtLiveState::default();
        live.dhvt_scheduled.insert(acc3.id.clone(), false);

        // 19:30 VN (UTC 12:30 -> outside 22h Ngoại hạng) -> eligible to borrow into Stage 5!
        let t_1930 = 1_798_547_400i64; // 2026-12-29 12:30 UTC = 19:30 VN
        assert!(can_borrow_for_stage5_now(&cfg, &acc3, None, &live, t_1930).is_ok());

        // Profile built via `to_stage5_farm_profile` is pure `free_farm`, while `acc3.windt_stage_override` stays `nv20_dhvt`!
        let prof = crate::model::windt_stage5_cfg::to_stage5_farm_profile(&cfg, &[], Some(&acc3));
        assert_eq!(prof.milestone_mode, "free_farm");
        assert!(!prof.do_main_quest);
        assert_eq!(acc3.windt_stage_override, "nv20_dhvt");

        // 21:58 VN (+2h28m = +8880s) -> ĐHVT pre-wake window active -> Stage 5 MUST yield (Err)!
        let t_2158 = t_1930 + 8_880;
        assert!(can_borrow_for_stage5_now(&cfg, &acc3, None, &live, t_2158).is_err());

        // Native running Stage 4 account -> Stage 5 MUST refuse to borrow!
        acc3.windt_stage_override = "nv21_trung_uy".into();
        let mut rt_run = AccountRuntime::default();
        rt_run.running = true;
        assert!(can_borrow_for_stage5_now(&cfg, &acc3, Some(&rt_run), &live, t_1930).is_err());
    }

    #[tokio::test]
    async fn borrow_yield_reborrow_and_s5_stop_preserve_native_stations_and_timers() {
        let dir = std::env::temp_dir().join(format!(
            "upsm_s5_bor_{}",
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        let _ = std::fs::create_dir_all(&dir);
        let store = Arc::new(crate::store::Store::new(dir.clone()).unwrap());
        let mgr = Manager::new(dir.clone(), store, Arc::new(|| {}));

        let mut cfg = WinDtConfig::default();
        cfg.drop_extra.stage5_borrow_all_idle = true;
        cfg.dhvt_tournament_types = vec![4];
        cfg.dhvt_wait_mode = "sleep".into();
        mgr.store.save_windt_config(cfg).unwrap();

        mgr.store.save_windt_accounts(vec![
            Account {
                id: "wdt_s5_nat".into(),
                username: "s5_nat".into(),
                server_id: "super3".into(),
                windt_stage_override: "free_farm".into(),
                ..Default::default()
            },
            Account {
                id: "wdt_s3_bor".into(),
                username: "s3_dhvt".into(),
                server_id: "super3".into(),
                windt_stage_override: "nv20_dhvt".into(),
                reached_task: 20,
                reached_task_index: 1,
                reached_power: 16_000_000,
                ..Default::default()
            },
            Account {
                id: "wdt_s4_run".into(),
                username: "s4_dt".into(),
                server_id: "super3".into(),
                windt_stage_override: "nv21_trung_uy".into(),
                reached_task: 21,
                reached_task_index: 1,
                reached_power: 26_000_000,
                ..Default::default()
            },
        ]).unwrap();

        // Simulate: s3_bor armed for ĐHVT sleep AND actively borrowed in S5; s4_run running natively in S4!
        {
            let mut live = mgr.windt_state.lock().unwrap();
            live.dhvt_scheduled.insert("wdt_s3_bor".into(), false);
            live.s5.borrowed_active.insert("wdt_s3_bor".into());
            live.s5.borrowed_return.insert("wdt_s3_bor".into());
            let rt3 = live.runtimes.entry("wdt_s3_bor".into()).or_default();
            rt3.account_id = "wdt_s3_bor".into();
            rt3.running = true;
            rt3.connected = true;
            let rt4 = live.runtimes.entry("wdt_s4_run".into()).or_default();
            rt4.account_id = "wdt_s4_run".into();
            rt4.running = true;
            rt4.connected = true;
        }

        // Snapshot must accurately reflect native_station, s5_borrowed, summary tallies, and Stage 5 squads!
        let snap = mgr.get_windt_snapshot();
        assert_eq!(snap.summary.station5_count, 1);
        assert_eq!(snap.summary.station5_borrowed_count, 2);
        assert_eq!(snap.summary.station5_borrowed_running, 1);
        assert_eq!(snap.summary.station5_yielded_count, 1);
        assert_eq!(snap.summary.station5_running, 1);
        assert_eq!(snap.summary.station3_running, 0, "borrowed ĐHVT must not double-count in station3_running");
        assert_eq!(snap.summary.station4_running, 1);
        let r3 = snap.rows.iter().find(|r| r.account.id == "wdt_s3_bor").unwrap();
        assert_eq!(r3.runtime.s5_borrow.native_station, 3);
        assert!(r3.runtime.s5_borrow.s5_borrowed);
        let r4 = snap.rows.iter().find(|r| r.account.id == "wdt_s4_run").unwrap();
        assert_eq!(r4.runtime.s5_borrow.native_station, 4);
        assert!(!r4.runtime.s5_borrow.s5_borrowed);
        assert!(r4.runtime.s5_borrow.s5_yield_reason.contains("Trạm 4"));

        // Yield s3_bor to ĐHVT (e.g. 21:58 pre-wake) -> hot-switched, windt_stage_override UNTOUCHED!
        assert!(mgr.yield_s5_borrowed_to_native("wdt_s3_bor", "Tới giờ ĐHVT", false));
        assert!(!mgr.is_windt_s5_borrowed("wdt_s3_bor"));
        assert_eq!(mgr.store.get_windt_account_by_id("wdt_s3_bor").unwrap().windt_stage_override, "nv20_dhvt");

        // Reborrow back to Stage 5 after ĐHVT finishes -> preserves dhvt_scheduled!
        assert!(mgr.reborrow_to_stage5_live("wdt_s3_bor", "Xong ĐHVT -> up ké lại"));
        assert!(mgr.is_windt_s5_borrowed("wdt_s3_bor"));
        assert!(mgr.windt_state.lock().unwrap().dhvt_scheduled.contains_key("wdt_s3_bor"));

        // StopWinDtStation(5, []) MUST stop s3_bor (preserving its dhvt_scheduled!) and NEVER touch native s4_run!
        let srep = mgr.stop_windt_station_accounts(5, &[]).await;
        assert_eq!(srep.stopped, 1);
        {
            let live = mgr.windt_state.lock().unwrap();
            assert!(!live.s5.borrowed_active.contains("wdt_s3_bor"));
            assert!(live.dhvt_scheduled.contains_key("wdt_s3_bor"), "dhvt_scheduled must survive S5 stop");
            assert!(live.runtimes.get("wdt_s4_run").unwrap().running, "native Stage 4 runner must NEVER be stopped by S5 stop");
        }

        let _ = std::fs::remove_dir_all(&dir);
    }
}
