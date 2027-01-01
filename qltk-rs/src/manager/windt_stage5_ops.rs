//! Stage 5 ("5 · Up Tự Do") Actions, Clan Scanner, Wild-Boss Handler & Unit Tests.
//! Split from `windt_stage5.rs` so every module stays clean and well below 500 lines.

use std::collections::HashSet;
use std::sync::Arc;

use serde::Serialize;

use crate::model::{now_unix_ms, ClanFarmSpot, WinDtConfig};

use super::windt_stage4::windt_station_of;
use super::windt_stage5::Stage5QuickConfigReq;
use super::Manager;

const S5_BOSS_BAN_MS: i64 = 600_000;
const S5_SCAN_NO_CLAN_GRACE_MS: i64 = 4_000;

#[derive(Debug, Clone, Default, Serialize)]
pub struct StartWinDtReport {
    pub requested: usize,
    pub launched: usize,
    pub switched_mode: usize,
    pub slept: usize,
    pub maint_queued: usize,
    pub already_running: usize,
    pub skipped_done: usize,
    #[serde(default)]
    pub skipped_native_busy: usize,
    pub capped_by_max_tabs: usize,
    pub missing_server: usize,
    pub failed: usize,
    pub max_tabs: usize,
    pub total_running: usize,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct StopWinDtStationReport {
    pub stopped: usize,
    pub cleared_scan_queue: usize,
    pub stopped_auto: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct SetWinDtAutoResult {
    pub ok: bool,
    pub eligible: usize,
    pub total_running: usize,
    pub max_tabs: usize,
    pub capped: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct BulkWinDtAddResult {
    pub added: usize,
    pub moved: usize,
    pub skipped: usize,
    pub invalid: usize,
}

impl Manager {
    pub fn log_start_windt_report(&self, rep: &StartWinDtReport, visible: bool, first_user: &str) {
        let mode_lbl = if visible { "Hiện" } else { "Ẩn" };
        if rep.launched > 0 {
            let who = if rep.launched == 1 && !first_user.is_empty() {
                first_user.to_string()
            } else {
                "WinDT".to_string()
            };
            self.add_log("INFO", &who, &format!("▶ Đang mở {} acc ({})", rep.launched, mode_lbl));
        }
        if rep.capped_by_max_tabs > 0 {
            self.add_log(
                "WARN",
                "WinDT",
                &format!(
                    "⚠ Đầy trần Luồng ({}/{}) — chưa thể mở thêm {} acc. Tăng ô Luồng hoặc dừng bớt tab đang chạy!",
                    rep.total_running, rep.max_tabs, rep.capped_by_max_tabs
                ),
            );
        }
    }

    /// SSOT bulk importer for Win DT / Stage 5:
    /// - Parses all formats (`|`, `\t`, `:`, `,`, and space-separated `tk mk [sv]`).
    /// - When targeting an explicit station (`stage_override`, e.g. `"free_farm"` for Trạm 5) and
    ///   `(username, server_id)` already exists on another station, MOVES it into the target station
    ///   instead of silently dropping it as duplicate!
    pub fn add_or_move_windt_accounts_bulk(
        &self,
        raw_text: &str,
        tag: &str,
        server_id: &str,
        def_pid: &str,
        def_cprx: &str,
        stage_override: &str,
    ) -> Result<BulkWinDtAddResult, String> {
        use std::collections::HashMap;
        use crate::account_parser::parse_account_line;
        use crate::model::{normalize_windt_stage_override, Account};

        let servers = self.store.get_servers();
        let def_sv = self
            .store
            .get_server_by_id(server_id)
            .map(|s| s.id)
            .unwrap_or_else(|| "sv1".into());
        let norm_stage_ov = normalize_windt_stage_override(stage_override);
        let target_station = match norm_stage_ov.as_str() {
            "nv20_15m" => Some(2u8),
            "nv20_dhvt" => Some(3u8),
            "nv21_trung_uy" => Some(4u8),
            "free_farm" => Some(5u8),
            _ => None,
        };
        let wcfg = self.store.get_windt_config();
        let mut list = self.store.get_windt_accounts();
        let mut idx_by_key: HashMap<String, usize> = list
            .iter()
            .enumerate()
            .map(|(i, a)| (format!("{}@{}", a.username.to_lowercase(), a.server_id), i))
            .collect();

        let mut res = BulkWinDtAddResult::default();
        let mut moved_ids: Vec<String> = Vec::new();
        for line in raw_text.replace("\r\n", "\n").lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let Some(p) = parse_account_line(trimmed, &def_sv, &servers) else {
                res.invalid += 1;
                res.skipped += 1;
                continue;
            };
            let key = format!("{}@{}", p.username.to_lowercase(), p.server_id);
            if let Some(&existing_idx) = idx_by_key.get(&key) {
                let existing = &mut list[existing_idx];
                let cur_station = windt_station_of(&wcfg, existing, None);
                let should_move = !norm_stage_ov.is_empty()
                    && (existing.windt_stage_override != norm_stage_ov
                        || target_station.map(|ts| cur_station != ts).unwrap_or(false));
                if should_move {
                    existing.windt_stage_override = norm_stage_ov.clone();
                    existing.done = false;
                    existing.done_reason.clear();
                    existing.target_task_override = 0;
                    existing.target_power_override = 0;
                    if !p.password.is_empty() {
                        existing.password = p.password;
                        existing.is_guest_user = p.is_guest_user;
                    } else if p.is_guest_user {
                        existing.is_guest_user = true;
                        existing.password.clear();
                    }
                    if let Some(t) = p.tag {
                        existing.tag = t;
                    } else if !tag.trim().is_empty() {
                        existing.tag = tag.trim().to_string();
                    }
                    if let Some(m) = p.map_id {
                        existing.map_id = m;
                    }
                    if let Some(z) = p.zone_id {
                        existing.zone_mode = if z >= 0 { "fixed".into() } else { "profile".into() };
                        existing.zone_id = z;
                    }
                    if let Some(cp) = p.custom_proxy {
                        existing.proxy_id = "custom".into();
                        existing.custom_proxy = cp;
                    } else if !def_cprx.is_empty() {
                        existing.proxy_id = "custom".into();
                        existing.custom_proxy = def_cprx.to_string();
                    } else if !def_pid.is_empty() && def_pid != "auto" {
                        existing.proxy_id = def_pid.to_string();
                        existing.custom_proxy.clear();
                    }
                    moved_ids.push(existing.id.clone());
                    res.moved += 1;
                } else {
                    res.skipped += 1;
                }
                continue;
            }
            let (pid, cprx) = if let Some(cp) = p.custom_proxy {
                ("custom".into(), cp)
            } else {
                (def_pid.to_string(), def_cprx.to_string())
            };
            let new_idx = list.len();
            list.push(Account {
                id: crate::app::new_id("wdt"),
                tag: p.tag.unwrap_or_else(|| tag.trim().to_string()),
                username: p.username,
                password: p.password,
                server_id: p.server_id,
                profile_id: "windt_profile".into(),
                windt_stage_override: norm_stage_ov.clone(),
                map_id: p.map_id.unwrap_or(-1),
                zone_mode: if p.zone_id.map(|z| z >= 0).unwrap_or(false) { "fixed".into() } else { "profile".into() },
                zone_id: p.zone_id.unwrap_or(-1),
                preferred_gender: -1,
                proxy_id: pid,
                custom_proxy: cprx,
                is_guest_user: p.is_guest_user,
                created_at: now_unix_ms() + (res.added as i64),
                ..Default::default()
            });
            idx_by_key.insert(key, new_idx);
            res.added += 1;
        }
        if res.added > 0 || res.moved > 0 {
            self.store.save_windt_accounts(list)?;
            if !moved_ids.is_empty() {
                self.clear_stale_done_runtimes();
                for id in &moved_ids {
                    self.push_windt_account_update(id);
                }
            }
            let who = if norm_stage_ov == "free_farm" { "Trạm 5" } else { "WinDT" };
            self.add_log(
                "INFO",
                who,
                &format!(
                    "＋ Nhập acc: thêm mới {}, chuyển từ trạm khác {}, bỏ qua {} (sai định dạng {})",
                    res.added, res.moved, res.skipped, res.invalid
                ),
            );
            self.notify_ui();
        }
        Ok(res)
    }
}

impl Manager {
    /// Wild boss / death-streak / full-zone evacuation handler for Stage 5 accounts (native + borrowed).
    pub fn handle_windt_stage5_boss_zone(&self, account_id: &str, msg: &str) {
        let Some(acc) = self.store.get_windt_account_by_id(account_id) else { return };
        let wcfg = self.store.get_windt_config();
        if wcfg.effective_stage_for_account(Some(&acc)) != "free_farm" && !self.is_windt_s5_borrowed(account_id) {
            return;
        }
        let parts: Vec<&str> = msg.split(':').collect();
        if parts.len() < 2 { return; }
        let Ok(map_id) = parts[0].trim().parse::<i32>() else { return };
        let Ok(zone_id) = parts[1].trim().parse::<i32>() else { return };
        let now_ms = now_unix_ms();
        {
            let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            live.s5.boss_zones.insert((acc.server_id.clone(), map_id, zone_id), now_ms + S5_BOSS_BAN_MS);
            live.s5.solo_zones.remove(account_id);
            live.s5.clan_auto_zones.retain(|_, &mut z| z != zone_id);
            live.last_group_sig.remove(account_id);
        }
        self.add_log(
            "WARN",
            &acc.username,
            &format!("[Trạm 5] Né Boss M{} K{} -> tự đổi sang khu khác (khóa 10p)", map_id, zone_id),
        );
        self.tick_windt_stage5_farm();
    }

    /// Finishes 1-click clan scan cleanly once character enters world and clan info arrives (or after 4s grace).
    pub fn on_windt_stage5_telemetry(
        self: &Arc<Self>,
        account_id: &str,
        map_id: i32,
        char_name: &str,
        has_clan: bool,
        clan_id: i32,
        clan_name: &str,
    ) {
        if map_id < 0 || char_name.trim().is_empty() { return; }
        let now_ms = now_unix_ms();
        let finish_scan = {
            let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(first_seen) = live.s5.scan_only.get_mut(account_id) {
                if *first_seen == 0 { *first_seen = now_ms; }
                let ready = (has_clan && (clan_id > 0 || !clan_name.trim().is_empty()))
                    || (now_ms - *first_seen >= S5_SCAN_NO_CLAN_GRACE_MS);
                if ready { live.s5.scan_only.remove(account_id); true } else { false }
            } else {
                false
            }
        };
        if finish_scan {
            let uname = self
                .store
                .get_windt_account_by_id(account_id)
                .map(|a| a.username)
                .unwrap_or_else(|| account_id.to_string());
            let clan_lbl = if has_clan && !clan_name.trim().is_empty() {
                format!("Bang [{}]", clan_name.trim())
            } else {
                "Không có Bang".to_string()
            };
            self.add_log(
                "INFO",
                &uname,
                &format!("[Trạm 5 · Quét Bang] {} · {} -> xong, tự đóng tab", char_name, clan_lbl),
            );
            let mgr = self.clone();
            let aid = account_id.to_string();
            tokio::spawn(async move { mgr.stop_windt_accounts(&[aid]).await; });
        }
    }

    /// Supervisor hook: feeds remaining `s5.scan_queue` accounts whenever a tab slot frees up.
    pub async fn tick_windt_stage5_scan_queue(self: &Arc<Self>) {
        let wcfg = self.store.get_windt_config();
        let max_tabs = wcfg.max_tabs.clamp(1, 500) as usize;
        let to_launch: Vec<String> = {
            let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            if live.s5.scan_queue.is_empty() { return; }
            let running = live.runtimes.values().filter(|r| r.running).count();
            let avail = max_tabs.saturating_sub(running + live.launching.len()).min(4);
            let mut batch = Vec::with_capacity(avail);
            while batch.len() < avail {
                let Some(id) = live.s5.scan_queue.pop_front() else { break };
                let busy = live.runtimes.get(&id).map(|r| r.running).unwrap_or(false)
                    || live.launching.contains(&id);
                if !busy {
                    live.s5.scan_only.insert(id.clone(), 0);
                    batch.push(id);
                }
            }
            batch
        };
        if !to_launch.is_empty() {
            self.start_windt_accounts_ex(&to_launch, false, false).await;
        }
    }

    /// 1-click "🔍 Quét Bang" on Station 5: scans provided IDs (or all unknown-clan Station 5 accounts) headless.
    pub async fn scan_windt_stage5_clans(self: &Arc<Self>, ids: &[String]) -> Result<usize, String> {
        let wcfg = self.store.get_windt_config();
        let accs = self.store.get_windt_accounts();
        let id_set: HashSet<&str> = ids.iter().map(|s| s.as_str()).collect();
        let targets: Vec<String> = {
            let live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            accs.iter()
                .filter(|a| {
                    if !id_set.is_empty() {
                        id_set.contains(a.id.as_str())
                    } else {
                        windt_station_of(&wcfg, a, live.runtimes.get(&a.id)) == 5
                            && a.last_clan_id <= 0
                            && a.last_clan_name.trim().is_empty()
                    }
                })
                .filter(|a| !live.runtimes.get(&a.id).map(|r| r.running).unwrap_or(false))
                .map(|a| a.id.clone())
                .collect()
        };
        if targets.is_empty() { return Ok(0); }
        let max_tabs = wcfg.max_tabs.clamp(1, 500) as usize;
        let first_batch: Vec<String> = {
            let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            let running = live.runtimes.values().filter(|r| r.running).count();
            let avail = max_tabs.saturating_sub(running).min(targets.len());
            let mut now_ids = Vec::with_capacity(avail);
            for (idx, id) in targets.iter().enumerate() {
                if idx < avail {
                    live.s5.scan_only.insert(id.clone(), 0);
                    now_ids.push(id.clone());
                } else if !live.s5.scan_queue.contains(id) {
                    live.s5.scan_queue.push_back(id.clone());
                }
            }
            now_ids
        };
        self.add_log(
            "INFO",
            "Trạm 5",
            &if first_batch.is_empty() {
                format!(
                    "🔍 Đã xếp hàng quét Bang cho {} acc (đang đầy trần Luồng {}/{} — sẽ tự chạy khi có slot trống)",
                    targets.len(),
                    self.windt_state.lock().unwrap_or_else(|e| e.into_inner()).runtimes.values().filter(|r| r.running).count(),
                    max_tabs
                )
            } else {
                format!(
                    "🔍 Bắt đầu quét Bang tự động cho {} acc (mở ngay {}, xếp hàng {})",
                    targets.len(),
                    first_batch.len(),
                    targets.len().saturating_sub(first_batch.len())
                )
            },
        );
        if !first_batch.is_empty() {
            let _ = self.start_windt_accounts_ex(&first_batch, false, false).await;
        }
        self.notify_ui();
        Ok(targets.len())
    }

    /// Unified 1-click Stop for a Win DT station (`station = 2 | 3 | 4 | 5`):
    /// stops running accounts, cancels Stage 5 clan-scan queue (`scan_queue` + `scan_only`),
    /// and turns off `auto_running` if that station owns auto-rotation so 1 click stops everything!
    pub async fn stop_windt_station_accounts(
        self: &Arc<Self>,
        station: u8,
        ids: &[String],
    ) -> StopWinDtStationReport {
        let wcfg = self.store.get_windt_config();
        let all_accs = self.store.get_windt_accounts();
        let req_set: HashSet<&str> = ids.iter().map(|s| s.as_str()).collect();
        let mut stop_ids: Vec<String> = Vec::new();
        let mut stop_borrowed_ids: Vec<String> = Vec::new();
        let mut cleared_scan_queue = 0usize;
        let mut stopped_auto = false;

        {
            let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            if req_set.is_empty() && live.auto_running && (station == 0 || live.auto_run_station == station) {
                live.auto_running = false;
                live.auto_run_mode.clear();
                live.auto_run_station = 0;
                stopped_auto = true;
            }
            if station == 5 || station == 0 {
                if req_set.is_empty() {
                    cleared_scan_queue = live.s5.scan_queue.len() + live.s5.scan_only.len();
                    live.s5.scan_queue.clear();
                    live.s5.scan_only.clear();
                    live.s5.borrowed_return.clear();
                } else {
                    let before_q = live.s5.scan_queue.len();
                    live.s5.scan_queue.retain(|x| !req_set.contains(x.as_str()));
                    cleared_scan_queue += before_q.saturating_sub(live.s5.scan_queue.len());
                    for id in ids {
                        if live.s5.scan_only.remove(id).is_some() {
                            cleared_scan_queue += 1;
                        }
                    }
                }
            }
            for a in &all_accs {
                let native_st = windt_station_of(&wcfg, a, live.runtimes.get(&a.id));
                let is_borrowed = native_st != 5 && live.s5.borrowed_active.contains(&a.id);
                if station == 5 && native_st != 5 {
                    // On Station 5 Stop: ONLY stop non-S5 accounts if they are actively borrowed in Stage 5
                    // (NEVER stop a native Station 2/3/4 account running its own milestone!).
                    let wanted = req_set.is_empty() || req_set.contains(a.id.as_str());
                    if wanted && is_borrowed {
                        live.launching.remove(&a.id);
                        stop_borrowed_ids.push(a.id.clone());
                    }
                    continue;
                }
                let in_scope = if !req_set.is_empty() {
                    req_set.contains(a.id.as_str())
                } else if station > 0 {
                    native_st == station
                } else {
                    true
                };
                if !in_scope {
                    continue;
                }
                let is_active = live.runtimes.get(&a.id).map(|r| r.running || r.sleeping).unwrap_or(false)
                    || live.desired_running.contains(&a.id)
                    || live.launching.contains(&a.id)
                    || live.dhvt_scheduled.contains_key(&a.id)
                    || live.s4_scheduled.contains_key(&a.id);
                if is_active || !req_set.is_empty() {
                    live.launching.remove(&a.id);
                    stop_ids.push(a.id.clone());
                }
            }
        }

        let stopped = stop_ids.len() + stop_borrowed_ids.len();
        if !stop_ids.is_empty() {
            self.stop_windt_accounts(&stop_ids).await;
        }
        if !stop_borrowed_ids.is_empty() {
            self.stop_windt_s5_borrowed_clean(&stop_borrowed_ids).await;
        }
        if stopped > 0 || cleared_scan_queue > 0 || stopped_auto {
            let st_lbl = if station > 0 { format!("Trạm {}", station) } else { "WinDT".into() };
            self.add_log(
                "INFO",
                &st_lbl,
                &format!(
                    "⏹ Đã dừng {} acc{}{}",
                    stopped,
                    if cleared_scan_queue > 0 { format!(" · hủy {} hàng đợi quét Bang", cleared_scan_queue) } else { String::new() },
                    if stopped_auto { " · tắt Auto Xoay Vòng" } else { "" }
                ),
            );
            self.notify_ui();
        }
        StopWinDtStationReport {
            stopped,
            cleared_scan_queue,
            stopped_auto,
        }
    }

    /// Upsert or clear a per-clan Map+Zone assignment in `windt_config.stage5_clan_spots`.
    pub fn set_stage5_clan_spot(&self, clan_name: &str, map_id: i32, zone_id: i32) -> Result<WinDtConfig, String> {
        let cn = clan_name.trim();
        if cn.is_empty() { return Err("tên Bang không được rỗng".into()); }
        let mut cfg = self.store.get_windt_config();
        cfg.stage5_clan_spots.retain(|s| !s.clan_name.trim().eq_ignore_ascii_case(cn));
        if map_id >= 0 || zone_id >= 0 {
            cfg.stage5_clan_spots.push(ClanFarmSpot {
                clan_name: cn.to_string(),
                map_id: map_id.clamp(-1, 300),
                zone_id: zone_id.clamp(-1, 99),
            });
        }
        let saved = self.store.save_windt_config(cfg)?;
        {
            let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            live.last_group_sig.clear();
            live.s5.clan_auto_zones.clear();
        }
        self.push_windt_config_update();
        self.add_log(
            "INFO",
            "Trạm 5",
            &format!(
                "Lưu bãi Bang [{}]: Map {} · Khu {}",
                cn,
                if map_id >= 0 { map_id.to_string() } else { "Mặc định".into() },
                if zone_id >= 0 { format!("K{}", zone_id) } else { "Tự gom trống".into() }
            ),
        );
        Ok(saved)
    }

    /// Fast inline toolbar config update for Station 5.
    pub fn set_stage5_quick_config(&self, req: Stage5QuickConfigReq) -> Result<WinDtConfig, String> {
        let mut cfg = self.store.get_windt_config();
        if let Some(m) = req.stage5_mode {
            cfg.stage5_mode = if m.trim() == "solo_split" { "solo_split".into() } else { "clan".into() };
        }
        if let Some(mid) = req.stage5_map_id { cfg.stage5_map_id = mid.clamp(0, 300); }
        if let Some(zid) = req.stage5_zone_id { cfg.stage5_zone_id = zid.clamp(-1, 99); }
        if let Some(lo) = req.stage5_solo_min_zone { cfg.stage5_solo_min_zone = lo.clamp(0, 99); }
        if let Some(hi) = req.stage5_solo_max_zone { cfg.stage5_solo_max_zone = hi.clamp(0, 99); }
        if let Some(tp) = req.stage5_target_power { cfg.stage5_target_power = tp.max(0); }
        if let Some(v) = req.stage5_auto_accept_from_s4 { cfg.stage5_auto_accept_from_s4 = v; }
        if let Some(v) = req.stage5_auto_start_fed { cfg.stage5_auto_start_fed = v; }
        if let Some(v) = req.stage5_stop_on_zero_stamina { cfg.stage5_stop_on_zero_stamina = v; }
        if let Some(v) = req.stage5_borrow_all_idle { cfg.drop_extra.stage5_borrow_all_idle = v; }
        let saved = self.store.save_windt_config(cfg)?;
        let _ = self.store.reconcile_windt_done_flags(&saved);
        {
            let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            live.last_group_sig.clear();
            live.s5.solo_zones.clear();
            live.s5.clan_auto_zones.clear();
        }
        self.push_windt_config_update();
        Ok(saved)
    }

    /// Move selected accounts (or all Stage 4 `✓ XONG TR.ÚY` accounts when `only_stage4_done == true`) into Station 5.
    pub fn move_windt_accounts_to_stage5(&self, ids: &[String], only_stage4_done: bool) -> Result<usize, String> {
        let id_set: HashSet<&str> = ids.iter().map(|s| s.as_str()).collect();
        let wcfg = self.store.get_windt_config();
        let runtimes = self.windt_state.lock().unwrap_or_else(|e| e.into_inner()).runtimes.clone();
        let mut moved_ids: Vec<String> = Vec::new();
        self.store.mutate_windt_accounts(|list| {
            let mut dirty = false;
            for a in list.iter_mut() {
                let matched = if !id_set.is_empty() {
                    id_set.contains(a.id.as_str())
                } else if only_stage4_done {
                    let rt = runtimes.get(&a.id);
                    let st = windt_station_of(&wcfg, a, rt);
                    let tid = rt.map(|r| r.task_id).unwrap_or(0).max(a.reached_task);
                    let tidx = match rt {
                        Some(r) if r.task_id > 0 => r.task_index,
                        _ => a.reached_task_index,
                    };
                    st == 4 && crate::model::is_stage4_trung_uy_done(tid, tidx)
                } else {
                    false
                };
                if !matched { continue; }
                a.windt_stage_override = "free_farm".into();
                a.target_task_override = 0;
                a.target_power_override = 0;
                a.done = false;
                a.done_reason.clear();
                moved_ids.push(a.id.clone());
                dirty = true;
            }
            dirty
        })?;
        if !moved_ids.is_empty() {
            self.clear_stale_done_runtimes();
            for id in &moved_ids { self.push_windt_account_update(id); }
            self.add_log("LOOT", "Trạm 5", &format!("➡ Đã đẩy {} acc sang Trạm 5 · Up Tự Do", moved_ids.len()));
            self.notify_ui();
        }
        Ok(moved_ids.len())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{HashMap, HashSet};
    use crate::manager::windt_stage4::windt_station_of;
    use crate::manager::windt_stage5::{allocate_stage5_solo_zones_pure, build_stage5_squads};
    use crate::model::{Account, AccountRow, AccountRuntime, ClanFarmSpot, WinDtConfig};

    #[test]
    fn solo_split_allocator_is_zero_collision_sticky_and_avoids_boss_zones() {
        let members = vec![
            ("a1".to_string(), None, None),
            ("a2".to_string(), Some(5), None),
            ("a3".to_string(), None, Some(3)),
            ("a4".to_string(), None, None),
            ("a5".to_string(), None, None),
        ];
        let mut existing = HashMap::new();
        existing.insert("a4".to_string(), 2);
        let mut banned = HashSet::new();
        banned.insert(0);

        let alloc = allocate_stage5_solo_zones_pure(&members, &existing, &banned, 0, 10);
        assert_eq!(alloc.get("a2"), Some(&5));
        assert_eq!(alloc.get("a4"), Some(&2));
        assert_eq!(alloc.get("a3"), Some(&3));
        assert_eq!(alloc.get("a1"), Some(&1));
        assert_eq!(alloc.get("a5"), Some(&4));
        let uniq: HashSet<i32> = alloc.values().copied().collect();
        assert_eq!(uniq.len(), 5);

        let small = vec![
            ("x1".to_string(), None, None),
            ("x2".to_string(), None, None),
            ("x3".to_string(), None, None),
        ];
        let wrap = allocate_stage5_solo_zones_pure(&small, &HashMap::new(), &HashSet::new(), 0, 1);
        assert_eq!(wrap.len(), 3);
        assert!(wrap.values().all(|&z| z == 0 || z == 1));
    }

    #[test]
    fn free_farm_station_classification_and_profile_have_zero_quest_or_dt_hijack() {
        let mut cfg = WinDtConfig::default();
        cfg.stage5_mode = "solo_split".into();
        cfg.stage5_map_id = 68;
        cfg.stage5_target_power = 0;
        cfg.stage5_target_hp = 50_000;
        let mut acc = Account {
            id: "wdt_s5_1".into(),
            server_id: "sv1".into(),
            windt_stage_override: "free_farm".into(),
            map_id: -1,
            reached_task: 22,
            reached_task_index: 0,
            reached_power: 45_000_000,
            ..Default::default()
        };
        assert_eq!(windt_station_of(&cfg, &acc, None), 5);
        assert!(!cfg.is_dhvt_stage_for_account(Some(&acc)));
        assert!(!cfg.is_account_goal_met(&acc));

        let prof = cfg.to_farm_profile_for_account(&[], Some(&acc));
        assert_eq!(prof.milestone_mode, "free_farm");
        assert_eq!(prof.challenge_quest_mode, "off");
        assert!(!prof.auto_daily_quest);
        assert!(!prof.auto_claim_bo_mong_gems);
        assert!(!prof.do_main_quest);
        assert!(!prof.dynamic_power_map);
        assert_eq!(prof.target_task_id, 0);
        assert_eq!(prof.target_power, 0);
        assert_eq!(prof.farm_map_id, 68);
        assert_eq!(prof.target_hp, 50_000);
        assert!(prof.group_farm_enabled);
        assert!(!prof.group_by_clan);

        acc.map_id = 70;
        assert_eq!(cfg.to_farm_profile_for_account(&[], Some(&acc)).farm_map_id, 70);
        acc.map_id = 0;
        assert_eq!(cfg.to_farm_profile_for_account(&[], Some(&acc)).farm_map_id, 68);

        cfg.stage5_target_power = 40_000_000;
        assert!(cfg.is_account_goal_met(&acc));
    }

    #[test]
    fn build_stage5_squads_resolves_custom_spots_and_fallback() {
        let mut cfg = WinDtConfig::default();
        cfg.stage5_map_id = 19;
        cfg.stage5_zone_id = -1;
        cfg.stage5_clan_spots = vec![ClanFarmSpot {
            clan_name: "BangAlpha".into(),
            map_id: 68,
            zone_id: 7,
        }];
        let mk_row = |id: &str, cid: i32, cname: &str| AccountRow {
            account: Account {
                id: id.into(),
                server_id: "sv3".into(),
                windt_stage_override: "free_farm".into(),
                map_id: -1,
                last_clan_id: cid,
                last_clan_name: cname.into(),
                ..Default::default()
            },
            runtime: AccountRuntime::default(),
            server_name: "Super 3".into(),
            profile_name: "Trạm 5".into(),
            proxy_label: "Auto".into(),
            proxy_status: "live".into(),
        };
        let rows = vec![
            mk_row("wdt_1", 10, "BangAlpha"),
            mk_row("wdt_2", 10, "BangAlpha"),
            mk_row("wdt_3", 20, "BangBeta"),
            mk_row("wdt_4", 0, ""),
        ];
        let squads = build_stage5_squads(&cfg, &rows);
        assert_eq!(squads.len(), 3);
        let alpha = squads.iter().find(|s| s.clan_name == "BangAlpha").unwrap();
        assert_eq!((alpha.assigned_map_id, alpha.assigned_zone_id, alpha.has_custom_spot, alpha.total), (68, 7, true, 2));
        let beta = squads.iter().find(|s| s.clan_name == "BangBeta").unwrap();
        assert_eq!((beta.assigned_map_id, beta.assigned_zone_id, beta.has_custom_spot, beta.total), (19, -1, false, 1));
        assert!(squads.last().unwrap().unknown_clan);
    }
}
