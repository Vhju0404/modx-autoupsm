//! Isolated Manager for Zone 2 — Tab "Tự Tham Gia Bang".
//! Zero mixing with Tab 1 `accounts.json` / `clans.json`!
//! Session ID prefixes: `cj_ldr_<id>` (Leaders) and `cj_mem_<id>` (Members).
//! Hard reservation cap: `joined + inflight <= min(quota, max_member - curr_member)`.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use crate::hub::{EventPayload, TelemetryPayload};
use crate::model::{
    now_unix_ms, Account, ClanJoinLeaderRow, ClanJoinMemberRow, ClanJoinSnapshot, ClanJoinSummary,
    FarmProfile,
};
use crate::shard_pool::SwarmLaunchSpec;
use crate::store::layout;

use super::Manager;

pub const CJ_LEADER_PREFIX: &str = "cj_ldr_";
pub const CJ_MEMBER_PREFIX: &str = "cj_mem_";

#[derive(Default)]
pub struct ClanJoinLiveState {
    pub running: bool,
    pub leader_connected: HashSet<String>,
    pub leader_running: HashSet<String>,
    pub leader_status: HashMap<String, String>,
    pub member_running: HashSet<String>,
    pub member_connected: HashSet<String>,
    pub member_status: HashMap<String, String>,
    /// Maps `member_id -> assigned_leader_id` for active in-flight reservations.
    pub inflight_assign: HashMap<String, String>,
    /// Maps `member_id -> char_name` once logged in so Leader's `allowed_chars` updates automatically.
    pub member_chars: HashMap<String, String>,
}

pub fn is_cj_session_id(account_id: &str) -> bool {
    account_id.starts_with(CJ_LEADER_PREFIX) || account_id.starts_with(CJ_MEMBER_PREFIX)
}

pub fn compute_leader_remaining_slots(quota: i32, joined: i32, curr_member: i32, max_member: i32) -> i32 {
    let q_rem = quota.max(1).saturating_sub(joined.max(0));
    if max_member > 0 {
        let cap_rem = max_member.saturating_sub(curr_member.max(0));
        q_rem.min(cap_rem).max(0)
    } else {
        q_rem.max(0)
    }
}

impl Manager {
    pub fn get_clan_join_snapshot(&self) -> ClanJoinSnapshot {
        let cfg = self.store.get_cj_config();
        let leaders = self.store.get_cj_leaders();
        let members = self.store.get_cj_members();
        let servers: HashMap<String, String> = self
            .store
            .get_servers()
            .into_iter()
            .map(|s| (s.id, s.name))
            .collect();
        let live = self.cj_state.lock().unwrap_or_else(|e| e.into_inner());

        let mut inflight_per_leader: HashMap<&str, usize> = HashMap::new();
        for lid in live.inflight_assign.values() {
            *inflight_per_leader.entry(lid.as_str()).or_insert(0) += 1;
        }

        let mut sum = ClanJoinSummary {
            running: live.running,
            total_leaders: leaders.len(),
            total_members: members.len(),
            ..Default::default()
        };

        let leader_rows: Vec<ClanJoinLeaderRow> = leaders
            .into_iter()
            .map(|l| {
                let running = live.leader_running.contains(&l.id);
                let connected = live.leader_connected.contains(&l.id);
                let inflight = inflight_per_leader.get(l.id.as_str()).copied().unwrap_or(0);
                if running {
                    sum.active_leaders += 1;
                }
                if l.status == "done" {
                    sum.done_leaders += 1;
                }
                let live_status = live
                    .leader_status
                    .get(&l.id)
                    .cloned()
                    .unwrap_or_else(|| l.error_msg.clone());
                let sv_name = servers.get(&l.server_id).cloned().unwrap_or_else(|| l.server_id.clone());
                ClanJoinLeaderRow {
                    leader: l,
                    server_name: sv_name,
                    running,
                    connected,
                    inflight_count: inflight,
                    live_status,
                }
            })
            .collect();

        let member_rows: Vec<ClanJoinMemberRow> = members
            .into_iter()
            .map(|m| {
                let running = live.member_running.contains(&m.id);
                let connected = live.member_connected.contains(&m.id);
                if running {
                    sum.inflight_members += 1;
                }
                match m.status.as_str() {
                    "joined" => sum.joined_members += 1,
                    "skipped" => sum.skipped_members += 1,
                    "error" => sum.error_members += 1,
                    _ => {
                        if !running {
                            sum.pending_members += 1;
                        }
                    }
                }
                let live_status = live
                    .member_status
                    .get(&m.id)
                    .cloned()
                    .unwrap_or_else(|| m.status_msg.clone());
                let sv_name = servers.get(&m.server_id).cloned().unwrap_or_else(|| m.server_id.clone());
                ClanJoinMemberRow {
                    member: m,
                    server_name: sv_name,
                    running,
                    connected,
                    live_status,
                }
            })
            .collect();

        ClanJoinSnapshot {
            running: live.running,
            config: cfg,
            leaders: leader_rows,
            members: member_rows,
            summary: sum,
        }
    }

