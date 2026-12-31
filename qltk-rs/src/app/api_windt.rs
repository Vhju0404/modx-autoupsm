//! Isolated RPC handlers for Zone 2 ("Tự Tham Gia Bang") and Zone 3 ("🏆 Setup Tới Win DT").

use std::collections::HashSet;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::account_parser::{normalize_single_guest_flag, parse_account_line};
use crate::model::{
    normalize_windt_stage_override, now_unix_ms, null_default, Account, ClanJoinConfig,
    ClanJoinLeader, ClanJoinMember, WinDtConfig,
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
    #[serde(default, deserialize_with = "null_default")]
    pub stage_override: String,
}

#[derive(Deserialize, Default)]
pub struct BulkWinDtAssignReq {
    #[serde(default, deserialize_with = "null_default")]
    pub ids: Vec<String>,
    #[serde(default, deserialize_with = "null_default")]
    pub set_stage: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub windt_stage_override: String,
    #[serde(default, deserialize_with = "null_default")]
    pub set_target_power: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub target_power_override: i64,
    #[serde(default, deserialize_with = "null_default")]
    pub set_dhvt_role: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub dhvt_role: String,
    #[serde(default, deserialize_with = "null_default")]
    pub set_tag: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub tag: String,
    #[serde(default, deserialize_with = "null_default")]
    pub set_server: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub server_id: String,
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
    pub reset_done: bool,
}

