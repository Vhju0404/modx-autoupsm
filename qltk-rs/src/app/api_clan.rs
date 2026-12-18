use std::collections::{HashMap, HashSet};
use std::fs;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::model::{now_unix_ms, null_default, Account, ClanPipelineConfig, ClanTarget};
use crate::proxy;
use crate::store::guest_user::AUTO_REG_PLACEHOLDER_NOTE;
use super::api_core::decode_arg;
use super::{new_id, App};

#[derive(Deserialize, Default)]
pub struct CreateAutoUserRequest {
    #[serde(default, deserialize_with = "null_default")]
    pub count: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub server_id: String,
    #[serde(default, deserialize_with = "null_default")]
    pub profile_id: String,
    #[serde(default, deserialize_with = "null_default")]
    pub target_task_override: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub target_power_override: i64,
    #[serde(default, deserialize_with = "null_default")]
    pub tag: String,
    #[serde(default, deserialize_with = "null_default")]
    pub preferred_gender: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub proxy_id: String,
    #[serde(default, deserialize_with = "null_default")]
    pub custom_proxy: String,
    #[serde(default, deserialize_with = "null_default")]
    pub start_mode: String,
    #[serde(default, deserialize_with = "null_default")]
    pub auto_start: bool,
}

#[derive(Serialize)]
pub struct CreateAutoUserResult {
    pub created: usize,
    pub account_ids: Vec<String>,
    pub started: bool,
    pub start_mode: String,
    pub message: String,
}

#[derive(Deserialize, Default)]
pub struct ExportGuestUsersRequest {
    #[serde(default, deserialize_with = "null_default")]
    pub format: String,
    #[serde(default, deserialize_with = "null_default")]
    pub ids: Vec<String>,
    #[serde(default, deserialize_with = "null_default")]
    pub only_done: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub only_guest: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub server_id: String,
    #[serde(default, deserialize_with = "null_default")]
    pub save_file: bool,
}

#[derive(Serialize)]
pub struct ExportGuestUsersResult {
    pub count: usize,
    pub content: String,
    pub file_name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub saved_path: String,
}

#[derive(Deserialize, Default)]
pub struct ImportClanLeadersRequest {
    #[serde(default, deserialize_with = "null_default")]
    pub raw_text: String,
    #[serde(default, deserialize_with = "null_default")]
    pub server_id: String,
    #[serde(default, deserialize_with = "null_default")]
    pub quota: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub proxy_id: String,
    #[serde(default, deserialize_with = "null_default")]
    pub custom_proxy: String,
    #[serde(default, deserialize_with = "null_default")]
    pub auto_probe: bool,
}

#[derive(Deserialize, Default)]
pub struct ImportManualClansRequest {
    #[serde(default, deserialize_with = "null_default")]
    pub raw_text: String,
    #[serde(default, deserialize_with = "null_default")]
    pub server_id: String,
    #[serde(default, deserialize_with = "null_default")]
    pub quota: i32,
}

#[derive(Serialize)]
pub struct ImportClansResult {
    pub added: usize,
    pub skipped: usize,
    pub clan_ids: Vec<String>,
}

#[derive(Deserialize, Default)]
pub struct AutoReplenishClanRequest {
    #[serde(default, deserialize_with = "null_default")]
    pub profile_id: String,
    #[serde(default, deserialize_with = "null_default")]
    pub preferred_gender: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub proxy_id: String,
    #[serde(default, deserialize_with = "null_default")]
    pub custom_proxy: String,
    #[serde(default, deserialize_with = "null_default")]
    pub start_mode: String,
}

#[derive(Serialize)]
pub struct AutoReplenishClanResult {
    pub created_total: usize,
    pub by_server: HashMap<String, usize>,
    pub message: String,
}

#[derive(Deserialize, Default)]
pub struct ImportGoldMulesRequest {
    #[serde(default, deserialize_with = "null_default")]
    pub raw_text: String,
    #[serde(default, deserialize_with = "null_default")]
    pub server_id: String,
    #[serde(default, deserialize_with = "null_default")]
    pub proxy_id: String,
    #[serde(default, deserialize_with = "null_default")]
    pub custom_proxy: String,
}

