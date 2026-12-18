use std::collections::{HashMap, HashSet};

use crate::model::{now_unix_ms, Account, AccountRuntime, FarmProfile};
use super::Manager;

const BOSS_ZONE_BLACKLIST_MS: i64 = 600_000;

#[derive(Default)]
pub struct GroupBucketState {
    pub shared_zone: i32,
    pub boss_zones: HashMap<String, i64>,
    pub sat_planter_id: String,
    pub sat_planter_order: usize,
    pub coop_zones: HashMap<i32, i32>,
}

#[derive(Default)]
pub struct GroupFarmEngine {
    pub buckets: HashMap<String, GroupBucketState>,
    pub last_sig: HashMap<String, String>,
}

struct GroupMember<'a> {
    acc: &'a Account,
    rt: &'a AccountRuntime,
    order: usize,
}

pub fn is_map12k_pipeline(prof: &FarmProfile) -> bool {
    prof.milestone_mode == "moc_3_map12k"
        || (prof.milestone_mode == "custom" && prof.target_task_id == 17)
}

pub fn effective_post_quest_map_id(prof: &FarmProfile) -> i32 {
    if prof.post_quest_map_id > 0 { prof.post_quest_map_id } else { 10 }
}

pub fn is_clan_coop_quest_map(map_id: i32) -> bool {
    matches!(map_id, 27 | 32 | 36 | 30 | 34 | 38)
}

pub fn min_task_for_group_map(map_id: i32) -> i32 {
    match map_id {
        0 | 7 | 14 => 0,
        1 | 8 | 15 => 2,
        42..=44 => 3,
        2 | 9 | 16 | 24..=26 => 4,
        3 | 11 | 17 => 7,
        4 | 12 | 18 => 8,
        46..=47 => 9,
        45 | 48 => 10,
        5 | 13 | 20 => 11,
        27..=28 | 31..=32 | 35..=36 => 13,
        29 | 33 | 37 => 14,
        30 | 34 | 38 | 84 => 15,
        6 | 10 | 19 => 17,
        63..=83 => 20,
        92..=103 => 24,
        105..=110 => 28,
        m if m >= 155 => 32,
        _ => 0,
    }
}

fn step_down_unlocked_group_map(configured: i32, max_task: i32) -> i32 {
    let ladder: &[i32] = match configured {
        19 | 38 | 37 => &[19, 38, 37],
        34 | 33 => &[34, 33],
        30 | 29 => &[30, 29],
        _ => return -1,
    };
    for &m in ladder {
        if m <= configured && max_task >= min_task_for_group_map(m) {
            return m;
        }
    }
    -1
}

fn is_exempt_solo_map(map_id: i32) -> bool {
    map_id < 0 || matches!(map_id, 21..=26 | 39..=47 | 84)
}

fn is_member_ready_for_bulon(prof: &FarmProfile, rt: &AccountRuntime) -> bool {
    if prof.group_farm_target_power_enabled && prof.group_farm_target_power > 0 {
        return rt.power >= prof.group_farm_target_power;
    }
    let req_hp = if prof.target_hp > 0 { prof.target_hp } else { 10_000 };
    let req_ki = if prof.target_ki > 0 { prof.target_ki } else { 1_000 };
    let req_sd = if prof.target_sd > 0 { prof.target_sd } else { 300 };
    rt.hp_goc >= req_hp && rt.mp_goc >= req_ki && rt.sd_goc >= req_sd
}

fn pick_safe_zone_avoiding(
    pref: i32,
    map_id: i32,
    boss_zones: &HashMap<String, i64>,
    used: &HashSet<i32>,
    now_ms: i64,
) -> i32 {
    let is_banned = |z: i32| -> bool {
        let key = format!("{}:{}", map_id, z);
        boss_zones.get(&key).map(|&until| until > now_ms).unwrap_or(false)
    };
    let start = if (0..15).contains(&pref) { pref } else { 0 };
    if !is_banned(start) && !used.contains(&start) {
        return start;
    }
    for step in 1..15 {
        let z = (start + step) % 15;
        if !is_banned(z) && !used.contains(&z) {
            return z;
        }
    }
    for step in 0..15 {
        let z = (start + step) % 15;
        if !is_banned(z) {
            return z;
        }
    }
    start
}

