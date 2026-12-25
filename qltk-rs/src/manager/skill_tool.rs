//! Isolated Manager & Auto-Rotation Supervisor for Zone 4 — Standalone Tab "📚 Auto Học Skill".
//! Session ID prefix: `skl_<id>`. ZERO mixing with Tab 1 or Win DT; supports timer-sleep wake-up!

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use crate::hub::{EventPayload, TelemetryPayload};
use crate::model::{
    now_unix_ms, Account, AccountRow, AccountRuntime, SkillToolSnapshot, SkillToolSummary,
};
use crate::shard_pool::SwarmLaunchSpec;
use crate::store::layout;
use crate::viewer_proc::ClientLaunchSpec;

use super::windt_auto::select_next_windt_rotation_batch;
use super::Manager;

pub const SKILL_PREFIX: &str = "skl_";

pub fn is_skill_session_id(account_id: &str) -> bool {
    account_id.starts_with(SKILL_PREFIX)
}

#[derive(Default)]
pub struct SkillToolLiveState {
    pub runtimes: HashMap<String, AccountRuntime>,
    pub desired_running: HashSet<String>,
    pub launching: HashSet<String>,
    pub manual_override: HashSet<String>,
    pub auto_running: bool,
    pub auto_run_mode: String,
}

impl Manager {
    pub fn get_skill_tool_snapshot(&self) -> SkillToolSnapshot {
        let cfg = self.store.get_skill_config();
        let accs = self.store.get_skill_accounts();
        let now = now_unix_ms();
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
        let live = self.skill_state.lock().unwrap_or_else(|e| e.into_inner());

        let mut sum = SkillToolSummary {
            total: accs.len(),
            auto_running: live.auto_running,
            auto_run_mode: live.auto_run_mode.clone(),
            max_tabs: cfg.max_tabs.clamp(1, 500),
            ..Default::default()
        };
        let rows: Vec<AccountRow> = accs
            .into_iter()
            .map(|mut a| {
                a.password.clear();
                a.password_enc.clear();
                let waiting_timer = !a.done && a.skill_learn_ready_at > now;
                let mut rt = live.runtimes.get(&a.id).cloned().unwrap_or_else(|| AccountRuntime {
                    account_id: a.id.clone(),
                    fsm_state: if a.done {
                        "DONE".into()
                    } else if waiting_timer {
                        "WAIT".into()
                    } else {
                        "IDLE".into()
                    },
                    status_text: if a.done {
                        a.done_reason.clone()
                    } else if waiting_timer {
                        let m = ((a.skill_learn_ready_at - now + 59_999) / 60_000).max(1);
                        format!("⏳ Đang chờ nhận {} (~{}p)", a.skill_learn_label, m)
                    } else if !a.done_reason.is_empty() {
                        a.done_reason.clone()
                    } else {
                        "Sẵn sàng học kỹ năng".into()
                    },
                    char_name: a.last_char_name.clone(),
                    planet: a.last_planet.clone(),
                    power: a.reached_power,
                    task_id: a.reached_task,
                    skill_learn_ready_at: a.skill_learn_ready_at,
                    skill_learn_label: a.skill_learn_label.clone(),
                    sleeping: waiting_timer,
                    next_wake_at: if waiting_timer { a.skill_learn_ready_at } else { 0 },
                    ..Default::default()
                });
                if a.done && !rt.running { rt.fsm_state = "DONE".into(); }
                if rt.running { sum.running += 1; }
                if rt.connected { sum.connected += 1; }
                if waiting_timer && !rt.running { sum.waiting_timer += 1; rt.sleeping = true; rt.next_wake_at = a.skill_learn_ready_at; }
                if a.done { sum.done += 1; }
                if rt.status_text.contains("Thiếu TN") || rt.status_text.contains("Thiếu SM") { sum.short_tn += 1; }
                if rt.fsm_state == "ERROR" { sum.error += 1; }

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
                    profile_name: "Auto Học Skill".into(),
                    proxy_label: plabel,
                    proxy_status: pstat,
                }
            })
            .collect();

