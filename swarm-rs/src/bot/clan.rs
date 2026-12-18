use std::collections::{HashMap, HashSet};

use crate::bot::fsm::BotEvent;
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::SessionState;
use crate::text::fold_vi;

/// Coordinates both Clan Leader auto-probe/accept (`account_role == "clan_leader"`)
/// and Clone clan-join pipeline (`pipeline_wait` / `wait_accept` / `send_only`).
#[derive(Default)]
pub struct ClanCoordinator {
    pub is_clan_leader: bool,
    pub assigned_clan_id: i32,
    pub assigned_clan_name: String,
    pub clan_join_mode: String,

    pub leader_accept_all: bool,
    pub leader_allowed_chars: HashSet<String>,

    leader_world_entered_ms: i64,
    leader_info_sent: bool,
    leader_last_info_ms: i64,
    leader_last_reported_members: i32,
    leader_err_sent: bool,
    leader_last_accept_ms: i64,
    leader_accepted_until_ms: HashMap<i32, i64>,
    leader_logged_msg_ids: HashSet<i32>,
    leader_wait_since_ms: i64,
    leader_last_resync_ms: i64,

    clone_last_ready_ms: i64,
    clone_req_sent: bool,
    clone_last_req_ms: i64,
    clone_last_search_ms: i64,
    clone_search_attempts: u32,
    clone_joined_sent: bool,
    clone_send_only_done: bool,
    clone_feedback_full: bool,
    clone_feedback_sent: bool,
}

impl ClanCoordinator {
    pub fn configure(
        &mut self,
        account_role: &str,
        assigned_clan_id: i32,
        assigned_clan_name: &str,
        clan_join_mode: &str,
    ) {
        self.is_clan_leader = account_role.eq_ignore_ascii_case("clan_leader");
        self.assigned_clan_id = assigned_clan_id;
        self.assigned_clan_name = assigned_clan_name.trim().to_string();
        self.clan_join_mode = clan_join_mode.trim().to_string();
    }

    pub fn promote_to_auto_leader(&mut self) {
        self.is_clan_leader = true;
        self.clan_join_mode.clear();
        self.leader_info_sent = false;
        self.leader_last_info_ms = 0;
        self.leader_err_sent = false;
        self.leader_wait_since_ms = 0;
    }

    pub fn release_auto_leader(&mut self) {
        self.is_clan_leader = false;
        self.leader_accept_all = false;
        self.leader_allowed_chars.clear();
        self.leader_wait_since_ms = 0;
    }

    pub fn is_clone_pipeline_active(&self) -> bool {
        !self.is_clan_leader
            && matches!(
                self.clan_join_mode.as_str(),
                "pipeline_wait" | "wait_accept" | "send_only"
            )
    }

    pub fn is_clone_pipeline_done(&self, st: &SessionState) -> bool {
        if !self.is_clone_pipeline_active() {
            return true;
        }
        if st.has_clan() {
            return true;
        }
        self.clan_join_mode == "send_only" && self.clone_send_only_done
    }

    pub fn on_reconnect(&mut self) {
        self.leader_world_entered_ms = 0;
        self.leader_info_sent = false;
        self.leader_last_info_ms = 0;
        self.leader_err_sent = false;
        self.leader_wait_since_ms = 0;
        self.clone_last_ready_ms = 0;
        self.clone_last_search_ms = 0;
        self.clone_last_req_ms = 0;
        self.clone_feedback_full = false;
        self.clone_feedback_sent = false;
    }

    pub fn apply_assign(&mut self, clan_id: i32, clan_name: &str, mode: &str) {
        self.assigned_clan_id = clan_id;
        self.assigned_clan_name = clan_name.trim().to_string();
        if !mode.trim().is_empty() {
            self.clan_join_mode = mode.trim().to_string();
        }
        self.clone_req_sent = false;
        self.clone_last_req_ms = 0;
        self.clone_last_search_ms = 0;
        self.clone_search_attempts = 0;
        self.clone_send_only_done = false;
        self.clone_feedback_full = false;
        self.clone_feedback_sent = false;
    }

