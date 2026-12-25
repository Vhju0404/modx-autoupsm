//! Isolated RPC handlers for Zone 4 — Standalone Tab "📚 Auto Học Skill".

use std::collections::HashSet;
use std::sync::Arc;

use serde::Deserialize;
use serde_json::Value;

use crate::account_parser::parse_account_line;
use crate::model::{now_unix_ms, null_default, Account, SkillToolConfig};
use crate::proxy;

use super::api_core::{decode_arg, BulkAddResult};
use super::{new_id, App};

#[derive(Deserialize, Default)]
pub struct BulkSkillAddReq {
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
    pub async fn dispatch_skill_api(
        self: &Arc<Self>,
        method: &str,
        args: &[Value],
    ) -> Result<Option<Value>, String> {
        match method {
            "GetSkillToolSnapshot" => Ok(Some(
                serde_json::to_value(self.mgr.get_skill_tool_snapshot()).map_err(|e| e.to_string())?,
            )),
            "SaveSkillToolConfig" => {
                let cfg: SkillToolConfig = decode_arg(args, 0)?;
                let saved = self.store.save_skill_config(cfg)?;
                self.mgr.push_skill_config_update();
                self.bump_and_emit_now();
                Ok(Some(serde_json::to_value(saved).map_err(|e| e.to_string())?))
            }
            "AddSkillAccountsBulk" => {
                let req: BulkSkillAddReq = decode_arg(args, 0)?;
                let res = self.api_add_skill_accounts_bulk(req)?;
                Ok(Some(serde_json::to_value(res).map_err(|e| e.to_string())?))
            }
            "ImportSkillAccountsFromZone" => {
                let source: String = decode_arg(args, 0)?;
                let src_list: Vec<Account> = if source == "windt" {
                    self.store.get_windt_accounts()
                } else {
                    self.store
                        .get_accounts()
                        .into_iter()
                        .filter(|a| !matches!(a.account_role.as_str(), "clan_leader" | "gold_mule"))
                        .collect()
                };
                let (added, skipped) = self
                    .store
                    .import_accounts_into_skill_tool(&src_list, || new_id("skl"))?;
                self.bump_and_emit_now();
                Ok(Some(serde_json::json!({ "added": added, "skipped": skipped })))
            }
            "DeleteSkillAccounts" => {
                let ids: Vec<String> = decode_arg(args, 0)?;
                self.mgr.stop_skill_accounts(&ids).await;
                self.store.delete_skill_accounts(&ids)?;
                self.bump_and_emit_now();
                Ok(None)
            }
            "ResetSkillDone" => {
                let ids: Vec<String> = decode_arg(args, 0)?;
                self.store.reset_skill_done_batch(&ids)?;
                self.bump_and_emit_now();
                Ok(None)
            }
            "StartSkillHeadless" => {
                let ids: Vec<String> = decode_arg(args, 0)?;
                self.mgr.start_skill_accounts(&ids, false).await;
                Ok(Some(Value::Bool(true)))
            }
            "StartSkillVisible" => {
                let ids: Vec<String> = decode_arg(args, 0)?;
                self.mgr.start_skill_accounts(&ids, true).await;
                Ok(Some(Value::Bool(true)))
            }
            "StopSkillAccounts" => {
                let ids: Vec<String> = decode_arg(args, 0)?;
                self.mgr.stop_skill_accounts(&ids).await;
                Ok(Some(Value::Bool(true)))
            }
            "StopAllSkillTool" => {
                self.mgr.stop_all_skill_tool().await;
                Ok(Some(Value::Bool(true)))
            }
            "SetSkillAutoRunning" => {
                let on: bool = decode_arg(args, 0)?;
                let mode: String = decode_arg(args, 1).unwrap_or_default();
                self.mgr.set_skill_auto_running(on, &mode);
                self.bump_and_emit_now();
                Ok(Some(Value::Bool(on)))
            }
            "SetSkillMaxTabs" => {
                let n: i32 = decode_arg(args, 0)?;
                let saved = self.mgr.set_skill_max_tabs(n)?;
                self.bump_and_emit_now();
                Ok(Some(serde_json::json!(saved)))
            }
            "PeekSkillAccount" => {
                let id: String = decode_arg(args, 0)?;
                self.mgr.peek_skill_account(&id).await;
                Ok(Some(Value::Bool(true)))
            }
            "ExportSkillAccountsText" => {
                let only_done: bool = decode_arg(args, 0)?;
                let list = self.store.get_skill_accounts();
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
            _ => self.dispatch_clan_api(method, args).await,
        }
    }

    fn api_add_skill_accounts_bulk(&self, req: BulkSkillAddReq) -> Result<BulkAddResult, String> {
        let servers = self.store.get_servers();
        let def_sv = self.store.get_server_by_id(&req.server_id).map(|s| s.id).unwrap_or_else(|| "sv1".into());
        let (def_pid, def_cprx) = if !req.custom_proxy.trim().is_empty() {
            let p = proxy::parse_line(&req.custom_proxy, "http")?;
            ("custom".into(), proxy::normalize_raw(&p))
        } else {
            (if req.proxy_id.is_empty() { "auto".into() } else { req.proxy_id.clone() }, String::new())
        };

        let mut list = self.store.get_skill_accounts();
        let mut seen: HashSet<String> = list
            .iter()
            .map(|a| format!("{}@{}", a.username.to_lowercase(), a.server_id))
            .collect();
        let (mut added, mut skipped) = (0usize, 0usize);
        for line in req.raw_text.replace("\r\n", "\n").lines() {
            if line.trim().is_empty() || line.trim().starts_with('#') { continue; }
            let Some(p) = parse_account_line(line, &def_sv, &servers) else { skipped += 1; continue; };
            let key = format!("{}@{}", p.username.to_lowercase(), p.server_id);
            if !seen.insert(key) { skipped += 1; continue; }
            let (pid, cprx) = if let Some(cp) = p.custom_proxy {
                ("custom".into(), cp)
            } else {
                (def_pid.clone(), def_cprx.clone())
            };
            list.push(Account {
                id: new_id("skl"),
                tag: req.tag.clone(),
                username: p.username,
                password: p.password,
                server_id: p.server_id,
                profile_id: "skill_tool_profile".into(),
                map_id: -1,
                zone_mode: "profile".into(),
                zone_id: -1,
                preferred_gender: -1,
                proxy_id: pid,
                custom_proxy: cprx,
                is_guest_user: p.is_guest_user,
                created_at: now_unix_ms(),
                ..Default::default()
            });
            added += 1;
        }
        if added > 0 {
            self.store.save_skill_accounts(list)?;
            self.bump_and_emit_now();
        }
        Ok(BulkAddResult { added, skipped })
    }
}
