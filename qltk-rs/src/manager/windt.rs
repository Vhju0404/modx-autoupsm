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
    pub sleep_grace_until: HashMap<String, i64>,
    pub last_group_sig: HashMap<String, String>,
    pub auto_running: bool,
    pub auto_run_mode: String,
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
        let live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());

        let mut sum = WinDtSummary {
            total: accs.len(),
            auto_running: live.auto_running,
            auto_run_mode: live.auto_run_mode.clone(),
            max_tabs: cfg.max_tabs.clamp(1, 500),
            ..Default::default()
        };
        let stage_prof_name = format!("Win DT ({})", cfg.stage_label());
        let rows: Vec<AccountRow> = accs
            .into_iter()
            .map(|mut a| {
                a.password.clear();
                a.password_enc.clear();
                let mut rt = live.runtimes.get(&a.id).cloned().unwrap_or_else(|| AccountRuntime {
                    account_id: a.id.clone(),
                    fsm_state: if a.done { "DONE".into() } else { "IDLE".into() },
                    status_text: if a.done { a.done_reason.clone() } else { "Sẵn sàng (NV#16+)".into() },
                    char_name: a.last_char_name.clone(),
                    planet: a.last_planet.clone(),
                    power: a.reached_power,
                    task_id: a.reached_task,
                    task_index: a.reached_task_index,
                    dhvt_wins: a.dhvt_wins,
                    dhvt_losses: a.dhvt_losses,
                    dhvt_registered_slot: a.dhvt_registered_slot.clone(),
                    ..Default::default()
                });
                if a.done && !rt.running {
                    rt.fsm_state = "DONE".into();
                }
                if rt.running { sum.running += 1; }
                if rt.connected { sum.connected += 1; }
                if rt.sleeping { sum.sleeping += 1; }
                if rt.dhvt_in_ring { sum.in_ring += 1; }
                if a.done { sum.done += 1; }
                if rt.fsm_state == "ERROR" { sum.error += 1; }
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
                    profile_name: stage_prof_name.clone(),
                    proxy_label: plabel,
                    proxy_status: pstat,
                }
            })
            .collect();

        let shared_drop_source = resolve_shared_drop_source(&self.store.get_profiles());
        let now_secs = now_unix_ms() / 1000;
        let dhvt_schedule = super::windt_dhvt::compute_dhvt_schedule_info(&cfg, now_secs);
        WinDtSnapshot {
            config: cfg,
            rows,
            summary: sum,
            shared_drop_source,
            dhvt_schedule,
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

    pub async fn start_windt_accounts(self: &Arc<Self>, ids: &[String], visible: bool) {
        self.start_windt_accounts_ex(ids, visible, true).await;
    }

    pub async fn start_windt_accounts_ex(self: &Arc<Self>, ids: &[String], visible: bool, manual: bool) {
        self.clear_dynamic_maintenance();
        let wcfg = self.store.get_windt_config();
        let tab1_profiles = self.store.get_profiles();
        let app_cfg = self.store.get_settings();
        let max_tabs = wcfg.max_tabs.clamp(1, 500) as usize;
        let mut launched_visible = 0usize;
        for (idx, id) in ids.iter().enumerate() {
            let Some(acc) = self.store.get_windt_account_by_id(id) else { continue };
            if acc.done {
                continue;
            }
            let prof = wcfg.to_farm_profile_for_account(&tab1_profiles, Some(&acc));
            {
                let live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
                let already_running = live.runtimes.get(id).map(|r| r.running).unwrap_or(false);
                if already_running {
                    continue;
                }
                let running_cnt = live.runtimes.values().filter(|r| r.running).count();
                if running_cnt >= max_tabs {
                    break;
                }
            }
            let Some(server) = self.store.get_server_by_id(&acc.server_id) else { continue };
            let (proxy_str, proxy_type, proxy_label) = self.resolve_proxy_for_account(&acc, &app_cfg);

            // Mutual exclusion before launching
            self.viewers.close_viewer(id);
            self.shards.stop_account(id);
            self.hub.disconnect(id);

            {
                let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
                live.desired_running.insert(id.clone());
                live.sleep_grace_until.remove(id);
                if manual { live.manual_override.insert(id.clone()); } else { live.manual_override.remove(id); }
                let rt = live.runtimes.entry(id.clone()).or_default();
                rt.account_id = id.clone();
                if rt.char_name.is_empty() { rt.char_name = acc.last_char_name.clone(); }
                if rt.planet.is_empty() { rt.planet = acc.last_planet.clone(); }
                if rt.power == 0 { rt.power = acc.reached_power; }
                if rt.task_id == 0 { rt.task_id = acc.reached_task; rt.task_index = acc.reached_task_index; }
                rt.running = true;
                rt.connected = false;
                rt.sleeping = false;
                rt.next_wake_at = 0;
                rt.next_wake_slot.clear();
                rt.headless = !visible;
                rt.active_proxy = proxy_label;
                rt.fsm_state = "LOGIN".into();
                rt.status_text = if visible {
                    "Đang mở Client Grid (Win DT)...".into()
                } else {
                    "Đang chạy ngầm Rust Swarm (Win DT)...".into()
                };
                rt.started_at = now_unix_ms();
                rt.last_heartbeat = rt.started_at;
            }

            let res = if visible {
                let title = self.build_windt_window_title(&acc, &server.name, app_cfg.privacy_mode, false);
                let cspec = ClientLaunchSpec {
                    account: acc.clone(),
                    server,
                    profile: prof.clone(),
                    proxy_str,
                    proxy_type,
                    hub_port: self.hub.port(),
                    relay_port: 0,
                    clan_join_mode: String::new(),
                    window_title: title,
                    privacy_mode: app_cfg.privacy_mode,
                    eco_mode: "grid".into(),
                };
                let mgr_w = Arc::downgrade(self);
                let on_closed = Arc::new(move |aid: String, _pid: u32, _clean: bool| {
                    if let Some(m) = mgr_w.upgrade() {
                        m.handle_windt_exit(&aid, "Cửa sổ Win DT đã đóng");
                    }
                });
                self.viewers.open_client(&cspec, app_cfg.window_width, app_cfg.window_height, on_closed)
            } else {
                let spec = SwarmLaunchSpec {
                    account: acc.clone(),
                    server,
                    profile: prof.clone(),
                    proxy_str,
                    proxy_type,
                    hub_port: self.hub.port(),
                    clan_join_mode: String::new(),
                };
                self.shards.start_account(spec).await
            };

            if let Err(e) = res {
                self.add_log("ERROR", &acc.username, &format!("[Win DT] Mở tab lỗi: {}", e));
                let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
                live.desired_running.remove(id);
                if let Some(rt) = live.runtimes.get_mut(id) {
                    rt.running = false;
                    rt.fsm_state = "ERROR".into();
                    rt.status_text = e;
                }
            } else if visible {
                launched_visible += 1;
                if idx + 1 < ids.len() {
                    tokio::time::sleep(Duration::from_millis(120)).await;
                }
            }
        }
        if launched_visible > 0 && app_cfg.auto_arrange_grid {
            let mgr = self.clone();
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(900)).await;
                mgr.arrange_all_windows_opts(true);
            });
        }
        self.notify_ui();
    }

    pub async fn stop_windt_accounts(self: &Arc<Self>, ids: &[String]) {
        {
            let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            for id in ids {
                live.desired_running.remove(id);
                live.manual_override.remove(id);
                live.sleep_grace_until.remove(id);
                live.last_group_sig.remove(id);
                if let Some(rt) = live.runtimes.get_mut(id) {
                    rt.running = false;
                    rt.connected = false;
                    rt.sleeping = false;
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
        if self.viewers.focus_or_show(id) {
            return;
        }
        if self.shards.is_account_active(id) && self.hub.send_to(id, "open_live_relay", None) {
            return;
        }
        self.start_windt_accounts(&[id.to_string()], true).await;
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
            self.windt_state.lock().unwrap_or_else(|e| e.into_inner()).last_group_sig.clear();
        }
        self.tick_windt_group_farm();
    }

    pub fn validate_windt_hello(&self, account_id: &str, sig: &str) -> bool {
        if !layout::runtime_integrity_ok() || !sig.eq_ignore_ascii_case(&layout::compute_session_sig(account_id)) {
            return false;
        }
        let live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
        live.desired_running.contains(account_id) && self.store.get_windt_account_by_id(account_id).is_some()
    }

    pub fn handle_windt_hello(self: &Arc<Self>, account_id: &str, pid: u32) {
        let prof = self
            .store
            .get_windt_account_by_id(account_id)
            .map(|a| self.build_windt_farm_profile_for_account(&a))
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
        let _ = self.hub.send_to(account_id, "set_privacy", Some(serde_json::json!({ "enabled": cfg.privacy_mode })));
        self.tick_windt_group_farm();
        self.auto_arrange_if_enabled(false);
        self.notify_ui();
    }

    pub fn handle_windt_telemetry(self: &Arc<Self>, account_id: &str, t: TelemetryPayload) {
        let planet = match t.gender { 0 => "TĐ", 1 => "NM", 2 => "XD", _ => "" }.to_string();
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
            rt.task_id = t.task_id;
            rt.task_index = t.task_index;
            rt.task_title = t.task_title;
            rt.dhvt_in_ring = t.map_id == 51;
            rt.has_clan = t.has_clan;
            rt.clan_id = t.clan_id;
            rt.clan_name = t.clan_name;
            rt.gold = t.gold;
            rt.gem = t.gem;
            rt.gem_lock = t.gem_lock;
            rt.tdlt_minutes = t.tdlt_minutes;
            rt.has_tdlt_active = t.has_tdlt_active;
            rt.c_flag = t.c_flag;
            rt.skill_learn_label = t.skill_learn_label;
            rt.fsm_state = t.fsm_state.clone();
            rt.status_text = t.status_text;
            rt.last_heartbeat = now_unix_ms();
            if t.fsm_state == "DONE" {
                live.desired_running.remove(account_id);
                mark_done = true;
            }
        }
        if !t.char_name.is_empty() || t.power > 0 || t.task_id > 0 {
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
                    if t.power > a.reached_power { a.reached_power = t.power; dirty = true; }
                    if t.task_id > a.reached_task
                        || (t.task_id == a.reached_task && t.task_index > a.reached_task_index)
                    {
                        a.reached_task = t.task_id;
                        a.reached_task_index = t.task_index;
                        dirty = true;
                    }
                    if mark_done && !a.done {
                        let lbl = self.store.get_windt_config().stage_label();
                        a.done = true;
                        a.done_reason = format!("Hoàn thành {}", lbl);
                        dirty = true;
                    }
                    return dirty;
                }
                false
            });
        }
        self.tick_windt_group_farm();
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
                let (pow, tid) = {
                    let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
                    live.desired_running.remove(account_id);
                    let rt = live.runtimes.entry(account_id.to_string()).or_default();
                    rt.fsm_state = "DONE".into();
                    rt.status_text = e.message.clone();
                    (rt.power, rt.task_id)
                };
                self.add_log("LOOT", &uname, &format!("[Win DT] Xong mốc: {}", e.message));
                let _ = self.store.mutate_windt_accounts(|list| {
                    if let Some(a) = list.iter_mut().find(|x| x.id == account_id) {
                        a.done = true;
                        a.done_reason = e.message.clone();
                        if pow > a.reached_power { a.reached_power = pow; }
                        if tid > a.reached_task { a.reached_task = tid; }
                        return true;
                    }
                    false
                });
                let mgr = self.clone();
                let aid = account_id.to_string();
                tokio::spawn(async move {
                    tokio::time::sleep(Duration::from_millis(1200)).await;
                    mgr.stop_windt_accounts(&[aid]).await;
                });
                self.notify_ui();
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
            "quest_info" => {
                self.add_log("INFO", &uname, &format!("[Win DT] {}", e.message));
            }
            "maint_notice" | "stuck" => {
                self.add_log("WARN", &uname, &format!("[Win DT] {}", e.message));
            }
            "relay_ready" => {
                if let Ok(port) = e.message.trim().parse::<u16>() {
                    self.open_windt_live_relay(account_id, port);
                }
            }
            _ => {}
        }
    }

    fn open_windt_live_relay(self: &Arc<Self>, account_id: &str, relay_port: u16) {
        if relay_port == 0 || self.viewers.focus_or_show(account_id) {
            return;
        }
        let Some(mut acc) = self.store.get_windt_account_by_id(account_id) else { return };
        let Some(server) = self.store.get_server_by_id(&acc.server_id) else { return };
        let prof = self.build_windt_farm_profile_for_account(&acc);
        let cfg = self.store.get_settings();
        let title = self.build_windt_window_title(&acc, &server.name, cfg.privacy_mode, true);
        acc.password.clear();
        acc.password_enc.clear();
        let cspec = ClientLaunchSpec {
            account: acc,
            server,
            profile: prof,
            proxy_str: "home".into(),
            proxy_type: "direct".into(),
            hub_port: 0,
            relay_port,
            clan_join_mode: String::new(),
            window_title: title,
            privacy_mode: cfg.privacy_mode,
            eco_mode: "grid".into(),
        };
        let mgr_w = Arc::downgrade(self);
        let on_closed = Arc::new(move |aid: String, _pid: u32, _clean: bool| {
            if let Some(m) = mgr_w.upgrade() {
                if let Some(rt) = m.windt_state.lock().unwrap_or_else(|e| e.into_inner()).runtimes.get_mut(&aid) {
                    rt.headless = true;
                }
                m.notify_ui();
            }
        });
        let _ = self.viewers.open_client(&cspec, cfg.window_width, cfg.window_height, on_closed);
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
                if !matches!(rt.fsm_state.as_str(), "DONE" | "ERROR") {
                    rt.fsm_state = "IDLE".into();
                    rt.status_text = "Đã ngắt kết nối".into();
                }
            }
        }
        drop(live);
        self.notify_ui();
    }

    pub fn handle_windt_exit(&self, account_id: &str, reason: &str) {
        let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
        live.desired_running.remove(account_id);
        if let Some(rt) = live.runtimes.get_mut(account_id) {
            rt.running = false;
            rt.connected = false;
            if !matches!(rt.fsm_state.as_str(), "DONE" | "ERROR") {
                rt.fsm_state = "IDLE".into();
                rt.status_text = if reason.is_empty() { "Đã thoát".into() } else { reason.to_string() };
            }
        }
        drop(live);
        self.auto_arrange_if_enabled(true);
        self.notify_ui();
    }
}