    pub fn apply_pipeline_sync(&mut self, clan_id: i32, clan_name: &str, mode: &str) {
        let m = mode.trim();
        self.clan_join_mode = m.to_string();
        if m.is_empty() || m == "pipeline_wait" {
            self.assigned_clan_id = 0;
            self.assigned_clan_name.clear();
        } else {
            self.assigned_clan_id = clan_id;
            self.assigned_clan_name = clan_name.trim().to_string();
        }
        self.clone_last_ready_ms = 0;
        self.clone_req_sent = false;
        self.clone_last_req_ms = 0;
        self.clone_last_search_ms = 0;
        self.clone_search_attempts = 0;
        self.clone_send_only_done = false;
        self.clone_feedback_full = false;
        self.clone_feedback_sent = false;
    }

    pub fn apply_leader_config(&mut self, accept_all: bool, allowed: Vec<String>, promote: bool) {
        if promote && !self.is_clan_leader {
            self.promote_to_auto_leader();
        }
        self.leader_accept_all = accept_all;
        self.leader_allowed_chars.clear();
        for ch in allowed {
            let norm = ch.trim().to_lowercase();
            if !norm.is_empty() {
                self.leader_allowed_chars.insert(norm);
            }
        }
    }

    pub fn on_server_notice(&mut self, text: &str) {
        if !self.is_clone_pipeline_active() {
            return;
        }
        let searching = self.assigned_clan_id <= 0 && !self.assigned_clan_name.is_empty() && self.clone_search_attempts > 0;
        if !self.clone_req_sent && !searching {
            return;
        }
        let f = fold_vi(text);
        if self.clone_req_sent
            && (f.contains("banghoidaday")
                || f.contains("bangday")
                || f.contains("thanhvienday")
                || f.contains("daduthanhvien")
                || f.contains("banghoidadu")
                || f.contains("sothanhvientoida"))
        {
            self.clone_feedback_full = true;
        } else if self.clone_req_sent
            && (f.contains("daguiyeucau")
                || f.contains("daxinvao")
                || f.contains("chobangchu")
                || f.contains("xinvaobang"))
        {
            self.clone_feedback_sent = true;
        } else if searching && (f.contains("khongtimthaybang") || f.contains("bangkhongtontai")) {
            self.clone_search_attempts = 99;
        }
    }

