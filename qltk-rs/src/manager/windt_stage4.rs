//! Stage 4 Clan-Squad Grouper & Live Doanh Trại Coordinator for Zone 3 (`Setup Tới Win DT`).
//! - Groups all accounts that completed ĐHVT (`NV #20.2` report / `NV #21+` / Stage 4 override) by `(server_id, clan)`.
//! - Assigns each clan a distinct stable color index (`0..12`) for the Stage 4 Squad panel and main table.
//! - Coordinates live same-clan accounts at Map 27 Rừng Bamboo: shared zone, elected free opener (auto-failover on
//!   `s4_opener_skip`), instant `camp_open` broadcast so teammates click `"Tham gia"`, and `m59_boss_done` propagation.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use crate::model::{Account, AccountRow, AccountRuntime, WinDtConfig, WinDtStage4Squad};
use super::Manager;

pub const CLAN_COLOR_COUNT: u8 = 12;

/// Stable color bucket (`0..12`) for a clan key so every clan always renders with its own distinct hue.
pub fn clan_color_index(server_id: &str, clan_id: i32, clan_name: &str) -> u8 {
    let key = if clan_id > 0 {
        format!("{}#{}", server_id.trim().to_ascii_lowercase(), clan_id)
    } else {
        format!("{}@{}", server_id.trim().to_ascii_lowercase(), clan_name.trim().to_ascii_lowercase())
    };
    let mut h: u32 = 2166136261;
    for b in key.as_bytes() {
        h ^= *b as u32;
        h = h.wrapping_mul(16777619);
    }
    (h % CLAN_COLOR_COUNT as u32) as u8
}

pub fn is_camp_map(map_id: i32) -> bool {
    (53..=62).contains(&map_id)
}

/// SSOT 5-Station Conveyor classifier for Win DT accounts (`2 | 3 | 4 | 5`):
/// - Station `5` (Up Tự Do): explicitly assigned `free_farm` (always wins; zero NV/ĐHVT/DT hijack).
/// - Station `4` (Trung Úy · DT): passed ĐHVT round 2 (`NV #20.2` report / `NV #21+`) OR assigned `nv21_trung_uy`.
/// - Station `3` (Auto ĐHVT): at `NV #20.1` / `NV #20 >= 15M SM` OR assigned `nv20_dhvt` (and not yet in Station 4).
/// - Station `2` (Tiền ĐHVT · 15M): `NV #16..#19` or `NV #20.0 < 15M SM`.
pub fn windt_station_of(cfg: &WinDtConfig, acc: &Account, rt: Option<&AccountRuntime>) -> u8 {
    let eff = cfg.effective_stage_for_account(Some(acc));
    if eff == "free_farm" {
        return 5;
    }
    let tid = rt.map(|r| r.task_id).unwrap_or(0).max(acc.reached_task);
    let tidx = match rt {
        Some(r) if r.task_id > 0 => r.task_index,
        _ => acc.reached_task_index,
    };
    let pow = rt.map(|r| r.power).unwrap_or(0).max(acc.reached_power);
    if tid >= 21 || (tid == 20 && tidx >= 2) || eff == "nv21_trung_uy" {
        return 4;
    }
    if (tid == 20 && (tidx >= 1 || pow >= 15_000_000)) || eff == "nv20_dhvt" {
        return 3;
    }
    2
}

/// True when an account belongs in the Stage 4 Clan Squad panel (1-to-1 SSOT with Station 4).
pub fn is_stage4_panel_candidate(cfg: &WinDtConfig, acc: &Account, rt: &AccountRuntime) -> bool {
    windt_station_of(cfg, acc, Some(rt)) == 4
}

pub fn resolve_account_clan(acc: &Account, rt: &AccountRuntime) -> (i32, String) {
    if rt.clan_id > 0 && !rt.clan_name.trim().is_empty() {
        return (rt.clan_id, rt.clan_name.trim().to_string());
    }
    if acc.last_clan_id > 0 && !acc.last_clan_name.trim().is_empty() {
        return (acc.last_clan_id, acc.last_clan_name.trim().to_string());
    }
    if rt.clan_id > 0 {
        return (rt.clan_id, format!("Bang #{}", rt.clan_id));
    }
    if acc.last_clan_id > 0 {
        return (acc.last_clan_id, format!("Bang #{}", acc.last_clan_id));
    }
    if !rt.clan_name.trim().is_empty() {
        return (0, rt.clan_name.trim().to_string());
    }
    if !acc.last_clan_name.trim().is_empty() {
        return (0, acc.last_clan_name.trim().to_string());
    }
    if !acc.assigned_clan_name.trim().is_empty() {
        return (acc.assigned_clan_id, acc.assigned_clan_name.trim().to_string());
    }
    (0, String::new())
}