    pub async fn start_clan_join(self: &Arc<Self>) -> Result<(), String> {
        let leaders = self.store.get_cj_leaders();
        if leaders.is_empty() {
            return Err("Chưa có acc Chủ Bang nào trong mục Tự Tham Gia Bang".into());
        }
        {
            let mut live = self.cj_state.lock().unwrap_or_else(|e| e.into_inner());
            live.running = true;
        }
        // Reset non-done leaders to probing so they log in and confirm live member counts
        let _ = self.store.mutate_cj_leaders(|list| {
            let mut dirty = false;
            for l in list.iter_mut() {
                if l.status != "done" {
                    l.status = "probing".into();
                    l.error_msg.clear();
                    dirty = true;
                }
            }
            dirty
        });
        for l in leaders {
            if l.status == "done" {
                continue;
            }
            self.launch_cj_leader(&l.id).await;
        }
        self.schedule_cj_members().await;
        self.notify_ui();
        Ok(())
    }

    pub async fn stop_clan_join(self: &Arc<Self>) {
        let (lids, mids): (Vec<String>, Vec<String>) = {
            let mut live = self.cj_state.lock().unwrap_or_else(|e| e.into_inner());
            live.running = false;
            let ls: Vec<String> = live.leader_running.drain().collect();
            let ms: Vec<String> = live.member_running.drain().collect();
            live.leader_connected.clear();
            live.member_connected.clear();
            live.inflight_assign.clear();
            live.member_chars.clear();
            (ls, ms)
        };
        for id in lids {
            let sid = format!("{}{}", CJ_LEADER_PREFIX, id);
            let _ = self.hub.send_to(&sid, "exit", None);
            self.shards.stop_account(&sid);
            self.hub.disconnect(&sid);
        }
        for id in mids {
            let sid = format!("{}{}", CJ_MEMBER_PREFIX, id);
            let _ = self.hub.send_to(&sid, "exit", None);
            self.shards.stop_account(&sid);
            self.hub.disconnect(&sid);
        }
        let _ = self.store.mutate_cj_members(|list| {
            let mut dirty = false;
            for m in list.iter_mut() {
                if matches!(m.status.as_str(), "running" | "leaving" | "applying") {
                    m.status = "pending".into();
                    m.status_msg = "Đã dừng".into();
                    dirty = true;
                }
            }
            dirty
        });
        self.notify_ui();
    }