#[derive(Serialize)]
pub struct BulkWinDtAssignRes {
    pub updated: usize,
    pub reopened: usize,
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
                let (reopened, promoted) = self.store.reconcile_windt_done_flags(&saved)?;
                if promoted > 0 {
                    self.mgr.add_log(
                        "LOOT",
                        "WinDT",
                        &format!(
                            "⚡ Tự chuyển {} acc xong chặng cũ sang chặng tiếp (tối đa {})",
                            promoted,
                            WinDtConfig::stage_short_label(&saved.auto_advance_max_stage)
                        ),
                    );
                }
                if reopened > 0 {
                    self.mgr.add_log(
                        "INFO",
                        "WinDT",
                        &format!("Tự mở khóa lại {} acc chưa đạt mốc mới ({})", reopened, saved.stage_label()),
                    );
                }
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
                let acc: Account = decode_arg(args, 0)?;
                self.api_update_windt_account(acc)?;
                Ok(None)
            }
            "BulkAssignWinDtAccounts" => {
                let req: BulkWinDtAssignReq = decode_arg(args, 0)?;
                let res = self.api_bulk_assign_windt_accounts(req)?;
                Ok(Some(serde_json::to_value(res).map_err(|e| e.to_string())?))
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
                self.mgr.clear_stale_done_runtimes();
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
            "StartWinDtStage4Squad" => {
                let ids: Vec<String> = decode_arg(args, 0)?;
                let visible: bool = decode_arg(args, 1)?;
                let launched = self.mgr.promote_and_start_windt_stage4_accounts(&ids, visible).await?;
                self.bump_and_emit_now();
                Ok(Some(serde_json::json!(launched)))
            }
            "StartWinDtStation" => {
                let station: u8 = decode_arg(args, 0)?;
                let ids: Vec<String> = decode_arg(args, 1)?;
                let visible: bool = decode_arg(args, 2)?;
                let launched = self
                    .mgr
                    .promote_and_start_windt_station_accounts(station, &ids, visible)
                    .await?;
                self.bump_and_emit_now();
                Ok(Some(serde_json::json!(launched)))
            }
            "SetStage5ClanSpot" => {
                let clan_name: String = decode_arg(args, 0)?;
                let map_id: i32 = decode_arg(args, 1)?;
                let zone_id: i32 = decode_arg(args, 2)?;
                let saved = self.mgr.set_stage5_clan_spot(&clan_name, map_id, zone_id)?;
                self.bump_and_emit_now();
                Ok(Some(serde_json::to_value(saved).map_err(|e| e.to_string())?))
            }
            "SetStage5QuickConfig" => {
                let req: crate::manager::windt_stage5::Stage5QuickConfigReq = decode_arg(args, 0)?;
                let saved = self.mgr.set_stage5_quick_config(req)?;
                self.bump_and_emit_now();
                Ok(Some(serde_json::to_value(saved).map_err(|e| e.to_string())?))
            }
            "MoveWinDtAccountsToStation5" => {
                let ids: Vec<String> = decode_arg(args, 0).unwrap_or_default();
                let only_s4_done: bool = decode_arg(args, 1).unwrap_or(false);
                let moved = self.mgr.move_windt_accounts_to_stage5(&ids, only_s4_done)?;
                self.bump_and_emit_now();
                Ok(Some(serde_json::json!(moved)))
            }
            "ScanWinDtStage5Clans" => {
                let ids: Vec<String> = decode_arg(args, 0).unwrap_or_default();
                let n = self.mgr.scan_windt_stage5_clans(&ids).await?;
                self.bump_and_emit_now();
                Ok(Some(serde_json::json!(n)))
            }
            "ExportWinDtStationAccountsText" => {
                let station: u8 = decode_arg(args, 0).unwrap_or(0);
                let only_done: bool = decode_arg(args, 1).unwrap_or(false);
                let wcfg = self.store.get_windt_config();
                let list = self.store.get_windt_accounts();
                let mut lines = Vec::new();
                for a in list {
                    if station > 0 && crate::manager::windt_stage4::windt_station_of(&wcfg, &a, None) != station {
                        continue;
                    }
                    if only_done && !a.done { continue; }
                    if a.is_guest_user {
                        lines.push(format!("{}||{}", a.username, a.server_id));
                    } else {
                        lines.push(format!("{}|{}|{}", a.username, a.password, a.server_id));
                    }
                }
                Ok(Some(Value::String(lines.join("\n"))))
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
                let station: u8 = decode_arg(args, 2).unwrap_or(0);
                self.mgr.set_windt_auto_running_station(on, &mode, station);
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
        let norm_stage_ov = normalize_windt_stage_override(&req.stage_override);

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
                windt_stage_override: norm_stage_ov.clone(),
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

    fn api_update_windt_account(self: &Arc<Self>, mut acc: Account) -> Result<(), String> {
        acc.username = acc.username.trim().to_string();
        if acc.username.is_empty() {
            return Err("tên tài khoản không được rỗng".into());
        }
        acc.is_guest_user = normalize_single_guest_flag(&acc.username, &acc.password, acc.is_guest_user);
        acc.profile_id = "windt_profile".into();
        acc.windt_stage_override = normalize_windt_stage_override(&acc.windt_stage_override);
        acc.target_task_override = acc.target_task_override.max(0);
        acc.target_power_override = acc.target_power_override.max(0);
        acc.dhvt_role = crate::manager::windt_dhvt::normalize_dhvt_role(&acc.dhvt_role);
        acc.zone_mode = match acc.zone_mode.as_str() {
            "fixed" => "fixed".into(),
            "empty" => "empty".into(),
            _ => "profile".into(),
        };
        acc.zone_id = if acc.zone_mode == "fixed" { acc.zone_id.max(0) } else { -1 };
        if acc.map_id < -1 {
            acc.map_id = -1;
        }
        let (pid, cprx) = self.resolve_bulk_proxy(&acc.proxy_id, &acc.custom_proxy)?;
        acc.proxy_id = pid;
        acc.custom_proxy = cprx;

        let old_opt = if acc.id.is_empty() {
            acc.id = new_id("wdt");
            acc.created_at = now_unix_ms();
            None
        } else {
            self.store.get_windt_account_by_id(&acc.id)
        };
        let wcfg = self.store.get_windt_config();
        if let Some(ref old) = old_opt {
            if old.server_id != acc.server_id {
                acc.reached_power = 0;
                acc.reached_task = 0;
                acc.reached_task_index = 0;
                acc.done = false;
                acc.done_reason.clear();
                acc.dhvt_registered_slot.clear();
                acc.dhvt_last_finished_slot.clear();
            } else {
                acc.reached_power = acc.reached_power.max(old.reached_power);
                if old.reached_task > acc.reached_task {
                    acc.reached_task = old.reached_task;
                    acc.reached_task_index = old.reached_task_index;
                }
                if acc.done && (acc.reached_task > 0 || acc.reached_power > 0) && !wcfg.is_account_goal_met(&acc) {
                    acc.done = false;
                    acc.done_reason.clear();
                    acc.dhvt_registered_slot.clear();
                    acc.dhvt_last_finished_slot.clear();
                }
            }
        }
        let new_clone = acc.clone();
        self.store.update_windt_account(acc)?;
        if let Some(old) = old_opt {
            self.mgr.sync_windt_account_updated(&old, &new_clone);
        }
        self.bump_and_emit_now();
        Ok(())
    }

    fn api_bulk_assign_windt_accounts(
        self: &Arc<Self>,
        req: BulkWinDtAssignReq,
    ) -> Result<BulkWinDtAssignRes, String> {
        if req.ids.is_empty() {
            return Ok(BulkWinDtAssignRes { updated: 0, reopened: 0 });
        }
        let custom_norm = if req.set_proxy && !req.custom_proxy.trim().is_empty() {
            let p = proxy::parse_line(&req.custom_proxy, "http")?;
            Some(proxy::normalize_raw(&p))
        } else {
            None
        };
        let norm_stage = normalize_windt_stage_override(&req.windt_stage_override);
        let norm_role = crate::manager::windt_dhvt::normalize_dhvt_role(&req.dhvt_role);
        let norm_zmode = match req.zone_mode.as_str() {
            "fixed" => "fixed".to_string(),
            "empty" => "empty".to_string(),
            _ => "profile".to_string(),
        };
        let target_ids: HashSet<&str> = req.ids.iter().map(|s| s.as_str()).collect();
        let wcfg = self.store.get_windt_config();
        let mut updated = 0usize;
        let mut reopened = 0usize;
        let mut sv_changed_pairs: Vec<(Account, Account)> = Vec::new();
        let mut live_sync_ids: Vec<String> = Vec::new();

        self.store.mutate_windt_accounts(|accs| {
            let mut dirty = false;
            for a in accs.iter_mut() {
                if !target_ids.contains(a.id.as_str()) { continue; }
                let old = a.clone();
                let mut touched = false;
                let was_done = a.done;

                if req.set_tag { a.tag = req.tag.trim().to_string(); touched = true; }
                if req.set_server && !req.server_id.is_empty() && a.server_id != req.server_id {
                    a.server_id = req.server_id.clone();
                    a.reached_power = 0;
                    a.reached_task = 0;
                    a.reached_task_index = 0;
                    a.done = false;
                    a.done_reason.clear();
                    a.dhvt_registered_slot.clear();
                    a.dhvt_last_finished_slot.clear();
                    sv_changed_pairs.push((old, a.clone()));
                    touched = true;
                }
                if req.set_stage {
                    a.windt_stage_override = norm_stage.clone();
                    a.target_task_override = 0;
                    touched = true;
                }
                if req.set_target_power {
                    a.target_power_override = req.target_power_override.max(0);
                    touched = true;
                }
                if req.set_dhvt_role {
                    a.dhvt_role = norm_role.clone();
                    touched = true;
                }
                if req.set_map {
                    a.map_id = if req.map_id < -1 { -1 } else { req.map_id };
                    touched = true;
                }
                if req.set_zone {
                    a.zone_mode = norm_zmode.clone();
                    a.zone_id = if norm_zmode == "fixed" { req.zone_id.max(0) } else { -1 };
                    touched = true;
                }
                if req.set_proxy {
                    if let Some(ref cn) = custom_norm {
                        a.proxy_id = "custom".into();
                        a.custom_proxy = cn.clone();
                    } else if req.proxy_id == "custom" {
                        a.proxy_id = "auto".into();
                        a.custom_proxy.clear();
                    } else {
                        a.proxy_id = if req.proxy_id.is_empty() { "auto".into() } else { req.proxy_id.clone() };
                        a.custom_proxy.clear();
                    }
                    touched = true;
                }
                if req.reset_done
                    || (a.done && (a.reached_task > 0 || a.reached_power > 0) && !wcfg.is_account_goal_met(a))
                {
                    if a.done || !a.done_reason.is_empty() || !a.dhvt_registered_slot.is_empty() || !a.dhvt_last_finished_slot.is_empty() {
                        a.done = false;
                        a.done_reason.clear();
                        a.dhvt_registered_slot.clear();
                        a.dhvt_last_finished_slot.clear();
                        touched = true;
                    }
                }
                if was_done && !a.done {
                    reopened += 1;
                }
                if touched {
                    updated += 1;
                    live_sync_ids.push(a.id.clone());
                    dirty = true;
                }
            }
            dirty
        })?;

        for (o, n) in sv_changed_pairs {
            self.mgr.sync_windt_account_updated(&o, &n);
        }
        self.mgr.clear_stale_done_runtimes();
        for id in &live_sync_ids {
            self.mgr.push_windt_account_update(id);
        }
        self.bump_and_emit_now();
        Ok(BulkWinDtAssignRes { updated, reopened })
    }
}
