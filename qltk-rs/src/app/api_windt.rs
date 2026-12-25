//! Isolated RPC handlers for Zone 2 ("Tự Tham Gia Bang") and Zone 3 ("🏆 Setup Tới Win DT").

use std::collections::HashSet;
use std::sync::Arc;

use serde::Deserialize;
use serde_json::Value;

use crate::account_parser::{normalize_single_guest_flag, parse_account_line};
use crate::model::{
    now_unix_ms, null_default, Account, ClanJoinConfig, ClanJoinLeader, ClanJoinMember, WinDtConfig,
};
use crate::proxy;

use super::api_core::{decode_arg, BulkAddResult};
use super::{new_id, App};

#[derive(Deserialize, Default)]
pub struct BulkClanJoinAddReq {
    #[serde(default, deserialize_with = "null_default")]
    pub raw_text: String,
    #[serde(default, deserialize_with = "null_default")]
    pub server_id: String,
    #[serde(default, deserialize_with = "null_default")]
    pub proxy_id: String,
    #[serde(default, deserialize_with = "null_default")]
    pub custom_proxy: String,
    #[serde(default, deserialize_with = "null_default")]
    pub quota: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub preferred_leader_id: String,
}

#[derive(Deserialize, Default)]
pub struct BulkWinDtAddReq {
    #[serde(default, deserialize_with = "null_default")]
    pub raw_text: String,
    #[serde(default, deserialize_with = "null_default")]
    pub tag: String,
    #[serde(default, deserialize_with = "null_default")]
    pub server_id: String,
    #[serde(default, deserialize_with = "null_default")]
    pub proxy_id: String,
    #[serde(default, deserialize_with = "null_default")]
    pub custom_proxy: String,
}

