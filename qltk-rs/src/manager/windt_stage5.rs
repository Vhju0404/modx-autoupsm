//! Dedicated Stage 5 ("5 · Up Tự Do") Core State, Clan Squad Grouper & Zero-Collision Zone Allocator.
//! Zero interference with Stations 1–4 (NV / ĐHVT / Doanh Trại):
//! - Mode `"clan"` ("🏰 Up Theo Bang"): per-clan Map + Zone cards (`-1` = auto-converge into 1 clean shared zone).
//! - Mode `"solo_split"` ("👤 Tách Lẻ 1 Acc / 1 Khu"): deterministic sticky 1-account-per-zone allocator across
//!   `[stage5_solo_min_zone..=stage5_solo_max_zone]`.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

use serde::Deserialize;

use crate::model::{
    now_unix_ms, Account, AccountRow, AccountRuntime, WinDtConfig, WinDtStage5Squad, WinDtSummary,
};

use super::group_farm::resolve_clan_farm_spot;
use super::windt_stage4::{clan_color_index, resolve_account_clan, windt_station_of, CLAN_COLOR_COUNT};
use super::Manager;

#[derive(Default)]
pub struct Stage5LiveState {
    pub solo_zones: HashMap<String, (String, i32, i32)>,
    pub clan_auto_zones: HashMap<String, i32>,
    pub boss_zones: HashMap<(String, i32, i32), i64>,
    pub scan_only: HashMap<String, i64>,
    pub scan_queue: VecDeque<String>,
    pub borrowed_active: HashSet<String>,
    pub borrowed_return: HashSet<String>,
    pub borrowed_visible: HashMap<String, bool>,
}

impl Stage5LiveState {
    pub fn clear_account(&mut self, id: &str) {
        self.solo_zones.remove(id);
        self.scan_only.remove(id);
        self.scan_queue.retain(|x| x != id);
        self.borrowed_active.remove(id);
        self.borrowed_return.remove(id);
        self.borrowed_visible.remove(id);
    }

    pub fn clear_all(&mut self) {
        self.solo_zones.clear();
        self.clan_auto_zones.clear();
        self.scan_only.clear();
        self.scan_queue.clear();
        self.borrowed_active.clear();
        self.borrowed_return.clear();
        self.borrowed_visible.clear();
    }
}

#[derive(Deserialize, Default)]
pub struct Stage5QuickConfigReq {
    #[serde(default)]
    pub stage5_mode: Option<String>,
    #[serde(default)]
    pub stage5_map_id: Option<i32>,
    #[serde(default)]
    pub stage5_zone_id: Option<i32>,
    #[serde(default)]
    pub stage5_solo_min_zone: Option<i32>,
    #[serde(default)]
    pub stage5_solo_max_zone: Option<i32>,
    #[serde(default)]
    pub stage5_target_power: Option<i64>,
    #[serde(default)]
    pub stage5_auto_accept_from_s4: Option<bool>,
    #[serde(default)]
    pub stage5_auto_start_fed: Option<bool>,
    #[serde(default)]
    pub stage5_stop_on_zero_stamina: Option<bool>,
    #[serde(default)]
    pub stage5_borrow_all_idle: Option<bool>,
}

/// SSOT station summary tally helper shared by `get_windt_snapshot`.
pub fn tally_windt_station_summary(
    sum: &mut WinDtSummary,
    cfg: &WinDtConfig,
    a: &Account,
    rt: &AccountRuntime,
) {
    let native = windt_station_of(cfg, a, Some(rt));
    let borrowed = native != 5 && rt.s5_borrow.s5_borrowed;
    match native {
        2 => {
            sum.station2_count += 1;
            if rt.running && !borrowed { sum.station2_running += 1; }
        }
        3 => {
            sum.station3_count += 1;
            if rt.running && !borrowed { sum.station3_running += 1; }
        }
        5 => {
            sum.station5_count += 1;
            if rt.running { sum.station5_running += 1; }
        }
        _ => {
            sum.station4_count += 1;
            if rt.running && !borrowed { sum.station4_running += 1; }
            let eff_tid = rt.task_id.max(a.reached_task);
            let eff_tidx = if rt.task_id > 0 { rt.task_index } else { a.reached_task_index };
            if crate::model::is_stage4_trung_uy_done(eff_tid, eff_tidx) {
                sum.station4_done_count += 1;
            }
        }
    }
    if borrowed && rt.running {
        sum.station5_running += 1;
        sum.station5_borrowed_running += 1;
    }
    if cfg.drop_extra.stage5_borrow_all_idle && native != 5 {
        sum.station5_borrowed_count += 1;
        if rt.running && !borrowed {
            sum.station5_yielded_count += 1;
        }
    }
}

