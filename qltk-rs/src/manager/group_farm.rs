use std::collections::{HashMap, HashSet};

use crate::model::{now_unix_ms, Account, AccountRuntime, ClanFarmSpot, FarmProfile};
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
    matches!(map_id, 27 | 31 | 32 | 35 | 36 | 30 | 34 | 38 | 6 | 10 | 19)
}

/// Active co-op kill quest map for Tab 1 (`NV #13` Heo rừng 27/31/35 · `NV #15` Bulon/Ukulele/Quỷ mập 30/34/38).
pub fn active_tab1_coop_quest_map(task_id: i32, task_index: i32, gender: i32) -> Option<i32> {
    match task_id {
        13 if task_index == 0 => Some(match gender { 1 => 31, 2 => 35, _ => 27 }),
        15 if task_index <= 1 => Some(match gender { 1 => 34, 2 => 38, _ => 30 }),
        _ => None,
    }
}

/// True when a Tab 1 account has ALREADY completed its Tab 1 pipeline (marked `done`, OR finished NV #16
/// `task_id >= 17` on Mốc 3 with `target_power == 0` -> must NEVER be pulled into Tab 1 group farm or woken up!).
pub fn is_tab1_pipeline_finished(acc: &Account, prof: &FarmProfile, live_task_id: i32) -> bool {
    if acc.done {
        return true;
    }
    if prof.on_milestone_done == "keep_farming" {
        return false;
    }
    let eff_task = live_task_id.max(acc.reached_task);
    is_map12k_pipeline(prof) && prof.target_power <= 0 && eff_task >= 17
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
        6 | 10 | 19 | 111 => 17,
        63..=83 => 20,
        92..=103 => 24,
        105..=110 => 28,
        m if m >= 155 => 32,
        _ => 0,
    }
}

fn step_down_unlocked_group_map(configured: i32, max_task: i32) -> i32 {
    if max_task < 14 {
        return -1;
    }
    let ladder: &[i32] = match configured {
        19 | 38 | 37 | 63..=83 | 105..=110 => &[19, 38, 37],
        10 | 34 | 33 => &[10, 34, 33],
        111 | 6 | 30 | 29 | 92..=103 => &[111, 6, 30, 29],
        _ => return -1,
    };
    let cfg_req = min_task_for_group_map(configured);
    for &m in ladder {
        let m_req = min_task_for_group_map(m);
        if m_req <= cfg_req && max_task >= m_req {
            return m;
        }
    }
    -1
}

/// SSOT spot lookup: exact case-insensitive clan name first, then positional `#1`, `#2`, `#3` rank.
pub fn resolve_clan_farm_spot<'a>(
    spots: &'a [ClanFarmSpot],
    clan_name: &str,
    clan_rank: usize,
) -> Option<&'a ClanFarmSpot> {
    let cn = clan_name.trim();
    if !cn.is_empty() {
        if let Some(hit) = spots.iter().find(|s| s.clan_name.trim().eq_ignore_ascii_case(cn)) {
            return Some(hit);
        }
    }
    if clan_rank > 0 {
        let pos_tag = format!("#{}", clan_rank);
        if let Some(hit) = spots.iter().find(|s| s.clan_name.trim().eq_ignore_ascii_case(&pos_tag)) {
            return Some(hit);
        }
    }
    None
}

pub fn resolve_group_configured_map(
    prof: &FarmProfile,
    spot: Option<&ClanFarmSpot>,
    post16: bool,
) -> i32 {
    if let Some(sp) = spot {
        if sp.map_id >= 0 {
            return sp.map_id;
        }
    }
    if post16 {
        effective_post_quest_map_id(prof)
    } else if prof.farm_map_id >= 0 {
        prof.farm_map_id
    } else if is_map12k_pipeline(prof) {
        37
    } else {
        -1
    }
}

fn is_exempt_solo_map(map_id: i32) -> bool {
    map_id < 0 || matches!(map_id, 21..=26 | 39..=47 | 84)
}

