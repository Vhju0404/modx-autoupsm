use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::model::{now_unix_ms, null_default, Account, AppSettings, FarmProfile, ServerConfig};
use crate::proxy;
use crate::store::defaults::default_official_servers;
use crate::win32::{tray, util};
use super::{new_id, App};

#[derive(Deserialize, Default)]
pub struct BulkAddRequest {
    #[serde(default, deserialize_with = "null_default")]
    pub raw_text: String,
    #[serde(default, deserialize_with = "null_default")]
    pub tag: String,
    #[serde(default, deserialize_with = "null_default")]
    pub server_id: String,
    #[serde(default, deserialize_with = "null_default")]
    pub profile_id: String,
    #[serde(default, deserialize_with = "null_default")]
    pub map_id: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub zone_mode: String,
    #[serde(default, deserialize_with = "null_default")]
    pub zone_id: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub preferred_gender: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub proxy_id: String,
    #[serde(default, deserialize_with = "null_default")]
    pub custom_proxy: String,
}

#[derive(Serialize)]
pub struct BulkAddResult {
    pub added: usize,
    pub skipped: usize,
}

#[derive(Serialize)]
pub struct ProxyCheckResult {
    pub ok: bool,
    pub r#type: String,
    pub host: String,
    pub port: i32,
    pub username: String,
    pub normalized: String,
    pub ping_ms: i64,
    pub message: String,
}

#[derive(Deserialize, Default)]
pub struct BulkAssignRequest {
    #[serde(default, deserialize_with = "null_default")]
    pub ids: Vec<String>,
    #[serde(default, deserialize_with = "null_default")]
    pub set_tag: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub tag: String,
    #[serde(default, deserialize_with = "null_default")]
    pub set_server: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub server_id: String,
    #[serde(default, deserialize_with = "null_default")]
    pub set_profile: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub profile_id: String,
    #[serde(default, deserialize_with = "null_default")]
    pub set_gender: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub preferred_gender: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub set_map: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub map_id: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub set_zone: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub zone_mode: String,
    #[serde(default, deserialize_with = "null_default")]
    pub zone_id: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub set_proxy: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub proxy_id: String,
    #[serde(default, deserialize_with = "null_default")]
    pub custom_proxy: String,
    #[serde(default, deserialize_with = "null_default")]
    pub set_target_task: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub target_task_override: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub set_target_power: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub target_power_override: i64,
}

pub fn decode_arg<T: serde::de::DeserializeOwned + Default>(args: &[Value], idx: usize) -> Result<T, String> {
    let Some(v) = args.get(idx) else {
        return Ok(T::default());
    };
    if v.is_null() {
        return Ok(T::default());
    }
    serde_json::from_value::<T>(v.clone()).map_err(|e| format!("tham số #{} không hợp lệ: {}", idx + 1, e))
}