#[derive(Serialize)]
pub struct ImportGoldMulesResult {
    pub added: usize,
    pub skipped: usize,
}

impl App {
    pub async fn dispatch_clan_api(self: &Arc<Self>, method: &str, args: &[Value]) -> Result<Option<Value>, String> {
        match method {
            "CreateAutoUserSlots" => {
                let req: CreateAutoUserRequest = decode_arg(args, 0)?;
                let res = self.api_create_auto_user_slots(req).await?;
                Ok(Some(serde_json::to_value(res).map_err(|e| e.to_string())?))
            }
            "ExportGuestUsers" => {
                let req: ExportGuestUsersRequest = decode_arg(args, 0)?;
                let res = self.api_export_guest_users(req)?;
                Ok(Some(serde_json::to_value(res).map_err(|e| e.to_string())?))
            }
            "ImportClanLeaders" => {
                let req: ImportClanLeadersRequest = decode_arg(args, 0)?;
                let res = self.api_import_clan_leaders(req)?;
                Ok(Some(serde_json::to_value(res).map_err(|e| e.to_string())?))
            }
            "ImportManualClans" => {
                let req: ImportManualClansRequest = decode_arg(args, 0)?;
                let res = self.api_import_manual_clans(req)?;
                Ok(Some(serde_json::to_value(res).map_err(|e| e.to_string())?))
            }
            "DeleteClans" => {
                let ids: Vec<String> = decode_arg(args, 0)?;
                let leader_ids = self.store.delete_clans(&ids)?;
                if !leader_ids.is_empty() {
                    self.mgr.purge_accounts(&leader_ids).await;
                    let _ = self.store.delete_accounts(&leader_ids);
                }
                self.mgr.sync_clan_pipeline_to_connected_clones();
                self.bump_and_emit_now();
                Ok(None)
            }
            "ResetClans" => {
                let ids: Vec<String> = decode_arg(args, 0)?;
                let filter: HashSet<String> = ids.into_iter().collect();
                let mut reset_keys = HashSet::new();
                self.store.mutate_clans(|clans| {
                    let mut dirty = false;
                    for c in clans.iter_mut() {
                        if !filter.is_empty() && !filter.contains(&c.id) { continue; }
                        c.assigned_count = 0;
                        c.joined_count = 0;
                        c.joined_account_ids.clear();
                        c.error_msg.clear();
                        c.status = if c.mode == "leader_acc" && c.clan_name.is_empty() { "pending_probe" } else { "ready" }.into();
                        c.updated_at = now_unix_ms();
                        reset_keys.insert(c.id.clone());
                        dirty = true;
                    }
                    dirty
                })?;
                if !reset_keys.is_empty() {
                    self.store.mutate_accounts(|accs| {
                        let mut dirty = false;
                        for a in accs.iter_mut() {
                            if reset_keys.contains(&a.assigned_clan_key) {
                                a.assigned_clan_key.clear();
                                a.assigned_clan_name.clear();
                                a.assigned_clan_id = 0;
                                dirty = true;
                            }
                        }
                        dirty
                    })?;
                }
                self.mgr.sync_clan_pipeline_to_connected_clones();
                self.bump_and_emit_now();
                Ok(None)
            }
            "ProbeClanLeaders" => {
                let ids: Vec<String> = decode_arg(args, 0)?;
                let n = self.mgr.probe_clan_leaders(&ids);
                Ok(Some(serde_json::json!(n)))
            }
            "StartClanLeaders" => {
                let ids: Vec<String> = decode_arg(args, 0)?;
                let n = self.mgr.start_clan_leaders(&ids);
                Ok(Some(serde_json::json!(n)))
            }
            "StopClanLeaders" => {
                let ids: Vec<String> = decode_arg(args, 0)?;
                let n = self.mgr.stop_clan_leaders(&ids);
                Ok(Some(serde_json::json!(n)))
            }
            "SaveClanPipelineConfig" => {
                let cfg: ClanPipelineConfig = decode_arg(args, 0)?;
                self.store.save_clan_config(cfg)?;
                self.mgr.sync_clan_pipeline_to_connected_clones();
                self.bump_and_emit_now();
                Ok(None)
            }
            "ToggleClanPipeline" => {
                let on: bool = decode_arg(args, 0)?;
                let mut cfg = self.store.get_clan_config();
                cfg.enabled = on;
                self.store.save_clan_config(cfg)?;
                self.mgr.sync_clan_pipeline_to_connected_clones();
                self.bump_and_emit_now();
                Ok(None)
            }
            "AutoReplenishClanClones" => {
                let req: AutoReplenishClanRequest = decode_arg(args, 0)?;
                let res = self.api_auto_replenish_clan_clones(req).await?;
                Ok(Some(serde_json::to_value(res).map_err(|e| e.to_string())?))
            }
            "ImportGoldMules" => {
                let req: ImportGoldMulesRequest = decode_arg(args, 0)?;
                let res = self.api_import_gold_mules(req)?;
                Ok(Some(serde_json::to_value(res).map_err(|e| e.to_string())?))
            }
            "DeleteGoldMules" => {
                let ids: Vec<String> = decode_arg(args, 0)?;
                if !ids.is_empty() {
                    self.mgr.stop_accounts(&ids).await;
                    self.store.delete_accounts(&ids)?;
                    self.bump_and_emit_now();
                }
                Ok(None)
            }
            "StartGoldMules" => {
                let ids: Vec<String> = decode_arg(args, 0)?;
                let filter: HashSet<&str> = ids.iter().map(|s| s.as_str()).collect();
                let mules: Vec<String> = self
                    .store
                    .get_accounts()
                    .into_iter()
                    .filter(|a| a.account_role == "gold_mule" && (filter.is_empty() || filter.contains(a.id.as_str())))
                    .map(|a| a.id)
                    .collect();
                let n = mules.len();
                for mid in mules {
                    let mgr = self.mgr.clone();
                    tokio::spawn(async move { let _ = mgr.start_one_internal(&mid, None, false).await; });
                }
                Ok(Some(serde_json::json!(n)))
            }
            "StopGoldMules" => {
                let ids: Vec<String> = decode_arg(args, 0)?;
                let filter: HashSet<&str> = ids.iter().map(|s| s.as_str()).collect();
                let mules: Vec<String> = self
                    .store
                    .get_accounts()
                    .into_iter()
                    .filter(|a| a.account_role == "gold_mule" && (filter.is_empty() || filter.contains(a.id.as_str())))
                    .map(|a| a.id)
                    .collect();
                let n = mules.len();
                if !mules.is_empty() {
                    self.mgr.stop_accounts(&mules).await;
                }
                Ok(Some(serde_json::json!(n)))
            }
            _ => Err(format!("không tìm thấy API: {}", method)),
        }
    }