impl App {
    pub async fn dispatch_v320_api(
        self: &Arc<Self>,
        method: &str,
        args: &[Value],
    ) -> Result<Option<Value>, String> {
        match method {
            // === Zone 2: Tự Tham Gia Bang ===
            "GetClanJoinSnapshot" => Ok(Some(
                serde_json::to_value(self.mgr.get_clan_join_snapshot()).map_err(|e| e.to_string())?,
            )),
            "SaveClanJoinConfig" => {
                let cfg: ClanJoinConfig = decode_arg(args, 0)?;
                let saved = self.store.save_cj_config(cfg)?;
                self.bump_and_emit_now();
                Ok(Some(serde_json::to_value(saved).map_err(|e| e.to_string())?))
            }
            "AddClanJoinLeadersBulk" => {
                let req: BulkClanJoinAddReq = decode_arg(args, 0)?;
                let res = self.api_add_cj_leaders_bulk(req)?;
                Ok(Some(serde_json::to_value(res).map_err(|e| e.to_string())?))
            }
            "AddClanJoinMembersBulk" => {
                let req: BulkClanJoinAddReq = decode_arg(args, 0)?;
                let res = self.api_add_cj_members_bulk(req)?;
                Ok(Some(serde_json::to_value(res).map_err(|e| e.to_string())?))
            }
            "UpdateClanJoinLeaderQuota" => {
                let lid: String = decode_arg(args, 0)?;
                let quota: i32 = decode_arg(args, 1)?;
                let clamped = quota.clamp(1, 50);
                self.store.mutate_cj_leaders(|list| {
                    if let Some(l) = list.iter_mut().find(|x| x.id == lid) {
                        l.quota = clamped;
                        if l.status == "done" && l.joined_count < clamped {
                            l.status = "idle".into();
                        }
                        return true;
                    }
                    false
                })?;
                self.bump_and_emit_now();
                Ok(Some(serde_json::json!(clamped)))
            }
            "DeleteClanJoinLeaders" => {
                let ids: Vec<String> = decode_arg(args, 0)?;
                self.store.delete_cj_leaders(&ids)?;
                self.bump_and_emit_now();
                Ok(None)
            }
            "DeleteClanJoinMembers" => {
                let ids: Vec<String> = decode_arg(args, 0)?;
                self.store.delete_cj_members(&ids)?;
                self.bump_and_emit_now();
                Ok(None)
            }
            "ResetClanJoinMembers" => {
                let ids: Vec<String> = decode_arg(args, 0)?;
                let set: HashSet<&str> = ids.iter().map(|s| s.as_str()).collect();
                self.store.mutate_cj_members(|list| {
                    let mut dirty = false;
                    for m in list.iter_mut() {
                        if set.is_empty() || set.contains(m.id.as_str()) {
                            m.status = "pending".into();
                            m.status_msg.clear();
                            dirty = true;
                        }
                    }
                    dirty
                })?;
                self.bump_and_emit_now();
                Ok(None)
            }
            "StartClanJoin" => {
                self.mgr.start_clan_join().await?;
                Ok(Some(Value::Bool(true)))
            }
            "StopClanJoin" => {
                self.mgr.stop_clan_join().await;
                Ok(Some(Value::Bool(true)))
            }
            "ExportClanJoinMembersText" => {
                let filter: String = decode_arg(args, 0)?;
                let list = self.store.get_cj_members();
                let mut lines = Vec::new();
                for m in list {
                    if !filter.is_empty() && m.status != filter {
                        continue;
                    }
                    if m.is_guest_user {
                        lines.push(format!("{}||{}", m.username, m.server_id));
                    } else {
                        lines.push(format!("{}|{}|{}", m.username, m.password, m.server_id));
                    }
                }
                Ok(Some(Value::String(lines.join("\n"))))
            }

            // === Zone 3: 🏆 Setup Tới Win DT ===
            "GetWinDtSnapshot" => Ok(Some(
                serde_json::to_value(self.mgr.get_windt_snapshot()).map_err(|e| e.to_string())?,
            )),
            "SaveWinDtConfig" => {
                let cfg: WinDtConfig = decode_arg(args, 0)?;
                let saved = self.store.save_windt_config(cfg)?;
                self.mgr.push_windt_config_update();
                self.bump_and_emit_now();
                Ok(Some(serde_json::to_value(saved).map_err(|e| e.to_string())?))
            }
            "AddWinDtAccountsBulk" => {
                let req: BulkWinDtAddReq = decode_arg(args, 0)?;
                let res = self.api_add_windt_accounts_bulk(req)?;
                Ok(Some(serde_json::to_value(res).map_err(|e| e.to_string())?))
            }
            "UpdateWinDtAccount" => {
                let mut acc: Account = decode_arg(args, 0)?;
                acc.username = acc.username.trim().to_string();
                if acc.username.is_empty() {
                    return Err("tên tài khoản không được rỗng".into());
                }
                acc.is_guest_user = normalize_single_guest_flag(&acc.username, &acc.password, acc.is_guest_user);
                if acc.id.is_empty() {
                    acc.id = new_id("wdt");
                    acc.created_at = now_unix_ms();
                }
                acc.profile_id = "windt_profile".into();
                self.store.update_windt_account(acc)?;
                self.bump_and_emit_now();
                Ok(None)
            }
            "DeleteWinDtAccounts" => {
                let ids: Vec<String> = decode_arg(args, 0)?;
                self.mgr.stop_windt_accounts(&ids).await;
                self.store.delete_windt_accounts(&ids)?;
                self.bump_and_emit_now();
                Ok(None)
            }
            "ResetWinDtDone" => {
                let ids: Vec<String> = decode_arg(args, 0)?;
                self.store.reset_windt_done_batch(&ids)?;
                self.bump_and_emit_now();
                Ok(None)
            }
            "StartWinDtHeadless" => {
                let ids: Vec<String> = decode_arg(args, 0)?;
                self.mgr.start_windt_accounts(&ids, false).await;
                Ok(Some(Value::Bool(true)))
            }
            "StartWinDtVisible" => {
                let ids: Vec<String> = decode_arg(args, 0)?;
                self.mgr.start_windt_accounts(&ids, true).await;
                Ok(Some(Value::Bool(true)))
            }
            "StopWinDtAccounts" => {
                let ids: Vec<String> = decode_arg(args, 0)?;
                self.mgr.stop_windt_accounts(&ids).await;
                Ok(Some(Value::Bool(true)))
            }
            "StopAllWinDt" => {
                self.mgr.stop_all_windt().await;
                Ok(Some(Value::Bool(true)))
            }
            "SetWinDtAutoRunning" => {
                let on: bool = decode_arg(args, 0)?;
                let mode: String = decode_arg(args, 1).unwrap_or_default();
                self.mgr.set_windt_auto_running(on, &mode);
                self.bump_and_emit_now();
                Ok(Some(Value::Bool(on)))
            }
            "SetWinDtMaxTabs" => {
                let n: i32 = decode_arg(args, 0)?;
                let saved = self.mgr.set_windt_max_tabs(n)?;
                self.bump_and_emit_now();
                Ok(Some(serde_json::json!(saved)))
            }
            "SetWinDtAccountDhvtRole" => {
                let id: String = decode_arg(args, 0)?;
                let role: String = decode_arg(args, 1)?;
                let saved = self.mgr.set_windt_account_dhvt_role(&id, &role)?;
                self.bump_and_emit_now();
                Ok(Some(serde_json::json!(saved)))
            }
            "PeekWinDtAccount" => {
                let id: String = decode_arg(args, 0)?;
                self.mgr.peek_windt_account(&id).await;
                Ok(Some(Value::Bool(true)))
            }
            "SendWinDtHotCommand" => {
                let ids: Vec<String> = decode_arg(args, 0)?;
                let cmd: String = decode_arg(args, 1)?;
                let arg: String = decode_arg(args, 2)?;
                let n = self.api_send_hot_command(&ids, &cmd, &arg);
                Ok(Some(serde_json::json!(n)))
            }
            "ExportWinDtAccountsText" => {
                let only_done: bool = decode_arg(args, 0)?;
                let list = self.store.get_windt_accounts();
                let mut lines = Vec::new();
                for a in list {
                    if only_done && !a.done { continue; }
                    if a.is_guest_user {
                        lines.push(format!("{}||{}", a.username, a.server_id));
                    } else {
                        lines.push(format!("{}|{}|{}", a.username, a.password, a.server_id));
                    }
                }
                Ok(Some(Value::String(lines.join("\n"))))
            }
            _ => self.dispatch_skill_api(method, args).await,
        }
    }