impl App {
    pub async fn dispatch_api(self: &Arc<Self>, method: &str, args: &[Value]) -> Result<Option<Value>, String> {
        match method {
            "GetBootstrap" => Ok(Some(serde_json::to_value(self.get_bootstrap()).map_err(|e| e.to_string())?)),
            "GetLiveSnapshot" => Ok(Some(serde_json::to_value(self.get_live_snapshot()).map_err(|e| e.to_string())?)),
            "GetAccessoryPanel" => Ok(Some(serde_json::to_value(self.mgr.get_accessory_panel_snapshot()).map_err(|e| e.to_string())?)),
            "SaveAccessoryConfig" => {
                let req: crate::model::SaveAccessoryConfigReq = decode_arg(args, 0)?;
                let snap = self.mgr.save_and_push_accessory_config(req.enabled, req.selected_ids)?;
                self.bump_and_emit_now();
                Ok(Some(serde_json::to_value(snap).map_err(|e| e.to_string())?))
            }
            "CheckProxyString" => {
                let raw: String = decode_arg(args, 0)?;
                let sv_id: String = decode_arg(args, 1)?;
                let res = self.api_check_proxy_string(&raw, &sv_id).await;
                Ok(Some(serde_json::to_value(res).map_err(|e| e.to_string())?))
            }
            "AddAccountsBulk" => {
                let req: BulkAddRequest = decode_arg(args, 0)?;
                let res = self.api_add_accounts_bulk(req)?;
                Ok(Some(serde_json::to_value(res).map_err(|e| e.to_string())?))
            }
            "UpdateAccount" => {
                let acc: Account = decode_arg(args, 0)?;
                self.api_update_account(acc)?;
                Ok(None)
            }
            "BulkAssignAccounts" => {
                let req: BulkAssignRequest = decode_arg(args, 0)?;
                self.api_bulk_assign_accounts(req)?;
                Ok(None)
            }
            "DeleteAccounts" => {
                let ids: Vec<String> = decode_arg(args, 0)?;
                self.mgr.purge_accounts(&ids).await;
                self.store.delete_accounts(&ids)?;
                self.bump_and_emit_now();
                Ok(None)
            }
            "ResetDoneAccounts" => {
                let ids: Vec<String> = decode_arg(args, 0)?;
                self.store.reset_accounts_done_batch(&ids)?;
                self.mgr.reset_circuit_breaker(&ids);
                self.bump_and_emit_now();
                Ok(None)
            }
            "DeleteProxies" => {
                let ids: Vec<String> = decode_arg(args, 0)?;
                let del: HashSet<&str> = ids.iter().map(|s| s.as_str()).collect();
                let kept = self.store.get_proxies().into_iter().filter(|p| !del.contains(p.id.as_str())).collect();
                self.store.save_proxies(kept)?;
                self.schedule_ui_emit();
                Ok(None)
            }
            "ExportAccountsText" => {
                let ids: Vec<String> = decode_arg(args, 0)?;
                let only_done: bool = decode_arg(args, 1)?;
                let inc_pass: bool = decode_arg(args, 2)?;
                Ok(Some(Value::String(self.api_export_accounts_text(&ids, only_done, inc_pass))))
            }
            "ToggleAutoRun" | "ToggleAutoRunWithMode" => {
                let on: bool = decode_arg(args, 0)?;
                let mode: String = decode_arg(args, 1)?;
                self.mgr.set_auto_running_with_mode(on, &mode);
                Ok(Some(Value::Bool(true)))
            }
            "StartSelected" => {
                let ids: Vec<String> = decode_arg(args, 0)?;
                self.mgr.reset_circuit_breaker(&ids);
                self.mgr.start_accounts(&ids).await;
                Ok(Some(Value::Bool(true)))
            }
            "StartHeadless" => {
                let ids: Vec<String> = decode_arg(args, 0)?;
                self.mgr.start_headless(&ids).await;
                Ok(Some(Value::Bool(true)))
            }
            "StartVisible" => {
                let ids: Vec<String> = decode_arg(args, 0)?;
                self.mgr.start_visible(&ids).await;
                Ok(Some(Value::Bool(true)))
            }
            "StopSelected" => {
                let ids: Vec<String> = decode_arg(args, 0)?;
                self.mgr.stop_accounts(&ids).await;
                Ok(Some(Value::Bool(true)))
            }
            "RestartSelected" => {
                let ids: Vec<String> = decode_arg(args, 0)?;
                self.mgr.restart_accounts(&ids).await;
                Ok(Some(Value::Bool(true)))
            }
            "StopAllTabs" => {
                self.mgr.set_auto_running_with_mode(false, "");
                self.mgr.stop_all_tabs().await;
                Ok(Some(Value::Bool(true)))
            }
            "SendHotCommand" => {
                let ids: Vec<String> = decode_arg(args, 0)?;
                let cmd: String = decode_arg(args, 1)?;
                let arg: String = decode_arg(args, 2)?;
                let n = self.api_send_hot_command(&ids, &cmd, &arg);
                Ok(Some(serde_json::json!(n)))
            }
            "PeekAccount" => {
                let id: String = decode_arg(args, 0)?;
                self.mgr.peek_account(&id).await;
                Ok(Some(Value::Bool(true)))
            }
            "SwitchAccountMode" => {
                let ids: Vec<String> = decode_arg(args, 0)?;
                let visible: bool = decode_arg(args, 1)?;
                self.mgr.switch_accounts_mode(&ids, visible).await;
                Ok(Some(Value::Bool(true)))
            }
            "FocusWindow" => {
                let id: String = decode_arg(args, 0)?;
                self.mgr.focus_account_window(&id);
                Ok(Some(Value::Bool(true)))
            }
            "ArrangeWindows" => {
                let mgr = self.mgr.clone();
                let _ = tokio::task::spawn_blocking(move || mgr.arrange_all_windows()).await;
                Ok(Some(Value::Bool(true)))
            }
            "SaveProfile" => {
                let mut prof: FarmProfile = decode_arg(args, 0)?;
                if prof.name.trim().is_empty() {
                    return Err("tên Profile không được rỗng".into());
                }
                if prof.id.trim().is_empty() {
                    prof.id = new_id("prof");
                }
                if prof.game_speed < 1.0 { prof.game_speed = 1.0; }
                if prof.target_fps < 6 { prof.target_fps = 12; }
                let saved = self.store.save_profile(prof)?;
                self.mgr.push_profile_update(&saved);
                if self.store.get_windt_config().share_drop_with_tab1 {
                    self.mgr.push_windt_config_update();
                }
                self.mgr.sync_clan_pipeline_to_connected_clones();
                self.bump_and_emit_now();
                Ok(Some(serde_json::to_value(saved).map_err(|e| e.to_string())?))
            }
            "DeleteProfile" => {
                let id: String = decode_arg(args, 0)?;
                if let Some(fb) = self.store.delete_profile(&id)? {
                    self.mgr.push_profile_update(&fb);
                }
                if self.store.get_windt_config().share_drop_with_tab1 {
                    self.mgr.push_windt_config_update();
                }
                self.bump_and_emit_now();
                Ok(None)
            }
            "ImportProxies" => {
                let raw: String = decode_arg(args, 0)?;
                let def_type: String = decode_arg(args, 1)?;
                let mut list = self.store.get_proxies();
                let mut seen: HashSet<String> = list.iter().map(|p| format!("{}:{}:{}", p.host, p.port, p.username)).collect();
                let mut added = 0usize;
                for line in raw.lines() {
                    if let Ok(mut p) = proxy::parse_line(line, &def_type) {
                        let k = format!("{}:{}:{}", p.host, p.port, p.username);
                        if seen.insert(k) {
                            p.id = new_id("prx");
                            list.push(p);
                            added += 1;
                        }
                    }
                }
                self.store.save_proxies(list)?;
                self.schedule_ui_emit();
                Ok(Some(serde_json::json!(added)))
            }
            "CheckAllProxies" => {
                let list = self.store.get_proxies();
                let sv = self.store.get_servers().into_iter().next();
                let (h, p) = sv.map(|s| (s.host, if s.port > 0 { s.port as u16 } else { 14445 })).unwrap_or(("dragon1.teamobi.com".into(), 14445));
                let updated = proxy::check_batch(list, h, p, 16).await;
                self.store.save_proxies(updated.clone())?;
                self.schedule_ui_emit();
                Ok(Some(serde_json::to_value(updated).map_err(|e| e.to_string())?))
            }
            "DeleteDeadProxies" => {
                let list = self.store.get_proxies();
                let before = list.len();
                let kept: Vec<_> = list.into_iter().filter(|p| p.status != "die").collect();
                let removed = before - kept.len();
                self.store.save_proxies(kept)?;
                self.schedule_ui_emit();
                Ok(Some(serde_json::json!(removed)))
            }
            "SaveServers" => {
                let mut list: Vec<ServerConfig> = decode_arg(args, 0)?;
                for s in list.iter_mut() {
                    if s.id.trim().is_empty() { s.id = new_id("sv"); }
                    if s.port <= 0 { s.port = 14445; }
                }
                self.store.save_servers(list)?;
                self.schedule_ui_emit();
                Ok(None)
            }
            "ResetDefaultServers" => {
                let defs = default_official_servers();
                self.store.save_servers(defs.clone())?;
                self.schedule_ui_emit();
                Ok(Some(serde_json::to_value(defs).map_err(|e| e.to_string())?))
            }
            "SaveSettings" => {
                let mut cfg: AppSettings = decode_arg(args, 0)?;
                let prev = self.store.get_settings();
                // Preserve global accessory selections managed via dedicated `SaveAccessoryConfig` API.
                cfg.accessories = prev.accessories.clone();
                self.store.save_settings(cfg)?;
                let saved = self.store.get_settings();
                if saved.window_width != prev.window_width || saved.window_height != prev.window_height {
                    let mgr = self.mgr.clone();
                    let (sw, sh) = (saved.window_width, saved.window_height);
                    let _ = tokio::task::spawn_blocking(move || mgr.resize_all_visible_windows(sw, sh)).await;
                }
                self.bump_and_emit_now();
                Ok(None)
            }
            "SetMaxTabs" => {
                let n: i32 = decode_arg(args, 0)?;
                let clamped = n.clamp(1, 2000);
                let mut cfg = self.store.get_settings();
                cfg.max_tabs = clamped;
                self.store.save_settings(cfg)?;
                self.mgr.on_max_tabs_changed();
                self.bump_and_emit_now();
                Ok(Some(serde_json::json!(clamped)))
            }
            "SetWindowSize" => {
                let w: i32 = decode_arg(args, 0)?;
                let h: i32 = decode_arg(args, 1)?;
                let cw = w.clamp(160, 1280);
                let ch = h.clamp(120, 768);
                let mut cfg = self.store.get_settings();
                cfg.window_width = cw;
                cfg.window_height = ch;
                self.store.save_settings(cfg)?;
                let mgr = self.mgr.clone();
                let _ = tokio::task::spawn_blocking(move || mgr.resize_all_visible_windows(cw, ch)).await;
                self.bump_and_emit_now();
                Ok(Some(Value::Bool(true)))
            }
            "TogglePrivacyMode" => {
                let on: bool = decode_arg(args, 0)?;
                let mut cfg = self.store.get_settings();
                cfg.privacy_mode = on;
                self.store.save_settings(cfg)?;
                let mgr = self.mgr.clone();
                let _ = tokio::task::spawn_blocking(move || mgr.set_privacy_mode(on)).await;
                Ok(None)
            }
            "TestTelegram" => {
                let mgr = self.mgr.clone();
                tokio::task::spawn_blocking(move || mgr.test_telegram())
                    .await
                    .map_err(|e| e.to_string())??;
                Ok(None)
            }
            "CheckCaptchaKey" => {
                let raw_url: String = decode_arg(args, 0)?;
                let api_key: String = decode_arg(args, 1)?;
                let res = self.mgr.check_captcha_key(raw_url, api_key).await;
                Ok(Some(serde_json::to_value(res).map_err(|e| e.to_string())?))
            }
            "ClearLogs" => {
                self.mgr.clear_logs();
                Ok(Some(Value::Bool(true)))
            }
            "ResumeMaintenanceNow" => {
                self.mgr.resume_after_maintenance(true).await;
                self.bump_and_emit_now();
                Ok(Some(Value::Bool(true)))
            }
            "OpenDataFolder" => {
                util::open_folder_explorer(self.store.data_dir());
                Ok(Some(Value::Bool(true)))
            }
            "CheckForUpdate" => {
                let force: bool = decode_arg(args, 0)?;
                if !force {
                    if let Some(cached) = self.cached_update.lock().unwrap_or_else(|e| e.into_inner()).clone() {
                        return Ok(Some(serde_json::to_value(cached).map_err(|e| e.to_string())?));
                    }
                }
                let base = self.base_dir.clone();
                let res = tokio::task::spawn_blocking(move || crate::updater::check_update_status(&base))
                    .await
                    .map_err(|e| e.to_string())?;
                *self.cached_update.lock().unwrap_or_else(|e| e.into_inner()) = Some(res.clone());
                Ok(Some(serde_json::to_value(res).map_err(|e| e.to_string())?))
            }
            "LaunchUpdater" => {
                let url: String = decode_arg(args, 0)?;
                let version: String = decode_arg(args, 1)?;
                self.mgr.set_auto_running_with_mode(false, "");
                self.mgr.stop_all_tabs().await;
                crate::updater::spawn_updater_detached(&self.base_dir, &url, &version)?;
                tokio::spawn(async move {
                    tokio::time::sleep(Duration::from_millis(180)).await;
                    tray::request_tray_quit();
                });
                Ok(Some(Value::Bool(true)))
            }
            "ShutdownApp" => {
                tokio::spawn(async move {
                    tokio::time::sleep(Duration::from_millis(150)).await;
                    tray::request_tray_quit();
                });
                Ok(Some(Value::Bool(true)))
            }
            _ => self.dispatch_v320_api(method, args).await,
        }
    }