    /// Safe, zero-action Leader loop: reads `-53` clan info & auto-accepts matching `-51` join requests via `-49`.
    pub fn tick_leader(
        &mut self,
        st: &mut SessionState,
        now_ms: i64,
        out: &mut Vec<Packet>,
        events: &mut Vec<BotEvent>,
    ) -> String {
        if self.leader_world_entered_ms == 0 {
            self.leader_world_entered_ms = now_ms;
        }
        if !st.clan_info_received {
            if now_ms - self.leader_world_entered_ms >= 9_000 && !self.leader_err_sent {
                self.leader_err_sent = true;
                events.push(BotEvent::Custom(
                    "clan_leader_error".into(),
                    "timeout_no_clan_packet".into(),
                ));
            }
            return "Chủ bang: đang đọc thông tin bang...".into();
        }
        if st.clan_id <= 0 || st.clan_name.trim().is_empty() {
            if !self.leader_err_sent {
                self.leader_err_sent = true;
                events.push(BotEvent::Custom("clan_leader_error".into(), "no_clan".into()));
            }
            return "Chủ bang: tài khoản chưa có bang".into();
        }

        let members_changed = st.clan_curr_member != self.leader_last_reported_members;
        if !self.leader_info_sent || members_changed || now_ms - self.leader_last_info_ms >= 15_000 {
            self.leader_info_sent = true;
            self.leader_last_info_ms = now_ms;
            self.leader_last_reported_members = st.clan_curr_member;
            events.push(BotEvent::Custom(
                "clan_leader_info".into(),
                format!(
                    "{}|{}|{}|{}|{}|{}",
                    st.clan_id,
                    st.clan_name.trim(),
                    st.clan_curr_member,
                    st.clan_max_member,
                    st.char_name.trim(),
                    st.clan_role
                ),
            ));
        }

        if st.clan_role != 0 {
            if !self.leader_err_sent {
                self.leader_err_sent = true;
                events.push(BotEvent::Custom(
                    "clan_leader_error".into(),
                    format!("not_leader:role={}", st.clan_role),
                ));
            }
            return format!(
                "Chủ bang [{}]: không phải Bang chủ (role={})",
                st.clan_name, st.clan_role
            );
        }

        for req in &st.clan_join_requests {
            if self.leader_logged_msg_ids.len() < 64 && self.leader_logged_msg_ids.insert(req.id) {
                events.push(BotEvent::QuestInfo(format!(
                    "ClanMsg type=2 id={} name='{}' allowed={}",
                    req.id,
                    req.player_name,
                    self.is_char_allowed(&req.player_name)
                )));
            }
        }
        if self.leader_last_accept_ms == 0 || now_ms - self.leader_last_accept_ms >= 5_200 {
            if let Some(req) = st.clan_join_requests.iter().find(|r| {
                let cooling = self.leader_accepted_until_ms.get(&r.id).copied().unwrap_or(0) > now_ms;
                !cooling && self.is_char_allowed(&r.player_name)
            }).cloned() {
                if self.leader_accepted_until_ms.len() >= 512 {
                    self.leader_accepted_until_ms.clear();
                }
                self.leader_accepted_until_ms.insert(req.id, now_ms + 15_000);
                self.leader_last_accept_ms = now_ms;
                self.leader_wait_since_ms = 0;
                out.push(tx::join_clan(req.id, 0)); // cmd=-49, action=0 ACCEPT
                events.push(BotEvent::Custom(
                    "clan_leader_accepted".into(),
                    format!(
                        "{}|{}|{}|{}",
                        req.player_name.trim(),
                        req.player_id,
                        st.clan_id,
                        st.clan_name.trim()
                    ),
                ));
                return format!(
                    "Chủ bang [{}] ({}/{}) — Đã duyệt {}",
                    st.clan_name, st.clan_curr_member, st.clan_max_member, req.player_name
                );
            }
        }

        // TeaMobi occasionally drops live `-51` join-request broadcasts while the leader changes maps/zones,
        // while subsequent clone retries are silently deduplicated server-side. If pending allowed clones wait
        // >= 45s with zero matching request in `st.clan_join_requests`, reconnect once (60s cooldown) so fresh
        // `-53` delivers the server's authoritative pending request queue immediately.
        let waiting_for_missing_req = !self.leader_allowed_chars.is_empty()
            && (st.clan_max_member <= 0 || st.clan_curr_member < st.clan_max_member)
            && !st
                .clan_join_requests
                .iter()
                .any(|r| self.is_char_allowed(&r.player_name));
        if waiting_for_missing_req {
            if self.leader_wait_since_ms == 0 {
                self.leader_wait_since_ms = now_ms;
            } else if now_ms - self.leader_wait_since_ms >= 45_000
                && (self.leader_last_resync_ms == 0 || now_ms - self.leader_last_resync_ms >= 60_000)
            {
                self.leader_last_resync_ms = now_ms;
                self.leader_wait_since_ms = 0;
                events.push(BotEvent::StuckRestart(format!(
                    "Chủ bang [{}] đồng bộ lại danh sách đơn xin vào bang (-53) sau 45s chờ",
                    st.clan_name
                )));
                return format!("Chủ bang [{}]: đồng bộ lại đơn xin vào bang...", st.clan_name);
            }
        } else {
            self.leader_wait_since_ms = 0;
        }

        let scope = if self.leader_accept_all {
            "ALL".to_string()
        } else {
            format!("{} clone", self.leader_allowed_chars.len())
        };
        format!(
            "Chủ bang [{}] ({}/{}, đơn={}) — Trực duyệt ({})",
            st.clan_name,
            st.clan_curr_member,
            st.clan_max_member,
            st.clan_join_requests.len(),
            scope
        )
    }