    fn resolve_bulk_proxy(&self, proxy_id: &str, custom_proxy: &str) -> Result<(String, String), String> {
        if !custom_proxy.trim().is_empty() {
            let p = proxy::parse_line(custom_proxy, "http")?;
            Ok(("custom".into(), proxy::normalize_raw(&p)))
        } else {
            let pid = if proxy_id.is_empty() { "auto".into() } else { proxy_id.to_string() };
            Ok((pid, String::new()))
        }
    }

    fn api_add_cj_leaders_bulk(&self, req: BulkClanJoinAddReq) -> Result<BulkAddResult, String> {
        let servers = self.store.get_servers();
        let def_sv = self.store.get_server_by_id(&req.server_id).map(|s| s.id).unwrap_or_else(|| "sv1".into());
        let (def_pid, def_cprx) = self.resolve_bulk_proxy(&req.proxy_id, &req.custom_proxy)?;
        let cj_cfg = self.store.get_cj_config();
        let quota = if req.quota > 0 { req.quota.clamp(1, 50) } else { cj_cfg.default_quota };

        let mut list = self.store.get_cj_leaders();
        let mut seen: HashSet<String> = list
            .iter()
            .map(|l| format!("{}@{}", l.username.to_lowercase(), l.server_id))
            .collect();
        let (mut added, mut skipped) = (0usize, 0usize);
        for line in req.raw_text.replace("\r\n", "\n").lines() {
            if line.trim().is_empty() || line.trim().starts_with('#') { continue; }
            let Some(p) = parse_account_line(line, &def_sv, &servers) else {
                skipped += 1;
                continue;
            };
            let key = format!("{}@{}", p.username.to_lowercase(), p.server_id);
            if !seen.insert(key) {
                skipped += 1;
                continue;
            }
            let (pid, cprx) = if let Some(cp) = p.custom_proxy {
                ("custom".into(), cp)
            } else {
                (def_pid.clone(), def_cprx.clone())
            };
            list.push(ClanJoinLeader {
                id: new_id("cjL"),
                username: p.username,
                password: p.password,
                is_guest_user: p.is_guest_user,
                server_id: p.server_id,
                proxy_id: pid,
                custom_proxy: cprx,
                quota,
                status: "idle".into(),
                updated_at: now_unix_ms(),
                ..Default::default()
            });
            added += 1;
        }
        if added > 0 {
            self.store.save_cj_leaders(list)?;
            self.bump_and_emit_now();
        }
        Ok(BulkAddResult { added, skipped })
    }