/// Pure Stage 5 Clan Squad builder grouping Station 5 accounts (plus borrowed Stations 2–4 when
/// `stage5_borrow_all_idle` is enabled) by `(server_id, clan)`.
pub fn build_stage5_squads(cfg: &WinDtConfig, rows: &[AccountRow]) -> Vec<WinDtStage5Squad> {
    let mut map: BTreeMap<String, WinDtStage5Squad> = BTreeMap::new();
    for r in rows {
        let a = &r.account;
        let rt = &r.runtime;
        let native = windt_station_of(cfg, a, Some(rt));
        if native != 5 && !cfg.drop_extra.stage5_borrow_all_idle && !rt.s5_borrow.s5_borrowed {
            continue;
        }
        let (cid, cname) = resolve_account_clan(a, rt);
        let unknown = cid <= 0 && cname.is_empty();
        let squad_key = if unknown {
            format!("{}|__unknown__", a.server_id)
        } else if cid > 0 {
            format!("{}|c{}", a.server_id, cid)
        } else {
            format!("{}|n:{}", a.server_id, cname.to_ascii_lowercase())
        };
        let entry = map.entry(squad_key.clone()).or_insert_with(|| {
            let spot = if unknown {
                None
            } else {
                resolve_clan_farm_spot(&cfg.stage5_clan_spots, &cname, 0)
            };
            let assigned_map_id = spot
                .map(|s| s.map_id)
                .filter(|&m| m >= 0)
                .unwrap_or(cfg.stage5_map_id);
            let assigned_zone_id = spot.map(|s| s.zone_id).unwrap_or(cfg.stage5_zone_id);
            WinDtStage5Squad {
                squad_key,
                server_id: a.server_id.clone(),
                server_name: r.server_name.clone(),
                clan_id: cid,
                clan_name: if unknown {
                    "Chưa đồng bộ / Không có Bang".to_string()
                } else {
                    cname.clone()
                },
                unknown_clan: unknown,
                color_idx: if unknown {
                    255
                } else {
                    clan_color_index(&a.server_id, cid, &cname)
                },
                assigned_map_id,
                assigned_zone_id,
                has_custom_spot: spot.is_some(),
                ..Default::default()
            }
        });
        entry.total += 1;
        entry.account_ids.push(a.id.clone());
        let is_s5_run = rt.running && (native == 5 || rt.s5_borrow.s5_borrowed);
        if is_s5_run { entry.running_count += 1; }
        if native == 5 {
            if a.done { entry.done_count += 1; }
        } else {
            entry.borrowed_count += 1;
            if rt.running && !rt.s5_borrow.s5_borrowed {
                entry.yielded_count += 1;
            }
        }
    }

    let mut squads: Vec<WinDtStage5Squad> = map.into_values().collect();
    squads.sort_by(|a, b| {
        a.unknown_clan
            .cmp(&b.unknown_clan)
            .then_with(|| b.running_count.cmp(&a.running_count))
            .then_with(|| b.total.cmp(&a.total))
            .then_with(|| a.clan_name.cmp(&b.clan_name))
    });
    let mut used = [false; CLAN_COLOR_COUNT as usize];
    for sq in squads.iter_mut() {
        if sq.unknown_clan { continue; }
        let mut idx = (sq.color_idx % CLAN_COLOR_COUNT) as usize;
        if used[idx] {
            if let Some(free) = used.iter().position(|&u| !u) { idx = free; }
        }
        used[idx] = true;
        sq.color_idx = idx as u8;
    }
    squads
}

