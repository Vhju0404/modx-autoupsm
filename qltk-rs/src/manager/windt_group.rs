//! Dedicated Clan/Group Farm Coordinator for Zone 3 — Tab "🏆 Setup Tới Win DT".
//! Extracted from `windt.rs` to keep every manager module well below the 800-line ceiling.

use std::collections::HashMap;

use crate::model::{Account, AccountRuntime};
use super::group_farm::resolve_clan_farm_spot;
use super::Manager;

/// Pure SSOT release predicate for Win DT `NV#17..19`:
/// Never hold an account in `hold_quest=true` or pin it to a clan farm/Zone-0 slot once:
/// 1. It is on `NV#19.4+` (NPC turn-in `"Báo cáo với Vua Vegeta / Quy Lão / Guru"`), OR
/// 2. Its SM already reached/exceeded its milestone `goal_pow` (e.g. `>= 15M SM` for `nv20_15m`), OR
/// 3. In `farm_first_sync` mode: the remaining clan members still farming are `all_ready`, OR
/// 4. In `quest_first` mode: this member itself is `is_ready`.
/// Releasing with `enabled=false, hold_quest=false, zone_pinned=false` lets the account complete
/// Akkuman (M19) / Tambourine (M6) / Drum (M10) / NPC report in unpinned boss-free empty zones
/// (preventing Ma Bư Noel/Broly Zone-0 ping-pong and stopping 19.3/19.4 from being dragged back
/// to Map 6/10), then seamlessly rejoins clan group farm at `NV#20.0` if `power < goal_pow`!
pub fn should_release_windt_nv19_to_quest(
    task_id: i32,
    task_index: i32,
    power: i64,
    goal_pow: i64,
    sync_mode: bool,
    all_ready: bool,
    self_ready: bool,
) -> bool {
    if !matches!(task_id, 17..=19) {
        return false;
    }
    // Turning in NV#19.4 awards +2,000,000 SM: once an account has finished its own stats
    // (`self_ready`) and reached `goal_pow - 2M` (e.g. >= 13M for the 15M milestone), release
    // immediately so it kills Akkuman/Tambourine/Drum + reports and hits 15M DONE without
    // wasting an extra 2M SM waiting on a slow clanmate!
    let ready_for_nv19_finish = self_ready
        && goal_pow > 0
        && power >= (goal_pow - 2_000_000).max(6_000_000);
    if task_index >= 4 || (goal_pow > 0 && power >= goal_pow) || ready_for_nv19_finish {
        return true;
    }
    if sync_mode {
        all_ready
    } else {
        self_ready
    }
}