        SkillToolSnapshot { config: cfg, rows, summary: sum }
    }

    pub async fn start_skill_accounts(self: &Arc<Self>, ids: &[String], visible: bool) {
        self.start_skill_accounts_ex(ids, visible, true).await;
    }

    pub async fn start_skill_accounts_ex(self: &Arc<Self>, ids: &[String], visible: bool, manual: bool) {
        self.clear_dynamic_maintenance();
        let scfg = self.store.get_skill_config();
        let prof = scfg.to_farm_profile();
        let app_cfg = self.store.get_settings();
        let max_tabs = scfg.max_tabs.clamp(1, 500) as usize;
        let mut launched_visible = 0usize;

        for (idx, id) in ids.iter().enumerate() {
            let Some(acc) = self.store.get_skill_account_by_id(id) else { continue };
            if acc.done { continue; }
            {
                let live = self.skill_state.lock().unwrap_or_else(|e| e.into_inner());
                if live.runtimes.get(id).map(|r| r.running).unwrap_or(false) { continue; }
                if live.runtimes.values().filter(|r| r.running).count() >= max_tabs { break; }
            }
            let Some(server) = self.store.get_server_by_id(&acc.server_id) else { continue };
            let (proxy_str, proxy_type, proxy_label) = self.resolve_proxy_for_account(&acc, &app_cfg);

            self.viewers.close_viewer(id);
            self.shards.stop_account(id);
            self.hub.disconnect(id);

            {
                let mut live = self.skill_state.lock().unwrap_or_else(|e| e.into_inner());
                live.desired_running.insert(id.clone());
                if manual { live.manual_override.insert(id.clone()); } else { live.manual_override.remove(id); }
                let rt = live.runtimes.entry(id.clone()).or_default();
                rt.account_id = id.clone();
                if rt.char_name.is_empty() { rt.char_name = acc.last_char_name.clone(); }
                if rt.planet.is_empty() { rt.planet = acc.last_planet.clone(); }
                if rt.power == 0 { rt.power = acc.reached_power; }
                if rt.task_id == 0 { rt.task_id = acc.reached_task; }
                rt.running = true;
                rt.connected = false;
                rt.sleeping = false;
                rt.headless = !visible;
                rt.active_proxy = proxy_label;
                rt.fsm_state = "LOGIN".into();
                rt.status_text = if visible { "Đang mở Client (Học Skill)...".into() } else { "Đang chạy ẩn Học Skill...".into() };
                rt.started_at = now_unix_ms();
                rt.last_heartbeat = rt.started_at;
            }

            let res = if visible {
                let title = self.build_skill_window_title(&acc, &server.name, app_cfg.privacy_mode, false);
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
                        m.handle_skill_exit(&aid, "Cửa sổ Học Skill đã đóng");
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
                self.add_log("ERROR", &acc.username, &format!("[Học Skill] Mở tab lỗi: {}", e));
                let mut live = self.skill_state.lock().unwrap_or_else(|e| e.into_inner());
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

    pub async fn stop_skill_accounts(self: &Arc<Self>, ids: &[String]) {
        {
            let mut live = self.skill_state.lock().unwrap_or_else(|e| e.into_inner());
            for id in ids {
                live.desired_running.remove(id);
                live.manual_override.remove(id);
                if let Some(rt) = live.runtimes.get_mut(id) {
                    rt.running = false;
                    rt.connected = false;
                    if !matches!(rt.fsm_state.as_str(), "DONE" | "ERROR" | "WAIT") {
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
        if closed_any { self.auto_arrange_if_enabled(true); }
        self.notify_ui();
    }

    pub async fn stop_all_skill_tool(self: &Arc<Self>) {
        {
            let mut live = self.skill_state.lock().unwrap_or_else(|e| e.into_inner());
            live.auto_running = false;
            live.auto_run_mode.clear();
            live.launching.clear();
        }
        let ids: Vec<String> = self.store.get_skill_accounts().into_iter().map(|a| a.id).collect();
        self.stop_skill_accounts(&ids).await;
    }

    pub async fn pause_skill_for_maintenance(self: &Arc<Self>, reason: &str) {
        let ids: Vec<String> = {
            let live = self.skill_state.lock().unwrap_or_else(|e| e.into_inner());
            live.runtimes
                .iter()
                .filter(|(_, r)| r.running)
                .map(|(id, _)| id.clone())
                .collect()
        };
        if ids.is_empty() { return; }
        self.stop_skill_accounts(&ids).await;
        let mut live = self.skill_state.lock().unwrap_or_else(|e| e.into_inner());
        for id in ids {
            if let Some(rt) = live.runtimes.get_mut(&id) {
                if !matches!(rt.fsm_state.as_str(), "DONE" | "ERROR" | "WAIT") {
                    rt.status_text = reason.to_string();
                }
            }
        }
    }

    pub fn set_skill_auto_running(&self, on: bool, mode: &str) {
        let clean = match mode.trim().to_ascii_lowercase().as_str() {
            "visible" => "visible",
            _ => "headless",
        };
        if on {
            self.clear_dynamic_maintenance();
            let mut cfg = self.store.get_skill_config();
            if !cfg.enabled {
                cfg.enabled = true;
                let _ = self.store.save_skill_config(cfg);
            }
        }
        {
            let mut live = self.skill_state.lock().unwrap_or_else(|e| e.into_inner());
            live.auto_running = on;
            live.auto_run_mode = if on { clean.to_string() } else { String::new() };
            if on { live.manual_override.clear(); }
        }
        self.add_log("INFO", "SkillTool", if on { "Bật Auto Xoay Vòng Học Skill" } else { "Tạm dừng Auto Học Skill" });
        self.notify_ui();
    }

    pub fn set_skill_max_tabs(&self, max_tabs: i32) -> Result<i32, String> {
        let mut cfg = self.store.get_skill_config();
        cfg.max_tabs = max_tabs.clamp(1, 500);
        let saved = self.store.save_skill_config(cfg)?;
        self.notify_ui();
        Ok(saved.max_tabs)
    }

    pub fn push_skill_config_update(&self) {
        let prof = self.store.get_skill_config().to_farm_profile();
        let Ok(pval) = serde_json::to_value(&prof) else { return };
        for acc in self.store.get_skill_accounts() {
            let _ = self.hub.send_to(&acc.id, "profile_update", Some(pval.clone()));
        }
    }

    pub async fn peek_skill_account(self: &Arc<Self>, id: &str) {
        if self.viewers.focus_or_show(id) { return; }
        if self.shards.is_account_active(id) && self.hub.send_to(id, "open_live_relay", None) { return; }
        self.start_skill_accounts(&[id.to_string()], true).await;
    }

    pub fn validate_skill_hello(&self, account_id: &str, sig: &str) -> bool {
        if !layout::runtime_integrity_ok() || !sig.eq_ignore_ascii_case(&layout::compute_session_sig(account_id)) {
            return false;
        }
        let live = self.skill_state.lock().unwrap_or_else(|e| e.into_inner());
        live.desired_running.contains(account_id) && self.store.get_skill_account_by_id(account_id).is_some()
    }

    pub fn handle_skill_hello(self: &Arc<Self>, account_id: &str, pid: u32) {
        let prof = self.store.get_skill_config().to_farm_profile();
        let cfg = self.store.get_settings();
        {
            let mut live = self.skill_state.lock().unwrap_or_else(|e| e.into_inner());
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
        if let Some(acc) = self.store.get_skill_account_by_id(account_id) {
            if acc.skill_learn_ready_at > 0 {
                let _ = self.hub.send_to(
                    account_id,
                    "skill_learn_sync",
                    Some(serde_json::json!({
                        "ready_at": acc.skill_learn_ready_at,
                        "label": acc.skill_learn_label,
                        "master_map": acc.skill_learn_master_map,
                        "master_npc": acc.skill_learn_master_npc,
                    })),
                );
            }
        }
        self.notify_ui();
    }

    pub fn handle_skill_telemetry(self: &Arc<Self>, account_id: &str, t: TelemetryPayload) {
        let planet = match t.gender { 0 => "TĐ", 1 => "NM", 2 => "XD", _ => "" }.to_string();
        {
            let mut live = self.skill_state.lock().unwrap_or_else(|e| e.into_inner());
            if !live.desired_running.contains(account_id) { return; }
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
            rt.power = t.power;
            rt.potential = t.potential;
            rt.task_id = t.task_id;
            rt.task_index = t.task_index;
            rt.skill_learn_ready_at = t.skill_learn_ready_at;
            rt.skill_learn_label = t.skill_learn_label.clone();
            rt.fsm_state = t.fsm_state;
            rt.status_text = t.status_text;
            rt.last_heartbeat = now_unix_ms();
        }
        if !t.char_name.is_empty() || t.power > 0 || t.skill_learn_ready_at > 0 {
            let _ = self.store.mutate_skill_accounts(|list| {
                if let Some(a) = list.iter_mut().find(|x| x.id == account_id) {
                    let mut dirty = false;
                    if !t.char_name.is_empty() && a.last_char_name != t.char_name { a.last_char_name = t.char_name.clone(); dirty = true; }
                    if !planet.is_empty() && a.last_planet != planet { a.last_planet = planet.clone(); dirty = true; }
                    if t.power > a.reached_power { a.reached_power = t.power; dirty = true; }
                    if t.task_id > a.reached_task { a.reached_task = t.task_id; dirty = true; }
                    if t.skill_learn_ready_at > 0 && t.skill_learn_ready_at != a.skill_learn_ready_at {
                        a.skill_learn_ready_at = t.skill_learn_ready_at;
                        a.skill_learn_label = t.skill_learn_label.clone();
                        dirty = true;
                    }
                    return dirty;
                }
                false
            });
        }
        self.notify_ui();
    }

    pub fn handle_skill_event(self: &Arc<Self>, account_id: &str, e: &EventPayload) {
        let uname = self.store.get_skill_account_by_id(account_id).map(|a| a.username).unwrap_or_else(|| account_id.to_string());
        match e.kind.as_str() {
            "skill_all_done" => {
                self.add_log("LOOT", &uname, &format!("[Học Skill] {}", e.message));
                let _ = self.store.mutate_skill_accounts(|list| {
                    if let Some(a) = list.iter_mut().find(|x| x.id == account_id) {
                        a.done = true;
                        a.done_reason = e.message.clone();
                        a.skill_learn_ready_at = 0;
                        a.skill_learn_label.clear();
                        return true;
                    }
                    false
                });
                {
                    let mut live = self.skill_state.lock().unwrap_or_else(|e| e.into_inner());
                    live.desired_running.remove(account_id);
                    if let Some(rt) = live.runtimes.get_mut(account_id) {
                        rt.fsm_state = "DONE".into();
                        rt.status_text = e.message.clone();
                    }
                }
                let mgr = self.clone();
                let aid = account_id.to_string();
                tokio::spawn(async move {
                    tokio::time::sleep(Duration::from_millis(800)).await;
                    mgr.stop_skill_accounts(&[aid]).await;
                });
                self.notify_ui();
            }
            "skill_timer_wait" => {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&e.message) {
                    let ready_at = v.get("ready_at").and_then(|x| x.as_i64()).unwrap_or(0);
                    let label = v.get("label").and_then(|x| x.as_str()).unwrap_or("Kỹ năng").to_string();
                    let mmap = v.get("master_map").and_then(|x| x.as_i64()).unwrap_or(-1) as i32;
                    let mnpc = v.get("master_npc").and_then(|x| x.as_i64()).unwrap_or(-1) as i32;
                    if ready_at > 0 {
                        let _ = self.store.mutate_skill_accounts(|list| {
                            if let Some(a) = list.iter_mut().find(|x| x.id == account_id) {
                                a.skill_learn_ready_at = ready_at;
                                a.skill_learn_label = label.clone();
                                a.skill_learn_master_map = mmap;
                                a.skill_learn_master_npc = mnpc;
                                return true;
                            }
                            false
                        });
                        let scfg = self.store.get_skill_config();
                        let rem_min = ((ready_at - now_unix_ms() + 59_999) / 60_000).max(1);
                        self.add_log("INFO", &uname, &format!("[Học Skill] Chờ nhận {} (~{}p)", label, rem_min));
                        let is_manual = self.skill_state.lock().unwrap_or_else(|e| e.into_inner()).manual_override.contains(account_id);
                        if scfg.sleep_during_timer && !is_manual {
                            let mgr = self.clone();
                            let aid = account_id.to_string();
                            let lbl_c = label.clone();
                            tokio::spawn(async move {
                                tokio::time::sleep(Duration::from_millis(1200)).await;
                                mgr.stop_skill_accounts(&[aid.clone()]).await;
                                let mut live = mgr.skill_state.lock().unwrap_or_else(|e| e.into_inner());
                                if let Some(rt) = live.runtimes.get_mut(&aid) {
                                    rt.sleeping = true;
                                    rt.next_wake_at = ready_at;
                                    rt.fsm_state = "WAIT".into();
                                    rt.status_text = format!("⏳ Ngủ chờ nhận {} (~{}p)", lbl_c, rem_min);
                                }
                                drop(live);
                                mgr.notify_ui();
                            });
                        }
                    }
                }
            }
            "skill_short_tn" | "skill_blocked" | "fatal_error" => {
                let is_err = e.kind == "fatal_error" || e.kind == "skill_blocked";
                self.add_log(if is_err { "ERROR" } else { "WARN" }, &uname, &format!("[Học Skill] {}", e.message));
                let _ = self.store.mutate_skill_accounts(|list| {
                    if let Some(a) = list.iter_mut().find(|x| x.id == account_id) {
                        a.done_reason = e.message.clone();
                        return true;
                    }
                    false
                });
                {
                    let mut live = self.skill_state.lock().unwrap_or_else(|e| e.into_inner());
                    live.desired_running.remove(account_id);
                    if let Some(rt) = live.runtimes.get_mut(account_id) {
                        rt.running = false;
                        rt.fsm_state = "ERROR".into();
                        rt.status_text = e.message.clone();
                        rt.last_error = e.message.clone();
                    }
                }
                let mgr = self.clone();
                let aid = account_id.to_string();
                tokio::spawn(async move { mgr.stop_skill_accounts(&[aid]).await; });
                self.notify_ui();
            }
            "login_heartbeat" => {
                let mut live = self.skill_state.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(rt) = live.runtimes.get_mut(account_id) {
                    rt.last_heartbeat = now_unix_ms();
                    rt.connected = true;
                    if !matches!(rt.fsm_state.as_str(), "DONE" | "ERROR") && !e.message.is_empty() {
                        rt.fsm_state = "LOGIN".into();
                        rt.status_text = e.message.clone();
                    }
                }
            }
            "quest_info" => self.add_log("INFO", &uname, &format!("[Học Skill] {}", e.message)),
            "relay_ready" => {
                if let Ok(port) = e.message.trim().parse::<u16>() {
                    self.open_skill_live_relay(account_id, port);
                }
            }
            _ => {}
        }
    }

    fn open_skill_live_relay(self: &Arc<Self>, account_id: &str, relay_port: u16) {
        if relay_port == 0 || self.viewers.focus_or_show(account_id) { return; }
        let Some(mut acc) = self.store.get_skill_account_by_id(account_id) else { return };
        let Some(server) = self.store.get_server_by_id(&acc.server_id) else { return };
        let prof = self.store.get_skill_config().to_farm_profile();
        let cfg = self.store.get_settings();
        let title = self.build_skill_window_title(&acc, &server.name, cfg.privacy_mode, true);
        acc.password.clear();
        acc.password_enc.clear();
        let cspec = ClientLaunchSpec {
            account: acc, server, profile: prof,
            proxy_str: "home".into(), proxy_type: "direct".into(),
            hub_port: 0, relay_port, clan_join_mode: String::new(),
            window_title: title, privacy_mode: cfg.privacy_mode, eco_mode: "grid".into(),
        };
        let mgr_w = Arc::downgrade(self);
        let on_closed = Arc::new(move |aid: String, _pid: u32, _clean: bool| {
            if let Some(m) = mgr_w.upgrade() {
                if let Some(rt) = m.skill_state.lock().unwrap_or_else(|e| e.into_inner()).runtimes.get_mut(&aid) {
                    rt.headless = true;
                }
                m.notify_ui();
            }
        });
        let _ = self.viewers.open_client(&cspec, cfg.window_width, cfg.window_height, on_closed);
    }

    pub fn build_skill_window_title(&self, acc: &Account, server_name: &str, privacy: bool, is_peek: bool) -> String {
        let label = if privacy { "Acc ***".to_string() } else { acc.username.clone() };
        let tag = if is_peek { "Skill [SOI]" } else { "Học Skill" };
        let stt = self.store.get_skill_accounts().iter().position(|a| a.id == acc.id).map(|i| i + 1);
        match stt {
            Some(n) => format!("{} | {} | {} | {}", n, label, server_name, tag),
            None => format!("{} | {} | {}", label, server_name, tag),
        }
    }

    pub fn handle_skill_disconnect(&self, account_id: &str) {
        let alive = self.shards.is_account_active(account_id) || self.viewers.is_open(account_id);
        let mut live = self.skill_state.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(rt) = live.runtimes.get_mut(account_id) {
            rt.connected = false;
            if !alive {
                rt.running = false;
                if !matches!(rt.fsm_state.as_str(), "DONE" | "ERROR" | "WAIT") {
                    rt.fsm_state = "IDLE".into();
                    rt.status_text = "Đã ngắt kết nối".into();
                }
            }
        }
        drop(live);
        self.notify_ui();
    }

    pub fn handle_skill_exit(&self, account_id: &str, reason: &str) {
        let mut live = self.skill_state.lock().unwrap_or_else(|e| e.into_inner());
        live.desired_running.remove(account_id);
        if let Some(rt) = live.runtimes.get_mut(account_id) {
            rt.running = false;
            rt.connected = false;
            if !matches!(rt.fsm_state.as_str(), "DONE" | "ERROR" | "WAIT") {
                rt.fsm_state = "IDLE".into();
                rt.status_text = if reason.is_empty() { "Đã thoát".into() } else { reason.to_string() };
            }
        }
        drop(live);
        self.auto_arrange_if_enabled(true);
        self.notify_ui();
    }

    pub async fn tick_skill_supervisor(self: &Arc<Self>) {
        let scfg = self.store.get_skill_config();
        let now = now_unix_ms();
        let valid_ids: HashSet<String> = self.store.get_skill_accounts().into_iter().map(|a| a.id).collect();
        let mut stale_ids: Vec<String> = Vec::new();
        let mut ui_dirty = false;
        {
            let mut live = self.skill_state.lock().unwrap_or_else(|e| e.into_inner());
            live.runtimes.retain(|k, _| valid_ids.contains(k));
            let keys: Vec<String> = live.runtimes.keys().cloned().collect();
            for id in keys {
                let alive = self.shards.is_account_active(&id) || self.viewers.is_open(&id);
                let is_launching = live.launching.contains(&id);
                let rt = live.runtimes.get_mut(&id).unwrap();
                if !rt.running { continue; }
                if !alive && !is_launching {
                    rt.running = false;
                    rt.connected = false;
                    if !matches!(rt.fsm_state.as_str(), "DONE" | "ERROR" | "WAIT") {
                        rt.fsm_state = "IDLE".into();
                        rt.status_text = "Tab Học Skill đã đóng".into();
                    }
                    ui_dirty = true;
                    continue;
                }
                if !rt.connected && rt.started_at > 0 && now - rt.started_at > 45_000 {
                    stale_ids.push(id);
                } else if rt.connected && rt.last_heartbeat > 0 && now - rt.last_heartbeat > 75_000 {
                    stale_ids.push(id);
                }
            }
        }
        if !stale_ids.is_empty() {
            self.stop_skill_accounts(&stale_ids).await;
            ui_dirty = true;
        }

        // Auto-rotation (skips accounts still waiting on skill-learn timer; automatically wakes when timer expires!)
        let (batch, visible) = {
            let mut live = self.skill_state.lock().unwrap_or_else(|e| e.into_inner());
            if !live.auto_running {
                (Vec::new(), false)
            } else {
                let accs: Vec<Account> = self
                    .store
                    .get_skill_accounts()
                    .into_iter()
                    .filter(|a| !(scfg.sleep_during_timer && a.skill_learn_ready_at > now))
                    .collect();
                let picks = select_next_windt_rotation_batch(
                    &accs,
                    &live.runtimes,
                    &live.launching,
                    scfg.max_tabs.clamp(1, 500) as usize,
                    6,
                );
                for id in &picks { live.launching.insert(id.clone()); }
                (picks, live.auto_run_mode == "visible")
            }
        };
        if !batch.is_empty() {
            let mgr = self.clone();
            tokio::spawn(async move {
                mgr.start_skill_accounts_ex(&batch, visible, false).await;
                let mut live = mgr.skill_state.lock().unwrap_or_else(|e| e.into_inner());
                for id in &batch { live.launching.remove(id); }
            });
            ui_dirty = true;
        }
        if ui_dirty { self.notify_ui(); }
    }
}