    async fn api_create_auto_user_slots(self: &Arc<Self>, req: CreateAutoUserRequest) -> Result<CreateAutoUserResult, String> {
        let count = req.count.clamp(1, 500) as usize;
        let sv = self.store.get_server_by_id(&req.server_id).ok_or("chưa cấu hình máy chủ")?;
        let prof = self.store.get_profile_by_id(&req.profile_id).ok_or("chưa cấu hình Profile")?;
        let t_task = req.target_task_override.max(0);
        let t_pow = req.target_power_override.max(0);
        let gender = if (-1..=2).contains(&req.preferred_gender) { req.preferred_gender } else { -1 };

        let mut custom_proxies = Vec::new();
        for line in req.custom_proxy.lines() {
            let t = line.trim();
            if t.is_empty() || t.starts_with('#') { continue; }
            let p = proxy::parse_line(t, "http")?;
            custom_proxies.push(proxy::normalize_raw(&p));
        }

        let tag = if !req.tag.trim().is_empty() {
            req.tag.trim().to_string()
        } else if t_task > 0 {
            format!("User-NV{}", t_task)
        } else {
            "AutoUser".into()
        };

        let mut accounts = self.store.get_accounts();
        let mut created_ids = Vec::with_capacity(count);
        let now = now_unix_ms();

        for i in 0..count {
            let id = new_id("acc");
            let tail = &id[id.len().saturating_sub(4)..];
            let uname = format!("AUTO_REG_{:03}_{}", i + 1, tail);
            let (pid, cprx) = if !custom_proxies.is_empty() {
                ("custom".into(), custom_proxies[i % custom_proxies.len()].clone())
            } else {
                (if req.proxy_id.is_empty() { "auto".into() } else { req.proxy_id.clone() }, String::new())
            };
            created_ids.push(id.clone());
            accounts.push(Account {
                id,
                tag: tag.clone(),
                username: uname,
                password: String::new(),
                server_id: sv.id.clone(),
                profile_id: prof.id.clone(),
                map_id: -1,
                zone_mode: "profile".into(),
                zone_id: 0,
                preferred_gender: gender,
                proxy_id: pid,
                custom_proxy: cprx,
                is_guest_user: true,
                pending_reg: true,
                target_task_override: t_task,
                target_power_override: t_pow,
                account_role: "clone".into(),
                note: AUTO_REG_PLACEHOLDER_NOTE.into(),
                created_at: now + (i as i64),
                ..Default::default()
            });
        }
        self.store.save_accounts(accounts)?;
        self.bump_and_emit_now();

        let eff_mode = if !req.start_mode.trim().is_empty() {
            req.start_mode.trim().to_ascii_lowercase()
        } else if req.auto_start {
            "headless".into()
        } else {
            "none".into()
        };
        let mut started = false;
        match eff_mode.as_str() {
            "headless" => {
                self.mgr.start_headless(&created_ids).await;
                started = true;
            }
            "visible" => {
                self.mgr.start_visible(&created_ids).await;
                started = true;
            }
            "profile" => {
                self.mgr.reset_circuit_breaker(&created_ids);
                self.mgr.start_accounts(&created_ids).await;
                started = true;
            }
            _ => {}
        }
        Ok(CreateAutoUserResult {
            created: created_ids.len(),
            account_ids: created_ids,
            started,
            start_mode: eff_mode,
            message: format!("Đã tạo {} slot Auto-Reg User trên {}", count, sv.name),
        })
    }