    fn is_char_allowed(&self, player_name: &str) -> bool {
        if self.leader_accept_all {
            return true;
        }
        let norm = player_name.trim().trim_start_matches('$').to_lowercase();
        if norm.is_empty() {
            return false;
        }
        if self.leader_allowed_chars.contains(&norm) {
            return true;
        }
        norm.split_whitespace()
            .next()
            .map(|tok| self.leader_allowed_chars.contains(tok))
            .unwrap_or(false)
    }

    /// Runs when a pipeline-managed clone has reached NV #12 (clan quest step).
    /// Returns `Some(status)` while still coordinating; returns `None` once done so milestone completes.
    pub fn tick_clone(
        &mut self,
        st: &SessionState,
        now_ms: i64,
        out: &mut Vec<Packet>,
        events: &mut Vec<BotEvent>,
    ) -> Option<String> {
        if !self.is_clone_pipeline_active() {
            return None;
        }
        if st.has_clan() {
            if !self.clone_joined_sent {
                self.clone_joined_sent = true;
                events.push(BotEvent::Custom(
                    "clan_joined".into(),
                    format!("{}|{}|{}", st.clan_name.trim(), st.clan_id, st.char_name.trim()),
                ));
            }
            return None;
        }

        if self.clan_join_mode == "pipeline_wait"
            || (self.assigned_clan_id <= 0 && self.assigned_clan_name.is_empty())
        {
            if self.clone_last_ready_ms == 0 || now_ms - self.clone_last_ready_ms >= 10_000 {
                self.clone_last_ready_ms = now_ms;
                events.push(BotEvent::Custom(
                    "clan_ready".into(),
                    format!("{}|{}", st.char_name.trim(), st.task.task_id),
                ));
            }
            return Some("Đạt NV Bang -> chờ QLTK phân bổ Bang...".into());
        }

        if self.clone_feedback_full {
            let cname = self.assigned_clan_name.clone();
            let cid = self.assigned_clan_id;
            events.push(BotEvent::Custom("clan_full".into(), format!("{}|{}", cname, cid)));
            self.reset_to_wait();
            return Some(format!("Bang {} đã đầy -> xin phân bổ lại", cname));
        }

        // Resolve exact clan ID if only name was assigned (Mode 2 manual list)
        if self.assigned_clan_id <= 0 {
            let want = self.assigned_clan_name.trim().to_lowercase();
            if let Some((cid, name, cur, max)) = st
                .clan_candidates
                .iter()
                .find(|(_, n, _, _)| n.trim().to_lowercase() == want)
            {
                if *max > 0 && *cur >= *max {
                    events.push(BotEvent::Custom("clan_full".into(), format!("{}|{}", name, cid)));
                    self.reset_to_wait();
                    return Some(format!("Bang {} đầy ({}/{}) -> xin phân bổ lại", name, cur, max));
                }
                self.assigned_clan_id = *cid;
            } else {
                if self.clone_search_attempts >= 4 && now_ms - self.clone_last_search_ms >= 4_500 {
                    let cname = self.assigned_clan_name.clone();
                    events.push(BotEvent::Custom("clan_not_found".into(), cname.clone()));
                    self.reset_to_wait();
                    return Some(format!("Không thấy Bang {} -> xin phân bổ lại", cname));
                }
                if self.clone_last_search_ms == 0 || now_ms - self.clone_last_search_ms >= 4_500 {
                    self.clone_last_search_ms = now_ms;
                    self.clone_search_attempts += 1;
                    out.push(tx::search_clan(&self.assigned_clan_name));
                }
                return Some(format!(
                    "Tìm Bang chính xác: {} ({}/4)",
                    self.assigned_clan_name, self.clone_search_attempts
                ));
            }
        }

        // Send join request `-51 (type=2, clanId)`
        let retry_gap = if self.clan_join_mode == "wait_accept" { 18_000 } else { 8_000 };
        if !self.clone_req_sent || now_ms - self.clone_last_req_ms >= retry_gap {
            self.clone_last_req_ms = now_ms;
            out.push(tx::clan_message(2, None, self.assigned_clan_id));
            if !self.clone_req_sent {
                self.clone_req_sent = true;
                events.push(BotEvent::Custom(
                    "clan_request_sent".into(),
                    format!(
                        "{}|{}|{}",
                        self.assigned_clan_name,
                        self.assigned_clan_id,
                        st.char_name.trim()
                    ),
                ));
            }
        }

        if self.clan_join_mode == "send_only"
            && self.clone_req_sent
            && (self.clone_feedback_sent || now_ms - self.clone_last_req_ms >= 3_500)
        {
            self.clone_send_only_done = true;
            return None;
        }

        Some(format!(
            "Đã xin vào Bang {} — chờ chủ bang duyệt...",
            self.assigned_clan_name
        ))
    }