    async fn launch_cj_leader(self: &Arc<Self>, leader_id: &str) {
        let Some(leader) = self.store.get_cj_leader_by_id(leader_id) else {
            return;
        };
        let Some(server) = self.store.get_server_by_id(&leader.server_id) else {
            let _ = self.store.mutate_cj_leaders(|list| {
                if let Some(l) = list.iter_mut().find(|x| x.id == leader_id) {
                    l.status = "error".into();
                    l.error_msg = "Không tìm thấy máy chủ".into();
                    return true;
                }
                false
            });
            return;
        };
        let sid = format!("{}{}", CJ_LEADER_PREFIX, leader.id);
        let cfg = self.store.get_settings();
        let tmp_acc = Account {
            id: sid.clone(),
            username: leader.username.clone(),
            password: leader.password.clone(),
            is_guest_user: leader.is_guest_user,
            server_id: leader.server_id.clone(),
            proxy_id: if leader.proxy_id.is_empty() { "auto".into() } else { leader.proxy_id.clone() },
            custom_proxy: leader.custom_proxy.clone(),
            account_role: "clan_join_leader".into(),
            ..Default::default()
        };
        let (proxy_str, proxy_type, _) = self.resolve_proxy_for_account(&tmp_acc, &cfg);
        {
            let mut live = self.cj_state.lock().unwrap_or_else(|e| e.into_inner());
            if !live.running || live.leader_running.contains(leader_id) {
                return;
            }
            live.leader_running.insert(leader_id.to_string());
            live.leader_status
                .insert(leader_id.to_string(), "Đang đăng nhập chủ bang...".into());
        }
        let spec = SwarmLaunchSpec {
            account: tmp_acc,
            server,
            profile: FarmProfile::default(),
            proxy_str,
            proxy_type,
            hub_port: self.hub.port(),
            clan_join_mode: String::new(),
        };
        if let Err(e) = self.shards.start_account(spec).await {
            let mut live = self.cj_state.lock().unwrap_or_else(|e| e.into_inner());
            live.leader_running.remove(leader_id);
            live.leader_status.insert(leader_id.to_string(), e.clone());
            drop(live);
            let _ = self.store.mutate_cj_leaders(|list| {
                if let Some(l) = list.iter_mut().find(|x| x.id == leader_id) {
                    l.status = "error".into();
                    l.error_msg = e.clone();
                    return true;
                }
                false
            });
        }
    }