    pub fn api_send_hot_command(self: &Arc<Self>, ids: &[String], cmd: &str, arg: &str) -> usize {
        let trimmed = arg.trim();
        let data = match cmd {
            "switch_zone" => trimmed.parse::<i32>().ok().map(|z| serde_json::json!({ "zone_id": z })),
            "set_eco_mode" if !trimmed.is_empty() => Some(serde_json::json!({ "mode": trimmed })),
            "set_flag" => trimmed.parse::<i32>().ok().map(|f| serde_json::json!({ "flag": f.clamp(0, 8) })),
            _ => None,
        };
        self.mgr.send_hot_command(ids, cmd, data)
    }

    async fn api_check_proxy_string(&self, raw: &str, sv_id: &str) -> ProxyCheckResult {
        if raw.trim().is_empty() {
            return ProxyCheckResult {
                ok: false,
                r#type: String::new(),
                host: String::new(),
                port: 0,
                username: String::new(),
                normalized: String::new(),
                ping_ms: 0,
                message: "Chưa nhập chuỗi proxy".into(),
            };
        }
        let sv = self.store.get_server_by_id(sv_id);
        let (host, port) = sv
            .map(|s| (s.host, if s.port > 0 { s.port as u16 } else { 14445 }))
            .unwrap_or(("dragon1.teamobi.com".into(), 14445));
        match proxy::check_one_auto(raw, &host, port, Duration::from_secs(5)).await {
            Ok((p, ok, ping, err)) => ProxyCheckResult {
                ok,
                r#type: p.r#type.clone(),
                host: p.host.clone(),
                port: p.port,
                username: p.username.clone(),
                normalized: proxy::normalize_raw(&p),
                ping_ms: ping,
                message: if ok {
                    format!("Proxy LIVE ({} · {}ms)", p.r#type.to_uppercase(), ping)
                } else {
                    err.unwrap_or_else(|| "Proxy không phản hồi".into())
                },
            },
            Err(e) => ProxyCheckResult {
                ok: false,
                r#type: String::new(),
                host: String::new(),
                port: 0,
                username: String::new(),
                normalized: String::new(),
                ping_ms: 0,
                message: e,
            },
        }
    }

    fn api_add_accounts_bulk(&self, req: BulkAddRequest) -> Result<BulkAddResult, String> {
        let def_prof = self.store.get_profile_by_id(&req.profile_id).map(|p| p.id).unwrap_or_default();
        let def_sv = self.store.get_server_by_id(&req.server_id).map(|s| s.id).unwrap_or_else(|| "sv1".into());
        let def_zm = if req.zone_mode.is_empty() { "profile".to_string() } else { req.zone_mode.clone() };

        let (def_proxy_id, def_custom_proxy) = if !req.custom_proxy.trim().is_empty() {
            let p = proxy::parse_line(&req.custom_proxy, "http")?;
            ("custom".to_string(), proxy::normalize_raw(&p))
        } else {
            let pid = if req.proxy_id.is_empty() { "auto".to_string() } else { req.proxy_id.clone() };
            (pid, String::new())
        };

        let mut accounts = self.store.get_accounts();
        let mut seen: HashSet<String> = accounts
            .iter()
            .map(|a| format!("{}@{}", a.username.to_lowercase(), a.server_id))
            .collect();
        let mut added = 0usize;
        let mut skipped = 0usize;
        let raw_clean = req.raw_text.trim_start_matches('\u{feff}').replace("\r\n", "\n");

        let servers = self.store.get_servers();
        for line in raw_clean.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some(parsed) = crate::account_parser::parse_account_line(line, &def_sv, &servers) else {
                skipped += 1;
                continue;
            };
            let user = parsed.username;
            let pass = parsed.password;
            let is_guest = parsed.is_guest_user;
            let sv_id = parsed.server_id;
            let map_id = parsed.map_id.unwrap_or(req.map_id);
            let (zone_mode, zone_id) = match parsed.zone_id {
                Some(z) => (if z > 0 { "fixed".into() } else { def_zm.clone() }, z),
                None => (def_zm.clone(), req.zone_id),
            };
            let tag = parsed.tag.unwrap_or_else(|| req.tag.clone());
            let (proxy_id, custom_proxy) = match parsed.custom_proxy {
                Some(cp) => ("custom".into(), cp),
                None => (def_proxy_id.clone(), def_custom_proxy.clone()),
            };

            let key = format!("{}@{}", user.to_lowercase(), sv_id);
            if !seen.insert(key) {
                skipped += 1;
                continue;
            }
            accounts.push(Account {
                id: new_id("acc"),
                tag,
                username: user,
                password: pass,
                server_id: sv_id,
                profile_id: def_prof.clone(),
                map_id,
                zone_mode,
                zone_id,
                preferred_gender: req.preferred_gender,
                proxy_id,
                custom_proxy,
                is_guest_user: is_guest,
                account_role: "clone".into(),
                created_at: now_unix_ms() + (added as i64),
                ..Default::default()
            });
            added += 1;
        }
        if added > 0 {
            self.store.save_accounts(accounts)?;
            self.bump_and_emit_now();
        }
        Ok(BulkAddResult { added, skipped })
    }

