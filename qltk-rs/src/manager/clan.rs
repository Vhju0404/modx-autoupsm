use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use crate::model::{
    now_unix_ms, Account, ClanPipelineConfig, ClanPipelineSummary, ClanTargetRow,
    FarmProfile, GoldMuleRow,
};
use super::Manager;

#[derive(Default)]
pub struct ClanState {
    pub ready_pool: HashMap<String, i64>,
    pub last_assign_at: HashMap<String, i64>,
    pub leader_close_gen: HashMap<String, u64>,
    pub active_auto_creators: HashMap<String, (String, i64)>, // server_id -> (acc_id, started_ms)
    pub gold_pumps: HashMap<String, super::clan_aux::GoldPumpSession>, // mule_id -> session
    pub pvp_sessions: HashMap<String, super::clan_aux::PvpKillSession>, // hunter_id -> session
    pub pvp_last_need: HashMap<String, i64>,
    pub squad_clans: HashMap<String, super::clan_aux::SquadClanState>, // "sv:cid" -> state
    pub squad_active_founder: HashMap<String, String>, // server_id -> founder_acc_id
    pub daily_exhausted_day: HashMap<String, String>, // acc_id -> "YYYY-MM-DD"
}

pub fn parse_profile_clan_names(prof: &FarmProfile) -> Vec<String> {
    if !prof.auto_join_clan {
        return Vec::new();
    }
    prof.target_clan_name
        .split(|c| matches!(c, '\n' | ';' | ','))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

pub fn stops_at_clan_quest_without_creating(prof: &FarmProfile, acc: &Account) -> bool {
    let eff_task = if acc.target_task_override > 0 {
        acc.target_task_override
    } else {
        prof.target_task_id
    };
    prof.milestone_mode == "moc_2_clan" || (prof.milestone_mode == "custom" && eff_task == 12)
}

impl Manager {
    pub fn resolve_clan_join_mode(&self, acc: &Account) -> String {
        if matches!(acc.account_role.as_str(), "clan_leader" | "gold_mule") {
            return String::new();
        }
        let cfg = self.store.get_clan_config();
        if !cfg.enabled {
            if let Some(prof) = self.store.get_profile_by_id(&acc.profile_id) {
                if !parse_profile_clan_names(&prof).is_empty() {
                    if acc.assigned_clan_key.starts_with("profclan:") {
                        return "wait_accept".into();
                    }
                    return "pipeline_wait".into();
                }
            }
            return String::new();
        }
        if !acc.assigned_clan_key.is_empty() {
            if let Some(cl) = self.store.get_clan_by_id(&acc.assigned_clan_key) {
                if cl.mode == "manual_name" && !cfg.manual_wait_accept {
                    return "send_only".into();
                }
                return "wait_accept".into();
            }
        }
        "pipeline_wait".into()
    }

    pub fn sync_clan_pipeline_to_connected_clones(self: &Arc<Self>) {
        let cfg = self.store.get_clan_config();
        if !cfg.enabled {
            self.clan_state.lock().unwrap().ready_pool.clear();
        }
        let accs = self.store.get_accounts();
        for acc in accs {
            if matches!(acc.account_role.as_str(), "clan_leader" | "gold_mule") {
                continue;
            }
            if !self.hub.is_connected(&acc.id) {
                continue;
            }
            let mode = self.resolve_clan_join_mode(&acc);
            let _ = self.hub.send_to(
                &acc.id,
                "clan_pipeline_sync",
                Some(serde_json::json!({
                    "clan_id": acc.assigned_clan_id,
                    "clan_name": acc.assigned_clan_name,
                    "mode": mode,
                })),
            );
        }
        let mgr = self.clone();
        tokio::spawn(async move { mgr.coordinate_clan_pool_now().await });
    }

    pub fn on_clan_client_hello(&self, acc: &Account) {
        if acc.account_role == "gold_mule" {
            self.on_gold_mule_hello(&acc.id);
            return;
        }
        if acc.account_role == "clan_leader" {
            let cfg = self.store.get_clan_config();
            if let Some(cl) = self.store.get_clans().into_iter().find(|c| c.leader_account_id == acc.id) {
                self.push_leader_config(&acc.id, &cl.id, cfg.leader_accept_all, false);
            }
            return;
        }
        if !acc.assigned_clan_key.is_empty() && !acc.assigned_clan_name.is_empty() {
            let mode = self.resolve_clan_join_mode(acc);
            let _ = self.hub.send_to(
                &acc.id,
                "clan_assign",
                Some(serde_json::json!({
                    "clan_id": acc.assigned_clan_id,
                    "clan_name": acc.assigned_clan_name,
                    "mode": mode,
                })),
            );
        }
    }

    pub fn push_leader_config(&self, leader_acc_id: &str, clan_key: &str, accept_all: bool, promote: bool) {
        let accs = self.store.get_accounts();
        let runtimes = self.state.lock().unwrap().runtimes.clone();
        let mut allowed = Vec::new();
        for a in accs {
            if a.assigned_clan_key == clan_key {
                let cn = runtimes
                    .get(&a.id)
                    .map(|r| r.char_name.clone())
                    .filter(|s| !s.is_empty())
                    .unwrap_or(a.last_char_name);
                if !cn.is_empty() && !allowed.iter().any(|x| x == &cn) {
                    allowed.push(cn);
                }
            }
        }
        let _ = self.hub.send_to(
            leader_acc_id,
            "clan_leader_config",
            Some(serde_json::json!({
                "accept_all": accept_all,
                "allowed_chars": allowed,
                "promote": promote,
            })),
        );
    }

    pub fn handle_clan_event(self: &Arc<Self>, account_id: &str, kind: &str, message: &str) -> bool {
        if self.handle_aux_clan_event(account_id, kind, message) {
            return true;
        }
        match kind {
            "clan_leader_info" => {
                let parts: Vec<&str> = message.split('|').collect();
                let cid = parts.first().and_then(|s| s.parse::<i32>().ok()).unwrap_or(0);
                let cname = parts.get(1).map(|s| s.trim().to_string()).unwrap_or_default();
                let curr = parts.get(2).and_then(|s| s.parse::<i32>().ok()).unwrap_or(0);
                let max = parts.get(3).and_then(|s| s.parse::<i32>().ok()).unwrap_or(10);
                let char_name = parts.get(4).map(|s| s.trim().to_string()).unwrap_or_default();
                let role = parts.get(5).and_then(|s| s.parse::<i32>().ok()).unwrap_or(0);
                let cfg = self.store.get_clan_config();
                let mut idle_close_clan: Option<(String, String)> = None;
                let mut push_cfg_clan: Option<String> = None;

                if let Ok((Some(cl), _)) = self.store.mutate_clan_by_leader(account_id, |c| {
                    c.clan_id = cid;
                    if !cname.is_empty() { c.clan_name = cname.clone(); }
                    c.curr_member = curr;
                    if max > 0 { c.max_member = max; }
                    if !char_name.is_empty() { c.leader_char_name = char_name.clone(); }
                    if role != 0 {
                        c.status = "error".into();
                        c.error_msg = "Không phải Bang Chủ (role != 0)".into();
                        idle_close_clan = Some((c.id.clone(), account_id.to_string()));
                    } else if c.max_member > 0 && c.curr_member >= c.max_member {
                        c.status = "full".into();
                        idle_close_clan = Some((c.id.clone(), account_id.to_string()));
                    } else if c.status == "pending_probe" {
                        c.status = "ready".into();
                        c.error_msg.clear();
                        idle_close_clan = Some((c.id.clone(), account_id.to_string()));
                    } else if c.status == "accepting" {
                        push_cfg_clan = Some(c.id.clone());
                    }
                    true
                }) {
                    if let Some(ck) = push_cfg_clan {
                        self.push_leader_config(account_id, &ck, cfg.leader_accept_all, false);
                    }
                    if let Some((ck, lid)) = idle_close_clan {
                        self.schedule_leader_idle_close(ck, lid);
                    }
                    self.add_log("INFO", account_id, &format!("Chủ Bang [{}] ({}/{}) trạng thái: {}", cl.clan_name, cl.curr_member, cl.max_member, cl.status));
                }
                let mgr = self.clone();
                tokio::spawn(async move { mgr.coordinate_clan_pool_now().await });
                self.notify_ui();
                true
            }
            "clan_leader_error" => {
                if let Ok((Some(cl), _)) = self.store.mutate_clan_by_leader(account_id, |c| {
                    c.status = "error".into();
                    c.error_msg = message.to_string();
                    true
                }) {
                    self.schedule_leader_idle_close(cl.id, account_id.to_string());
                }
                self.add_log("WARN", account_id, &format!("Lỗi Chủ Bang: {}", message));
                self.notify_ui();
                true
            }
            "clan_leader_accepted" => {
                self.add_log("LOOT", account_id, &format!("Chủ Bang đã duyệt đơn: {}", message));
                true
            }
            "clan_ready" => {
                let cn = message.split('|').next().unwrap_or("").trim();
                if !cn.is_empty() {
                    let _ = self.store.update_account_char_meta(account_id, cn, "");
                }
                self.clan_state.lock().unwrap().ready_pool.insert(account_id.to_string(), now_unix_ms());
                let mgr = self.clone();
                tokio::spawn(async move { mgr.coordinate_clan_pool_now().await });
                true
            }
            "clan_request_sent" => {
                let Some(acc) = self.store.get_account_by_id(account_id) else { return true };
                let cfg = self.store.get_clan_config();
                if let Some(cl) = self.store.get_clan_by_id(&acc.assigned_clan_key) {
                    if matches!(cl.mode.as_str(), "leader_acc" | "auto_created") && !cl.leader_account_id.is_empty() {
                        self.push_leader_config(&cl.leader_account_id, &cl.id, cfg.leader_accept_all, false);
                    } else if cl.mode == "manual_name" && !cfg.manual_wait_accept {
                        let _ = self.store.mutate_clan(&cl.id, |c| {
                            if !c.joined_account_ids.iter().any(|x| x == account_id) {
                                c.joined_account_ids.push(account_id.to_string());
                                c.joined_count += 1;
                                let q = if c.quota > 0 { c.quota } else { cfg.clones_per_clan };
                                if c.joined_count >= q {
                                    c.status = "done".into();
                                }
                                return true;
                            }
                            false
                        });
                    }
                }
                self.notify_ui();
                true
            }
            "clan_joined" => {
                self.clan_state.lock().unwrap().ready_pool.remove(account_id);
                let Some(acc) = self.store.get_account_by_id(account_id) else { return true };
                let cfg = self.store.get_clan_config();
                if !acc.assigned_clan_key.is_empty() && !acc.assigned_clan_key.starts_with("profclan:") {
                    let mut close_ldr: Option<(String, String)> = None;
                    let _ = self.store.mutate_clan(&acc.assigned_clan_key, |c| {
                        if !c.joined_account_ids.iter().any(|x| x == account_id) {
                            c.joined_account_ids.push(account_id.to_string());
                            c.joined_count += 1;
                            c.curr_member += 1;
                        }
                        let q = if c.quota > 0 { c.quota } else { cfg.clones_per_clan };
                        if c.max_member > 0 && c.curr_member >= c.max_member {
                            c.status = "full".into();
                            if !c.leader_account_id.is_empty() { close_ldr = Some((c.id.clone(), c.leader_account_id.clone())); }
                        } else if c.joined_count >= q {
                            c.status = "done".into();
                            if !c.leader_account_id.is_empty() { close_ldr = Some((c.id.clone(), c.leader_account_id.clone())); }
                        } else if c.assigned_count <= c.joined_count {
                            c.status = "ready".into();
                        }
                        true
                    });
                    if let Some((ck, lid)) = close_ldr {
                        self.schedule_leader_idle_close(ck, lid);
                    }
                }
                self.add_log("LOOT", &acc.username, &format!("Đã vào bang: {}", message));
                self.notify_ui();
                true
            }
            "clan_full" | "clan_not_found" => {
                let is_full = kind == "clan_full";
                if let Some(acc) = self.store.get_account_by_id(account_id) {
                    if !acc.assigned_clan_key.is_empty() && !acc.assigned_clan_key.starts_with("profclan:") {
                        let _ = self.store.mutate_clan(&acc.assigned_clan_key, |c| {
                            c.status = if is_full { "full" } else { "error" }.into();
                            if !is_full { c.error_msg = message.to_string(); }
                            if c.assigned_count > c.joined_count { c.assigned_count -= 1; }
                            true
                        });
                    }
                    let _ = self.store.assign_clone_to_clan(account_id, "", "", 0);
                }
                self.clan_state.lock().unwrap().ready_pool.insert(account_id.to_string(), now_unix_ms());
                let mgr = self.clone();
                tokio::spawn(async move { mgr.coordinate_clan_pool_now().await });
                self.notify_ui();
                true
            }
            _ => false,
        }
    }

    pub fn on_clan_client_disconnect(&self, account_id: &str) {
        self.clan_state.lock().unwrap().ready_pool.remove(account_id);
        self.on_aux_client_disconnect(account_id);
    }

    pub async fn coordinate_clan_pool_now(self: &Arc<Self>) {
        let _guard = self.clan_coord_lock.lock().await;
        let cfg = self.store.get_clan_config();
        let pool_snapshot: Vec<(String, i64)> = {
            let mut list: Vec<_> = self
                .clan_state
                .lock()
                .unwrap()
                .ready_pool
                .iter()
                .filter(|(id, _)| self.hub.is_connected(id))
                .map(|(k, &v)| (k.clone(), v))
                .collect();
            list.sort_by(|a, b| a.0.cmp(&b.0));
            list
        };
        if pool_snapshot.is_empty() {
            return;
        }
        if !cfg.enabled {
            self.coordinate_profile_clans(&pool_snapshot);
            return;
        }

        let accounts = self.store.get_accounts();
        let acc_map: HashMap<String, Account> = accounts.into_iter().map(|a| (a.id.clone(), a)).collect();
        let now = now_unix_ms();

        // Group waiting unassigned clones by server_id
        let mut by_sv: HashMap<String, Vec<String>> = HashMap::new();
        for (aid, _) in &pool_snapshot {
            if let Some(a) = acc_map.get(aid) {
                if a.assigned_clan_key.is_empty() && !matches!(a.account_role.as_str(), "clan_leader" | "gold_mule") {
                    by_sv.entry(a.server_id.clone()).or_default().push(aid.clone());
                }
            }
        }
        if by_sv.is_empty() {
            return;
        }

        let mut assignments: Vec<(String, String, i32, String, String)> = Vec::new(); // (clone_id, clan_key, clan_id, clan_name, mode)
        let mut wake_leaders: Vec<(String, String)> = Vec::new(); // (clan_key, leader_acc_id)

        let _ = self.store.mutate_clans(|clans| {
            let mut dirty = false;
            let mut cs = self.clan_state.lock().unwrap();
            for c in clans.iter_mut() {
                if !matches!(c.status.as_str(), "ready" | "accepting") || c.clan_name.is_empty() {
                    continue;
                }
                let Some(sv_pool) = by_sv.get_mut(&c.server_id) else { continue };
                if sv_pool.is_empty() { continue; }
                let last_at = cs.last_assign_at.get(&c.id).copied().unwrap_or(0);
                if cfg.join_stagger_sec > 0 && now - last_at < (cfg.join_stagger_sec as i64) * 1000 {
                    continue;
                }
                let quota = if c.quota > 0 { c.quota } else { cfg.clones_per_clan };
                let rem_quota = (quota - c.assigned_count).max(0);
                let inflight = (c.assigned_count - c.joined_count).max(0);
                let rem_inflight = (cfg.max_inflight_per_clan.max(1) - inflight).max(0);
                let rem_cap = if c.max_member > 0 { (c.max_member - c.curr_member - inflight).max(0) } else { rem_quota };
                let take_n = rem_quota.min(rem_inflight).min(rem_cap).min(sv_pool.len() as i32);
                if take_n <= 0 { continue; }

                let mode = if c.mode == "manual_name" && !cfg.manual_wait_accept { "send_only" } else { "wait_accept" };
                for _ in 0..take_n {
                    let cid = sv_pool.remove(0);
                    c.assigned_count += 1;
                    assignments.push((cid, c.id.clone(), c.clan_id, c.clan_name.clone(), mode.into()));
                }
                if matches!(c.mode.as_str(), "leader_acc" | "auto_created") {
                    c.status = "accepting".into();
                    if !c.leader_account_id.is_empty() {
                        wake_leaders.push((c.id.clone(), c.leader_account_id.clone()));
                    }
                }
                c.updated_at = now;
                cs.last_assign_at.insert(c.id.clone(), now);
                dirty = true;
            }
            dirty
        });

        for (idx, (clone_id, clan_key, clan_id, clan_name, mode)) in assignments.iter().enumerate() {
            let _ = self.store.assign_clone_to_clan(clone_id, clan_key, clan_name, *clan_id);
            self.clan_state.lock().unwrap().ready_pool.remove(clone_id);
            let mgr = self.clone();
            let cid = clone_id.clone();
            let cname = clan_name.clone();
            let m = mode.clone();
            let cl_id = *clan_id;
            let delay = Duration::from_secs((idx as u64) * (cfg.join_stagger_sec.max(0) as u64));
            tokio::spawn(async move {
                if !delay.is_zero() {
                    tokio::time::sleep(delay).await;
                }
                let _ = mgr.hub.send_to(
                    &cid,
                    "clan_assign",
                    Some(serde_json::json!({ "clan_id": cl_id, "clan_name": cname, "mode": m })),
                );
            });
        }

        for (clan_key, leader_id) in wake_leaders {
            {
                let mut cs = self.clan_state.lock().unwrap();
                let g = cs.leader_close_gen.entry(clan_key.clone()).or_insert(0);
                *g += 1;
            }
            if self.hub.is_connected(&leader_id) {
                self.push_leader_config(&leader_id, &clan_key, cfg.leader_accept_all, false);
            } else {
                let mgr = self.clone();
                tokio::spawn(async move {
                    let _ = mgr.start_one_internal(&leader_id, None, false).await;
                });
            }
        }

        if assignments.is_empty() {
            self.try_elect_auto_create_clans(&by_sv);
        }
        self.notify_ui();
    }

    fn coordinate_profile_clans(&self, pool: &[(String, i64)]) {
        let accounts = self.store.get_accounts();
        let now = now_unix_ms();
        let mut counts: HashMap<String, i32> = HashMap::new();
        for a in &accounts {
            if let Some(rest) = a.assigned_clan_key.strip_prefix("profclan:") {
                *counts.entry(format!("{}|{}", a.server_id, rest)).or_insert(0) += 1;
            }
        }
        let acc_map: HashMap<String, Account> = accounts.into_iter().map(|a| (a.id.clone(), a)).collect();
        for (aid, _) in pool {
            let Some(a) = acc_map.get(aid) else { continue };
            if !a.assigned_clan_key.is_empty() { continue; }
            let Some(prof) = self.store.get_profile_by_id(&a.profile_id) else { continue };
            let names = parse_profile_clan_names(&prof);
            if names.is_empty() { continue; }
            let cap = if prof.max_clones_per_clan > 0 { prof.max_clones_per_clan } else { 3 };
            for name in names {
                let low = name.to_lowercase();
                let k = format!("{}|{}", a.server_id, low);
                let cur = *counts.get(&k).unwrap_or(&0);
                if cur >= cap { continue; }
                let last_key = format!("prof:{}", k);
                {
                    let mut cs = self.clan_state.lock().unwrap();
                    let last = cs.last_assign_at.get(&last_key).copied().unwrap_or(0);
                    if now - last < 2500 { continue; }
                    cs.last_assign_at.insert(last_key, now);
                    cs.ready_pool.remove(aid);
                }
                counts.insert(k, cur + 1);
                let ckey = format!("profclan:{}", low);
                let _ = self.store.assign_clone_to_clan(aid, &ckey, &name, 0);
                let _ = self.hub.send_to(
                    aid,
                    "clan_assign",
                    Some(serde_json::json!({ "clan_id": 0, "clan_name": name, "mode": "wait_accept" })),
                );
                break;
            }
        }
    }

    pub fn schedule_leader_idle_close(self: &Arc<Self>, clan_key: String, leader_acc_id: String) {
        let my_gen = {
            let mut cs = self.clan_state.lock().unwrap();
            let g = cs.leader_close_gen.entry(clan_key.clone()).or_insert(0);
            *g += 1;
            *g
        };
        let mgr = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(3500)).await;
            let cur_gen = mgr.clan_state.lock().unwrap().leader_close_gen.get(&clan_key).copied().unwrap_or(0);
            if cur_gen != my_gen {
                return;
            }
            if let Some(cl) = mgr.store.get_clan_by_id(&clan_key) {
                if cl.status == "accepting" {
                    return;
                }
            }
            mgr.stop_one_internal(&leader_acc_id, "Đóng Chủ Bang (nhàn rỗi)", false).await;
        });
    }

    pub fn tick_clan_coordinator(self: &Arc<Self>) {
        let cfg = self.store.get_clan_config();
        let timeout_ms = (cfg.leader_accept_timeout_sec.max(20) as i64) * 1000;
        let now = now_unix_ms();
        let mut to_close = Vec::new();
        let _ = self.store.mutate_clans(|clans| {
            let mut dirty = false;
            for c in clans.iter_mut() {
                if c.status == "accepting" && now - c.updated_at > timeout_ms {
                    c.status = "ready".into();
                    c.updated_at = now;
                    if !c.leader_account_id.is_empty() {
                        to_close.push((c.id.clone(), c.leader_account_id.clone()));
                    }
                    dirty = true;
                }
            }
            dirty
        });
        for (ck, lid) in to_close {
            self.schedule_leader_idle_close(ck, lid);
        }
        self.tick_auto_create_and_helpers();
        if !self.clan_state.lock().unwrap().ready_pool.is_empty() {
            let mgr = self.clone();
            tokio::spawn(async move { mgr.coordinate_clan_pool_now().await });
        }
    }

    pub fn probe_clan_leaders(self: &Arc<Self>, ids: &[String]) -> usize {
        let filter: HashSet<&str> = ids.iter().map(|s| s.as_str()).collect();
        let mut leaders = Vec::new();
        let _ = self.store.mutate_clans(|clans| {
            let mut dirty = false;
            for c in clans.iter_mut() {
                if c.mode != "leader_acc" || c.leader_account_id.is_empty() { continue; }
                let want = if filter.is_empty() {
                    matches!(c.status.as_str(), "pending_probe" | "error")
                } else {
                    filter.contains(c.id.as_str())
                };
                if want {
                    c.status = "pending_probe".into();
                    c.error_msg.clear();
                    leaders.push(c.leader_account_id.clone());
                    dirty = true;
                }
            }
            dirty
        });
        let cnt = leaders.len();
        for lid in leaders {
            let mgr = self.clone();
            tokio::spawn(async move { let _ = mgr.start_one_internal(&lid, None, false).await; });
        }
        if cnt > 0 { self.notify_ui(); }
        cnt
    }

    pub fn start_clan_leaders(self: &Arc<Self>, ids: &[String]) -> usize {
        let filter: HashSet<&str> = ids.iter().map(|s| s.as_str()).collect();
        let leaders: Vec<String> = self
            .store
            .get_clans()
            .into_iter()
            .filter(|c| c.mode == "leader_acc" && !c.leader_account_id.is_empty() && (filter.is_empty() || filter.contains(c.id.as_str())))
            .map(|c| c.leader_account_id)
            .collect();
        let cnt = leaders.len();
        for lid in leaders {
            let mgr = self.clone();
            tokio::spawn(async move { let _ = mgr.start_one_internal(&lid, None, false).await; });
        }
        cnt
    }

    pub fn stop_clan_leaders(self: &Arc<Self>, ids: &[String]) -> usize {
        let filter: HashSet<&str> = ids.iter().map(|s| s.as_str()).collect();
        let leaders: Vec<String> = self
            .store
            .get_clans()
            .into_iter()
            .filter(|c| !c.leader_account_id.is_empty() && (filter.is_empty() || filter.contains(c.id.as_str())))
            .map(|c| c.leader_account_id)
            .collect();
        let cnt = leaders.len();
        if !leaders.is_empty() {
            let mgr = self.clone();
            tokio::spawn(async move { mgr.stop_accounts(&leaders).await; });
        }
        cnt
    }

    pub fn get_clan_snapshot(&self) -> (Vec<ClanTargetRow>, ClanPipelineSummary, ClanPipelineConfig) {
        let clans = self.store.get_clans();
        let cfg = self.store.get_clan_config();
        let accs = self.store.get_accounts();
        let servers: HashMap<String, String> = self.store.get_servers().into_iter().map(|s| (s.id, s.name)).collect();
        let runtimes = self.state.lock().unwrap().runtimes.clone();
        let pool_cnt = self.clan_state.lock().unwrap().ready_pool.len();

        let mut assigned_by_clan: HashMap<String, Vec<String>> = HashMap::new();
        let mut gold_mules_total = 0usize;
        let mut gold_mules_running = 0usize;
        for a in &accs {
            if a.account_role == "gold_mule" {
                gold_mules_total += 1;
                if runtimes.get(&a.id).map(|r| r.running).unwrap_or(false) {
                    gold_mules_running += 1;
                }
            }
            if !a.assigned_clan_key.is_empty() {
                assigned_by_clan.entry(a.assigned_clan_key.clone()).or_default().push(a.username.clone());
            }
        }

        let mut rows = Vec::with_capacity(clans.len());
        let mut sum = ClanPipelineSummary {
            enabled: cfg.enabled,
            total_clans: clans.len(),
            clones_ready_pool: pool_cnt,
            auto_create_mode: cfg.auto_create_mode.clone(),
            gold_mules_total,
            gold_mules_running,
            ..Default::default()
        };
        for c in clans {
            match c.status.as_str() {
                "ready" => sum.ready_clans += 1,
                "accepting" => sum.accepting_clans += 1,
                "done" => sum.done_clans += 1,
                "error" => sum.error_clans += 1,
                _ => {}
            }
            if c.mode == "auto_created" { sum.auto_created_clans += 1; }
            sum.total_quota += c.quota;
            sum.total_assigned += c.assigned_count;
            sum.total_joined += c.joined_count;
            let ldr_rt = runtimes.get(&c.leader_account_id);
            rows.push(ClanTargetRow {
                server_name: servers.get(&c.server_id).cloned().unwrap_or_else(|| c.server_id.clone()),
                leader_running: ldr_rt.map(|r| r.running).unwrap_or(false),
                leader_connected: ldr_rt.map(|r| r.connected).unwrap_or(false),
                leader_fsm_state: ldr_rt.map(|r| r.fsm_state.clone()).unwrap_or_default(),
                leader_status: ldr_rt.map(|r| r.status_text.clone()).unwrap_or_default(),
                assigned_clones: assigned_by_clan.remove(&c.id).unwrap_or_default(),
                clan: c,
            });
        }
        (rows, sum, cfg)
    }

    pub fn get_gold_mule_rows(&self) -> Vec<GoldMuleRow> {
        let accs = self.store.get_accounts();
        let servers: HashMap<String, String> = self.store.get_servers().into_iter().map(|s| (s.id, s.name)).collect();
        let runtimes = self.state.lock().unwrap().runtimes.clone();
        accs.into_iter()
            .filter(|a| a.account_role == "gold_mule")
            .map(|a| {
                let rt = runtimes.get(&a.id);
                GoldMuleRow {
                    account_id: a.id,
                    username: a.username,
                    server_name: servers.get(&a.server_id).cloned().unwrap_or_else(|| a.server_id.clone()),
                    server_id: a.server_id,
                    char_name: rt.map(|r| r.char_name.clone()).filter(|s| !s.is_empty()).unwrap_or(a.last_char_name),
                    gold: rt.map(|r| r.gold).unwrap_or(0),
                    running: rt.map(|r| r.running).unwrap_or(false),
                    connected: rt.map(|r| r.connected).unwrap_or(false),
                    fsm_state: rt.map(|r| r.fsm_state.clone()).unwrap_or_default(),
                    status_text: rt.map(|r| r.status_text.clone()).unwrap_or_default(),
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::super::clan_aux::resolve_squad_clan_cap;

    #[test]
    fn squad_clan_cap_strictly_honors_profile_max_clones_per_clan() {
        // Profile sets 9 on Lv1 clan (server max 10) => total 9 (1 founder + 8 members, leaving 1 free slot!)
        assert_eq!(resolve_squad_clan_cap(10, 9), 9);
        // Profile sets 5 => strictly capped at 5
        assert_eq!(resolve_squad_clan_cap(10, 5), 5);
        // Profile sets 1 => solo clan (1 founder, 0 joiners)
        assert_eq!(resolve_squad_clan_cap(10, 1), 1);
        // Profile sets 15 on Lv1 clan (server max 10) => bounded by server max 10
        assert_eq!(resolve_squad_clan_cap(10, 15), 10);
        // Upgraded Lv2 clan (server max 15) + profile sets 12 => 12
        assert_eq!(resolve_squad_clan_cap(15, 12), 12);
        // Unset/zero profile cap => falls back to server max
        assert_eq!(resolve_squad_clan_cap(10, 0), 10);
        assert_eq!(resolve_squad_clan_cap(0, 9), 9);
    }
}