fn is_member_ready_for_bulon(prof: &FarmProfile, rt: &AccountRuntime) -> bool {
    // Mốc 3 Tab 1 ALWAYS uses fixed 10k HP / 1k KI / 300 SĐ (never overridden by stale v3.1 hold-power checkbox).
    if !is_map12k_pipeline(prof) && prof.group_farm_target_power_enabled && prof.group_farm_target_power > 0 {
        return rt.power >= prof.group_farm_target_power;
    }
    let req_hp = if prof.target_hp > 0 { prof.target_hp } else { 10_000 };
    let req_ki = if prof.target_ki > 0 { prof.target_ki } else { 1_000 };
    let req_sd = if prof.target_sd > 0 { prof.target_sd } else { 300 };
    rt.hp_goc >= req_hp && rt.mp_goc >= req_ki && rt.sd_goc >= req_sd
}

/// Pure decision for one member's `(target_map, target_zone, hold_quest)` in a Tab 1 group bucket.
/// - `quest_first`: each member advances as soon as its own stats are ready (only holds itself before Bulon).
/// - `farm_first_sync` ("Chờ nhau"):
///   1. Pre-Bulon: hold all `NV #15` members at the farm spot until EVERY active `(NV #13..#15)` teammate reaches `10k/1k/300`.
///   2. Co-op `NV #15` (Bulon/Ukulele/Quỷ mập): all ready teammates enter ONE shared `coop_zone` together; anyone who
///      finishes `NV #15` early (`15.2+` / `16`) STAYS in `(wait_map, coop_zone)` with `hold_quest = true` soaking TNSM
///      until ALL teammates finish `NV #15`, then the whole group advances to `NV #16` together!
///   3. Co-op `NV #13` (Heo rừng): same wait-and-soak behavior when nobody is at `NV #15` yet.
#[allow(clippy::too_many_arguments)]
pub fn decide_tab1_member_sync(
    prof: &FarmProfile,
    m_rt: &AccountRuntime,
    all_rts: &[&AccountRuntime],
    shared_map: i32,
    shared_zone: i32,
    coop_zones: &HashMap<i32, i32>,
    explicit_clan_spot_active: bool,
    any_std_below_pow: bool,
    min_elig_task: i32,
) -> (i32, i32, bool) {
    let moc3 = is_map12k_pipeline(prof);
    let sync_mode = prof.group_quest_mode == "farm_first_sync";

    if !moc3 {
        let hold = (any_std_below_pow || explicit_clan_spot_active) && m_rt.task_id >= min_elig_task;
        return (shared_map, shared_zone, hold);
    }

    if !sync_mode {
        // quest_first: ai đủ chỉ số trước tự đi làm NV trước
        let hold = m_rt.task_id == 15 && m_rt.task_index <= 1 && !is_member_ready_for_bulon(prof, m_rt);
        return (shared_map, shared_zone, hold);
    }

    // farm_first_sync ("Chờ nhau")
    let any_pre_bulon_unready = all_rts.iter().any(|r| {
        ((r.task_id == 15 && r.task_index <= 1) || (13..=14).contains(&r.task_id))
            && !is_member_ready_for_bulon(prof, r)
    });
    if any_pre_bulon_unready {
        // Giữ toàn bộ acc NV #15 (và acc đã qua NV #15.2 / #16 nếu còn đồng đội chưa đủ chỉ số) ở bãi up chung;
        // acc đang NV #0..14 được chạy NV tới NV #15 để lên bãi up cùng anh em.
        let hold = m_rt.task_id == 15 && m_rt.task_index <= 1;
        return (shared_map, shared_zone, hold);
    }

    // Toàn bộ anh em NV #13..#15 đều đã đủ chỉ số -> kiểm tra đang làm chung NV #15 (Bulon/Ukulele/Quỷ mập)
    let nv15_maps: Vec<i32> = all_rts
        .iter()
        .filter(|r| r.task_id == 15 && r.task_index <= 1)
        .filter_map(|r| active_tab1_coop_quest_map(r.task_id, r.task_index, r.gender))
        .collect();
    if !nv15_maps.is_empty() {
        let own_qmap = active_tab1_coop_quest_map(15, 0, m_rt.gender).unwrap_or(nv15_maps[0]);
        if m_rt.task_id == 15 && m_rt.task_index <= 1 {
            // Đang đánh NV #15 -> cùng vào 1 khu co-op đánh chung
            let qz = coop_zones.get(&own_qmap).copied().unwrap_or(shared_zone);
            return (own_qmap, qz, false);
        }
        if (m_rt.task_id == 15 && m_rt.task_index >= 2) || m_rt.task_id == 16 {
            // Đã xong NV #15 trước đồng đội -> ở lại map/khu của đồng đội hít TNSM chờ xong cùng nhau!
            let wait_map = if nv15_maps.contains(&own_qmap) { own_qmap } else { nv15_maps[0] };
            let wait_zone = coop_zones.get(&wait_map).copied().unwrap_or(shared_zone);
            return (wait_map, wait_zone, true);
        }
        return (shared_map, shared_zone, false);
    }

    // Co-op NV #13 Heo rừng (khi chưa ai lên NV #15)
    let nv13_maps: Vec<i32> = all_rts
        .iter()
        .filter(|r| r.task_id == 13 && r.task_index == 0)
        .filter_map(|r| active_tab1_coop_quest_map(r.task_id, r.task_index, r.gender))
        .collect();
    if !nv13_maps.is_empty() {
        let own_qmap = active_tab1_coop_quest_map(13, 0, m_rt.gender).unwrap_or(nv13_maps[0]);
        if m_rt.task_id == 13 && m_rt.task_index == 0 {
            let qz = coop_zones.get(&own_qmap).copied().unwrap_or(shared_zone);
            return (own_qmap, qz, false);
        }
        if (m_rt.task_id == 13 && m_rt.task_index >= 1) || m_rt.task_id == 14 {
            let wait_map = if nv13_maps.contains(&own_qmap) { own_qmap } else { nv13_maps[0] };
            let wait_zone = coop_zones.get(&wait_map).copied().unwrap_or(shared_zone);
            return (wait_map, wait_zone, true);
        }
    }

    (shared_map, shared_zone, false)
}