    fn api_export_guest_users(&self, req: ExportGuestUsersRequest) -> Result<ExportGuestUsersResult, String> {
        let fmt = if req.format.trim().is_empty() { "std_pipe" } else { req.format.trim() };
        let filter: HashSet<&str> = req.ids.iter().map(|s| s.as_str()).collect();
        let servers: HashMap<String, crate::model::ServerConfig> = self.store.get_servers().into_iter().map(|s| (s.id.clone(), s)).collect();
        let rows = self.mgr.get_account_rows();

        let mut matched = Vec::new();
        for r in rows {
            if r.account.account_role == "clan_leader" || r.account.pending_reg { continue; }
            if !filter.is_empty() && !filter.contains(r.account.id.as_str()) { continue; }
            if req.only_guest && !(r.account.is_guest_user || r.account.username.to_ascii_lowercase().starts_with("user")) {
                continue;
            }
            if req.only_done && !r.account.done { continue; }
            if !req.server_id.is_empty() && r.account.server_id != req.server_id { continue; }
            matched.push(r);
        }

        let count = matched.len();
        let content = if fmt == "json" {
            let items: Vec<Value> = matched
                .iter()
                .map(|r| {
                    let sv = servers.get(&r.account.server_id);
                    let pow = r.runtime.power.max(r.account.reached_power);
                    let tid = r.runtime.task_id.max(r.account.reached_task);
                    let cname = if !r.runtime.char_name.is_empty() { &r.runtime.char_name } else { &r.account.last_char_name };
                    let planet = if !r.runtime.planet.is_empty() { &r.runtime.planet } else { &r.account.last_planet };
                    serde_json::json!({
                        "username": r.account.username,
                        "password": "",
                        "login_type": if r.account.is_guest_user { 1 } else { 0 },
                        "server_id": r.account.server_id,
                        "server_name": r.server_name,
                        "host": sv.map(|s| s.host.as_str()).unwrap_or(""),
                        "port": sv.map(|s| s.port).unwrap_or(14445),
                        "char_name": cname,
                        "planet": planet,
                        "task_id": tid,
                        "power": pow,
                        "done": r.account.done,
                        "tag": r.account.tag,
                    })
                })
                .collect();
            serde_json::to_string_pretty(&items).unwrap_or_else(|_| "[]".into())
        } else {
            let mut s = String::new();
            for r in &matched {
                match fmt {
                    "user_only" => s.push_str(&format!("{}\n", r.account.username)),
                    "full_pipe" => {
                        let pow = r.runtime.power.max(r.account.reached_power);
                        let tid = r.runtime.task_id.max(r.account.reached_task);
                        let cname = if !r.runtime.char_name.is_empty() { &r.runtime.char_name } else { &r.account.last_char_name };
                        let planet = if !r.runtime.planet.is_empty() { &r.runtime.planet } else { &r.account.last_planet };
                        let tag = if r.account.done { "DA_XONG" } else { "DANG_UP" };
                        s.push_str(&format!("{}||{}|{}|{}|NV:{}|SM:{}|{}\n", r.account.username, r.account.server_id, cname, planet, tid, pow, tag));
                    }
                    _ => s.push_str(&format!("{}||{} \n", r.account.username, r.account.server_id).replace(" \n", "\n")),
                }
            }
            s
        };

        let ts = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let ext = if fmt == "json" { "json" } else { "txt" };
        let file_name = format!("nro_users_{}_{}.{}", fmt, ts, ext);
        let mut saved_path = String::new();
        if req.save_file {
            let exp_dir = self.store.data_dir().join("exports");
            let _ = fs::create_dir_all(&exp_dir);
            let full = exp_dir.join(&file_name);
            fs::write(&full, &content).map_err(|e| format!("lưu file xuất lỗi: {}", e))?;
            saved_path = full.to_string_lossy().to_string();
        }
        Ok(ExportGuestUsersResult { count, content, file_name, saved_path })
    }

