//! Isolated Manager for Zone 3 — Tab "🏆 Setup Tới Win DT" (NV #16+ -> NV #19 Tambourine/Drum/Akkuman -> NV #20).
//! ZERO mixing with Tab 1 `accounts.json` / `profiles.json`!
//! Session ID prefix: `wdt_<id>`. Reuses shared `ShardPool` & `ViewerManager` (including `Soi Tab`).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use crate::hub::{EventPayload, TelemetryPayload};
use crate::model::{
    now_unix_ms, resolve_shared_drop_source, Account, AccountRow, AccountRuntime, FarmProfile,
    WinDtSnapshot, WinDtSummary,
};
use crate::shard_pool::SwarmLaunchSpec;
use crate::store::layout;
use crate::viewer_proc::ClientLaunchSpec;

use super::Manager;

pub const WINDT_PREFIX: &str = "wdt_";

pub fn is_windt_session_id(account_id: &str) -> bool {
    account_id.starts_with(WINDT_PREFIX)
}

#[derive(Default)]
pub struct WinDtLiveState {
    pub runtimes: HashMap<String, AccountRuntime>,
    pub desired_running: HashSet<String>,
    pub launching: HashSet<String>,
    pub manual_override: HashSet<String>,
    /// Accounts armed for ĐHVT sleep/wake scheduling (`account_id -> visible`), matching `auto-dhvt`.
    pub dhvt_scheduled: HashMap<String, bool>,
    pub sleep_grace_until: HashMap<String, i64>,
    pub last_group_sig: HashMap<String, String>,
    pub s4_skipped_openers: HashSet<String>,
    pub s4_last_sync_sig: HashMap<String, String>,
    pub s4_clan_sleep: HashMap<(String, i32), super::windt_stage4_sleep::Stage4ClanSleepRecord>,
    pub s4_scheduled: HashMap<String, bool>,
    pub s5: super::windt_stage5::Stage5LiveState,
    pub auto_running: bool,
    pub auto_run_mode: String,
    pub auto_run_station: u8,
}

impl Manager {
    /// SSOT builder for Win DT runtime profile (resolves shared drop settings from Tab 1 + per-account ĐHVT role/state).
    pub fn build_windt_farm_profile(&self) -> FarmProfile {
        let wcfg = self.store.get_windt_config();
        let tab1_profiles = self.store.get_profiles();
        wcfg.to_farm_profile_for_account(&tab1_profiles, None)
    }

    pub fn build_windt_farm_profile_for_account(&self, acc: &Account) -> FarmProfile {
        let wcfg = self.store.get_windt_config();
        let tab1_profiles = self.store.get_profiles();
        wcfg.to_farm_profile_for_account(&tab1_profiles, Some(acc))
    }

    pub fn get_windt_snapshot(&self) -> WinDtSnapshot {
        let cfg = self.store.get_windt_config();
        let accs = self.store.get_windt_accounts();
        let servers: HashMap<String, String> = self
            .store
            .get_servers()
            .into_iter()
            .map(|s| (s.id, s.name))
            .collect();
        let proxies: HashMap<String, (String, String)> = self
            .store
            .get_proxies()
            .into_iter()
            .map(|p| (p.id, (format!("{}:{}", p.host, p.port), p.status)))
            .collect();
        let shared_drop_source = resolve_shared_drop_source(&self.store.get_profiles());
        let live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());