impl Manager {
    pub fn tick_windt_group_farm(&self) {
        let wcfg = self.store.get_windt_config();
        let accs = self.store.get_windt_accounts();
        let (runtimes, borrowed_set) = {
            let live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            (live.runtimes.clone(), live.s5.borrowed_active.clone())
        };
        let req_hp = if wcfg.target_hp > 0 { wcfg.target_hp } else { 10_000 };
        let req_ki = if wcfg.target_ki > 0 { wcfg.target_ki } else { 1_000 };
        let req_sd = if wcfg.target_sd > 0 { wcfg.target_sd } else { 300 };

        let mut buckets: HashMap<String, (String, Vec<(&Account, &AccountRuntime)>)> = HashMap::new();
        let mut solo_disable: Vec<String> = Vec::new();
        for a in &accs {
            if wcfg.effective_stage_for_account(Some(a)) == "free_farm" || borrowed_set.contains(&a.id) {
                continue;
            }
            let Some(rt) = runtimes.get(&a.id) else { continue };
            if !rt.running || !rt.connected { continue; }
            let (goal_task, goal_pow) = wcfg.effective_goal_for_account(Some(a));
            let self_ready_here = if wcfg.group_farm_target_power_enabled && wcfg.group_farm_target_power > 0 {
                rt.power >= wcfg.group_farm_target_power
            } else {
                rt.hp_goc >= req_hp && rt.mp_goc >= req_ki && rt.sd_goc >= req_sd
            };
            let nv19_must_finish = matches!(rt.task_id, 17..=19)
                && (rt.task_index >= 4
                    || (goal_pow > 0 && rt.power >= goal_pow)
                    || (self_ready_here && goal_pow > 0 && rt.power >= (goal_pow - 2_000_000).max(6_000_000)));
            if a.done
                || nv19_must_finish
                || (rt.task_id >= goal_task && (goal_pow <= 0 || rt.power >= goal_pow))
                || (rt.task_id == 20 && rt.task_index >= 2)
                || crate::model::is_stage4_trung_uy_done(rt.task_id, rt.task_index)
                || (rt.task_id == 21 && (rt.task_index >= 1 || rt.power >= 25_000_000))
                || (53..=62).contains(&rt.map_id)
                || (wcfg.is_dhvt_stage_for_account(Some(a))
                    && ((rt.task_id == 20 && rt.task_index == 1 && wcfg.dhvt_wait_mode != "farm")
                        || matches!(rt.map_id, 51 | 52)))
            {
                solo_disable.push(a.id.clone());
                continue;
            }
            if !wcfg.group_farm_enabled || (wcfg.group_by_clan && !rt.has_clan) || a.map_id >= 0 || a.zone_mode == "fixed" {
                solo_disable.push(a.id.clone());
                continue;
            }
            let bkey = if wcfg.group_by_clan {
                format!("{}|c{}", a.server_id, rt.clan_id)
            } else {
                format!("{}|all", a.server_id)
            };
            let entry = buckets.entry(bkey).or_insert_with(|| (rt.clan_name.clone(), Vec::new()));
            entry.1.push((a, rt));
        }

        let mut keys: Vec<String> = buckets.keys().cloned().collect();
        keys.sort();
        let mut to_send: Vec<(String, serde_json::Value)> = Vec::new();
        {
            let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            let push_disable = |last_sig: &mut HashMap<String, String>,
                                out: &mut Vec<(String, serde_json::Value)>,
                                aid: String| {
                let sig = "off".to_string();
                if last_sig.get(&aid).map(|s| s != &sig).unwrap_or(false) {
                    last_sig.insert(aid.clone(), sig);
                    out.push((
                        aid,
                        serde_json::json!({
                            "enabled": false, "map_id": -1, "zone_id": -1,
                            "zone_pinned": false, "sat_turn": false,
                            "sat_item_id": wcfg.satellite_item_id, "sat_target": wcfg.satellite_target_count, "hold_quest": false
                        }),
                    ));
                }
            };
            for aid in solo_disable {
                push_disable(&mut live.last_group_sig, &mut to_send, aid);
            }
            for (idx, k) in keys.iter().enumerate() {
                let (clan_name, members) = &buckets[k];
                let spot = resolve_clan_farm_spot(&wcfg.clan_farm_spots, clan_name, idx + 1);
                let map_id = spot.map(|s| s.map_id).filter(|&m| m >= 0).unwrap_or(wcfg.farm_map_id);
                let zone_id = spot.map(|s| s.zone_id).filter(|&z| z >= 0).unwrap_or(wcfg.farm_zone_id);
                let zone_pinned = zone_id >= 0;

                let is_ready = |rt: &AccountRuntime| -> bool {
                    if wcfg.group_farm_target_power_enabled && wcfg.group_farm_target_power > 0 {
                        rt.power >= wcfg.group_farm_target_power
                    } else {
                        rt.hp_goc >= req_hp && rt.mp_goc >= req_ki && rt.sd_goc >= req_sd
                    }
                };
                let all_ready = members.iter().all(|(_, rt)| {
                    is_ready(rt) && !(rt.task_id == 19 && rt.task_index == 0 && rt.power < 6_000_000)
                });
                let sat_holder_id = members.first().map(|(a, _)| a.id.as_str()).unwrap_or("");
                let s2_sat_holder_id = members
                    .iter()
                    .find(|(_, rt)| rt.task_id >= 20)
                    .map(|(a, _)| a.id.as_str())
                    .unwrap_or(sat_holder_id);
                let s2_map = if !wcfg.stage2_use_stage1 && wcfg.stage2_farm_map_id >= 0 {
                    wcfg.stage2_farm_map_id
                } else {
                    map_id
                };
                let s2_zone = if !wcfg.stage2_use_stage1 {
                    wcfg.stage2_farm_zone_id
                } else {
                    zone_id
                };
                let s2_pin = s2_zone >= 0;
                let u25_map = if wcfg.stage4_up25_map_id >= 0 {
                    wcfg.stage4_up25_map_id
                } else {
                    map_id
                };
                let u25_zone = if wcfg.stage4_up25_map_id >= 0 {
                    wcfg.stage4_up25_zone_id
                } else if wcfg.stage4_up25_zone_id >= 0 {
                    wcfg.stage4_up25_zone_id
                } else {
                    zone_id
                };
                let u25_pin = u25_zone >= 0;
                let u25_sat_holder_id = members
                    .iter()
                    .find(|(_, rt)| rt.task_id == 21 && rt.task_index == 0 && rt.power < 25_000_000)
                    .map(|(a, _)| a.id.as_str())
                    .unwrap_or(sat_holder_id);
                let sync_mode = wcfg.group_quest_mode == "farm_first_sync";

                for (a, rt) in members {
                    let (_, goal_pow) = wcfg.effective_goal_for_account(Some(a));
                    if should_release_windt_nv19_to_quest(
                        rt.task_id,
                        rt.task_index,
                        rt.power,
                        goal_pow,
                        sync_mode,
                        all_ready,
                        is_ready(rt),
                    ) {
                        push_disable(&mut live.last_group_sig, &mut to_send, a.id.clone());
                        continue;
                    }
                    let is_s4_up25 = rt.task_id == 21 && rt.task_index == 0 && rt.power < 25_000_000;
                    let (eff_map, eff_zone, eff_pin, hold) = if matches!(rt.task_id, 17..=19) {
                        (map_id, zone_id, zone_pinned, true)
                    } else if is_s4_up25 {
                        (u25_map, u25_zone, u25_pin, false)
                    } else if rt.task_id >= 20 && !wcfg.stage2_use_stage1 {
                        (s2_map, s2_zone, s2_pin, false)
                    } else {
                        (map_id, zone_id, zone_pinned, false)
                    };
                    let want_sat_holder = if is_s4_up25 {
                        u25_sat_holder_id
                    } else if rt.task_id >= 20 && !wcfg.stage2_use_stage1 {
                        s2_sat_holder_id
                    } else {
                        sat_holder_id
                    };
                    let base_sat_map = if is_s4_up25 {
                        u25_map
                    } else if rt.task_id >= 20 && !wcfg.stage2_use_stage1 {
                        s2_map
                    } else {
                        map_id
                    };
                    let sat_turn = wcfg.auto_satellite && a.id == want_sat_holder && eff_map == base_sat_map;
                    let sig = format!("{}:{}:{}:{}:{}", eff_map, eff_zone, eff_pin, sat_turn, hold);
                    if live.last_group_sig.get(&a.id).map(|s| s != &sig).unwrap_or(true) {
                        live.last_group_sig.insert(a.id.clone(), sig);
                        to_send.push((
                            a.id.clone(),
                            serde_json::json!({
                                "enabled": true,
                                "map_id": eff_map,
                                "zone_id": eff_zone,
                                "zone_pinned": eff_pin,
                                "sat_turn": sat_turn,
                                "sat_item_id": wcfg.satellite_item_id,
                                "sat_target": wcfg.satellite_target_count,
                                "hold_quest": hold,
                            }),
                        ));
                    }
                }
            }
        }
        for (aid, payload) in to_send {
            let _ = self.hub.send_to(&aid, "group_farm_sync", Some(payload));
        }
    }