/// Pure builder grouping Stage 4 candidates by `(server_id, clan)` with per-clan color and live counters.
pub fn build_stage4_squads(cfg: &WinDtConfig, rows: &[AccountRow]) -> Vec<WinDtStage4Squad> {
    let mut map: BTreeMap<String, WinDtStage4Squad> = BTreeMap::new();
    for r in rows {
        let a = &r.account;
        let rt = &r.runtime;
        if !is_stage4_panel_candidate(cfg, a, rt) {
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
        let entry = map.entry(squad_key.clone()).or_insert_with(|| WinDtStage4Squad {
            squad_key,
            server_id: a.server_id.clone(),
            server_name: r.server_name.clone(),
            clan_id: cid,
            clan_name: if unknown {
                "Chưa đồng bộ tên Bang".to_string()
            } else {
                cname.clone()
            },
            unknown_clan: unknown,
            color_idx: if unknown {
                255
            } else {
                clan_color_index(&a.server_id, cid, &cname)
            },
            zone_27: -1,
            ..Default::default()
        });
        entry.total += 1;
        entry.account_ids.push(a.id.clone());

        let tid = rt.task_id.max(a.reached_task);
        let tidx = if rt.task_id > 0 { rt.task_index } else { a.reached_task_index };
        let pow = rt.power.max(a.reached_power);
        if crate::model::is_stage4_trung_uy_done(tid, tidx) {
            entry.done_count += 1;
        } else if tid == 20 && tidx >= 2 {
            entry.need_report_dhvt += 1;
        } else if tid == 21 && tidx == 0 && pow < 25_000_000 {
            entry.need_25m_count += 1;
        } else {
            entry.ready_count += 1;
        }
        if rt.running {
            entry.running_count += 1;
            if is_camp_map(rt.map_id) {
                entry.in_camp_count += 1;
                entry.camp_open = true;
            } else if rt.map_id == 27 && rt.zone_id >= 0 && entry.zone_27 < 0 {
                entry.zone_27 = rt.zone_id;
            }
        }
    }

    let mut squads: Vec<WinDtStage4Squad> = map.into_values().collect();
    // Sort known clans first (most active/ready first), unknown clan bucket always at bottom.
    squads.sort_by(|a, b| {
        a.unknown_clan
            .cmp(&b.unknown_clan)
            .then_with(|| b.in_camp_count.cmp(&a.in_camp_count))
            .then_with(|| (b.ready_count + b.need_report_dhvt).cmp(&(a.ready_count + a.need_report_dhvt)))
            .then_with(|| b.total.cmp(&a.total))
            .then_with(|| a.clan_name.cmp(&b.clan_name))
    });
    // Guarantee visually distinct adjacent colors across known squads if two hashes collide.
    let mut used = [false; CLAN_COLOR_COUNT as usize];
    for sq in squads.iter_mut() {
        if sq.unknown_clan {
            continue;
        }
        let mut idx = (sq.color_idx % CLAN_COLOR_COUNT) as usize;
        if used[idx] {
            if let Some(free) = used.iter().position(|&u| !u) {
                idx = free;
            }
        }
        used[idx] = true;
        sq.color_idx = idx as u8;
    }
    squads
}

/// Pure Stage 4 batch sorter: keeps same-clan Stage 4 accounts contiguous so auto-rotation launches
/// complete clan squads together instead of stranding 1 account per clan at Map 27!
pub fn sort_accounts_for_stage4_clans(cfg: &WinDtConfig, accs: &[Account]) -> Vec<Account> {
    let mut out: Vec<Account> = accs.to_vec();
    let any_s4 = out.iter().any(|a| !a.done && cfg.effective_stage_for_account(Some(a)) == "nv21_trung_uy");
    if !any_s4 {
        return out;
    }
    out.sort_by(|a, b| {
        let a_s4 = cfg.effective_stage_for_account(Some(a)) == "nv21_trung_uy";
        let b_s4 = cfg.effective_stage_for_account(Some(b)) == "nv21_trung_uy";
        match (a_s4, b_s4) {
            (true, true) => {
                let ka = (a.server_id.as_str(), a.last_clan_id <= 0, a.last_clan_id, a.last_clan_name.as_str());
                let kb = (b.server_id.as_str(), b.last_clan_id <= 0, b.last_clan_id, b.last_clan_name.as_str());
                ka.cmp(&kb)
            }
            _ => std::cmp::Ordering::Equal,
        }
    });
    out
}

impl Manager {
    /// Broadcast `dt_s4_sync` to all running Stage 4 accounts grouped by `(server_id, clan_id)`.
    pub fn tick_windt_stage4_clans(&self) {
        let wcfg = self.store.get_windt_config();
        let accs = self.store.get_windt_accounts();
        let (runtimes, skipped_openers, borrowed_set) = {
            let live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            (live.runtimes.clone(), live.s4_skipped_openers.clone(), live.s5.borrowed_active.clone())
        };

        let mut clans: HashMap<(String, i32), Vec<(&Account, &AccountRuntime)>> = HashMap::new();
        for a in &accs {
            if a.done || wcfg.effective_stage_for_account(Some(a)) != "nv21_trung_uy" || borrowed_set.contains(&a.id) {
                continue;
            }
            let Some(rt) = runtimes.get(&a.id) else { continue };
            if !rt.running || !rt.connected {
                continue;
            }
            let cid = if rt.clan_id > 0 { rt.clan_id } else { a.last_clan_id };
            if cid <= 0 {
                continue;
            }
            // Only coordinate accounts at NV #21.1 ("Diệt Trung Úy Trắng") or already inside Doanh Trại
            // (never hijack NV #20.2 ĐHVT report or NV #21.0 farming to 25M SM!)
            let in_s4_action = (rt.task_id == 21 && rt.task_index == 1) || is_camp_map(rt.map_id);
            if !in_s4_action {
                continue;
            }
            clans.entry((a.server_id.clone(), cid)).or_default().push((a, rt));
        }

        let mut to_send: Vec<(String, serde_json::Value)> = Vec::new();
        {
            let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            for members in clans.values() {
                let camp_open = members.iter().any(|(_, rt)| is_camp_map(rt.map_id));
                let m59_boss_done = members
                    .iter()
                    .any(|(_, rt)| rt.task_id > 21 || (rt.task_id == 21 && rt.task_index >= 2));
                let clan_online = members.len() as i32;

                // Pick shared Map 27 zone for this clan: explicit config > zone with most clanmates at M27 > -1
                let zone_27: i32 = if wcfg.stage4_zone27 >= 0 {
                    wcfg.stage4_zone27
                } else {
                    let mut z_counts: HashMap<i32, usize> = HashMap::new();
                    for (_, rt) in members {
                        if rt.map_id == 27 && rt.zone_id >= 0 {
                            *z_counts.entry(rt.zone_id).or_insert(0) += 1;
                        }
                    }
                    z_counts
                        .into_iter()
                        .max_by(|(z1, c1), (z2, c2)| c1.cmp(c2).then_with(|| z1.cmp(z2)))
                        .map(|(z, _)| z)
                        .unwrap_or(-1)
                };

                // Elect 1 opener per clan (prefer member already standing at M27 who hasn't been skipped)
                let opener_id = members
                    .iter()
                    .filter(|(a, _)| !skipped_openers.contains(&a.id))
                    .min_by_key(|(a, rt)| (if rt.map_id == 27 { 0 } else { 1 }, a.id.as_str()))
                    .map(|(a, _)| a.id.as_str())
                    .unwrap_or("");

                for (a, _) in members {
                    let is_opener = !opener_id.is_empty() && a.id == opener_id;
                    let sig = format!("{}:{}:{}:{}:{}", zone_27, is_opener, camp_open, m59_boss_done, clan_online);
                    if live.s4_last_sync_sig.get(&a.id).map(|s| s != &sig).unwrap_or(true) {
                        live.s4_last_sync_sig.insert(a.id.clone(), sig);
                        to_send.push((
                            a.id.clone(),
                            serde_json::json!({
                                "zone_27": zone_27,
                                "is_opener": is_opener,
                                "camp_open": camp_open,
                                "m59_boss_done": m59_boss_done,
                                "clan_online": clan_online,
                            }),
                        ));
                    }
                }
            }
        }
        for (aid, payload) in to_send {
            let _ = self.hub.send_to(&aid, "dt_s4_sync", Some(payload));
        }
    }

    pub fn handle_windt_s4_opener_skip(&self, account_id: &str, reason: &str) {
        let uname = self
            .store
            .get_windt_account_by_id(account_id)
            .map(|a| a.username)
            .unwrap_or_else(|| account_id.to_string());
        self.add_log(
            "INFO",
            &uname,
            &format!("[Win DT · Chặng 4] Chuyển quyền mở trại sang đồng đội cùng Bang ({})", reason),
        );
        {
            let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            live.s4_skipped_openers.insert(account_id.to_string());
            live.s4_last_sync_sig.clear();
        }
        self.tick_windt_stage4_clans();
    }

    /// 1-click Clan Squad launch for Stage 4:
    /// Promotes every non-NV#22 account in `ids` to `nv21_trung_uy` (`done = false`, clears stale overrides),
    /// clears skipped-opener cache for the squad, updates running profiles, and launches all eligible accounts!
    pub async fn promote_and_start_windt_stage4_accounts(
        self: &Arc<Self>,
        ids: &[String],
        visible: bool,
    ) -> Result<super::windt_stage5_ops::StartWinDtReport, String> {
        let mut rep = super::windt_stage5_ops::StartWinDtReport {
            max_tabs: self.store.get_windt_config().max_tabs.clamp(1, 500) as usize,
            ..Default::default()
        };
        if ids.is_empty() {
            return Ok(rep);
        }
        let hot_reclaimed = self.reclaim_ids_for_native_station(ids, 4);
        let id_set: std::collections::HashSet<&str> = ids.iter().map(|s| s.as_str()).collect();
        let mut launch_ids: Vec<String> = Vec::new();
        self.store.mutate_windt_accounts(|list| {
            let mut dirty = false;
            for a in list.iter_mut() {
                if !id_set.contains(a.id.as_str()) {
                    continue;
                }
                if crate::model::is_stage4_trung_uy_done(a.reached_task, a.reached_task_index) {
                    continue;
                }
                if a.windt_stage_override != "nv21_trung_uy" {
                    a.windt_stage_override = "nv21_trung_uy".into();
                    dirty = true;
                }
                if a.target_task_override != 0 || a.target_power_override != 0 {
                    a.target_task_override = 0;
                    a.target_power_override = 0;
                    dirty = true;
                }
                if a.done {
                    a.done = false;
                    a.done_reason.clear();
                    dirty = true;
                }
                launch_ids.push(a.id.clone());
            }
            dirty
        })?;
        {
            let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            let mut launch_clans: std::collections::HashSet<(String, i32)> = std::collections::HashSet::new();
            for a in self.store.get_windt_accounts() {
                if id_set.contains(a.id.as_str()) {
                    let cid = live
                        .runtimes
                        .get(&a.id)
                        .map(|r| r.clan_id)
                        .filter(|&c| c > 0)
                        .unwrap_or(a.last_clan_id);
                    if cid > 0 {
                        launch_clans.insert((a.server_id, cid));
                    }
                }
            }
            for ck in launch_clans {
                live.s4_clan_sleep.remove(&ck);
            }
            for id in &launch_ids {
                live.s4_skipped_openers.remove(id);
                live.s4_last_sync_sig.remove(id);
                live.s4_scheduled.remove(id);
                if let Some(rt) = live.runtimes.get_mut(id) {
                    if !rt.running && (rt.fsm_state == "DONE" || rt.fsm_state == "SLEEP") {
                        rt.sleeping = false;
                        rt.next_wake_at = 0;
                        rt.next_wake_slot.clear();
                        rt.fsm_state = "IDLE".into();
                        rt.status_text = "Sẵn sàng Chặng 4 (Trung Úy Trắng)".into();
                    }
                }
            }
        }
        for id in &launch_ids {
            self.push_windt_account_update(id);
        }
        let need_start: Vec<String> = launch_ids
            .iter()
            .filter(|id| !hot_reclaimed.contains(*id))
            .cloned()
            .collect();
        if !need_start.is_empty() {
            rep = self.start_windt_accounts(&need_start, visible).await;
        }
        rep.switched_mode += hot_reclaimed.len();
        self.tick_windt_stage4_clans();
        self.notify_ui();
        Ok(rep)
    }

    /// Ensure all unfinished accounts currently sitting in `station` (`2 | 3 | 4 | 5`) have their stage target
    /// aligned to that station (clearing stale `done = true` from a prior station before rotation starts).
    pub fn ensure_station_accounts_promoted(&self, station: u8) {
        if !matches!(station, 2 | 3 | 4 | 5) {
            return;
        }
        let wcfg = self.store.get_windt_config();
        let target_stage = match station {
            2 => "nv20_15m",
            3 => "nv20_dhvt",
            5 => "free_farm",
            _ => "nv21_trung_uy",
        };
        let runtimes = self.windt_state.lock().unwrap_or_else(|e| e.into_inner()).runtimes.clone();
        let _ = self.store.mutate_windt_accounts(|list| {
            let mut dirty = false;
            for a in list.iter_mut() {
                if windt_station_of(&wcfg, a, runtimes.get(&a.id)) != station {
                    continue;
                }
                if station == 4 && crate::model::is_stage4_trung_uy_done(a.reached_task, a.reached_task_index) {
                    continue;
                }
                if station == 5 && wcfg.is_account_goal_met(a) {
                    continue;
                }
                if a.windt_stage_override != target_stage {
                    a.windt_stage_override = target_stage.into();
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
        });
    }

    /// Unified 1-click Station launcher (`station` = `2 | 3 | 4 | 5`): promotes selected/station accounts
    /// to that station's target stage, clears stale done flags, pushes live updates, and launches.
    pub async fn promote_and_start_windt_station_accounts(
        self: &Arc<Self>,
        station: u8,
        ids: &[String],
        visible: bool,
    ) -> Result<super::windt_stage5_ops::StartWinDtReport, String> {
        if station == 4 {
            return self.promote_and_start_windt_stage4_accounts(ids, visible).await;
        }
        if station == 5 {
            return self.start_stage5_station_accounts(ids, visible).await;
        }
        let mut rep = super::windt_stage5_ops::StartWinDtReport {
            max_tabs: self.store.get_windt_config().max_tabs.clamp(1, 500) as usize,
            ..Default::default()
        };
        if ids.is_empty() {
            return Ok(rep);
        }
        let hot_reclaimed = self.reclaim_ids_for_native_station(ids, station);
        let target_stage = match station {
            3 => "nv20_dhvt",
            _ => "nv20_15m",
        };
        let id_set: std::collections::HashSet<&str> = ids.iter().map(|s| s.as_str()).collect();
        let mut launch_ids: Vec<String> = Vec::new();
        self.store.mutate_windt_accounts(|list| {
            let mut dirty = false;
            for a in list.iter_mut() {
                if !id_set.contains(a.id.as_str()) {
                    continue;
                }
                if a.windt_stage_override != target_stage {
                    a.windt_stage_override = target_stage.into();
                    a.target_task_override = 0;
                    a.target_power_override = 0;
                    dirty = true;
                }
                if a.done {
                    a.done = false;
                    a.done_reason.clear();
                    dirty = true;
                }
                launch_ids.push(a.id.clone());
            }
            dirty
        })?;
        {
            let wcfg = self.store.get_windt_config();
            let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            for id in &launch_ids {
                if station == 3 && wcfg.dhvt_wait_mode == "sleep" && hot_reclaimed.contains(id) {
                    live.dhvt_scheduled.insert(id.clone(), visible);
                    live.manual_override.remove(id);
                }
                if let Some(rt) = live.runtimes.get_mut(id) {
                    if !rt.running && matches!(rt.fsm_state.as_str(), "DONE" | "ERROR") {
                        rt.fsm_state = "IDLE".into();
                        rt.last_error.clear();
                    }
                }
            }
        }
        for id in &launch_ids {
            self.push_windt_account_update(id);
        }
        let need_start: Vec<String> = launch_ids
            .iter()
            .filter(|id| !hot_reclaimed.contains(*id))
            .cloned()
            .collect();
        if !need_start.is_empty() {
            rep = self.start_windt_accounts(&need_start, visible).await;
        }
        rep.switched_mode += hot_reclaimed.len();
        self.notify_ui();
        Ok(rep)
    }
}
