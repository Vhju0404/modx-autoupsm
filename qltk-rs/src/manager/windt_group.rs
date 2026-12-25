//! Dedicated Clan/Group Farm Coordinator for Zone 3 — Tab "🏆 Setup Tới Win DT".
//! Extracted from `windt.rs` to keep every manager module well below the 800-line ceiling.

use std::collections::HashMap;

use crate::model::{Account, AccountRuntime};
use super::group_farm::resolve_clan_farm_spot;
use super::Manager;

impl Manager {
    pub fn tick_windt_group_farm(&self) {
        let wcfg = self.store.get_windt_config();
        let accs = self.store.get_windt_accounts();
        let runtimes = self.windt_state.lock().unwrap_or_else(|e| e.into_inner()).runtimes.clone();
        let req_hp = if wcfg.target_hp > 0 { wcfg.target_hp } else { 10_000 };
        let req_ki = if wcfg.target_ki > 0 { wcfg.target_ki } else { 1_000 };
        let req_sd = if wcfg.target_sd > 0 { wcfg.target_sd } else { 300 };

        let (goal_task, goal_pow) = wcfg.effective_goal();
        let mut buckets: HashMap<String, (String, Vec<(&Account, &AccountRuntime)>)> = HashMap::new();
        let mut solo_disable: Vec<String> = Vec::new();
        for a in &accs {
            let Some(rt) = runtimes.get(&a.id) else { continue };
            if !rt.running || !rt.connected { continue; }
            if a.done
                || (rt.task_id >= goal_task && (goal_pow <= 0 || rt.power >= goal_pow))
                || (wcfg.is_dhvt_stage()
                    && ((rt.task_id == 20 && rt.task_index == 1 && wcfg.dhvt_wait_mode != "farm")
                        || matches!(rt.map_id, 51 | 52)))
            {
                solo_disable.push(a.id.clone());
                continue;
            }
            if !wcfg.group_farm_enabled || (wcfg.group_by_clan && !rt.has_clan) {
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
            for aid in solo_disable {
                let sig = "off".to_string();
                if live.last_group_sig.get(&aid).map(|s| s != &sig).unwrap_or(false) {
                    live.last_group_sig.insert(aid.clone(), sig);
                    to_send.push((
                        aid,
                        serde_json::json!({
                            "enabled": false, "map_id": -1, "zone_id": -1,
                            "zone_pinned": false, "sat_turn": false,
                            "sat_item_id": wcfg.satellite_item_id, "sat_target": wcfg.satellite_target_count, "hold_quest": false
                        }),
                    ));
                }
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
                let sync_mode = wcfg.group_quest_mode == "farm_first_sync";

                // Active NV #19 mob-kill maps from live task_title (Tambourine M6 · Drum M10 · Akkuman M19)
                let nv19_qmap_of = |rt: &AccountRuntime| -> Option<i32> {
                    if !matches!(rt.task_id, 17..=19) { return None; }
                    let low = rt.task_title.to_lowercase();
                    if low.contains("tambourine") { Some(6) }
                    else if low.contains("drum") { Some(10) }
                    else if low.contains("akkuman") || low.contains("akuman") { Some(19) }
                    else { None }
                };
                let min_mob_idx: Option<i32> = if sync_mode && all_ready {
                    members
                        .iter()
                        .filter(|(_, rt)| nv19_qmap_of(rt).is_some())
                        .map(|(_, rt)| rt.task_index)
                        .min()
                } else {
                    None
                };
                let lag_qmap: Option<(i32, i32)> = min_mob_idx.and_then(|mi| {
                    members
                        .iter()
                        .find(|(_, rt)| matches!(rt.task_id, 17..=19) && rt.task_index == mi && nv19_qmap_of(rt).is_some())
                        .and_then(|(_, rt)| {
                            let qm = nv19_qmap_of(rt)?;
                            let qz = if rt.map_id == qm && rt.zone_id >= 0 {
                                rt.zone_id
                            } else if zone_id >= 0 {
                                zone_id
                            } else {
                                (idx as i32) % 15
                            };
                            Some((qm, qz))
                        })
                });

                for (a, rt) in members {
                    let (eff_map, eff_zone, eff_pin, hold) = if matches!(rt.task_id, 17..=19) {
                        if sync_mode {
                            if !all_ready {
                                (map_id, zone_id, zone_pinned, true)
                            } else if let (Some(mi), Some((lqm, lqz))) = (min_mob_idx, lag_qmap) {
                                let my_qm = nv19_qmap_of(rt);
                                if rt.task_index == mi && my_qm.is_some() {
                                    (my_qm.unwrap_or(lqm), lqz, true, false)
                                } else if rt.task_index > mi || my_qm.is_none() {
                                    (lqm, lqz, true, true)
                                } else {
                                    (map_id, zone_id, zone_pinned, false)
                                }
                            } else {
                                (map_id, zone_id, zone_pinned, false)
                            }
                        } else {
                            (map_id, zone_id, zone_pinned, rt.task_index <= 3 && !is_ready(rt))
                        }
                    } else if rt.task_id >= 20 && !wcfg.stage2_use_stage1 {
                        (s2_map, s2_zone, s2_pin, false)
                    } else {
                        (map_id, zone_id, zone_pinned, false)
                    };
                    let want_sat_holder = if rt.task_id >= 20 && !wcfg.stage2_use_stage1 {
                        s2_sat_holder_id
                    } else {
                        sat_holder_id
                    };
                    let base_sat_map = if rt.task_id >= 20 && !wcfg.stage2_use_stage1 {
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
}
