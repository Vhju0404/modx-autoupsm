//! Anti-Ban Auto-Sleep & Daily `04:05` VN Reset Coordinator for Win DT Stage 4 (`NV #21.1`).
//! Mirrors `auto-win-dt` `dt_gate.rs` daily 04:00 AM VN rollover so accounts NEVER idle or spam Lính Canh at M27:
//! - Clan hit free-turn limit (`!stage4_allow_gems`) or ALL online clanmates exhausted today -> disconnect `#21.1`
//!   clanmates into `SLEEP` until `04:05` VN next day (0 proxy, 0 M27 idle ban risk), while `#21.0 (<25M)` keeps farming!
//! - Solo 1-member clan (`< 2` ready `#21.1` accounts) -> disconnect into `SLEEP` after 60s and auto-wake the instant
//!   a 2nd clanmate finishes 25M SM!
//! - Flipping `stage4_allow_gems` (`false -> true`) or manually launching a squad clears the sleep lock immediately!

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::model::{now_unix_ms, Account, AccountRuntime, WinDtConfig};

use super::windt_stage4::is_camp_map;
use super::Manager;

const VN_OFFSET_SECS: i64 = 7 * 3600;
const DAY_SECS: i64 = 86_400;
const RESET_HOUR_VN_SECS: i64 = 4 * 3600;
const WAKE_AFTER_RESET_SECS: i64 = 4 * 3600 + 5 * 60; // 04:05 VN (past 03:30-04:00 maintenance)

#[derive(Clone, Debug)]
pub struct Stage4ClanSleepRecord {
    pub day_key: String,
    pub wake_at_ms: i64,
    pub allow_gems_snapshot: bool,
    pub solo_wait: bool,
    pub reason: String,
}

/// VN `UTC+7` Doanh Trại day key (rolls over at `04:00` VN, 1-to-1 with `auto-win-dt`).
pub fn current_dt_day_key_vn(now_unix_secs: i64) -> String {
    let shifted_day = (now_unix_secs + VN_OFFSET_SECS - RESET_HOUR_VN_SECS).div_euclid(DAY_SECS);
    format!("dt_d{}", shifted_day)
}

/// Exact Unix ms timestamp of the next `04:05` VN reset window (always strictly in the future).
pub fn next_dt_wake_vn_ms(now_unix_secs: i64) -> i64 {
    let vn_secs = now_unix_secs + VN_OFFSET_SECS;
    let vn_day = vn_secs.div_euclid(DAY_SECS);
    let sec_of_day = vn_secs.rem_euclid(DAY_SECS);
    let target_day = if sec_of_day < WAKE_AFTER_RESET_SECS {
        vn_day
    } else {
        vn_day + 1
    };
    let target_utc_secs = target_day * DAY_SECS + WAKE_AFTER_RESET_SECS - VN_OFFSET_SECS;
    target_utc_secs * 1000
}

/// True ONLY for unfinished Stage 4 accounts currently at `NV #21.1` ("Diệt Trung Úy Trắng") outside camp.
/// Returns `false` for `NV #21.0` (`< 25M SM`) so Up-25M farmers NEVER get put to sleep!
pub fn is_account_stage4_m27_waiter(cfg: &WinDtConfig, acc: &Account, rt: Option<&AccountRuntime>) -> bool {
    if acc.done || cfg.effective_stage_for_account(Some(acc)) != "nv21_trung_uy" {
        return false;
    }
    let tid = rt.map(|r| r.task_id).unwrap_or(0).max(acc.reached_task);
    let tidx = match rt {
        Some(r) if r.task_id > 0 => r.task_index,
        _ => acc.reached_task_index,
    };
    if crate::model::is_stage4_trung_uy_done(tid, tidx) {
        return false;
    }
    if rt.map(|r| is_camp_map(r.map_id)).unwrap_or(false) {
        return false;
    }
    tid == 21 && tidx == 1
}

fn account_clan_key(acc: &Account, rt: Option<&AccountRuntime>) -> Option<(String, i32)> {
    let cid = rt
        .map(|r| r.clan_id)
        .filter(|&c| c > 0)
        .unwrap_or(acc.last_clan_id);
    if cid > 0 {
        Some((acc.server_id.clone(), cid))
    } else {
        None
    }
}