/// Pure deterministic zero-collision zone allocator for Stage 5 `"solo_split"` mode.
pub fn allocate_stage5_solo_zones_pure(
    members: &[(String, Option<i32>, Option<i32>)],
    existing: &HashMap<String, i32>,
    banned_zones: &HashSet<i32>,
    min_zone: i32,
    max_zone: i32,
) -> HashMap<String, i32> {
    let lo = min_zone.clamp(0, 99);
    let hi = max_zone.clamp(lo, 99);
    let mut assigned: HashMap<String, i32> = HashMap::with_capacity(members.len());
    let mut claimed: HashSet<i32> = HashSet::new();

    for (id, pinned, _) in members {
        if let Some(z) = *pinned {
            if z >= 0 {
                assigned.insert(id.clone(), z);
                claimed.insert(z);
            }
        }
    }
    for (id, pinned, _) in members {
        if pinned.is_some() { continue; }
        if let Some(&prev) = existing.get(id) {
            if (lo..=hi).contains(&prev) && !banned_zones.contains(&prev) && !claimed.contains(&prev) {
                assigned.insert(id.clone(), prev);
                claimed.insert(prev);
            }
        }
    }
    for (id, pinned, live_z) in members {
        if pinned.is_some() || assigned.contains_key(id) { continue; }
        if let Some(z) = *live_z {
            if (lo..=hi).contains(&z) && !banned_zones.contains(&z) && !claimed.contains(&z) {
                assigned.insert(id.clone(), z);
                claimed.insert(z);
            }
        }
    }
    let mut overflow_idx = 0usize;
    let pool: Vec<i32> = (lo..=hi).filter(|z| !banned_zones.contains(z)).collect();
    for (id, _, _) in members {
        if assigned.contains_key(id) { continue; }
        if let Some(&free_z) = pool.iter().find(|z| !claimed.contains(z)) {
            assigned.insert(id.clone(), free_z);
            claimed.insert(free_z);
        } else if !pool.is_empty() {
            assigned.insert(id.clone(), pool[overflow_idx % pool.len()]);
            overflow_idx += 1;
        } else {
            let span = (hi - lo + 1).max(1);
            assigned.insert(id.clone(), lo + ((overflow_idx as i32) % span));
            overflow_idx += 1;
        }
    }
    assigned
}