    fn reset_to_wait(&mut self) {
        self.assigned_clan_id = 0;
        self.assigned_clan_name.clear();
        self.clan_join_mode = "pipeline_wait".into();
        self.clone_req_sent = false;
        self.clone_last_req_ms = 0;
        self.clone_last_search_ms = 0;
        self.clone_search_attempts = 0;
        self.clone_last_ready_ms = 0;
        self.clone_feedback_full = false;
        self.clone_feedback_sent = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::ClanJoinRequest;

    #[test]
    fn leader_probes_and_accepts_allowed_join_request_with_cmd_neg49_action_0() {
        let mut cc = ClanCoordinator::default();
        cc.configure("clan_leader", 0, "", "");
        cc.apply_leader_config(false, vec!["CloneA".into()], false);

        let mut st = SessionState::default();
        st.char_name = "LeaderX".into();
        st.clan_info_received = true;
        st.clan_id = 777;
        st.clan_name = "BangVip".into();
        st.clan_curr_member = 2;
        st.clan_max_member = 10;
        st.clan_role = 0;
        st.clan_join_requests.push(ClanJoinRequest {
            id: 9001,
            player_id: 55,
            player_name: "Stranger".into(),
        });
        st.clan_join_requests.push(ClanJoinRequest {
            id: 9002,
            player_id: 56,
            player_name: "clonea (331,7 k)".into(),
        });

        let mut out = Vec::new();
        let mut evs = Vec::new();
        let status = cc.tick_leader(&mut st, 2000, &mut out, &mut evs);
        assert!(status.contains("clonea"));
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].cmd, -49);
        assert_eq!(out[0].data, vec![0, 0, 0x23, 0x2a, 0]); // 9002 big-endian + action=0 (ACCEPT)
        assert!(evs.iter().any(|e| matches!(e, BotEvent::Custom(k, v) if k == "clan_leader_info" && v == "777|BangVip|2|10|LeaderX|0")));
        assert!(evs.iter().any(|e| matches!(e, BotEvent::Custom(k, v) if k == "clan_leader_accepted" && v == "clonea (331,7 k)|56|777|BangVip")));
        // Non-destructive queue (1-1 C# UpSmClanCoordinator): request stays under 15s TTL for retry if server cooldown dropped first -49
        assert_eq!(st.clan_join_requests.len(), 2);
        out.clear();
        evs.clear();
        let wait_st = cc.tick_leader(&mut st, 8_000, &mut out, &mut evs);
        assert!(out.is_empty() && wait_st.contains("đơn=2"), "must respect 15s TTL before retrying: {wait_st}");
        let retry_st = cc.tick_leader(&mut st, 18_000, &mut out, &mut evs);
        assert!(retry_st.contains("clonea") && out.len() == 1 && out[0].cmd == -49, "must retry join_clan after 15s TTL");
    }

    #[test]
    fn clone_pipeline_wait_assign_exact_match_and_send_only() {
        let mut cc = ClanCoordinator::default();
        cc.configure("clone", 0, "", "pipeline_wait");

        let mut st = SessionState::default();
        st.char_name = "Cut01".into();
        st.task.task_id = 12;

        let mut out = Vec::new();
        let mut evs = Vec::new();
        assert!(cc.tick_clone(&st, 1000, &mut out, &mut evs).is_some());
        assert!(evs.iter().any(|e| matches!(e, BotEvent::Custom(k, v) if k == "clan_ready" && v == "Cut01|12")));
        assert!(!cc.is_clone_pipeline_done(&st));

        // Assign manual clan name (no ID yet) -> sends search_clan
        cc.apply_assign(0, "BangTest", "send_only");
        out.clear();
        evs.clear();
        assert!(cc.tick_clone(&st, 2000, &mut out, &mut evs).is_some());
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].cmd, -47);

        // Server returns partial + exact match -> must pick exact match only
        st.clan_candidates = vec![
            (10, "BangTest2".into(), 1, 10),
            (20, "BangTest".into(), 3, 10),
        ];
        out.clear();
        evs.clear();
        assert!(cc.tick_clone(&st, 3000, &mut out, &mut evs).is_some());
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].cmd, -51);
        assert!(evs.iter().any(|e| matches!(e, BotEvent::Custom(k, v) if k == "clan_request_sent" && v == "BangTest|20|Cut01")));

        // After 3.5s send_only completes
        out.clear();
        assert!(cc.tick_clone(&st, 7000, &mut out, &mut evs).is_none());
        assert!(cc.is_clone_pipeline_done(&st));
    }

    #[test]
    fn notice_guard_blocks_false_full_and_pipeline_sync_disables_cleanly() {
        let mut cc = ClanCoordinator::default();
        cc.configure("clone", 77, "BangVip", "wait_accept");
        // Before sending join request, generic "Đã đủ..." notice must NOT flag clan_full
        cc.on_server_notice("Bạn đã đủ tiềm năng để nâng cấp");
        assert!(!cc.clone_feedback_full);
        cc.on_server_notice("Bảng xếp hạng hôm nay đầy rồi");
        assert!(!cc.clone_feedback_full);

        // Toggle pipeline OFF mid-run -> clears clan_join_mode cleanly
        cc.apply_pipeline_sync(0, "", "");
        assert!(!cc.is_clone_pipeline_active());
        assert!(cc.is_clone_pipeline_done(&SessionState::default()));
    }

    #[test]
    fn leader_triggers_resync_after_45s_waiting_for_dropped_clan_msg() {
        let mut cc = ClanCoordinator::default();
        cc.configure("clan_leader", 0, "", "");
        cc.apply_leader_config(false, vec!["spnhxe5".into()], true);

        let mut st = SessionState::default();
        st.char_name = "fztcjp15".into();
        st.clan_info_received = true;
        st.clan_id = 1769070;
        st.clan_name = "fztcjp15".into();
        st.clan_curr_member = 4;
        st.clan_max_member = 10;
        st.clan_role = 0;
        // Stale prior requests only (spnhxe5 live -51 was dropped)
        st.clan_join_requests.push(ClanJoinRequest {
            id: 1,
            player_id: 10,
            player_name: "egurr4g (323k)".into(),
        });

        let mut out = Vec::new();
        let mut evs = Vec::new();
        let _ = cc.tick_leader(&mut st, 10_000, &mut out, &mut evs);
        assert!(!evs.iter().any(|e| matches!(e, BotEvent::StuckRestart(_))));

        evs.clear();
        let _ = cc.tick_leader(&mut st, 54_999, &mut out, &mut evs);
        assert!(!evs.iter().any(|e| matches!(e, BotEvent::StuckRestart(_))));

        evs.clear();
        let _ = cc.tick_leader(&mut st, 55_001, &mut out, &mut evs);
        assert!(evs.iter().any(|e| matches!(e, BotEvent::StuckRestart(_))));

        // Cooldown prevents resync spam within 60s
        cc.on_reconnect();
        evs.clear();
        let _ = cc.tick_leader(&mut st, 60_000, &mut out, &mut evs);
        let _ = cc.tick_leader(&mut st, 110_000, &mut out, &mut evs);
        assert!(!evs.iter().any(|e| matches!(e, BotEvent::StuckRestart(_))));
    }
}