        let mut sum = WinDtSummary {
            total: accs.len(),
            auto_running: live.auto_running,
            auto_run_mode: live.auto_run_mode.clone(),
            auto_run_station: live.auto_run_station,
            max_tabs: cfg.max_tabs.clamp(1, 500),
            ..Default::default()
        };
        let rows: Vec<AccountRow> = accs
            .into_iter()
            .map(|mut a| {
                a.password.clear();
                a.password_enc.clear();
                let eff_stage = cfg.effective_stage_for_account(Some(&a));
                let has_ov = !a.windt_stage_override.trim().is_empty()
                    || a.target_power_override > 0
                    || a.target_task_override > 0;
                let row_prof_name = if has_ov {
                    format!("★ {}", crate::model::WinDtConfig::stage_short_label(eff_stage))
                } else {
                    crate::model::WinDtConfig::stage_short_label(eff_stage).to_string()
                };
                let mut rt = live.runtimes.get(&a.id).cloned().unwrap_or_else(|| AccountRuntime {
                    account_id: a.id.clone(),
                    fsm_state: if a.done { "DONE".into() } else { "IDLE".into() },
                    status_text: if a.done { a.done_reason.clone() } else if eff_stage == "free_farm" { "Sẵn sàng (Up Tự Do)".into() } else { "Sẵn sàng (NV#16+)".into() },
                    char_name: a.last_char_name.clone(),
                    planet: a.last_planet.clone(),
                    has_clan: a.last_clan_id > 0 || !a.last_clan_name.is_empty(),
                    clan_id: a.last_clan_id,
                    clan_name: a.last_clan_name.clone(),
                    power: a.reached_power,
                    task_id: a.reached_task,
                    task_index: a.reached_task_index,
                    charm_expiries: a.charm_expiries.clone(),
                    dhvt_wins: a.dhvt_wins,
                    dhvt_losses: a.dhvt_losses,
                    dhvt_registered_slot: a.dhvt_registered_slot.clone(),
                    ..Default::default()
                });
                if a.done && !rt.running {
                    rt.fsm_state = "DONE".into();
                } else if !a.done && !rt.running && rt.fsm_state == "DONE" {
                    rt.fsm_state = "IDLE".into();
                    rt.status_text = "Sẵn sàng (mốc mới)".into();
                }
                if rt.running { sum.running += 1; }
                if rt.connected { sum.connected += 1; }
                if rt.sleeping { sum.sleeping += 1; }
                if rt.dhvt_in_ring { sum.in_ring += 1; }
                if a.done { sum.done += 1; }
                if rt.fsm_state == "ERROR" { sum.error += 1; }
                super::windt_stage5::tally_windt_station_summary(&mut sum, &cfg, &a, &rt);
                if a.note.contains("Tab 1") {
                    sum.auto_fed += 1;
                }
                let sv_name = servers.get(&a.server_id).cloned().unwrap_or_else(|| a.server_id.clone());
                let (plabel, pstat) = if a.proxy_id == "custom" {
                    (a.custom_proxy.clone(), "live".into())
                } else if a.proxy_id == "home" || a.proxy_id == "direct" {
                    ("IP Nhà".into(), "live".into())
                } else if let Some(p) = proxies.get(&a.proxy_id) {
                    p.clone()
                } else {
                    ("Auto Pool".into(), "live".into())
                };
                AccountRow {
                    account: a,
                    runtime: rt,
                    server_name: sv_name,
                    profile_name: row_prof_name,
                    proxy_label: plabel,
                    proxy_status: pstat,
                }
            })
            .collect();