    fn api_update_account(self: &Arc<Self>, mut acc: Account) -> Result<(), String> {
        acc.username = acc.username.trim().to_string();
        if acc.username.is_empty() {
            return Err("tên tài khoản không được rỗng".into());
        }
        acc.is_guest_user = crate::account_parser::normalize_single_guest_flag(
            &acc.username,
            &acc.password,
            acc.is_guest_user,
        );
        if !acc.custom_proxy.trim().is_empty() {
            let p = proxy::parse_line(&acc.custom_proxy, "http")?;
            acc.custom_proxy = proxy::normalize_raw(&p);
            acc.proxy_id = "custom".into();
        } else if acc.proxy_id == "custom" {
            acc.proxy_id = "auto".into();
        }
        if let Some(p) = self.store.get_profile_by_id(&acc.profile_id) {
            acc.profile_id = p.id;
        }
        if let Some(s) = self.store.get_server_by_id(&acc.server_id) {
            acc.server_id = s.id;
        }
        if acc.zone_id < 0 { acc.zone_id = 0; }
        if acc.id.is_empty() {
            acc.id = new_id("acc");
            acc.created_at = now_unix_ms();
        }
        let old = self.store.get_account_by_id(&acc.id);
        if let Some(ref o) = old {
            if !o.username.eq_ignore_ascii_case(&acc.username) || o.server_id != acc.server_id {
                let _ = self.store.release_clones_from_clans(&[acc.id.clone()]);
                acc.assigned_clan_key.clear();
                acc.assigned_clan_name.clear();
                acc.assigned_clan_id = 0;
                acc.title_name.clear();
                acc.title_expiry_ms = 0;
                acc.reached_power = 0;
                acc.reached_task = 0;
                acc.done = false;
                acc.done_reason.clear();
            }
        }
        self.store.update_account(acc.clone())?;
        if let Some(o) = old {
            self.mgr.sync_account_updated(&o, &acc);
        }
        self.bump_and_emit_now();
        Ok(())
    }