    pub async fn schedule_cj_members(self: &Arc<Self>) {
        let cj_cfg = self.store.get_cj_config();
        let leaders = self.store.get_cj_leaders();
        let members = self.store.get_cj_members();

        let to_launch: Vec<(String, String, i32, String)> = {
            let mut live = self.cj_state.lock().unwrap_or_else(|e| e.into_inner());
            if !live.running {
                return;
            }
            let max_conc = cj_cfg.max_concurrent_members.max(1) as usize;
            let mut cur_running = live.member_running.len();
            if cur_running >= max_conc {
                return;
            }

            // Compute remaining free reservation slots per active online leader
            let mut rem_slots: HashMap<String, i32> = HashMap::new();
            for l in &leaders {
                if l.status == "accepting" && l.clan_id > 0 && live.leader_connected.contains(&l.id) {
                    let inflight = live.inflight_assign.values().filter(|v| v.as_str() == l.id).count() as i32;
                    let avail = compute_leader_remaining_slots(l.quota, l.joined_count, l.curr_member, l.max_member)
                        .saturating_sub(inflight);
                    if avail > 0 {
                        rem_slots.insert(l.id.clone(), avail);
                    }
                }
            }
            if rem_slots.is_empty() {
                return;
            }

            let mut picks = Vec::new();
            for m in &members {
                if cur_running >= max_conc {
                    break;
                }
                if m.status != "pending" && !m.status.is_empty() {
                    continue;
                }
                if live.member_running.contains(&m.id) {
                    continue;
                }
                // Match preferred leader first, else any active leader on same server with remaining quota
                let chosen_leader = if !m.preferred_leader_id.is_empty() {
                    leaders.iter().find(|l| {
                        l.id == m.preferred_leader_id
                            && rem_slots.get(&l.id).copied().unwrap_or(0) > 0
                    })
                } else {
                    leaders.iter().find(|l| {
                        l.server_id == m.server_id
                            && rem_slots.get(&l.id).copied().unwrap_or(0) > 0
                    })
                };
                if let Some(l) = chosen_leader {
                    *rem_slots.get_mut(&l.id).unwrap() -= 1;
                    live.member_running.insert(m.id.clone());
                    live.inflight_assign.insert(m.id.clone(), l.id.clone());
                    live.member_status
                        .insert(m.id.clone(), format!("Đang vào bang [{}]...", l.clan_name));
                    cur_running += 1;
                    picks.push((m.id.clone(), l.id.clone(), l.clan_id, l.clan_name.clone()));
                }
            }
            picks
        };

        if to_launch.is_empty() {
            self.check_cj_leaders_done().await;
            return;
        }

        let cfg = self.store.get_settings();
        let mode_str = if cj_cfg.leave_old_clan {
            "leave_and_join".to_string()
        } else {
            "keep_existing".to_string()
        };

        for (mid, _lid, cid, cname) in to_launch {
            let Some(m) = self.store.get_cj_member_by_id(&mid) else { continue };
            let Some(server) = self.store.get_server_by_id(&m.server_id) else {
                self.finish_cj_member(&mid, "error", "Không tìm thấy máy chủ");
                continue;
            };
            let _ = self.store.mutate_cj_members(|list| {
                if let Some(x) = list.iter_mut().find(|y| y.id == mid) {
                    x.status = "running".into();
                    x.target_clan_id = cid;
                    x.target_clan_name = cname.clone();
                    x.status_msg = format!("Đang đăng nhập vào bang [{}]...", cname);
                    x.updated_at = now_unix_ms();
                    return true;
                }
                false
            });
            let sid = format!("{}{}", CJ_MEMBER_PREFIX, mid);
            let tmp_acc = Account {
                id: sid.clone(),
                username: m.username.clone(),
                password: m.password.clone(),
                is_guest_user: m.is_guest_user,
                server_id: m.server_id.clone(),
                proxy_id: if m.proxy_id.is_empty() { "auto".into() } else { m.proxy_id.clone() },
                custom_proxy: m.custom_proxy.clone(),
                account_role: "clan_join_member".into(),
                assigned_clan_id: cid,
                assigned_clan_name: cname.clone(),
                ..Default::default()
            };
            let (proxy_str, proxy_type, _) = self.resolve_proxy_for_account(&tmp_acc, &cfg);
            let spec = SwarmLaunchSpec {
                account: tmp_acc,
                server,
                profile: FarmProfile::default(),
                proxy_str,
                proxy_type,
                hub_port: self.hub.port(),
                clan_join_mode: mode_str.clone(),
            };
            if let Err(e) = self.shards.start_account(spec).await {
                self.finish_cj_member(&mid, "error", &e);
            }
        }
        self.notify_ui();
    }

    async fn check_cj_leaders_done(self: &Arc<Self>) {
        let leaders = self.store.get_cj_leaders();
        let members = self.store.get_cj_members();
        let mut to_close: Vec<(String, String)> = Vec::new();
        {
            let mut live = self.cj_state.lock().unwrap_or_else(|e| e.into_inner());
            if !live.running {
                return;
            }
            for l in &leaders {
                if !live.leader_running.contains(&l.id) {
                    continue;
                }
                let inflight = live.inflight_assign.values().filter(|v| v.as_str() == l.id).count();
                let rem = compute_leader_remaining_slots(l.quota, l.joined_count, l.curr_member, l.max_member);
                let any_pending_for_sv = members.iter().any(|m| {
                    (m.status.is_empty() || m.status == "pending")
                        && m.server_id == l.server_id
                        && (m.preferred_leader_id.is_empty() || m.preferred_leader_id == l.id)
                });
                let reached_quota = l.status == "accepting" && (rem <= 0 || (!any_pending_for_sv && inflight == 0));
                if reached_quota && inflight == 0 {
                    live.leader_running.remove(&l.id);
                    live.leader_connected.remove(&l.id);
                    let reason = if rem <= 0 {
                        format!("Đủ chỉ tiêu ({}/{})", l.joined_count, l.quota)
                    } else {
                        format!("Hết acc chờ ({} đã vào)", l.joined_count)
                    };
                    live.leader_status.insert(l.id.clone(), reason.clone());
                    to_close.push((l.id.clone(), reason));
                }
            }
            if live.leader_running.is_empty() && live.member_running.is_empty() {
                live.running = false;
            }
        }
        for (lid, reason) in to_close {
            let sid = format!("{}{}", CJ_LEADER_PREFIX, lid);
            let _ = self.hub.send_to(&sid, "exit", None);
            self.shards.stop_account(&sid);
            self.hub.disconnect(&sid);
            let _ = self.store.mutate_cj_leaders(|list| {
                if let Some(x) = list.iter_mut().find(|y| y.id == lid) {
                    x.status = "done".into();
                    x.error_msg = reason.clone();
                    x.updated_at = now_unix_ms();
                    return true;
                }
                false
            });
        }
        self.notify_ui();
    }