        drop(live);
        let now_secs = now_unix_ms() / 1000;
        let dhvt_schedule = super::windt_dhvt::compute_dhvt_schedule_info(&cfg, now_secs);
        let stage4_squads = super::windt_stage4::build_stage4_squads(&cfg, &rows);
        let stage5_squads = super::windt_stage5::build_stage5_squads(&cfg, &rows);
        WinDtSnapshot {
            config: cfg,
            rows,
            summary: sum,
            shared_drop_source,
            dhvt_schedule,
            stage4_squads,
            stage5_squads,
        }
    }

    /// Auto-feed completed Tab 1 account (`task_id >= 17`) into isolated `data/windt_accounts.json`.
    pub fn feed_completed_tab1_to_windt(self: &Arc<Self>, src: &Account, power: i64, task_id: i32) {
        if task_id < 17 || is_windt_session_id(&src.id) || super::clan_join::is_cj_session_id(&src.id) {
            return;
        }
        let new_id = crate::app::new_id("wdt");
        match self.store.feed_account_from_tab1(src, power, task_id, new_id) {
            Ok(Some(fed)) => {
                self.add_log(
                    "INFO",
                    &src.username,
                    "Đã tự nạp sang tab Setup Tới Win DT (xong NV #16)",
                );
                let cfg = self.store.get_windt_config();
                if cfg.auto_start_fed {
                    let mgr = self.clone();
                    let fid = fed.id.clone();
                    tokio::spawn(async move {
                        tokio::time::sleep(Duration::from_millis(2500)).await;
                        mgr.start_windt_accounts(&[fid], false).await;
                    });
                }
                self.notify_ui();
            }
            Ok(None) => {}
            Err(e) => {
                self.add_log("WARN", &src.username, &format!("Nạp sang Win DT lỗi: {}", e));
            }
        }
    }

    pub async fn start_windt_accounts(self: &Arc<Self>, ids: &[String], visible: bool) -> super::windt_stage5_ops::StartWinDtReport {
        self.start_windt_accounts_ex(ids, visible, true).await
    }

    pub async fn start_windt_accounts_ex(
        self: &Arc<Self>,
        ids: &[String],
        visible: bool,
        manual: bool,
    ) -> super::windt_stage5_ops::StartWinDtReport {
        let wcfg = self.store.get_windt_config();
        let max_tabs = wcfg.max_tabs.clamp(1, 500) as usize;
        if self.try_queue_windt_for_maintenance(ids, visible) {
            return super::windt_stage5_ops::StartWinDtReport {
                requested: ids.len(),
                maint_queued: ids.len(),
                max_tabs,
                ..Default::default()
            };
        }
        self.clear_dynamic_maintenance();
        let tab1_profiles = self.store.get_profiles();
        let app_cfg = self.store.get_settings();
        let use_unified_swarm = self.shards.is_available();
        let mut launched_visible = 0usize;
        let mut first_user = String::new();
        let mut rep = super::windt_stage5_ops::StartWinDtReport { requested: ids.len(), max_tabs, ..Default::default() };
        for (idx, id) in ids.iter().enumerate() {
            let Some(acc) = self.store.get_windt_account_by_id(id) else { continue };
            if acc.done { rep.skipped_done += 1; continue; }
            if self.switch_active_swarm_mode(id, visible) { rep.switched_mode += 1; continue; }
            let (slept_now, dhvt_managed) = self.precheck_windt_dhvt_sleep(&wcfg, &acc, visible);
            if slept_now { rep.slept += 1; continue; }
            let prof = wcfg.to_farm_profile_for_account(&tab1_profiles, Some(&acc));
            {
                let live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
                if live.runtimes.get(id).map(|r| r.running).unwrap_or(false) { rep.already_running += 1; continue; }
                let running_cnt = live.runtimes.values().filter(|r| r.running).count();
                rep.total_running = running_cnt;
                if running_cnt >= max_tabs {
                    rep.capped_by_max_tabs = ids.len().saturating_sub(idx);
                    break;
                }
            }
            let Some(server) = self.store.get_server_by_id(&acc.server_id) else {
                rep.missing_server += 1;
                self.add_log("ERROR", &acc.username, &format!("[Win DT] Không tìm thấy server '{}'", acc.server_id));
                continue;
            };
            let (proxy_str, proxy_type, proxy_label) = self.resolve_proxy_for_account(&acc, &app_cfg);

            // Mutual exclusion before launching
            self.viewers.close_viewer(id);
            self.shards.stop_account(id);
            self.hub.disconnect(id);
            self.set_want_viewer(id, use_unified_swarm && visible);

            {
                let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
                live.desired_running.insert(id.clone());
                live.sleep_grace_until.remove(id);
                if manual && !dhvt_managed { live.manual_override.insert(id.clone()); } else { live.manual_override.remove(id); }
                let rt = live.runtimes.entry(id.clone()).or_default();
                rt.account_id = id.clone();
                if rt.char_name.is_empty() { rt.char_name = acc.last_char_name.clone(); }
                if rt.planet.is_empty() { rt.planet = acc.last_planet.clone(); }
                if rt.power == 0 { rt.power = acc.reached_power; }
                if rt.task_id == 0 { rt.task_id = acc.reached_task; rt.task_index = acc.reached_task_index; }
                rt.running = true; rt.connected = false; rt.sleeping = false;
                rt.next_wake_at = 0; rt.next_wake_slot.clear(); rt.headless = !visible;
                rt.active_proxy = proxy_label; rt.fsm_state = "LOGIN".into(); rt.last_error.clear();
                rt.status_text = if visible { "Đang vào game (tự mở cửa sổ)...".into() } else { "Đang chạy ngầm Rust Swarm...".into() };
                rt.started_at = now_unix_ms(); rt.last_heartbeat = rt.started_at;
            }

            let mut wire_acc = acc.clone();
            wire_acc.target_task_override = 0;
            wire_acc.target_power_override = 0;

            let res = if visible && !use_unified_swarm {
                let title = self.build_windt_window_title(&acc, &server.name, app_cfg.privacy_mode, false);
                let cspec = ClientLaunchSpec {
                    account: wire_acc, server, profile: prof.clone(), proxy_str, proxy_type,
                    hub_port: self.hub.port(), relay_port: 0, clan_join_mode: String::new(),
                    window_title: title, privacy_mode: app_cfg.privacy_mode, eco_mode: "grid".into(),
                };
                let mgr_w = Arc::downgrade(self);
                let on_closed = Arc::new(move |aid: String, _pid: u32, _clean: bool| {
                    if let Some(m) = mgr_w.upgrade() { m.handle_windt_exit(&aid, "Cửa sổ Win DT đã đóng"); }
                });
                self.viewers.open_client(&cspec, app_cfg.window_width, app_cfg.window_height, on_closed)
            } else {
                let spec = SwarmLaunchSpec {
                    account: wire_acc, server, profile: prof.clone(), proxy_str, proxy_type,
                    hub_port: self.hub.port(), clan_join_mode: String::new(),
                };
                self.shards.start_account(spec).await
            };

            if let Err(e) = res {
                rep.failed += 1;
                self.clear_want_viewer(id);
                self.add_log("ERROR", &acc.username, &format!("[Win DT] Mở tab lỗi: {}", e));
                let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
                live.desired_running.remove(id);
                if let Some(rt) = live.runtimes.get_mut(id) {
                    rt.running = false; rt.fsm_state = "ERROR".into(); rt.status_text = e.clone(); rt.last_error = e;
                }
            } else {
                rep.launched += 1;
                if first_user.is_empty() { first_user = acc.username.clone(); }
                if visible && !use_unified_swarm {
                    launched_visible += 1;
                    if idx + 1 < ids.len() { tokio::time::sleep(Duration::from_millis(120)).await; }
                }
            }
        }
        rep.total_running = self.windt_state.lock().unwrap_or_else(|e| e.into_inner()).runtimes.values().filter(|r| r.running).count();
        self.log_start_windt_report(&rep, visible, &first_user);
        if launched_visible > 0 && app_cfg.auto_arrange_grid { self.request_debounced_arrange(true, true, 700); }
        self.notify_ui();
        rep
    }

    pub async fn stop_windt_accounts(self: &Arc<Self>, ids: &[String]) {
        {
            let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            for id in ids {
                live.desired_running.remove(id);
                live.manual_override.remove(id);
                live.dhvt_scheduled.remove(id);
                live.s4_scheduled.remove(id);
                live.s5.clear_account(id);
                live.sleep_grace_until.remove(id);
                live.last_group_sig.remove(id);
                if let Some(rt) = live.runtimes.get_mut(id) {
                    rt.running = false;
                    rt.connected = false;
                    rt.sleeping = false;
                    rt.next_wake_at = 0;
                    rt.next_wake_slot.clear();
                    rt.dhvt_in_ring = false;
                    if !matches!(rt.fsm_state.as_str(), "DONE" | "ERROR") {
                        rt.fsm_state = "IDLE".into();
                        rt.status_text = "Đã dừng".into();
                    }
                }
            }
        }
        let mut closed_any = false;
        for id in ids {
            self.clear_want_viewer(id);
            closed_any |= self.viewers.close_viewer(id);
            let _ = self.hub.send_to(id, "exit", None);
            self.shards.stop_account(id);
            self.hub.disconnect(id);
        }
        if closed_any {
            self.auto_arrange_if_enabled(true);
        }
        self.notify_ui();
    }

    pub async fn stop_all_windt(self: &Arc<Self>) {
        {
            let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            live.auto_running = false;
            live.auto_run_mode.clear();
            live.launching.clear();
            live.dhvt_scheduled.clear();
            live.s4_scheduled.clear();
            live.s5.clear_all();
        }
        let ids: Vec<String> = self
            .store
            .get_windt_accounts()
            .into_iter()
            .map(|a| a.id)
            .collect();
        self.stop_windt_accounts(&ids).await;
    }

    pub async fn peek_windt_account(self: &Arc<Self>, id: &str) {
        let _ = self.switch_account_mode(id, true).await;
    }

    pub fn clear_stale_done_runtimes(&self) {
        let accs: HashMap<String, bool> = self
            .store
            .get_windt_accounts()
            .into_iter()
            .map(|a| (a.id, a.done))
            .collect();
        let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
        for (id, rt) in live.runtimes.iter_mut() {
            let is_done = accs.get(id).copied().unwrap_or(false);
            if !is_done && !rt.running && rt.fsm_state == "DONE" {
                rt.fsm_state = "IDLE".into();
                rt.status_text = "Sẵn sàng (mốc mới)".into();
            }
        }
    }

    pub fn push_windt_account_update(&self, id: &str) {
        let Some(acc) = self.store.get_windt_account_by_id(id) else { return };
        let wcfg = self.store.get_windt_config();
        let tab1_profiles = self.store.get_profiles();
        let prof = wcfg.to_farm_profile_for_account(&tab1_profiles, Some(&acc));
        if let Ok(pval) = serde_json::to_value(&prof) {
            let _ = self.hub.send_to(id, "profile_update", Some(pval));
        }
        let zm = if acc.zone_mode.is_empty() || acc.zone_mode == "profile" {
            prof.zone_strategy.as_str()
        } else {
            acc.zone_mode.as_str()
        };
        let zid = if acc.zone_mode.is_empty() || acc.zone_mode == "profile" {
            prof.fixed_zone_id
        } else {
            acc.zone_id.max(0)
        };
        let _ = self.hub.send_to(
            id,
            "account_update",
            Some(serde_json::json!({
                "map_id": acc.map_id,
                "zone_mode": zm,
                "zone_id": zid,
                "is_guest_user": acc.is_guest_user,
                "target_task_override": 0,
                "target_power_override": 0,
            })),
        );
        {
            let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            live.last_group_sig.remove(id);
            live.s4_last_sync_sig.remove(id);
        }
        self.tick_windt_group_farm();
        self.tick_windt_stage4_clans();
        self.tick_windt_stage5_farm();
    }

    pub fn sync_windt_account_updated(self: &Arc<Self>, old: &Account, new_acc: &Account) {
        if !old.username.eq_ignore_ascii_case(&new_acc.username) || old.server_id != new_acc.server_id {
            let mgr = self.clone();
            let aid = new_acc.id.clone();
            tokio::spawn(async move {
                mgr.stop_windt_accounts(&[aid.clone()]).await;
                let mut live = mgr.windt_state.lock().unwrap_or_else(|e| e.into_inner());
                live.runtimes.remove(&aid);
            });
            return;
        }
        self.clear_stale_done_runtimes();
        self.push_windt_account_update(&new_acc.id);
    }

    pub fn push_windt_config_update(&self) {
        let wcfg = self.store.get_windt_config();
        let tab1_profiles = self.store.get_profiles();
        for acc in self.store.get_windt_accounts() {
            let prof = wcfg.to_farm_profile_for_account(&tab1_profiles, Some(&acc));
            if let Ok(pval) = serde_json::to_value(&prof) {
                let _ = self.hub.send_to(&acc.id, "profile_update", Some(pval));
            }
        }
        {
            let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            live.last_group_sig.clear();
            live.s4_last_sync_sig.clear();
        }
        self.clear_stale_done_runtimes();
        self.on_windt_s4_config_changed(wcfg.stage4_allow_gems);
        self.tick_windt_group_farm();
        self.tick_windt_stage4_clans();
        self.tick_windt_stage5_farm();
    }

    pub fn validate_windt_hello(&self, account_id: &str, sig: &str) -> bool {
        if !layout::runtime_integrity_ok() || !sig.eq_ignore_ascii_case(&layout::compute_session_sig(account_id)) {
            return false;
        }
        let desired = {
            let live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            live.desired_running.contains(account_id)
        };
        desired && self.store.get_windt_account_by_id(account_id).is_some()
    }

    pub fn handle_windt_hello(self: &Arc<Self>, account_id: &str, pid: u32) {
        let acc_opt = self.store.get_windt_account_by_id(account_id);
        let prof = acc_opt
            .as_ref()
            .map(|a| self.build_windt_farm_profile_for_account(a))
            .unwrap_or_else(|| self.build_windt_farm_profile());
        let cfg = self.store.get_settings();
        {
            let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            let rt = live.runtimes.entry(account_id.to_string()).or_default();
            rt.account_id = account_id.to_string();
            rt.running = true;
            rt.connected = true;
            if pid > 0 { rt.pid = pid; }
            rt.last_heartbeat = now_unix_ms();
        }
        let _ = self.hub.send_to(
            account_id,
            "session_sync",
            Some(serde_json::json!({
                "ack": layout::compute_server_ack(account_id),
                "tag": layout::hud_header_label(),
            })),
        );
        if let Ok(pval) = serde_json::to_value(&prof) {
            let _ = self.hub.send_to(account_id, "profile_update", Some(pval));
        }
        if let Some(ref acc) = acc_opt {
            self.send_charm_sync_on_hello(acc);
        }
        let _ = self.hub.send_to(account_id, "set_privacy", Some(serde_json::json!({ "enabled": cfg.privacy_mode })));
        {
            self.windt_state.lock().unwrap_or_else(|e| e.into_inner()).s4_last_sync_sig.remove(account_id);
        }
        self.tick_windt_group_farm();
        self.tick_windt_stage4_clans();
        self.tick_windt_stage5_farm();
        self.auto_arrange_if_enabled(false);
        self.notify_ui();
    }

    pub fn handle_windt_telemetry(self: &Arc<Self>, account_id: &str, t: TelemetryPayload) {
        let planet = match t.gender { 0 => "TĐ", 1 => "NM", 2 => "XD", _ => "" }.to_string();
        let viewer_open = self.viewers.is_open(account_id);
        let mut mark_done = false;
        {
            let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            if !live.desired_running.contains(account_id) {
                return;
            }
            let rt = live.runtimes.entry(account_id.to_string()).or_default();
            rt.account_id = account_id.to_string();
            rt.running = true;
            rt.connected = true;
            rt.headless = !viewer_open && !self.wants_viewer(account_id);
            rt.hwnd = self.viewers.get_hwnd(account_id);
            rt.char_name = t.char_name.clone();
            rt.gender = t.gender;
            rt.planet = planet.clone();
            rt.map_id = t.map_id;
            rt.map_name = t.map_name;
            rt.zone_id = t.zone_id;
            rt.hp = t.hp;
            rt.hp_max = t.hp_max;
            rt.mp = t.mp;
            rt.mp_max = t.mp_max;
            rt.power = t.power;
            rt.potential = t.potential;
            rt.hp_goc = t.hp_goc;
            rt.mp_goc = t.mp_goc;
            rt.sd_goc = t.sd_goc;
            rt.stamina = t.stamina;
            rt.max_stamina = t.max_stamina;
            rt.task_id = t.task_id;
            rt.task_index = t.task_index;
            rt.task_title = t.task_title;
            rt.dhvt_in_ring = t.map_id == 51;
            rt.has_clan = t.has_clan;
            rt.clan_id = t.clan_id;
            rt.clan_name = t.clan_name.clone();
            rt.gold = t.gold;
            rt.gem = t.gem;
            rt.gem_lock = t.gem_lock;
            rt.tdlt_minutes = t.tdlt_minutes;
            rt.has_tdlt_active = t.has_tdlt_active;
            if !t.charm_summary.is_empty() { rt.charm_summary = t.charm_summary.clone(); }
            if !t.charm_expiries.is_empty() { rt.charm_expiries = t.charm_expiries.clone(); }
            rt.c_flag = t.c_flag;
            rt.hits_per_min = t.hits_per_min;
            rt.total_hits = t.total_hits;
            rt.target_mob = t.target_mob;
            rt.active_skill = t.active_skill;
            rt.bag_used = t.bag_used;
            rt.bag_max = t.bag_max;
            rt.train_stats = t.train_stats;
            rt.skill_learn_label = t.skill_learn_label;
            rt.fsm_state = t.fsm_state.clone();
            rt.status_text = t.status_text;
            rt.last_heartbeat = now_unix_ms();
            if t.fsm_state == "DONE" {
                mark_done = true;
            }
        }
        if !t.char_name.is_empty() || t.power > 0 || t.task_id > 0 || (t.has_clan && t.clan_id > 0) {
            let _ = self.store.mutate_windt_accounts(|list| {
                if let Some(a) = list.iter_mut().find(|x| x.id == account_id) {
                    let mut dirty = false;
                    if !t.char_name.is_empty() && a.last_char_name != t.char_name {
                        a.last_char_name = t.char_name.clone();
                        dirty = true;
                    }
                    if !planet.is_empty() && a.last_planet != planet {
                        a.last_planet = planet.clone();
                        dirty = true;
                    }
                    if t.has_clan && t.clan_id > 0 {
                        if a.last_clan_id != t.clan_id {
                            a.last_clan_id = t.clan_id;
                            dirty = true;
                        }
                        if !t.clan_name.trim().is_empty() && a.last_clan_name != t.clan_name.trim() {
                            a.last_clan_name = t.clan_name.trim().to_string();
                            dirty = true;
                        }
                    }
                    // Throttle disk writes for incremental power gains (250k SM hysteresis, matching Tab 1)
                    // while always persisting immediately on first power reading, task advance, or completion.
                    if t.power > a.reached_power
                        && (mark_done || a.reached_power == 0 || t.power >= a.reached_power + 250_000)
                    {
                        a.reached_power = t.power;
                        dirty = true;
                    }
                    if t.task_id > a.reached_task
                        || (t.task_id == a.reached_task && t.task_index > a.reached_task_index)
                    {
                        a.reached_task = t.task_id;
                        a.reached_task_index = t.task_index;
                        dirty = true;
                    }
                    return dirty;
                }
                false
            });
        }
        if !t.charm_expiries.is_empty() {
            self.persist_charm_expiries_if_changed(account_id, &t.charm_expiries);
        }
        if mark_done {
            let uname = self
                .store
                .get_windt_account_by_id(account_id)
                .map(|a| a.username)
                .unwrap_or_else(|| account_id.to_string());
            self.complete_or_advance_windt_stage(account_id, &uname, t.power, t.task_id, t.task_index, "", false);
        }
        if t.map_id >= 0 && !t.char_name.is_empty() && !mark_done {
            self.maybe_auto_open_relay(account_id);
        }
        self.on_windt_stage5_telemetry(account_id, t.map_id, &t.char_name, t.has_clan, t.clan_id, &t.clan_name);
        self.tick_windt_group_farm();
        self.tick_windt_stage4_clans();
        self.tick_windt_stage5_farm();
        self.notify_ui();
    }

    pub fn handle_windt_event(self: &Arc<Self>, account_id: &str, e: &EventPayload) {
        let uname = self
            .store
            .get_windt_account_by_id(account_id)
            .map(|a| a.username)
            .unwrap_or_else(|| account_id.to_string());
        match e.kind.as_str() {
            "milestone_done" => {
                let (msg_pow, msg_tid, msg_tidx) = super::windt_auto::parse_milestone_power_and_task(&e.message);
                let (pow, tid, tidx) = {
                    let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
                    let rt = live.runtimes.entry(account_id.to_string()).or_default();
                    if msg_pow > rt.power { rt.power = msg_pow; }
                    if msg_tid > rt.task_id {
                        rt.task_id = msg_tid;
                        rt.task_index = msg_tidx;
                    } else if msg_tid == rt.task_id && msg_tidx > rt.task_index {
                        rt.task_index = msg_tidx;
                    }
                    (rt.power, rt.task_id, rt.task_index)
                };
                self.complete_or_advance_windt_stage(account_id, &uname, pow, tid, tidx, &e.message, true);
            }
            "windt_prereq_not_met" | "fatal_error" => {
                self.add_log("ERROR", &uname, &format!("[Win DT] {}", e.message));
                {
                    let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
                    live.desired_running.remove(account_id);
                    let rt = live.runtimes.entry(account_id.to_string()).or_default();
                    rt.running = false;
                    rt.fsm_state = "ERROR".into();
                    rt.status_text = e.message.clone();
                    rt.last_error = e.message.clone();
                }
                let mgr = self.clone();
                let aid = account_id.to_string();
                tokio::spawn(async move { mgr.stop_windt_accounts(&[aid]).await; });
                self.notify_ui();
            }
            "login_heartbeat" => {
                let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(rt) = live.runtimes.get_mut(account_id) {
                    rt.last_heartbeat = now_unix_ms();
                    rt.connected = true;
                    if !matches!(rt.fsm_state.as_str(), "DONE" | "ERROR") && !e.message.is_empty() {
                        rt.fsm_state = "LOGIN".into();
                        rt.status_text = e.message.clone();
                    }
                }
            }
            "dhvt_event" => {
                self.handle_windt_dhvt_event(account_id, &e.message);
            }
            "s4_opener_skip" => {
                self.handle_windt_s4_opener_skip(account_id, &e.message);
            }
            "s4_clan_free_exhausted" => {
                self.handle_windt_s4_clan_free_exhausted(account_id, &e.message);
            }
            "s4_solo_wait_sleep" => {
                self.handle_windt_s4_solo_wait_sleep(account_id, &e.message);
            }
            "boss_zone" => {
                self.handle_windt_stage5_boss_zone(account_id, &e.message);
            }
            "quest_info" => { self.add_log("INFO", &uname, &format!("[Win DT] {}", e.message)); }
            "maint_notice" | "stuck" => { self.add_log("WARN", &uname, &format!("[Win DT] {}", e.message)); }
            "maint_countdown" => {
                let sv_id = self.store.get_windt_account_by_id(account_id).map(|a| a.server_id).unwrap_or_default();
                self.on_maint_countdown_notice(&uname, &sv_id, &e.message);
            }
            "server_maintenance" => {
                let sv_id = self.store.get_windt_account_by_id(account_id).map(|a| a.server_id).unwrap_or_default();
                self.handle_server_maintenance_event(&uname, &sv_id, &e.message);
            }
            "server_unreachable" => { self.trigger_server_maintenance_probe_async(); }
            "zero_stamina_stop" => { self.handle_zero_stamina_stop(account_id, &e.message); }
            "relay_ready" => {
                if let Ok(port) = e.message.trim().parse::<u16>() {
                    self.open_live_relay_viewer(account_id, port);
                }
            }
            "relay_detached" => self.handle_relay_detached(account_id),
            "relay_timeout" => self.handle_relay_timeout(account_id),
            "relay_reconnecting" => self.mark_relay_reconnecting(account_id),
            _ => {}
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
        let _ = self.viewers.close_viewer(account_id);
        let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
        live.desired_running.remove(account_id);
        if let Some(rt) = live.runtimes.get_mut(account_id) {
            rt.running = false;
            rt.connected = false;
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