impl Manager {
    /// Called when any clan member receives `"Bang hội của ngươi ngày hôm nay đã vào 1 lần rồi"`
    /// or sees only paid gem options while `stage4_allow_gems == false`.
    pub fn handle_windt_s4_clan_free_exhausted(&self, account_id: &str, reason: &str) {
        let wcfg = self.store.get_windt_config();
        if wcfg.stage4_allow_gems {
            return;
        }
        let Some(acc) = self.store.get_windt_account_by_id(account_id) else {
            return;
        };
        let now_secs = now_unix_ms() / 1000;
        let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
        let Some(key) = account_clan_key(&acc, live.runtimes.get(account_id)) else {
            return;
        };
        let day_key = current_dt_day_key_vn(now_secs);
        let wake_at_ms = next_dt_wake_vn_ms(now_secs);
        let already = live
            .s4_clan_sleep
            .get(&key)
            .map(|r| r.day_key == day_key && !r.solo_wait)
            .unwrap_or(false);
        let clean_reason = if reason.trim().is_empty() {
            "Bang đã hết lượt DT miễn phí hôm nay".to_string()
        } else {
            reason.trim().chars().take(80).collect()
        };
        live.s4_clan_sleep.insert(
            key,
            Stage4ClanSleepRecord {
                day_key,
                wake_at_ms,
                allow_gems_snapshot: false,
                solo_wait: false,
                reason: format!("💤 Hết lượt DT miễn phí (chờ 04:05 VN) · {}", clean_reason),
            },
        );
        drop(live);
        if !already {
            self.add_log(
                "INFO",
                &acc.username,
                &format!(
                    "[Win DT · Chặng 4] Cả Bang {} hết lượt miễn phí hôm nay -> tự ngủ chờ 04:05 VN (chống treo M27)",
                    if acc.last_clan_name.is_empty() { "hội" } else { acc.last_clan_name.as_str() }
                ),
            );
        }
    }

    /// Called when a solo `#21.1` account waited 60s alone at M27 with no online clanmate.
    pub fn handle_windt_s4_solo_wait_sleep(&self, account_id: &str, _reason: &str) {
        let Some(acc) = self.store.get_windt_account_by_id(account_id) else {
            return;
        };
        let now_secs = now_unix_ms() / 1000;
        let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
        let Some(key) = account_clan_key(&acc, live.runtimes.get(account_id)) else {
            return;
        };
        // Never overwrite a full-day exhaustion record with solo_wait
        if live.s4_clan_sleep.get(&key).map(|r| !r.solo_wait).unwrap_or(false) {
            return;
        }
        let already = live.s4_clan_sleep.contains_key(&key);
        live.s4_clan_sleep.insert(
            key,
            Stage4ClanSleepRecord {
                day_key: current_dt_day_key_vn(now_secs),
                wake_at_ms: 0,
                allow_gems_snapshot: self.store.get_windt_config().stage4_allow_gems,
                solo_wait: true,
                reason: "💤 Ngủ chờ thêm đồng đội cùng Bang đủ 25M (tránh treo M27)".into(),
            },
        );
        drop(live);
        if !already {
            self.add_log(
                "INFO",
                &acc.username,
                &format!(
                    "[Win DT · Chặng 4] Bang {} mới có 1 acc đủ 25M -> tạm ngủ chống treo M27 (tự dậy khi có người thứ 2)",
                    if acc.last_clan_name.is_empty() { "hội" } else { acc.last_clan_name.as_str() }
                ),
            );
        }
    }

    /// Immediately clears free-exhausted Stage 4 sleep locks when user enables `stage4_allow_gems`.
    pub fn on_windt_s4_config_changed(&self, allow_gems: bool) {
        let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
        if allow_gems {
            live.s4_clan_sleep.retain(|_, rec| rec.solo_wait || rec.allow_gems_snapshot);
            live.s4_skipped_openers.clear();
            live.s4_last_sync_sig.clear();
        }
    }