impl Manager {
    /// Dedicated Stage 5 coordinator (handles native Station 5 AND actively borrowed Stations 2–4).
    /// Zero clan zone overlap: pre-seeds all established clan auto-zones and emits `avoid_zones` so
    /// colliding/boss-evacuated clans scout real open zones via TeaMobi `open_ui_zone()` (works up to K120+!).
    pub fn tick_windt_stage5_farm(&self) {
        let wcfg = self.store.get_windt_config();
        let accs = self.store.get_windt_accounts();
        let now_ms = now_unix_ms();
        let (runtimes, borrowed_set) = {
            let live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            (live.runtimes.clone(), live.s5.borrowed_active.clone())
        };

        let mut active_s5: Vec<(&Account, &AccountRuntime)> = Vec::new();
        for a in &accs {
            let is_native_s5 = !a.done && wcfg.effective_stage_for_account(Some(a)) == "free_farm";
            let is_borrowed_s5 = borrowed_set.contains(&a.id);
            if !is_native_s5 && !is_borrowed_s5 { continue; }
            let Some(rt) = runtimes.get(&a.id) else { continue };
            if rt.running && rt.connected { active_s5.push((a, rt)); }
        }
        if active_s5.is_empty() { return; }

        let mut to_send: Vec<(String, serde_json::Value)> = Vec::new();
        {
            let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            live.s5.boss_zones.retain(|_, &mut until| until > now_ms);
            let active_ids: HashSet<&str> = active_s5.iter().map(|(a, _)| a.id.as_str()).collect();
            live.s5.solo_zones.retain(|id, _| active_ids.contains(id.as_str()));

            if wcfg.stage5_mode == "solo_split" {
                let mut by_sv_map: BTreeMap<(String, i32), Vec<(&Account, &AccountRuntime)>> = BTreeMap::new();
                for (a, rt) in &active_s5 {
                    if live.s5.scan_only.contains_key(&a.id) { continue; }
                    let eff_map = if a.map_id > 0 { a.map_id } else { wcfg.stage5_map_id };
                    by_sv_map.entry((a.server_id.clone(), eff_map)).or_default().push((a, rt));
                }
                for ((sv_id, eff_map), mut group) in by_sv_map {
                    group.sort_by(|(a1, _), (a2, _)| a1.id.cmp(&a2.id));
                    let mut existing: HashMap<String, i32> = HashMap::new();
                    for (a, _) in &group {
                        if let Some((esv, emap, ez)) = live.s5.solo_zones.get(&a.id) {
                            if esv == &sv_id && *emap == eff_map { existing.insert(a.id.clone(), *ez); }
                        }
                    }
                    let banned: HashSet<i32> = live.s5.boss_zones.iter()
                        .filter(|((bsv, bm, _), &until)| bsv == &sv_id && *bm == eff_map && until > now_ms)
                        .map(|((_, _, bz), _)| *bz)
                        .collect();
                    let members: Vec<(String, Option<i32>, Option<i32>)> = group.iter().map(|(a, rt)| {
                        let pinned = (a.zone_mode == "fixed" && a.zone_id >= 0).then_some(a.zone_id);
                        let live_z = (rt.map_id == eff_map && rt.zone_id >= 0).then_some(rt.zone_id);
                        (a.id.clone(), pinned, live_z)
                    }).collect();
                    let alloc = allocate_stage5_solo_zones_pure(
                        &members, &existing, &banned, wcfg.stage5_solo_min_zone, wcfg.stage5_solo_max_zone,
                    );
                    for (a, _) in &group {
                        let z = alloc.get(&a.id).copied().unwrap_or(wcfg.stage5_solo_min_zone);
                        live.s5.solo_zones.insert(a.id.clone(), (sv_id.clone(), eff_map, z));
                        let sat_turn = wcfg.auto_satellite;
                        let sig = format!("s5_solo:{}:{}:{}", eff_map, z, sat_turn);
                        if live.last_group_sig.get(&a.id).map(|s| s != &sig).unwrap_or(true) {
                            live.last_group_sig.insert(a.id.clone(), sig);
                            to_send.push((a.id.clone(), serde_json::json!({
                                "enabled": true, "map_id": eff_map, "zone_id": z, "zone_pinned": false,
                                "sat_turn": sat_turn, "sat_item_id": wcfg.satellite_item_id,
                                "sat_target": wcfg.satellite_target_count, "hold_quest": false,
                            })));
                        }
                    }
                }
            } else {
                let mut buckets: BTreeMap<String, (String, String, Vec<(&Account, &AccountRuntime)>)> = BTreeMap::new();
                for (a, rt) in &active_s5 {
                    if live.s5.scan_only.contains_key(&a.id) { continue; }
                    let (cid, cname) = resolve_account_clan(a, rt);
                    let bkey = if cid > 0 { format!("{}|c{}", a.server_id, cid) }
                        else if !cname.is_empty() { format!("{}|n:{}", a.server_id, cname.to_ascii_lowercase()) }
                        else { format!("{}|__noclan__", a.server_id) };
                    let entry = buckets.entry(bkey).or_insert_with(|| (a.server_id.clone(), cname.clone(), Vec::new()));
                    if entry.1.is_empty() && !cname.is_empty() { entry.1 = cname; }
                    entry.2.push((a, rt));
                }
                let mut claimed_by_sv_map: HashMap<(String, i32), HashSet<i32>> = HashMap::new();
                // Pass 1: reserve all explicit custom clan spots AND existing valid cached auto-zones (1st clan keeps, dup evicted!)
                for (bkey, (sv_id, cname, _)) in &buckets {
                    let spot = resolve_clan_farm_spot(&wcfg.stage5_clan_spots, cname, 0);
                    let em = spot.map(|s| s.map_id).filter(|&m| m >= 0).unwrap_or(wcfg.stage5_map_id);
                    let ez = spot.map(|s| s.zone_id).unwrap_or(wcfg.stage5_zone_id);
                    if ez >= 0 {
                        claimed_by_sv_map.entry((sv_id.clone(), em)).or_default().insert(ez);
                    } else {
                        let auto_key = format!("{}|m{}", bkey, em);
                        if let Some(&cz) = live.s5.clan_auto_zones.get(&auto_key) {
                            let is_banned = live.s5.boss_zones.get(&(sv_id.clone(), em, cz)).map(|&u| u > now_ms).unwrap_or(false);
                            let entry = claimed_by_sv_map.entry((sv_id.clone(), em)).or_default();
                            if cz >= 0 && !is_banned && entry.insert(cz) {
                                // Valid unique auto-zone preserved
                            } else {
                                live.s5.clan_auto_zones.remove(&auto_key);
                            }
                        }
                    }
                }
                for (bkey, (sv_id, cname, members)) in buckets {
                    let spot = resolve_clan_farm_spot(&wcfg.stage5_clan_spots, &cname, 0);
                    let base_map = spot.map(|s| s.map_id).filter(|&m| m >= 0).unwrap_or(wcfg.stage5_map_id);
                    let cfg_zone = spot.map(|s| s.zone_id).unwrap_or(wcfg.stage5_zone_id);
                    let banned: HashSet<i32> = live.s5.boss_zones.iter()
                        .filter(|((bsv, bm, _), &until)| bsv == &sv_id && *bm == base_map && until > now_ms)
                        .map(|((_, _, bz), _)| *bz)
                        .collect();
                    let (shared_zone, zone_pinned, avoid_zones) = if cfg_zone >= 0 {
                        (cfg_zone, true, Vec::new())
                    } else {
                        let auto_key = format!("{}|m{}", bkey, base_map);
                        let own_cached = live.s5.clan_auto_zones.get(&auto_key).copied();
                        let mut claimed_others = claimed_by_sv_map.get(&(sv_id.clone(), base_map)).cloned().unwrap_or_default();
                        if let Some(oz) = own_cached {
                            claimed_others.remove(&oz);
                        }
                        let mut live_counts: HashMap<i32, usize> = HashMap::new();
                        for (_, rt) in &members {
                            if rt.map_id == base_map && rt.zone_id >= 0 && !banned.contains(&rt.zone_id) && !claimed_others.contains(&rt.zone_id) {
                                *live_counts.entry(rt.zone_id).or_insert(0) += 1;
                            }
                        }
                        let picked = live_counts.into_iter()
                            .max_by(|(z1, c1), (z2, c2)| c1.cmp(c2).then_with(|| z2.cmp(z1)))
                            .map(|(z, _)| z)
                            .or_else(|| own_cached.filter(|z| *z >= 0 && !banned.contains(z) && !claimed_others.contains(z)));
                        if let Some(z) = picked {
                            live.s5.clan_auto_zones.insert(auto_key, z);
                            claimed_by_sv_map.entry((sv_id.clone(), base_map)).or_default().insert(z);
                            (z, false, Vec::new())
                        } else {
                            // No member in a clean unclaimed zone -> scout a real empty zone via TeaMobi `open_ui_zone`
                            // while strictly avoiding every zone claimed by other clans or boss/death-banned!
                            live.s5.clan_auto_zones.remove(&auto_key);
                            let mut av: Vec<i32> = claimed_others.union(&banned).copied().filter(|&z| (0..=127).contains(&z)).collect();
                            av.sort_unstable();
                            av.dedup();
                            (-1, false, av)
                        }
                    };
                    let sat_holder_id = members.first().map(|(a, _)| a.id.as_str()).unwrap_or("");
                    for (a, _) in &members {
                        let eff_map = if a.map_id > 0 { a.map_id } else { base_map };
                        let (eff_zone, eff_pin, eff_avoid) = if a.zone_mode == "fixed" && a.zone_id >= 0 {
                            (a.zone_id, true, Vec::new())
                        } else if eff_map == base_map {
                            (shared_zone, zone_pinned, avoid_zones.clone())
                        } else {
                            (-1, false, Vec::new())
                        };
                        let sat_turn = wcfg.auto_satellite && a.id == sat_holder_id && eff_map == base_map;
                        let sig = format!("s5_clan:{}:{}:{}:{}:{:?}", eff_map, eff_zone, eff_pin, sat_turn, eff_avoid);
                        if live.last_group_sig.get(&a.id).map(|s| s != &sig).unwrap_or(true) {
                            live.last_group_sig.insert(a.id.clone(), sig);
                            to_send.push((a.id.clone(), serde_json::json!({
                                "enabled": true, "map_id": eff_map, "zone_id": eff_zone, "zone_pinned": eff_pin,
                                "sat_turn": sat_turn, "sat_item_id": wcfg.satellite_item_id,
                                "sat_target": wcfg.satellite_target_count, "hold_quest": false,
                                "avoid_zones": eff_avoid,
                            })));
                        }
                    }
                }
            }
        }
        for (aid, payload) in to_send {
            let _ = self.hub.send_to(&aid, "group_farm_sync", Some(payload));
        }
    }
}