    fn finish_cj_member(self: &Arc<Self>, mid: &str, status: &str, msg: &str) {
        let sid = format!("{}{}", CJ_MEMBER_PREFIX, mid);
        let _ = self.hub.send_to(&sid, "exit", None);
        self.shards.stop_account(&sid);
        self.hub.disconnect(&sid);

        let assigned_lid = {
            let mut live = self.cj_state.lock().unwrap_or_else(|e| e.into_inner());
            live.member_running.remove(mid);
            live.member_connected.remove(mid);
            live.member_chars.remove(mid);
            live.member_status.insert(mid.to_string(), msg.to_string());
            live.inflight_assign.remove(mid)
        };
        let _ = self.store.mutate_cj_members(|list| {
            if let Some(x) = list.iter_mut().find(|y| y.id == mid) {
                x.status = status.into();
                x.status_msg = msg.into();
                x.updated_at = now_unix_ms();
                return true;
            }
            false
        });
        if status == "joined" {
            if let Some(ref lid) = assigned_lid {
                let _ = self.store.mutate_cj_leaders(|list| {
                    if let Some(l) = list.iter_mut().find(|y| y.id == *lid) {
                        l.joined_count += 1;
                        l.curr_member = l.curr_member.saturating_add(1);
                        l.updated_at = now_unix_ms();
                        return true;
                    }
                    false
                });
            }
        }
        if let Some(ref lid) = assigned_lid {
            self.push_cj_leader_allowed(lid);
        }
        let mgr_next = self.clone();
        tokio::spawn(async move {
            mgr_next.schedule_cj_members().await;
        });
        self.notify_ui();
    }

    fn push_cj_leader_allowed(&self, leader_id: &str) {
        let cfg = self.store.get_cj_config();
        let allowed: Vec<String> = {
            let live = self.cj_state.lock().unwrap_or_else(|e| e.into_inner());
            live.inflight_assign
                .iter()
                .filter(|(_, lid)| lid.as_str() == leader_id)
                .filter_map(|(mid, _)| live.member_chars.get(mid).cloned())
                .filter(|s| !s.trim().is_empty())
                .collect()
        };
        let sid = format!("{}{}", CJ_LEADER_PREFIX, leader_id);
        let _ = self.hub.send_to(
            &sid,
            "leader_config",
            Some(serde_json::json!({
                "accept_all": cfg.leader_accept_all,
                "allowed_chars": allowed,
                "promote": false,
            })),
        );
    }

    pub fn validate_cj_hello(&self, account_id: &str, sig: &str) -> bool {
        if !layout::runtime_integrity_ok() || !sig.eq_ignore_ascii_case(&layout::compute_session_sig(account_id)) {
            return false;
        }
        let live = self.cj_state.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(lid) = account_id.strip_prefix(CJ_LEADER_PREFIX) {
            return live.leader_running.contains(lid);
        }
        if let Some(mid) = account_id.strip_prefix(CJ_MEMBER_PREFIX) {
            return live.member_running.contains(mid);
        }
        false
    }

    pub fn handle_cj_hello(self: &Arc<Self>, account_id: &str) {
        let _ = self.hub.send_to(
            account_id,
            "session_sync",
            Some(serde_json::json!({
                "ack": layout::compute_server_ack(account_id),
                "tag": layout::hud_header_label(),
            })),
        );
        if let Some(lid) = account_id.strip_prefix(CJ_LEADER_PREFIX) {
            {
                let mut live = self.cj_state.lock().unwrap_or_else(|e| e.into_inner());
                live.leader_connected.insert(lid.to_string());
            }
            self.push_cj_leader_allowed(lid);
        } else if let Some(mid) = account_id.strip_prefix(CJ_MEMBER_PREFIX) {
            let mut live = self.cj_state.lock().unwrap_or_else(|e| e.into_inner());
            live.member_connected.insert(mid.to_string());
        }
        self.notify_ui();
    }