pub fn pick_safe_zone_avoiding(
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

    /// Lock-safe guard preventing Tab 1 batch start / Watchdog / AutoRun from EVER waking an account that already
    /// finished NV #16 (`reached_task >= 17` on Mốc 3 `target_power == 0`) — auto-marks Done & feeds Win DT instead!
    /// Never locks `self.state`, so safe to call from any lock scope.
    pub fn check_and_finalize_tab1_done_before_start(&self, acc: &Account) -> bool {
        if acc.done {
            return true;
        }
        let Some(prof) = self.store.get_profile_by_id(&acc.profile_id) else {
            return false;
        };
        if !is_tab1_pipeline_finished(acc, &prof, acc.reached_task) {
            return false;
        }
        let reason = "Đã xong NV #16 -> tự chuyển sang Win DT";
        let _ = self.store.mark_account_milestone_done(&acc.id, reason, acc.reached_power, acc.reached_task);
        let new_id = crate::app::new_id("wdt");
        let _ = self.store.feed_account_from_tab1(acc, acc.reached_power, acc.reached_task, new_id);
        true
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
        if is_tab1_pipeline_finished(&acc, &prof, rt.task_id) {
            return;
        }
        if prof.group_by_clan && !rt.has_clan {
            return;
        }
        let post16 = is_map12k_pipeline(&prof) && prof.target_power > 0 && rt.task_id >= 17;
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

        // Group ONLY connected, NOT-YET-FINISHED non-aux accounts into buckets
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
            // Hard exclusion: NEVER pull already-done or NV#16-completed accounts back into Tab 1 group farm!
            if is_tab1_pipeline_finished(acc, prof, rt.task_id) {
                solo_disable.push(acc.id.clone());
                continue;
            }
            if !prof.group_farm_enabled || (prof.group_by_clan && !rt.has_clan) {
                solo_disable.push(acc.id.clone());
                continue;
            }
            let post16 = is_map12k_pipeline(prof) && prof.target_power > 0 && rt.task_id >= 17;
            let key = build_bucket_key(acc, prof, rt, post16);
            let clan_name = rt.clan_name.clone();
            let entry = grouped
                .entry(key)
                .or_insert_with(|| (prof.clone(), post16, clan_name.clone(), Vec::new()));
            if entry.2.is_empty() && !clan_name.is_empty() {
                entry.2 = clan_name;
            }
            entry.3.push(GroupMember { acc, rt, order });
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

            let mut used_zones_by_sv_map: HashMap<(String, i32), HashMap<i32, String>> = HashMap::new();
            let mut keys: Vec<String> = grouped.keys().cloned().collect();
            keys.sort();

            let mut clan_ranks: HashMap<String, usize> = HashMap::new();
            let mut seen_per_sp: HashMap<(String, String), Vec<String>> = HashMap::new();
            for k in &keys {
                let base_key = k.strip_suffix("|p16").unwrap_or(k).to_string();
                let (prof, _, _, members) = &grouped[k];
                let sp_key = (members[0].acc.server_id.clone(), prof.id.clone());
                let list = seen_per_sp.entry(sp_key).or_default();
                if !list.contains(&base_key) {
                    list.push(base_key.clone());
                }
                let rank = list.iter().position(|x| x == &base_key).map(|i| i + 1).unwrap_or(1);
                clan_ranks.insert(k.clone(), rank);
            }

            for key in keys {
                let base_clan_key = key.strip_suffix("|p16").unwrap_or(&key).to_string();
                let (prof, post16, clan_name, members) = &grouped[&key];
                let sv_id = members[0].acc.server_id.clone();
                let clan_rank = clan_ranks.get(&key).copied().unwrap_or(1);

                let spot = resolve_clan_farm_spot(&prof.clan_farm_spots, clan_name, clan_rank);
                let configured_map = resolve_group_configured_map(prof, spot, *post16);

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

                let owner_map = used_zones_by_sv_map.entry((sv_id.clone(), shared_map)).or_default();
                let used_by_others: HashSet<i32> = owner_map
                    .iter()
                    .filter(|(_, owner)| owner.as_str() != base_clan_key.as_str())
                    .map(|(&z, _)| z)
                    .collect();
                let explicit_zone = spot.map(|s| s.zone_id).unwrap_or(-1);
                let has_explicit_zone = explicit_zone >= 0 || prof.farm_zone_id >= 0;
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

                let active_sat_zone = members
                    .iter()
                    .find(|m| m.rt.map_id == shared_map && m.rt.sat_map_count > 0 && m.rt.zone_id >= 0)
                    .map(|m| m.rt.zone_id);
                let shared_zone = if let Some(sz) = active_sat_zone.filter(|&sz| !has_explicit_zone || sz == pref_zone) {
                    let mz = format!("{}:{}", shared_map, sz);
                    let banned = b.boss_zones.get(&mz).map(|&u| u > now_ms).unwrap_or(false);
                    if !banned && !used_by_others.contains(&sz) {
                        sz
                    } else {
                        pick_safe_zone_avoiding(pref_zone, shared_map, &b.boss_zones, &used_by_others, now_ms)
                    }
                } else {
                    pick_safe_zone_avoiding(pref_zone, shared_map, &b.boss_zones, &used_by_others, now_ms)
                };
                b.shared_zone = shared_zone;
                if shared_map >= 0 && shared_zone >= 0 {
                    owner_map.entry(shared_zone).or_insert_with(|| base_clan_key.clone());
                }

                // Allocate shared co-op quest zones for any active NV#13 / NV#15 quest map in this clan
                if prof.group_quest_mode == "farm_first_sync" {
                    let mut needed_qmaps: Vec<i32> = members
                        .iter()
                        .filter_map(|m| active_tab1_coop_quest_map(m.rt.task_id, m.rt.task_index, m.rt.gender))
                        .collect();
                    needed_qmaps.sort_unstable();
                    needed_qmaps.dedup();
                    for qm in needed_qmaps {
                        let q_owners = used_zones_by_sv_map.entry((sv_id.clone(), qm)).or_default();
                        let q_others: HashSet<i32> = q_owners
                            .iter()
                            .filter(|(_, owner)| owner.as_str() != base_clan_key.as_str())
                            .map(|(&z, _)| z)
                            .collect();
                        let cur_pref = b.coop_zones.get(&qm).copied().unwrap_or_else(|| {
                            members
                                .iter()
                                .find(|m| m.rt.map_id == qm && m.rt.zone_id >= 0)
                                .map(|m| m.rt.zone_id)
                                .unwrap_or(shared_zone.max(0))
                        });
                        let qz = pick_safe_zone_avoiding(cur_pref, qm, &b.boss_zones, &q_others, now_ms);
                        b.coop_zones.insert(qm, qz);
                        q_owners.entry(qz).or_insert_with(|| base_clan_key.clone());
                    }
                }
                let coop_zones_snap = b.coop_zones.clone();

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

                let moc3 = is_map12k_pipeline(prof);
                let min_elig_task = if shared_map >= 0 {
                    min_task_for_group_map(shared_map).max(3)
                } else {
                    14
                };
                let hold_pow_target = if !moc3 && prof.group_farm_target_power_enabled && prof.group_farm_target_power > 0 {
                    prof.group_farm_target_power
                } else if !moc3 && prof.group_quest_mode == "farm_first_sync" && prof.target_power > 0 {
                    prof.target_power
                } else {
                    0
                };
                let any_std_below_pow = !moc3
                    && hold_pow_target > 0
                    && members
                        .iter()
                        .any(|m| m.rt.task_id >= min_elig_task && m.rt.power < hold_pow_target);
                let explicit_clan_spot_active = !moc3
                    && spot.map(|s| s.map_id >= 0).unwrap_or(false)
                    && shared_map >= 0
                    && (!prof.do_main_quest || prof.group_quest_mode == "farm_first_sync");

                let all_rts: Vec<&AccountRuntime> = members.iter().map(|m| m.rt).collect();
                for m in members {
                    let (eff_map, eff_zone, hold_quest) = decide_tab1_member_sync(
                        prof,
                        m.rt,
                        &all_rts,
                        shared_map,
                        shared_zone,
                        &coop_zones_snap,
                        explicit_clan_spot_active,
                        any_std_below_pow,
                        min_elig_task,
                    );

                    let sat_turn = prof.auto_satellite && m.acc.id == planter_id && eff_map == shared_map;
                    let sig = format!(
                        "on|{}|{}|{}|{}|{}|{}",
                        eff_map, eff_zone, sat_turn, sat_item_id, sat_target, hold_quest
                    );
                    if gf.last_sig.get(&m.acc.id).map(|s| s != &sig).unwrap_or(true) {
                        gf.last_sig.insert(m.acc.id.clone(), sig);
                        to_send.push((
                            m.acc.id.clone(),
                            serde_json::json!({
                                "enabled": true,
                                "map_id": eff_map,
                                "zone_id": eff_zone,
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

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_rt(task_id: i32, task_index: i32, gender: i32, hp: i32, ki: i32, sd: i32) -> AccountRuntime {
        AccountRuntime {
            running: true,
            connected: true,
            task_id,
            task_index,
            gender,
            hp_goc: hp,
            mp_goc: ki,
            sd_goc: sd,
            ..Default::default()
        }
    }

    #[test]
    fn clan_spot_resolves_literal_name_and_positional_rank() {
        let spots = vec![
            ClanFarmSpot { clan_name: "#1".into(), map_id: 38, zone_id: 13 },
            ClanFarmSpot { clan_name: "BangVip".into(), map_id: 19, zone_id: 7 },
            ClanFarmSpot { clan_name: "#2".into(), map_id: 34, zone_id: 5 },
        ];
        let s1 = resolve_clan_farm_spot(&spots, "BangAlpha", 1).expect("rank #1 must match");
        assert_eq!((s1.map_id, s1.zone_id), (38, 13));
        let s_lit = resolve_clan_farm_spot(&spots, "bangvip", 1).expect("literal name wins over #1");
        assert_eq!((s_lit.map_id, s_lit.zone_id), (19, 7));
        let s2 = resolve_clan_farm_spot(&spots, "BangBeta", 2).expect("rank #2 must match");
        assert_eq!((s2.map_id, s2.zone_id), (34, 5));
        assert!(resolve_clan_farm_spot(&spots, "BangGamma", 3).is_none());
    }

    #[test]
    fn explicit_clan_spot_overrides_post16_default_map() {
        let mut prof = FarmProfile::default();
        prof.milestone_mode = "moc_3_map12k".into();
        prof.post_quest_map_id = 10;
        let spot = ClanFarmSpot { clan_name: "#1".into(), map_id: 19, zone_id: 8 };
        assert_eq!(resolve_group_configured_map(&prof, Some(&spot), true), 19);
        let fallback_spot = ClanFarmSpot { clan_name: "#1".into(), map_id: -1, zone_id: 8 };
        assert_eq!(resolve_group_configured_map(&prof, Some(&fallback_spot), true), 10);
    }

    #[test]
    fn step_down_covers_all_three_planets() {
        assert_eq!(step_down_unlocked_group_map(19, 14), 37);
        assert_eq!(step_down_unlocked_group_map(10, 14), 33);
        assert_eq!(step_down_unlocked_group_map(6, 14), 29);
        assert_eq!(step_down_unlocked_group_map(111, 15), 30);
        assert_eq!(step_down_unlocked_group_map(19, 12), -1);
    }

    #[test]
    fn finished_nv16_accounts_are_strictly_excluded_from_tab1_group_farm() {
        let mut prof = FarmProfile::default();
        prof.milestone_mode = "moc_3_map12k".into();
        prof.target_power = 0;
        let mut acc = Account { id: "a1".into(), reached_task: 15, ..Default::default() };
        assert!(!is_tab1_pipeline_finished(&acc, &prof, 15));
        assert!(!is_tab1_pipeline_finished(&acc, &prof, 16));
        assert!(is_tab1_pipeline_finished(&acc, &prof, 17));
        acc.reached_task = 17;
        assert!(is_tab1_pipeline_finished(&acc, &prof, 0));
        acc.reached_task = 10;
        acc.done = true;
        assert!(is_tab1_pipeline_finished(&acc, &prof, 10));
    }

    #[test]
    fn farm_first_sync_waits_pre_bulon_then_coops_and_early_finisher_soaks_tnsm() {
        let mut prof = FarmProfile::default();
        prof.milestone_mode = "moc_3_map12k".into();
        prof.group_quest_mode = "farm_first_sync".into();
        prof.target_hp = 10_000;
        prof.target_ki = 1_000;
        prof.target_sd = 300;
        let mut coop = HashMap::new();
        coop.insert(38, 9);

        // Phase 1: acc1 ready (10k/1k/300), acc2 still unready at NV #15 -> BOTH held at farm spot (M37 K13)
        let a1 = mk_rt(15, 0, 2, 10_000, 1_000, 300);
        let a2 = mk_rt(15, 0, 2, 5_000, 400, 300);
        assert_eq!(decide_tab1_member_sync(&prof, &a1, &[&a1, &a2], 37, 13, &coop, false, false, 14), (37, 13, true));
        assert_eq!(decide_tab1_member_sync(&prof, &a2, &[&a1, &a2], 37, 13, &coop, false, false, 14), (37, 13, true));

        // Phase 2: BOTH ready -> both enter shared co-op quest map/zone (M38 K9) with hold_quest = false
        let a2_ok = mk_rt(15, 0, 2, 10_000, 1_000, 300);
        assert_eq!(decide_tab1_member_sync(&prof, &a1, &[&a1, &a2_ok], 37, 13, &coop, false, false, 14), (38, 9, false));
        assert_eq!(decide_tab1_member_sync(&prof, &a2_ok, &[&a1, &a2_ok], 37, 13, &coop, false, false, 14), (38, 9, false));

        // Phase 3: acc1 finished NV #15 early (now NV #16) while acc2 still killing Quỷ mập (NV #15.0)
        // -> acc1 STAYS on M38 K9 with hold_quest=true soaking TNSM until acc2 finishes!
        let a1_done15 = mk_rt(16, 0, 2, 10_000, 1_000, 300);
        assert_eq!(decide_tab1_member_sync(&prof, &a1_done15, &[&a1_done15, &a2_ok], 37, 13, &coop, false, false, 14), (38, 9, true));
        assert_eq!(decide_tab1_member_sync(&prof, &a2_ok, &[&a1_done15, &a2_ok], 37, 13, &coop, false, false, 14), (38, 9, false));

        // Phase 4: acc2 ALSO finished NV #15 -> hold_quest releases for both to run NV #16!
        let a2_done15 = mk_rt(16, 0, 2, 10_000, 1_000, 300);
        assert_eq!(decide_tab1_member_sync(&prof, &a1_done15, &[&a1_done15, &a2_done15], 37, 13, &coop, false, false, 14), (37, 13, false));
    }
}