    fn api_bulk_assign_accounts(self: &Arc<Self>, req: BulkAssignRequest) -> Result<(), String> {
        if req.ids.is_empty() {
            return Ok(());
        }
        let custom_norm = if req.set_proxy && !req.custom_proxy.trim().is_empty() {
            let p = proxy::parse_line(&req.custom_proxy, "http")?;
            Some(proxy::normalize_raw(&p))
        } else {
            None
        };
        let target_ids: HashSet<&str> = req.ids.iter().map(|s| s.as_str()).collect();
        let mut sv_changed_pairs: Vec<(Account, Account)> = Vec::new();
        let mut sv_changed_ids: Vec<String> = Vec::new();

        self.store.mutate_accounts(|accs| {
            let mut dirty = false;
            for a in accs.iter_mut() {
                if !target_ids.contains(a.id.as_str()) { continue; }
                let old = a.clone();
                if req.set_tag { a.tag = req.tag.clone(); dirty = true; }
                if req.set_server && !req.server_id.is_empty() && a.server_id != req.server_id {
                    a.server_id = req.server_id.clone();
                    a.title_name.clear();
                    a.title_expiry_ms = 0;
                    a.reached_power = 0;
                    a.reached_task = 0;
                    a.done = false;
                    a.done_reason.clear();
                    sv_changed_ids.push(a.id.clone());
                    sv_changed_pairs.push((old, a.clone()));
                    dirty = true;
                }
                if req.set_profile && !req.profile_id.is_empty() {
                    a.profile_id = req.profile_id.clone();
                    if !req.set_target_task { a.target_task_override = 0; }
                    dirty = true;
                }
                if req.set_gender { a.preferred_gender = req.preferred_gender; dirty = true; }
                if req.set_map { a.map_id = req.map_id; dirty = true; }
                if req.set_zone {
                    a.zone_mode = req.zone_mode.clone();
                    a.zone_id = req.zone_id.max(0);
                    dirty = true;
                }
                if req.set_proxy {
                    if let Some(ref cn) = custom_norm {
                        a.proxy_id = "custom".into();
                        a.custom_proxy = cn.clone();
                    } else if req.proxy_id == "custom" {
                        a.proxy_id = "auto".into();
                        a.custom_proxy.clear();
                    } else {
                        a.proxy_id = req.proxy_id.clone();
                        a.custom_proxy.clear();
                    }
                    dirty = true;
                }
                if req.set_target_task { a.target_task_override = req.target_task_override.max(0); dirty = true; }
                if req.set_target_power { a.target_power_override = req.target_power_override.max(0); dirty = true; }
            }
            dirty
        })?;

        if !sv_changed_ids.is_empty() {
            let _ = self.store.release_clones_from_clans(&sv_changed_ids);
            for (o, n) in sv_changed_pairs {
                self.mgr.sync_account_updated(&o, &n);
            }
        }
        self.mgr.sync_accounts_bulk_assigned(&req.ids);
        if req.set_profile {
            if let Some(prof) = self.store.get_profile_by_id(&req.profile_id) {
                self.mgr.push_profile_update(&prof);
            }
        }
        self.bump_and_emit_now();
        Ok(())
    }