    pub fn handle_cj_telemetry(self: &Arc<Self>, account_id: &str, t: &TelemetryPayload) {
        if let Some(lid) = account_id.strip_prefix(CJ_LEADER_PREFIX) {
            let mut live = self.cj_state.lock().unwrap_or_else(|e| e.into_inner());
            live.leader_connected.insert(lid.to_string());
            live.leader_status.insert(lid.to_string(), t.status_text.clone());
            self.notify_ui();
            return;
        }
        if let Some(mid) = account_id.strip_prefix(CJ_MEMBER_PREFIX) {
            let assigned_lid = {
                let mut live = self.cj_state.lock().unwrap_or_else(|e| e.into_inner());
                live.member_connected.insert(mid.to_string());
                live.member_status.insert(mid.to_string(), t.status_text.clone());
                let changed = !t.char_name.is_empty()
                    && live.member_chars.get(mid).map(|s| s != &t.char_name).unwrap_or(true);
                if changed {
                    live.member_chars.insert(mid.to_string(), t.char_name.clone());
                    live.inflight_assign.get(mid).cloned()
                } else {
                    None
                }
            };
            if !t.char_name.is_empty() {
                let _ = self.store.mutate_cj_members(|list| {
                    if let Some(x) = list.iter_mut().find(|y| y.id == mid) {
                        if x.char_name != t.char_name {
                            x.char_name = t.char_name.clone();
                            return true;
                        }
                    }
                    false
                });
            }
            if let Some(lid) = assigned_lid {
                self.push_cj_leader_allowed(&lid);
            }
            self.notify_ui();
        }
    }