    fn api_add_cj_members_bulk(&self, req: BulkClanJoinAddReq) -> Result<BulkAddResult, String> {
        let servers = self.store.get_servers();
        let def_sv = self.store.get_server_by_id(&req.server_id).map(|s| s.id).unwrap_or_else(|| "sv1".into());
        let (def_pid, def_cprx) = self.resolve_bulk_proxy(&req.proxy_id, &req.custom_proxy)?;

        let mut list = self.store.get_cj_members();
        let mut seen: HashSet<String> = list
            .iter()
            .map(|m| format!("{}@{}", m.username.to_lowercase(), m.server_id))
            .collect();
        let (mut added, mut skipped) = (0usize, 0usize);
        for line in req.raw_text.replace("\r\n", "\n").lines() {
            if line.trim().is_empty() || line.trim().starts_with('#') { continue; }
            let Some(p) = parse_account_line(line, &def_sv, &servers) else {
                skipped += 1;
                continue;
            };
            let key = format!("{}@{}", p.username.to_lowercase(), p.server_id);
            if !seen.insert(key) {
                skipped += 1;
                continue;
            }
            let (pid, cprx) = if let Some(cp) = p.custom_proxy {
                ("custom".into(), cp)
            } else {
                (def_pid.clone(), def_cprx.clone())
            };
            list.push(ClanJoinMember {
                id: new_id("cjM"),
                username: p.username,
                password: p.password,
                is_guest_user: p.is_guest_user,
                server_id: p.server_id,
                proxy_id: pid,
                custom_proxy: cprx,
                preferred_leader_id: req.preferred_leader_id.clone(),
                status: "pending".into(),
                updated_at: now_unix_ms(),
                ..Default::default()
            });
            added += 1;
        }
        if added > 0 {
            self.store.save_cj_members(list)?;
            self.bump_and_emit_now();
        }
        Ok(BulkAddResult { added, skipped })
    }

    fn api_add_windt_accounts_bulk(&self, req: BulkWinDtAddReq) -> Result<BulkAddResult, String> {
        let servers = self.store.get_servers();
        let def_sv = self.store.get_server_by_id(&req.server_id).map(|s| s.id).unwrap_or_else(|| "sv1".into());
        let (def_pid, def_cprx) = self.resolve_bulk_proxy(&req.proxy_id, &req.custom_proxy)?;

        let mut list = self.store.get_windt_accounts();
        let mut seen: HashSet<String> = list
            .iter()
            .map(|a| format!("{}@{}", a.username.to_lowercase(), a.server_id))
            .collect();
        let (mut added, mut skipped) = (0usize, 0usize);
        for line in req.raw_text.replace("\r\n", "\n").lines() {
            if line.trim().is_empty() || line.trim().starts_with('#') { continue; }
            let Some(p) = parse_account_line(line, &def_sv, &servers) else {
                skipped += 1;
                continue;
            };
            let key = format!("{}@{}", p.username.to_lowercase(), p.server_id);
            if !seen.insert(key) {
                skipped += 1;
                continue;
            }
            let (pid, cprx) = if let Some(cp) = p.custom_proxy {
                ("custom".into(), cp)
            } else {
                (def_pid.clone(), def_cprx.clone())
            };
            list.push(Account {
                id: new_id("wdt"),
                tag: p.tag.unwrap_or_else(|| req.tag.clone()),
                username: p.username,
                password: p.password,
                server_id: p.server_id,
                profile_id: "windt_profile".into(),
                map_id: p.map_id.unwrap_or(-1),
                zone_mode: if p.zone_id.map(|z| z > 0).unwrap_or(false) { "fixed".into() } else { "profile".into() },
                zone_id: p.zone_id.unwrap_or(-1),
                preferred_gender: -1,
                proxy_id: pid,
                custom_proxy: cprx,
                is_guest_user: p.is_guest_user,
                created_at: now_unix_ms() + (added as i64),
                ..Default::default()
            });
            added += 1;
        }
        if added > 0 {
            self.store.save_windt_accounts(list)?;
            self.bump_and_emit_now();
        }
        Ok(BulkAddResult { added, skipped })
    }
}