    fn api_export_accounts_text(&self, ids: &[String], only_done: bool, inc_pass: bool) -> String {
        let rows = self.mgr.get_account_rows();
        let pass_map: HashMap<String, String> = self.store.get_accounts().into_iter().map(|a| (a.id, a.password)).collect();
        let filter: HashSet<&str> = ids.iter().map(|s| s.as_str()).collect();
        let mut out = String::new();
        for r in rows {
            if matches!(r.account.account_role.as_str(), "clan_leader" | "gold_mule") { continue; }
            if !filter.is_empty() && !filter.contains(r.account.id.as_str()) { continue; }
            if only_done && !r.account.done { continue; }
            let pow = r.runtime.power.max(r.account.reached_power);
            let tid = r.runtime.task_id.max(r.account.reached_task);
            let planet = if !r.runtime.planet.is_empty() { &r.runtime.planet } else { &r.account.last_planet };
            let tag = if r.account.done { "DA_XONG" } else { "DANG_UP" };
            if inc_pass {
                let pw = pass_map.get(&r.account.id).map(|s| s.as_str()).unwrap_or("");
                out.push_str(&format!("{}|{}|{}|{}|SM:{}|NV:{}|{}\n", r.account.username, pw, r.server_name, planet, pow, tid, tag));
            } else {
                out.push_str(&format!("{}|{}|{}|SM:{}|NV:{}|{}\n", r.account.username, r.server_name, planet, pow, tid, tag));
            }
        }
        out
    }

    pub fn normalize_server_token(&self, raw: &str, fallback: &str) -> String {
        let t = raw.trim().to_lowercase();
        if t.is_empty() {
            return fallback.to_string();
        }
        if let Ok(n) = t.parse::<i32>() {
            if (1..=15).contains(&n) {
                return format!("sv{}", n);
            }
        }
        match t.as_str() {
            "s1" | "super1" => return "super1".into(),
            "s2" | "super2" => return "super2".into(),
            "s3" | "super3" => return "super3".into(),
            "v2" | "vip2" => return "vip2".into(),
            "u1" | "universe1" => return "u1".into(),
            "naga" => return "naga".into(),
            _ => {}
        }
        let compact = t.replace(' ', "");
        if let Some(rest) = compact.strip_prefix("vutru").or_else(|| compact.strip_prefix("vũtrụ")) {
            if let Ok(n) = rest.parse::<i32>() {
                if (1..=15).contains(&n) {
                    return format!("sv{}", n);
                }
            }
        }
        let svs = self.store.get_servers();
        if let Some(found) = svs.iter().find(|s| s.id.eq_ignore_ascii_case(&t) || s.name.to_lowercase().replace(' ', "") == compact) {
            return found.id.clone();
        }
        t
    }
}