    fn api_import_clan_leaders(self: &Arc<Self>, req: ImportClanLeadersRequest) -> Result<ImportClansResult, String> {
        let cfg = self.store.get_clan_config();
        let def_quota = if req.quota > 0 { req.quota } else { cfg.clones_per_clan };
        let def_prof = self.store.get_profile_by_id("prof_moc2_clan").map(|p| p.id).unwrap_or_default();
        let def_sv = self.store.get_server_by_id(&req.server_id).map(|s| s.id).unwrap_or_else(|| "sv1".into());
        let (pid, cprx) = if !req.custom_proxy.trim().is_empty() {
            let p = proxy::parse_line(&req.custom_proxy, "http")?;
            ("custom".to_string(), proxy::normalize_raw(&p))
        } else {
            (if req.proxy_id.is_empty() { "auto".into() } else { req.proxy_id.clone() }, String::new())
        };

        let mut accounts = self.store.get_accounts();
        let mut clans = self.store.get_clans();
        let mut seen: HashSet<String> = clans
            .iter()
            .filter(|c| !c.leader_username.is_empty())
            .map(|c| format!("{}@{}", c.leader_username.to_lowercase(), c.server_id))
            .collect();
        let mut added = 0usize;
        let mut skipped = 0usize;
        let mut clan_ids = Vec::new();

        for line in req.raw_text.replace("\r\n", "\n").lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') { continue; }
            let sep = if line.contains('|') { '|' } else if line.contains('\t') { '\t' } else if line.contains(':') { ':' } else { ',' };
            let parts: Vec<&str> = line.split(sep).map(|s| s.trim()).collect();
            if parts.len() < 2 || parts[0].is_empty() { skipped += 1; continue; }
            let user = parts[0];
            let pass = parts[1];
            let is_guest = pass.is_empty() && user.to_ascii_lowercase().starts_with("user");
            if pass.is_empty() && !is_guest { skipped += 1; continue; }
            let sv_id = parts.get(2).filter(|s| !s.is_empty()).map(|s| self.normalize_server_token(s, &def_sv)).unwrap_or_else(|| def_sv.clone());
            let quota = parts.get(3).and_then(|s| s.parse::<i32>().ok()).filter(|&q| q > 0).unwrap_or(def_quota);
            let key = format!("{}@{}", user.to_lowercase(), sv_id);
            if !seen.insert(key) { skipped += 1; continue; }

            let ldr_id = new_id("ldr");
            let cid = new_id("clan");
            accounts.push(Account {
                id: ldr_id.clone(),
                tag: "Chủ Bang".into(),
                username: user.to_string(),
                password: pass.to_string(),
                server_id: sv_id.clone(),
                profile_id: def_prof.clone(),
                map_id: -1,
                zone_mode: "profile".into(),
                preferred_gender: -1,
                proxy_id: pid.clone(),
                custom_proxy: cprx.clone(),
                is_guest_user: is_guest,
                account_role: "clan_leader".into(),
                note: "Chủ Bang (chỉ đọc bang & duyệt đơn)".into(),
                created_at: now_unix_ms(),
                ..Default::default()
            });
            clans.push(ClanTarget {
                id: cid.clone(),
                mode: "leader_acc".into(),
                server_id: sv_id,
                leader_account_id: ldr_id,
                leader_username: user.to_string(),
                quota,
                status: "pending_probe".into(),
                updated_at: now_unix_ms(),
                ..Default::default()
            });
            clan_ids.push(cid);
            added += 1;
        }
        if added > 0 {
            self.store.save_accounts(accounts)?;
            self.store.save_clans(clans)?;
            if req.auto_probe {
                self.mgr.probe_clan_leaders(&clan_ids);
            }
            self.bump_and_emit_now();
        }
        Ok(ImportClansResult { added, skipped, clan_ids })
    }

    fn api_import_manual_clans(self: &Arc<Self>, req: ImportManualClansRequest) -> Result<ImportClansResult, String> {
        let cfg = self.store.get_clan_config();
        let def_quota = if req.quota > 0 { req.quota } else { cfg.clones_per_clan };
        let def_sv = self.store.get_server_by_id(&req.server_id).map(|s| s.id).unwrap_or_else(|| "sv1".into());
        let mut clans = self.store.get_clans();
        let mut seen: HashSet<String> = clans
            .iter()
            .map(|c| format!("{}@{}", c.clan_name.trim().to_lowercase(), c.server_id))
            .collect();
        let mut added = 0usize;
        let mut skipped = 0usize;
        let mut clan_ids = Vec::new();
        for line in req.raw_text.replace("\r\n", "\n").lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') { continue; }
            let parts: Vec<&str> = line.split('|').map(|s| s.trim()).collect();
            let name = parts.first().copied().unwrap_or("");
            if name.is_empty() { skipped += 1; continue; }
            let sv_id = parts.get(1).filter(|s| !s.is_empty()).map(|s| self.normalize_server_token(s, &def_sv)).unwrap_or_else(|| def_sv.clone());
            let quota = parts.get(2).and_then(|s| s.parse::<i32>().ok()).filter(|&q| q > 0).unwrap_or(def_quota);
            let key = format!("{}@{}", name.to_lowercase(), sv_id);
            if !seen.insert(key) { skipped += 1; continue; }
            let cid = new_id("clan");
            clans.push(ClanTarget {
                id: cid.clone(),
                mode: "manual_name".into(),
                server_id: sv_id,
                clan_name: name.to_string(),
                quota,
                status: "ready".into(),
                updated_at: now_unix_ms(),
                ..Default::default()
            });
            clan_ids.push(cid);
            added += 1;
        }
        if added > 0 {
            self.store.save_clans(clans)?;
            let mgr = self.mgr.clone();
            tokio::spawn(async move { mgr.coordinate_clan_pool_now().await; });
            self.bump_and_emit_now();
        }
        Ok(ImportClansResult { added, skipped, clan_ids })
    }

    async fn api_auto_replenish_clan_clones(self: &Arc<Self>, req: AutoReplenishClanRequest) -> Result<AutoReplenishClanResult, String> {
        let clans = self.store.get_clans();
        let cfg = self.store.get_clan_config();
        let accs = self.store.get_accounts();

        let mut need_by_sv: HashMap<String, i32> = HashMap::new();
        for c in &clans {
            if matches!(c.status.as_str(), "done" | "full" | "error") { continue; }
            let q = if c.quota > 0 { c.quota } else { cfg.clones_per_clan };
            let rem = (q - c.assigned_count).max(0);
            if rem > 0 {
                *need_by_sv.entry(c.server_id.clone()).or_insert(0) += rem;
            }
        }
        for a in &accs {
            if a.account_role == "clan_leader" || a.done || !a.assigned_clan_key.is_empty() { continue; }
            if let Some(n) = need_by_sv.get_mut(&a.server_id) {
                *n = (*n - 1).max(0);
            }
        }

        let prof_id = if req.profile_id.is_empty() { "prof_moc2_clan".into() } else { req.profile_id };
        let start_mode = if req.start_mode.is_empty() { "headless".into() } else { req.start_mode };
        let mut by_server = HashMap::new();
        let mut created_total = 0usize;

        for (sv, need) in need_by_sv {
            if need <= 0 { continue; }
            let r = self
                .api_create_auto_user_slots(CreateAutoUserRequest {
                    count: need,
                    server_id: sv.clone(),
                    profile_id: prof_id.clone(),
                    target_task_override: 12,
                    target_power_override: 0,
                    tag: "Clan-NV12".into(),
                    preferred_gender: req.preferred_gender,
                    proxy_id: req.proxy_id.clone(),
                    custom_proxy: req.custom_proxy.clone(),
                    start_mode: start_mode.clone(),
                    auto_start: start_mode != "none",
                })
                .await?;
            created_total += r.created;
            by_server.insert(sv, r.created);
        }
        if created_total > 0 && !cfg.enabled {
            let mut ncfg = cfg;
            ncfg.enabled = true;
            let _ = self.store.save_clan_config(ncfg);
        }
        self.bump_and_emit_now();
        Ok(AutoReplenishClanResult {
            created_total,
            by_server,
            message: format!("Đã bù thêm {} acc clone cho dây chuyền Bang", created_total),
        })
    }

    fn api_import_gold_mules(&self, req: ImportGoldMulesRequest) -> Result<ImportGoldMulesResult, String> {
        let def_prof = self.store.get_profile_by_id("prof_moc2_clan").map(|p| p.id).unwrap_or_default();
        let def_sv = self.store.get_server_by_id(&req.server_id).map(|s| s.id).unwrap_or_else(|| "sv1".into());
        let (pid, cprx) = if !req.custom_proxy.trim().is_empty() {
            let p = proxy::parse_line(&req.custom_proxy, "http")?;
            ("custom".to_string(), proxy::normalize_raw(&p))
        } else {
            (if req.proxy_id.is_empty() { "auto".into() } else { req.proxy_id.clone() }, String::new())
        };
        let mut accounts = self.store.get_accounts();
        let mut seen: HashSet<String> = accounts
            .iter()
            .filter(|a| a.account_role == "gold_mule")
            .map(|a| format!("{}@{}", a.username.to_lowercase(), a.server_id))
            .collect();
        let mut added = 0usize;
        let mut skipped = 0usize;
        for line in req.raw_text.replace("\r\n", "\n").lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') { continue; }
            let sep = if line.contains('|') { '|' } else if line.contains('\t') { '\t' } else if line.contains(':') { ':' } else { ',' };
            let parts: Vec<&str> = line.split(sep).map(|s| s.trim()).collect();
            if parts.len() < 2 || parts[0].is_empty() { skipped += 1; continue; }
            let user = parts[0];
            let pass = parts[1];
            let is_guest = pass.is_empty() && user.to_ascii_lowercase().starts_with("user");
            if pass.is_empty() && !is_guest { skipped += 1; continue; }
            let sv_id = parts.get(2).filter(|s| !s.is_empty()).map(|s| self.normalize_server_token(s, &def_sv)).unwrap_or_else(|| def_sv.clone());
            let key = format!("{}@{}", user.to_lowercase(), sv_id);
            if !seen.insert(key) { skipped += 1; continue; }
            accounts.push(Account {
                id: new_id("gold"),
                tag: "Nhả Vàng".into(),
                username: user.to_string(),
                password: pass.to_string(),
                server_id: sv_id,
                profile_id: def_prof.clone(),
                map_id: -1,
                zone_mode: "profile".into(),
                preferred_gender: -1,
                proxy_id: pid.clone(),
                custom_proxy: cprx.clone(),
                is_guest_user: is_guest,
                account_role: "gold_mule".into(),
                note: "Acc phụ Nhả Vàng tạo Bang (chết về nhà chờ acc kia nhặt)".into(),
                created_at: now_unix_ms(),
                ..Default::default()
            });
            added += 1;
        }
        if added > 0 {
            self.store.save_accounts(accounts)?;
            self.bump_and_emit_now();
        }
        Ok(ImportGoldMulesResult { added, skipped })
    }
}