    pub fn handle_cj_event(self: &Arc<Self>, account_id: &str, e: &EventPayload) {
        if let Some(lid) = account_id.strip_prefix(CJ_LEADER_PREFIX) {
            match e.kind.as_str() {
                "clan_leader_info" => {
                    let parts: Vec<&str> = e.message.split('|').collect();
                    if parts.len() >= 6 {
                        let cid: i32 = parts[0].parse().unwrap_or(0);
                        let cname = parts[1].trim().to_string();
                        let curr: i32 = parts[2].parse().unwrap_or(0);
                        let max: i32 = parts[3].parse().unwrap_or(0);
                        let ch = parts[4].trim().to_string();
                        let role: i32 = parts[5].parse().unwrap_or(-1);
                        let _ = self.store.mutate_cj_leaders(|list| {
                            if let Some(l) = list.iter_mut().find(|x| x.id == lid) {
                                l.clan_id = cid;
                                l.clan_name = cname.clone();
                                l.curr_member = curr;
                                l.max_member = max;
                                l.char_name = ch.clone();
                                if role != 0 {
                                    l.status = "error".into();
                                    l.error_msg = format!("Không phải Bang chủ (role={})", role);
                                } else {
                                    l.status = "accepting".into();
                                    l.error_msg.clear();
                                }
                                l.updated_at = now_unix_ms();
                                return true;
                            }
                            false
                        });
                        self.push_cj_leader_allowed(lid);
                        let mgr = self.clone();
                        tokio::spawn(async move { mgr.schedule_cj_members().await; });
                    }
                }
                "clan_leader_error" => {
                    let msg = if e.message == "no_clan" {
                        "Acc chủ bang chưa có bang!".to_string()
                    } else {
                        format!("Lỗi chủ bang: {}", e.message)
                    };
                    let _ = self.store.mutate_cj_leaders(|list| {
                        if let Some(l) = list.iter_mut().find(|x| x.id == lid) {
                            l.status = "error".into();
                            l.error_msg = msg.clone();
                            l.updated_at = now_unix_ms();
                            return true;
                        }
                        false
                    });
                    let mut live = self.cj_state.lock().unwrap_or_else(|e| e.into_inner());
                    live.leader_running.remove(lid);
                    live.leader_connected.remove(lid);
                    drop(live);
                    let _ = self.hub.send_to(account_id, "exit", None);
                    self.shards.stop_account(account_id);
                    self.notify_ui();
                }
                _ => {}
            }
            return;
        }

        if let Some(mid) = account_id.strip_prefix(CJ_MEMBER_PREFIX) {
            match e.kind.as_str() {
                "clan_request_sent" => {
                    let parts: Vec<&str> = e.message.split('|').collect();
                    let ch = parts.get(2).copied().unwrap_or("").trim().to_string();
                    let assigned_lid = {
                        let mut live = self.cj_state.lock().unwrap_or_else(|e| e.into_inner());
                        if !ch.is_empty() {
                            live.member_chars.insert(mid.to_string(), ch);
                        }
                        live.inflight_assign.get(mid).cloned()
                    };
                    if let Some(lid) = assigned_lid {
                        self.push_cj_leader_allowed(&lid);
                    }
                }
                "clan_join_result" => {
                    let parts: Vec<&str> = e.message.split('|').collect();
                    let code = parts.first().copied().unwrap_or("error");
                    let cname = parts.get(2).copied().unwrap_or("");
                    let (st_str, msg) = match code {
                        "joined" => ("joined", format!("Đã vào bang [{}]", cname)),
                        "skipped_has_clan" => ("skipped", format!("Bỏ qua (đã ở bang [{}])", cname)),
                        "err_solo_leader" => ("error", format!("Chủ bang [{}] 1 mình không rời được", cname)),
                        "err_leave_failed" => ("error", format!("Rời bang cũ [{}] thất bại", cname)),
                        "full" => ("error", "Bang đích đã đầy thành viên".into()),
                        "not_found" => ("error", "Không tìm thấy bang đích".into()),
                        "timeout" => ("error", "Chờ duyệt quá hạn 95s".into()),
                        _ => ("error", format!("Lỗi vào bang: {}", code)),
                    };
                    let mgr = self.clone();
                    let mid_s = mid.to_string();
                    let st_owned = st_str.to_string();
                    tokio::spawn(async move {
                        tokio::time::sleep(Duration::from_millis(300)).await;
                        mgr.finish_cj_member(&mid_s, &st_owned, &msg);
                    });
                }
                "fatal_error" => {
                    let mgr = self.clone();
                    let mid_s = mid.to_string();
                    let msg = e.message.clone();
                    tokio::spawn(async move { mgr.finish_cj_member(&mid_s, "error", &msg); });
                }
                _ => {}
            }
        }
    }

    pub fn handle_cj_exit(self: &Arc<Self>, account_id: &str, reason: &str) {
        if let Some(lid) = account_id.strip_prefix(CJ_LEADER_PREFIX) {
            let mut live = self.cj_state.lock().unwrap_or_else(|e| e.into_inner());
            live.leader_running.remove(lid);
            live.leader_connected.remove(lid);
            if !reason.is_empty() && !reason.contains("StoppedByControl") {
                live.leader_status.insert(lid.to_string(), reason.to_string());
            }
            self.notify_ui();
        } else if let Some(mid) = account_id.strip_prefix(CJ_MEMBER_PREFIX) {
            let was_running = {
                let live = self.cj_state.lock().unwrap_or_else(|e| e.into_inner());
                live.member_running.contains(mid)
            };
            if was_running {
                let is_fatal = reason.contains("FatalAuth") || reason.to_ascii_lowercase().contains("proxy error");
                let status = if is_fatal { "error" } else { "pending" };
                let msg = if reason.is_empty() { "Đã thoát".into() } else { reason.to_string() };
                let mgr = self.clone();
                let mid_s = mid.to_string();
                let st_o = status.to_string();
                tokio::spawn(async move { mgr.finish_cj_member(&mid_s, &st_o, &msg); });
            }
        }
    }
}