    pub fn build_windt_window_title(&self, acc: &Account, server_name: &str, privacy: bool, is_peek: bool) -> String {
        let label = if privacy { "Acc ***".to_string() } else { acc.username.clone() };
        let tag = if is_peek { "WinDT [SOI]" } else { "WinDT" };
        let stt = self.store.get_windt_accounts().iter().position(|a| a.id == acc.id).map(|i| i + 1);
        match stt {
            Some(n) => format!("{} | {} | {} | {}", n, label, server_name, tag),
            None => format!("{} | {} | {}", label, server_name, tag),
        }
    }

    pub fn handle_windt_disconnect(&self, account_id: &str) {
        self.clear_account_accessories(account_id);
        let alive = self.shards.is_account_active(account_id) || self.viewers.is_open(account_id);
        let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(rt) = live.runtimes.get_mut(account_id) {
            rt.connected = false;
            if !alive {
                rt.running = false;
                if !matches!(rt.fsm_state.as_str(), "DONE" | "ERROR" | "SLEEP" | "OFFLINE" | "MAINT") {
                    rt.fsm_state = "IDLE".into();
                    rt.status_text = "Đã ngắt kết nối".into();
                }
            }
        }
        drop(live);
        self.notify_ui();
    }

    pub fn handle_windt_exit(&self, account_id: &str, reason: &str) {
        self.clear_want_viewer(account_id);
        self.clear_account_accessories(account_id);
        let _ = self.viewers.close_viewer(account_id);
        let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
        live.desired_running.remove(account_id);
        live.s5.borrowed_active.remove(account_id);
        if let Some(rt) = live.runtimes.get_mut(account_id) {
            rt.running = false;
            rt.connected = false;
            rt.s5_borrow.s5_borrowed = false;
            if !matches!(rt.fsm_state.as_str(), "DONE" | "ERROR" | "SLEEP" | "OFFLINE" | "MAINT") {
                rt.fsm_state = "IDLE".into();
                rt.status_text = if reason.is_empty() { "Đã thoát".into() } else { reason.to_string() };
            }
        }
        drop(live);
        self.auto_arrange_if_enabled(true);
        self.notify_ui();
    }
}

#[cfg(test)]
mod tests {
    use super::should_release_windt_nv19_to_quest;