impl Manager {
    pub fn reset_group_farm_sig(&self, account_id: &str) {
        self.group_farm.lock().unwrap().last_sig.remove(account_id);
    }

    pub fn handle_group_boss_zone_event(&self, account_id: &str, msg: &str) {
        let parts: Vec<&str> = msg.split(':').collect();
        if parts.len() < 2 {
            return;
        }
        let Ok(map_id) = parts[0].trim().parse::<i32>() else { return };
        let Ok(zone_id) = parts[1].trim().parse::<i32>() else { return };
        let Some(acc) = self.store.get_account_by_id(account_id) else { return };
        let Some(prof) = self.store.get_profile_by_id(&acc.profile_id) else { return };
        if !prof.group_farm_enabled {
            return;
        }
        let rt = self.state.lock().unwrap().runtimes.get(account_id).cloned().unwrap_or_default();
        if prof.group_by_clan && !rt.has_clan {
            return;
        }
        let post16 = is_map12k_pipeline(&prof) && rt.task_id >= 17;
        let bucket_key = build_bucket_key(&acc, &prof, &rt, post16);
        let now_ms = now_unix_ms();
        let mz_key = format!("{}:{}", map_id, zone_id);
        let mut should_log = false;
        {
            let mut gf = self.group_farm.lock().unwrap();
            let b = gf.buckets.entry(bucket_key).or_insert_with(|| GroupBucketState { shared_zone: -1, ..Default::default() });
            let prev = b.boss_zones.get(&mz_key).copied().unwrap_or(0);
            if prev <= now_ms + 570_000 {
                should_log = true;
            }
            b.boss_zones.insert(mz_key, now_ms + BOSS_ZONE_BLACKLIST_MS);
            if !post16 && is_clan_coop_quest_map(map_id) {
                if b.coop_zones.get(&map_id) == Some(&zone_id) {
                    let nz = pick_safe_zone_avoiding((zone_id + 1) % 15, map_id, &b.boss_zones, &HashSet::new(), now_ms);
                    b.coop_zones.insert(map_id, nz);
                }
            } else if b.shared_zone == zone_id || b.shared_zone < 0 {
                let nz = pick_safe_zone_avoiding((zone_id + 1) % 15, map_id, &b.boss_zones, &HashSet::new(), now_ms);
                b.shared_zone = nz;
            }
        }
        if should_log {
            self.add_log("WARN", &acc.username, &format!("Nhóm né khu Boss M{} K{} (khóa 10 phút)", map_id, zone_id));
        }
        self.tick_group_farm();
    }