#[cfg(test)]
mod stage5_manager_tests {
    use std::sync::Arc;
    use crate::manager::Manager;
    use crate::model::{Account, WinDtConfig};
    use crate::store::Store;

    fn make_test_mgr(tag: &str) -> (Arc<Manager>, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "upsm_s5_ut_{}_{}",
            tag,
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::create_dir_all(&dir);
        let store = Arc::new(Store::new(dir.clone()).expect("init test store"));
        let mgr = Manager::new(dir.clone(), store, Arc::new(|| {}));
        (mgr, dir)
    }

    #[test]
    fn stage5_bulk_add_moves_existing_station4_account_and_supports_space_lines() {
        let (mgr, dir) = make_test_mgr("bulk_move");
        let existing = Account {
            id: "wdt_existing_s4".into(),
            username: "0900000001".into(),
            password: "oldpw".into(),
            server_id: "super3".into(),
            profile_id: "windt_profile".into(),
            windt_stage_override: "nv21_trung_uy".into(),
            reached_task: 21,
            reached_task_index: 0,
            reached_power: 20_000_000,
            done: true,
            done_reason: "old".into(),
            ..Default::default()
        };
        mgr.store.save_windt_accounts(vec![existing]).unwrap();

        let raw = "0900000001|newpw|super3\n0900000999 pass123 Super 3\nUser999888777 super3\nbadline\n";
        let res = mgr
            .add_or_move_windt_accounts_bulk(raw, "Lo5", "super3", "auto", "", "free_farm")
            .unwrap();
        assert_eq!((res.added, res.moved, res.skipped, res.invalid), (2, 1, 1, 1));

        let accs = mgr.store.get_windt_accounts();
        assert_eq!(accs.len(), 3);
        let moved = accs.iter().find(|a| a.id == "wdt_existing_s4").unwrap();
        assert_eq!(moved.windt_stage_override, "free_farm");
        assert!(!moved.done);
        assert_eq!(moved.password, "newpw");
        assert_eq!(moved.tag, "Lo5");

        // Re-importing same account already in Stage 5 must skip (not duplicate or re-move)
        let res2 = mgr
            .add_or_move_windt_accounts_bulk("0900000001|newpw|super3", "", "super3", "auto", "", "free_farm")
            .unwrap();
        assert_eq!((res2.added, res2.moved, res2.skipped, res2.invalid), (0, 0, 1, 0));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn stop_windt_station5_clears_scan_queue_and_auto_running_and_start_reports_cap() {
        let (mgr, dir) = make_test_mgr("stop_and_cap");
        let mut wcfg = WinDtConfig::default();
        wcfg.max_tabs = 1;
        mgr.store.save_windt_config(wcfg).unwrap();
        mgr.store
            .save_windt_accounts(vec![
                Account {
                    id: "wdt_s5_a".into(),
                    username: "acc_s5_a".into(),
                    password: "pw".into(),
                    server_id: "super3".into(),
                    windt_stage_override: "free_farm".into(),
                    ..Default::default()
                },
                Account {
                    id: "wdt_s5_b".into(),
                    username: "acc_s5_b".into(),
                    password: "pw".into(),
                    server_id: "super3".into(),
                    windt_stage_override: "free_farm".into(),
                    ..Default::default()
                },
            ])
            .unwrap();

        // Simulate 1 running tab occupying max_tabs=1 + queued scan + auto_running on station 5
        {
            let mut live = mgr.windt_state.lock().unwrap();
            live.auto_running = true;
            live.auto_run_mode = "headless".into();
            live.auto_run_station = 5;
            live.s5.scan_only.insert("wdt_s5_a".into(), 0);
            live.s5.scan_queue.push_back("wdt_s5_b".into());
            let rt = live.runtimes.entry("wdt_s5_a".into()).or_default();
            rt.account_id = "wdt_s5_a".into();
            rt.running = true;
        }

        // Launching wdt_s5_b while max_tabs=1 is occupied MUST report capped_by_max_tabs=1 (not silently pretend success)
        let cap_rep = mgr
            .promote_and_start_windt_station_accounts(5, &["wdt_s5_b".into()], false)
            .await
            .unwrap();
        assert_eq!(cap_rep.launched, 0);
        assert_eq!(cap_rep.capped_by_max_tabs, 1);
        assert_eq!(cap_rep.max_tabs, 1);
        assert_eq!(cap_rep.total_running, 1);

        // Re-queue scan item and verify 1-click StopWinDtStation(5, []) clears EVERYTHING
        {
            let mut live = mgr.windt_state.lock().unwrap();
            live.s5.scan_queue.push_back("wdt_s5_b".into());
        }
        let stop_rep = mgr.stop_windt_station_accounts(5, &[]).await;
        assert!(stop_rep.stopped_auto);
        assert_eq!(stop_rep.cleared_scan_queue, 2);
        assert!(stop_rep.stopped >= 1);
        {
            let live = mgr.windt_state.lock().unwrap();
            assert!(!live.auto_running);
            assert_eq!(live.auto_run_station, 0);
            assert!(live.s5.scan_queue.is_empty());
            assert!(live.s5.scan_only.is_empty());
            assert!(!live.runtimes.get("wdt_s5_a").map(|r| r.running).unwrap_or(false));
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stage5_clan_zone_coordinator_separates_two_clans_colliding_in_k101_via_avoid_zones() {
        let (mgr, dir) = make_test_mgr("clan_overlap");
        let mut wcfg = WinDtConfig::default();
        wcfg.stage5_mode = "clan".into();
        wcfg.stage5_map_id = 19;
        wcfg.stage5_zone_id = -1;
        mgr.store.save_windt_config(wcfg).unwrap();
        mgr.store
            .save_windt_accounts(vec![
                Account {
                    id: "wdt_c1".into(),
                    username: "c1".into(),
                    server_id: "super3".into(),
                    windt_stage_override: "free_farm".into(),
                    last_clan_id: 100,
                    last_clan_name: "Alpha".into(),
                    ..Default::default()
                },
                Account {
                    id: "wdt_c2".into(),
                    username: "c2".into(),
                    server_id: "super3".into(),
                    windt_stage_override: "free_farm".into(),
                    last_clan_id: 200,
                    last_clan_name: "Beta".into(),
                    ..Default::default()
                },
            ])
            .unwrap();

        {
            let mut live = mgr.windt_state.lock().unwrap();
            for (id, cid, cn) in [("wdt_c1", 100, "Alpha"), ("wdt_c2", 200, "Beta")] {
                let rt = live.runtimes.entry(id.into()).or_default();
                rt.running = true;
                rt.connected = true;
                rt.map_id = 19;
                rt.zone_id = 101;
                rt.clan_id = cid;
                rt.clan_name = cn.into();
            }
        }
        mgr.tick_windt_stage5_farm();

        let live = mgr.windt_state.lock().unwrap();
        let sig1 = live.last_group_sig.get("wdt_c1").cloned().unwrap_or_default();
        let sig2 = live.last_group_sig.get("wdt_c2").cloned().unwrap_or_default();
        assert!(sig1.starts_with("s5_clan:19:101:"), "Clan 1 keeps K101, got {}", sig1);
        assert!(
            sig2.starts_with("s5_clan:19:-1:") && sig2.contains("[101]"),
            "Clan 2 MUST scout a new open zone avoiding [101], got {}",
            sig2
        );
        drop(live);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