    #[test]
    fn windt_nv19_releases_past_goal_power_report_step_and_ready_clan_without_pinning() {
        // 1. Account already hit 15M+ SM at NV#19.2 MUST release immediately even if clan is NOT all_ready!
        assert!(should_release_windt_nv19_to_quest(19, 2, 15_200_000, 15_000_000, true, false, false));
        // 2. Account at NV#19.4 (NPC turn-in) MUST release immediately even below 15M SM & not all_ready!
        assert!(should_release_windt_nv19_to_quest(19, 4, 12_000_000, 15_000_000, true, false, false));
        // 3. Account below 13M SM in farm_first_sync while clan is NOT ready stays held at clan farm spot
        assert!(!should_release_windt_nv19_to_quest(19, 2, 11_000_000, 15_000_000, true, false, true));
        // 3b. Account with ready stats and >= 13M SM (15M - 2M NV#19 reward) releases immediately!
        assert!(should_release_windt_nv19_to_quest(19, 1, 13_700_000, 15_000_000, true, false, true));
        // 3c. Account at 13.7M SM whose OWN stats are NOT ready yet stays farming stats
        assert!(!should_release_windt_nv19_to_quest(19, 1, 13_700_000, 15_000_000, true, false, false));
        // 4. Once clan IS all_ready, all NV#19.1..19.3 release unpinned (no dragging 19.3 back to M6 or Zone 0!)
        assert!(should_release_windt_nv19_to_quest(19, 3, 13_000_000, 15_000_000, true, true, true));
        // 5. quest_first releases as soon as self_ready is true
        assert!(should_release_windt_nv19_to_quest(19, 2, 11_000_000, 15_000_000, false, false, true));
        assert!(!should_release_windt_nv19_to_quest(19, 2, 11_000_000, 15_000_000, false, false, false));
        // 6. NV#20.0 below 15M SM stays in clan group farm (returns false)
        assert!(!should_release_windt_nv19_to_quest(20, 0, 13_000_000, 15_000_000, true, true, true));
    }

    #[test]
    fn windt_config_stage4_up25_roundtrip_and_profile_mapping() {
        let mut cfg = crate::model::WinDtConfig::default();
        assert_eq!(cfg.stage4_up25_map_id, -1);
        assert_eq!(cfg.stage4_up25_zone_id, -1);
        cfg.stage4_up25_map_id = 19;
        cfg.stage4_up25_zone_id = 4;
        cfg.stage4_up25_hp = 22_000;
        cfg.stage4_up25_ki = 2_500;
        cfg.stage4_up25_sd = 600;
        let norm = cfg.normalized();
        let prof = norm.to_farm_profile();
        assert_eq!(prof.stage4_up25_map_id, 19);
        assert_eq!(prof.stage4_up25_zone_id, 4);
        assert_eq!(prof.stage4_up25_hp, 22_000);
        assert_eq!(prof.stage4_up25_ki, 2_500);
        assert_eq!(prof.stage4_up25_sd, 600);
    }

    #[test]
    fn stage4_trung_uy_goal_met_at_nv21_sub3_and_reconcile_marks_done() {
        let cfg = crate::model::WinDtConfig::default();
        let mk = |tid: i32, tidx: i32, pow: i64| crate::model::Account {
            id: format!("wdt_{}_{}", tid, tidx),
            windt_stage_override: "nv21_trung_uy".into(),
            reached_task: tid,
            reached_task_index: tidx,
            reached_power: pow,
            ..Default::default()
        };
        let mut accs = vec![
            mk(21, 0, 21_000_000), // Up 25M -> NOT done
            mk(21, 1, 25_500_000), // Diệt Trung Úy -> NOT done
            mk(21, 2, 25_600_000), // Báo cáo Sư Phụ -> NOT done
            mk(21, 3, 25_075_143), // Đạt 30 Tr SM (đã báo cáo xong Trung Úy!) -> DONE!
            mk(21, 5, 31_066_613), // Đến ĐHVT sau 30M -> DONE!
            mk(22, 0, 32_000_000), // NV #22 -> DONE!
        ];
        assert!(!cfg.is_account_goal_met(&accs[0]));
        assert!(!cfg.is_account_goal_met(&accs[1]));
        assert!(!cfg.is_account_goal_met(&accs[2]));
        assert!(cfg.is_account_goal_met(&accs[3]));
        assert!(cfg.is_account_goal_met(&accs[4]));
        assert!(cfg.is_account_goal_met(&accs[5]));

        crate::store::windt::reconcile_windt_accounts_with_config(&mut accs, &cfg);
        assert!(!accs[0].done && !accs[1].done && !accs[2].done);
        assert!(accs[3].done && accs[4].done && accs[5].done);
    }
}