    pub fn tick_group_farm(&self) {
        let accounts = self.store.get_accounts();
        let profiles: HashMap<String, FarmProfile> = self
            .store
            .get_profiles()
            .into_iter()
            .map(|p| (p.id.clone(), p))
            .collect();
        let runtimes = self.state.lock().unwrap().runtimes.clone();
        let now_ms = now_unix_ms();

        // Group connected non-aux accounts into buckets
        let mut grouped: HashMap<String, (FarmProfile, bool, String, Vec<GroupMember<'_>>)> = HashMap::new();
        let mut solo_disable: Vec<String> = Vec::new();

        for (order, acc) in accounts.iter().enumerate() {
            if matches!(acc.account_role.as_str(), "clan_leader" | "gold_mule") {
                continue;
            }
            let Some(rt) = runtimes.get(&acc.id) else { continue };
            if !rt.running || !rt.connected {
                continue;
            }
            let Some(prof) = profiles.get(&acc.profile_id) else { continue };
            if !prof.group_farm_enabled || (prof.group_by_clan && !rt.has_clan) {
                solo_disable.push(acc.id.clone());
                continue;
            }
            let post16 = is_map12k_pipeline(prof) && rt.task_id >= 17;
            let key = build_bucket_key(acc, prof, rt, post16);
            let clan_name = rt.clan_name.clone();
            grouped
                .entry(key)
                .or_insert_with(|| (prof.clone(), post16, clan_name, Vec::new()))
                .3
                .push(GroupMember { acc, rt, order });
        }

        let mut to_send: Vec<(String, serde_json::Value)> = Vec::new();
        {
            let mut gf = self.group_farm.lock().unwrap();
            for aid in solo_disable {
                let sig = "off".to_string();
                if gf.last_sig.get(&aid).map(|s| s != &sig).unwrap_or(false) {
                    gf.last_sig.insert(aid.clone(), sig);
                    to_send.push((
                        aid,
                        serde_json::json!({
                            "enabled": false, "map_id": -1, "zone_id": -1,
                            "zone_pinned": false, "sat_turn": false,
                            "sat_item_id": 343, "sat_target": 3, "hold_quest": false
                        }),
                    ));
                }
            }

            let mut used_zones_by_sv_map: HashMap<(String, i32), HashSet<i32>> = HashMap::new();
            let mut keys: Vec<String> = grouped.keys().cloned().collect();
            keys.sort();

            for key in keys {
                let (prof, post16, clan_name, members) = &grouped[&key];
                let sv_id = members[0].acc.server_id.clone();

                // Resolve configured map
                let spot = prof.clan_farm_spots.iter().find(|s| {
                    !clan_name.is_empty() && s.clan_name.eq_ignore_ascii_case(clan_name)
                });
                let configured_map = if *post16 {
                    effective_post_quest_map_id(prof)
                } else if let Some(sp) = spot {
                    if sp.map_id >= 0 { sp.map_id } else { prof.farm_map_id }
                } else if prof.farm_map_id < 0 && is_map12k_pipeline(prof) {
                    37
                } else {
                    prof.farm_map_id
                };

                let max_task = members.iter().map(|m| m.rt.task_id).max().unwrap_or(0);
                let shared_map = if configured_map >= 0 {
                    if max_task >= min_task_for_group_map(configured_map) {
                        configured_map
                    } else if max_task >= 14 {
                        step_down_unlocked_group_map(configured_map, max_task)
                    } else {
                        -1
                    }
                } else {
                    members
                        .iter()
                        .find(|m| m.rt.fsm_state == "FARM" && !is_exempt_solo_map(m.rt.map_id))
                        .map(|m| m.rt.map_id)
                        .unwrap_or(-1)
                };

                let b = gf.buckets.entry(key.clone()).or_insert_with(|| GroupBucketState { shared_zone: -1, ..Default::default() });
                b.boss_zones.retain(|_, &mut until| until > now_ms);

                let used = used_zones_by_sv_map.entry((sv_id.clone(), shared_map)).or_default();
                let explicit_zone = spot.map(|s| s.zone_id).unwrap_or(-1);
                let pref_zone = if explicit_zone >= 0 {
                    explicit_zone
                } else if prof.farm_zone_id >= 0 {
                    prof.farm_zone_id
                } else if prof.zone_strategy == "fixed" && prof.fixed_zone_id >= 0 {
                    prof.fixed_zone_id
                } else if b.shared_zone >= 0 {
                    b.shared_zone
                } else {
                    members.iter().find(|m| m.rt.map_id == shared_map && m.rt.zone_id >= 0).map(|m| m.rt.zone_id).unwrap_or(0)
                };

                // Sticky satellite retention: keep current active satellite zone if not boss-banned
                let active_sat_zone = members
                    .iter()
                    .find(|m| m.rt.map_id == shared_map && m.rt.sat_map_count > 0 && m.rt.zone_id >= 0)
                    .map(|m| m.rt.zone_id);
                let shared_zone = if let Some(sz) = active_sat_zone {
                    let mz = format!("{}:{}", shared_map, sz);
                    let banned = b.boss_zones.get(&mz).map(|&u| u > now_ms).unwrap_or(false);
                    if !banned && !used.contains(&sz) {
                        sz
                    } else {
                        pick_safe_zone_avoiding(pref_zone, shared_map, &b.boss_zones, used, now_ms)
                    }
                } else {
                    pick_safe_zone_avoiding(pref_zone, shared_map, &b.boss_zones, used, now_ms)
                };
                b.shared_zone = shared_zone;
                if shared_map >= 0 && shared_zone >= 0 {
                    used.insert(shared_zone);
                }

                // Satellite planter rotation
                let sat_item_id = if matches!(prof.satellite_item_id, 342 | 343 | 344 | 345) {
                    prof.satellite_item_id
                } else {
                    343
                };
                let sat_target = prof.satellite_target_count.clamp(1, 3);
                let eligible_sat: Vec<&GroupMember<'_>> = members
                    .iter()
                    .filter(|m| {
                        m.rt.sat_bag_count > 0
                            && matches!(m.rt.fsm_state.as_str(), "FARM" | "BUFF")
                            && m.rt.map_id == shared_map
                            && m.rt.zone_id == shared_zone
                    })
                    .collect();
                if !prof.auto_satellite || eligible_sat.is_empty() {
                    b.sat_planter_id.clear();
                } else if !eligible_sat.iter().any(|m| m.acc.id == b.sat_planter_id) {
                    let next = eligible_sat
                        .iter()
                        .find(|m| m.order > b.sat_planter_order)
                        .or_else(|| eligible_sat.first())
                        .unwrap();
                    b.sat_planter_id = next.acc.id.clone();
                    b.sat_planter_order = next.order;
                }
                let planter_id = b.sat_planter_id.clone();

                // Hold quest computation (Moc 3 vs standard)
                let moc3 = is_map12k_pipeline(prof);
                let any_nv15_unready = moc3
                    && members
                        .iter()
                        .any(|m| m.rt.task_id == 15 && m.rt.task_index <= 1 && !is_member_ready_for_bulon(prof, m.rt));
                let min_elig_task = if shared_map >= 0 {
                    min_task_for_group_map(shared_map).max(3)
                } else {
                    14
                };
                let any_std_below_pow = !moc3
                    && prof.group_farm_target_power_enabled
                    && prof.group_farm_target_power > 0
                    && members
                        .iter()
                        .any(|m| m.rt.task_id >= min_elig_task && m.rt.power < prof.group_farm_target_power);

                for m in members {
                    let hold_quest = if moc3 {
                        if m.rt.task_id == 15 && m.rt.task_index <= 1 {
                            if prof.group_quest_mode == "farm_first_sync" {
                                any_nv15_unready
                            } else {
                                !is_member_ready_for_bulon(prof, m.rt)
                            }
                        } else {
                            false
                        }
                    } else if any_std_below_pow && m.rt.task_id >= min_elig_task {
                        true
                    } else {
                        false
                    };

                    let sat_turn = prof.auto_satellite && m.acc.id == planter_id;
                    let sig = format!(
                        "on|{}|{}|{}|{}|{}|{}",
                        shared_map, shared_zone, sat_turn, sat_item_id, sat_target, hold_quest
                    );
                    if gf.last_sig.get(&m.acc.id).map(|s| s != &sig).unwrap_or(true) {
                        gf.last_sig.insert(m.acc.id.clone(), sig);
                        to_send.push((
                            m.acc.id.clone(),
                            serde_json::json!({
                                "enabled": true,
                                "map_id": shared_map,
                                "zone_id": shared_zone,
                                "zone_pinned": true,
                                "sat_turn": sat_turn,
                                "sat_item_id": sat_item_id,
                                "sat_target": sat_target,
                                "hold_quest": hold_quest,
                            }),
                        ));
                    }
                }
            }
        }

        for (aid, data) in to_send {
            let _ = self.hub.send_to(&aid, "group_farm_sync", Some(data));
        }
    }
}

fn build_bucket_key(acc: &Account, prof: &FarmProfile, rt: &AccountRuntime, post16: bool) -> String {
    let mut key = if !prof.group_by_clan {
        format!("{}|{}", acc.server_id, acc.profile_id)
    } else if rt.clan_id > 0 {
        format!("{}|{}|clan:{}", acc.server_id, acc.profile_id, rt.clan_id)
    } else {
        format!("{}|{}|clan:{}", acc.server_id, acc.profile_id, rt.clan_name.trim().to_lowercase())
    };
    if post16 {
        key.push_str("|p16");
    }
    key
}