    /// Main periodic Stage 4 anti-ban sleep & auto-wake evaluator (invoked by `tick_windt_auto`).
    /// Returns `(skip_launch_ids, ui_dirty)`.
    pub async fn evaluate_and_apply_stage4_sleep(
        self: &Arc<Self>,
        now_ms: i64,
    ) -> (HashSet<String>, bool) {
        let wcfg = self.store.get_windt_config();
        let all_accs = self.store.get_windt_accounts();
        let now_secs = now_ms / 1000;
        let today_vn = current_dt_day_key_vn(now_secs);
        let wake_vn_ms = next_dt_wake_vn_ms(now_secs);
        let max_tabs_cap = wcfg.max_tabs.clamp(1, 500) as usize;

        let mut ui_dirty = false;
        let mut skip_launch: HashSet<String> = HashSet::new();
        let mut to_sleep: Vec<(String, i64, String, String)> = Vec::new();
        let mut to_wake: Vec<(String, bool)> = Vec::new();
        let mut to_yield_s5: Vec<String> = Vec::new();

        {
            let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());

            // 1. Count ready `#21.1` members & running M27 members per clan
            let mut ready_per_clan: HashMap<(String, i32), usize> = HashMap::new();
            let mut m27_running_per_clan: HashMap<(String, i32), Vec<String>> = HashMap::new();
            let mut camp_open_clans: HashSet<(String, i32)> = HashSet::new();
            for acc in &all_accs {
                let rt = live.runtimes.get(&acc.id);
                let Some(key) = account_clan_key(acc, rt) else {
                    continue;
                };
                if let Some(r) = rt {
                    if r.running && is_camp_map(r.map_id) {
                        camp_open_clans.insert(key.clone());
                    }
                }
                if is_account_stage4_m27_waiter(&wcfg, acc, rt) {
                    *ready_per_clan.entry(key.clone()).or_insert(0) += 1;
                    if let Some(r) = rt {
                        if r.running && r.connected && r.map_id == 27 {
                            m27_running_per_clan.entry(key).or_default().push(acc.id.clone());
                        }
                    }
                }
            }

            // 2. Expire old-day records (>= 04:05 VN), gem-toggled records, or solo-wait clans that now have >= 2 ready!
            let prev_len = live.s4_clan_sleep.len();
            live.s4_clan_sleep.retain(|key, rec| {
                if rec.solo_wait {
                    return ready_per_clan.get(key).copied().unwrap_or(0) < 2;
                }
                if !rec.allow_gems_snapshot && wcfg.stage4_allow_gems {
                    return false;
                }
                rec.day_key == today_vn && (rec.wake_at_ms == 0 || now_ms < rec.wake_at_ms)
            });
            if live.s4_clan_sleep.len() < prev_len {
                live.s4_skipped_openers.clear();
                live.s4_last_sync_sig.clear();
                ui_dirty = true;
            }

            // 3. Detect clans where EVERY online M27 `#21.1` member has been skipped (`!camp_open`) -> sleep whole clan!
            for (key, member_ids) in &m27_running_per_clan {
                if camp_open_clans.contains(key) || member_ids.is_empty() {
                    continue;
                }
                let all_skipped = member_ids.iter().all(|id| live.s4_skipped_openers.contains(id));
                if all_skipped && !live.s4_clan_sleep.get(key).map(|r| !r.solo_wait).unwrap_or(false) {
                    let msg = if wcfg.stage4_allow_gems {
                        "💤 Hết lượt / thiếu ngọc mở DT hôm nay (chờ 04:05 VN)".to_string()
                    } else {
                        "💤 Hết lượt DT miễn phí hôm nay (chờ 04:05 VN · hoặc bật mở ngọc)".to_string()
                    };
                    live.s4_clan_sleep.insert(
                        key.clone(),
                        Stage4ClanSleepRecord {
                            day_key: today_vn.clone(),
                            wake_at_ms: wake_vn_ms,
                            allow_gems_snapshot: wcfg.stage4_allow_gems,
                            solo_wait: false,
                            reason: msg,
                        },
                    );
                }
            }

            // 4. Apply SLEEP to running/armed `#21.1` members of sleeping clans & wake expired `s4_scheduled`!
            let mut active_slots = live.runtimes.values().filter(|r| r.running).count()
                + live
                    .launching
                    .iter()
                    .filter(|id| !live.runtimes.get(*id).map(|r| r.running).unwrap_or(false))
                    .count();

            for acc in &all_accs {
                let rt_snap = live.runtimes.get(&acc.id).cloned();
                if !is_account_stage4_m27_waiter(&wcfg, acc, rt_snap.as_ref()) {
                    continue;
                }
                let Some(key) = account_clan_key(acc, rt_snap.as_ref()) else {
                    continue;
                };
                if camp_open_clans.contains(&key) {
                    continue;
                }
                let is_running = rt_snap.as_ref().map(|r| r.running).unwrap_or(false);
                let is_err = rt_snap.as_ref().map(|r| r.fsm_state == "ERROR").unwrap_or(false);
                let is_s5_bor = live.s5.borrowed_active.contains(&acc.id);

                if let Some(rec) = live.s4_clan_sleep.get(&key).cloned() {
                    skip_launch.insert(acc.id.clone());
                    let slot_lbl = if rec.solo_wait {
                        "Chờ đồng đội ≥25M".to_string()
                    } else {
                        "Reset DT 04:05 VN".to_string()
                    };
                    if is_running && !is_s5_bor {
                        to_sleep.push((acc.id.clone(), rec.wake_at_ms, slot_lbl, rec.reason));
                    } else if !is_running && live.s4_scheduled.contains_key(&acc.id) && !is_err {
                        let rt = live.runtimes.entry(acc.id.clone()).or_default();
                        if !rt.sleeping || rt.fsm_state != "SLEEP" || rt.status_text != rec.reason {
                            rt.account_id = acc.id.clone();
                            rt.sleeping = true;
                            rt.next_wake_at = rec.wake_at_ms;
                            rt.next_wake_slot = slot_lbl;
                            rt.fsm_state = "SLEEP".into();
                            rt.status_text = rec.reason;
                            ui_dirty = true;
                        }
                    }
                } else if let Some(vis) = live.s4_scheduled.remove(&acc.id) {
                    // Clan sleep expired (04:05 VN, gems enabled, or 2nd teammate arrived) -> auto-wake!
                    if let Some(rt) = live.runtimes.get_mut(&acc.id) {
                        rt.sleeping = false;
                        rt.next_wake_at = 0;
                        rt.next_wake_slot.clear();
                    }
                    if is_running && is_s5_bor {
                        // Currently borrowed in Stage 5 -> 0ms hot-handoff straight back to Stage 4 DT!
                        to_yield_s5.push(acc.id.clone());
                    } else if !is_running && !is_err && !live.launching.contains(&acc.id) && active_slots < max_tabs_cap {
                        live.launching.insert(acc.id.clone());
                        to_wake.push((acc.id.clone(), vis));
                        active_slots += 1;
                    }
                    ui_dirty = true;
                }
            }
        }

        for id in to_yield_s5 {
            self.yield_s5_borrowed_to_native(&id, "Hết ngủ chờ DT (04:05 VN / đủ đồng đội) — nhường về Trạm 4", false);
            ui_dirty = true;
        }
        if !to_sleep.is_empty() {
            // If Stage 5 Borrow-All is active for this account, seamlessly hot-switch into Stage 5 farming
            // while keeping `s4_scheduled` armed for 04:05 VN reset instead of disconnecting!
            let mut still_sleep = Vec::with_capacity(to_sleep.len());
            for item in to_sleep {
                let vis = {
                    let live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
                    live.s4_scheduled.get(&item.0).copied()
                        .or_else(|| live.runtimes.get(&item.0).map(|r| !r.headless))
                        .unwrap_or(false)
                };
                if self.reborrow_to_stage5_live(&item.0, "Trạm 4 DT tạm nghỉ -> tự quay lại up ké Trạm 5") {
                    let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
                    live.s4_scheduled.insert(item.0, vis);
                } else {
                    still_sleep.push(item);
                }
            }
            if !still_sleep.is_empty() {
                self.stop_windt_stage4_accounts_for_sleep(still_sleep).await;
            }
            ui_dirty = true;
        }
        if !to_wake.is_empty() {
            let mgr = self.clone();
            tokio::spawn(async move {
                let mut any_vis = false;
                for (id, vis) in &to_wake {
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
        (skip_launch, ui_dirty)
    }

    async fn stop_windt_stage4_accounts_for_sleep(
        self: &Arc<Self>,
        items: Vec<(String, i64, String, String)>,
    ) {
        if items.is_empty() {
            return;
        }
        let stop_ids: Vec<String> = items.iter().map(|(id, _, _, _)| id.clone()).collect();
        let saved_sched: Vec<(String, bool)> = {
            let live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            items
                .iter()
                .map(|(id, _, _, _)| {
                    let vis = live
                        .s4_scheduled
                        .get(id)
                        .copied()
                        .or_else(|| live.runtimes.get(id).map(|r| !r.headless))
                        .unwrap_or(false);
                    (id.clone(), vis)
                })
                .collect()
        };
        self.stop_windt_accounts(&stop_ids).await;
        {
            let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            for (id, vis) in saved_sched {
                live.s4_scheduled.insert(id, vis);
            }
            for (id, wake_at_ms, slot_lbl, reason) in items {
                let rt = live.runtimes.entry(id.clone()).or_default();
                rt.account_id = id;
                rt.running = false;
                rt.connected = false;
                rt.sleeping = true;
                rt.next_wake_at = wake_at_ms;
                rt.next_wake_slot = slot_lbl;
                rt.fsm_state = "SLEEP".into();
                rt.status_text = reason;
            }
        }
        self.notify_ui();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vn_dt_reset_rolls_over_at_0400_vn_and_wakes_at_0405_vn() {
        // 2026-12-29 03:59:00 VN = 2026-12-28 20:59:00 UTC
        let before_4am = 1_798_491_540i64;
        // 2026-12-29 04:01:00 VN = 2026-12-28 21:01:00 UTC
        let after_4am = before_4am + 120;
        assert_ne!(
            current_dt_day_key_vn(before_4am),
            current_dt_day_key_vn(after_4am),
            "day key must roll over at 04:00 VN (UTC+7)"
        );
        // At 03:59 VN -> next wake is 04:05 VN same day (+6 min = +360s)
        assert_eq!(next_dt_wake_vn_ms(before_4am), (before_4am + 360) * 1000);
        // At 04:06 VN -> next wake is 04:05 VN tomorrow (+23h59m)
        let after_405 = before_4am + 7 * 60;
        assert_eq!(next_dt_wake_vn_ms(after_405), (before_4am + 360 + DAY_SECS) * 1000);
    }

    #[test]
    fn stage4_sleep_only_targets_nv21_1_and_never_sleeps_nv21_0_up25m_farmers() {
        let mut cfg = WinDtConfig::default();
        cfg.target_stage = "nv21_trung_uy".into();

        let mut acc_21_0 = Account::default();
        acc_21_0.id = "wdt_up25".into();
        acc_21_0.reached_task = 21;
        acc_21_0.reached_task_index = 0;
        acc_21_0.reached_power = 21_000_000;
        assert!(
            !is_account_stage4_m27_waiter(&cfg, &acc_21_0, None),
            "NV #21.0 Up-25M farmer MUST keep farming Map 19 and never sleep!"
        );

        let mut acc_21_1 = Account::default();
        acc_21_1.id = "wdt_dt".into();
        acc_21_1.reached_task = 21;
        acc_21_1.reached_task_index = 1;
        acc_21_1.reached_power = 25_500_000;
        assert!(is_account_stage4_m27_waiter(&cfg, &acc_21_1, None));

        // Account already inside M59 must NOT be slept while fighting boss!
        let mut rt_camp = AccountRuntime::default();
        rt_camp.task_id = 21;
        rt_camp.task_index = 1;
        rt_camp.map_id = 59;
        assert!(!is_account_stage4_m27_waiter(&cfg, &acc_21_1, Some(&rt_camp)));
    }
}
