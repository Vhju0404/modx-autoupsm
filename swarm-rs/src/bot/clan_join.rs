//! Standalone Tab 2 ("Tự Tham Gia Bang") Member Engine.
//! Handles isolated clan-join workflow with optional Leave Old Clan (`Service.leaveClan`, `cmd = -55`):
//! 1. Already in target clan -> mark `joined` immediately (never leaves!).
//! 2. In different clan & `!leave_old_clan` -> mark `skipped_has_clan` & exit.
//! 3. In different clan & `leave_old_clan`:
//!    - Solo leader (`role == 0 && curr_member <= 1`, `Panel.cs:3525-3545`) -> fail-fast `err_solo_leader`.
//!    - Otherwise send `cmd = -55`, wait `clan_id <= 0` -> search (`-47`) + apply (`-51`) -> wait accept -> `joined` & exit!

use crate::bot::fsm::BotEvent;
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::SessionState;
use crate::text::fold_vi;

#[derive(Default)]
pub struct ClanJoinMemberEngine {
    pub active: bool,
    pub target_clan_id: i32,
    pub target_clan_name: String,
    pub leave_old_clan: bool,

    world_entered_ms: i64,
    leave_attempts: u8,
    last_leave_ms: i64,
    leave_started_ms: i64,
    leave_rejected: bool,

    search_attempts: u8,
    last_search_ms: i64,
    req_sent: bool,
    req_started_ms: i64,
    last_req_ms: i64,
    feedback_full: bool,
    done_emitted: bool,
}

impl ClanJoinMemberEngine {
    pub fn configure(&mut self, role: &str, clan_id: i32, clan_name: &str, mode: &str) {
        self.active = role.eq_ignore_ascii_case("clan_join_member");
        self.target_clan_id = clan_id;
        self.target_clan_name = clan_name.trim().to_string();
        self.leave_old_clan = mode.eq_ignore_ascii_case("leave_and_join");
        self.reset_runtime();
    }

    pub fn on_reconnect(&mut self) {
        self.world_entered_ms = 0;
        self.last_leave_ms = 0;
        self.last_search_ms = 0;
        self.last_req_ms = 0;
    }

    fn reset_runtime(&mut self) {
        self.world_entered_ms = 0;
        self.leave_attempts = 0;
        self.last_leave_ms = 0;
        self.leave_started_ms = 0;
        self.leave_rejected = false;
        self.search_attempts = 0;
        self.last_search_ms = 0;
        self.req_sent = false;
        self.req_started_ms = 0;
        self.last_req_ms = 0;
        self.feedback_full = false;
        self.done_emitted = false;
    }

    pub fn on_server_notice(&mut self, text: &str) {
        if !self.active || self.done_emitted {
            return;
        }
        let f = fold_vi(text);
        if self.leave_attempts > 0
            && (f.contains("khongtheroibang")
                || f.contains("phainhuongquyen")
                || f.contains("khongduocroi")
                || f.contains("bangchu"))
        {
            self.leave_rejected = true;
        }
        if self.req_sent
            && (f.contains("banghoidaday")
                || f.contains("bangday")
                || f.contains("thanhvienday")
                || f.contains("daduthanhvien")
                || f.contains("banghoidadu")
                || f.contains("sothanhvientoida"))
        {
            self.feedback_full = true;
        }
    }

    fn matches_target(&self, st: &SessionState) -> bool {
        if st.clan_id <= 0 {
            return false;
        }
        if self.target_clan_id > 0 && st.clan_id == self.target_clan_id {
            return true;
        }
        !self.target_clan_name.is_empty()
            && !st.clan_name.trim().is_empty()
            && st.clan_name.trim().eq_ignore_ascii_case(&self.target_clan_name)
    }

    fn finish(&mut self, code: &str, st: &SessionState, events: &mut Vec<BotEvent>, msg: String) -> String {
        if !self.done_emitted {
            self.done_emitted = true;
            events.push(BotEvent::Custom(
                "clan_join_result".into(),
                format!(
                    "{}|{}|{}|{}",
                    code,
                    st.clan_id,
                    st.clan_name.trim(),
                    st.char_name.trim()
                ),
            ));
            events.push(BotEvent::RequestExit);
        }
        msg
    }

    pub fn tick(
        &mut self,
        st: &SessionState,
        now_ms: i64,
        out: &mut Vec<Packet>,
        events: &mut Vec<BotEvent>,
    ) -> String {
        if self.done_emitted {
            return "Hoàn tất vào bang — đóng tab...".into();
        }
        if self.world_entered_ms == 0 {
            self.world_entered_ms = now_ms;
        }
        let elapsed = now_ms - self.world_entered_ms;

        // Wait briefly for server `-53` clan info packet so `clan_id / clan_role / clan_curr_member` are authoritative.
        let clan_ready = st.clan_info_received
            || (st.clan_id <= 0 && elapsed >= 2_500)
            || elapsed >= 6_000;
        if !clan_ready {
            return "Đang kiểm tra trạng thái bang hiện tại...".into();
        }

        if self.target_clan_id <= 0 && self.target_clan_name.is_empty() {
            return self.finish("err_no_target", st, events, "Chưa chỉ định bang đích".into());
        }

        // Case 1: Already in target clan -> DONE immediately (never leave!).
        if self.matches_target(st) {
            return self.finish(
                "joined",
                st,
                events,
                format!("Đã ở trong bang [{}] — hoàn tất!", st.clan_name.trim()),
            );
        }

        // Case 2: Currently in a DIFFERENT clan.
        if st.clan_id > 0 {
            if !self.leave_old_clan {
                return self.finish(
                    "skipped_has_clan",
                    st,
                    events,
                    format!("Đã có bang khác [{}] (tắt rời bang cũ)", st.clan_name.trim()),
                );
            }
            // Panel.cs:3525-3545: Solo Clan Leader cannot leave clan (UI hides leave button).
            if st.clan_info_received && st.clan_role == 0 && st.clan_curr_member <= 1 {
                return self.finish(
                    "err_solo_leader",
                    st,
                    events,
                    format!("Chủ bang [{}] 1 mình — game không cho rời", st.clan_name.trim()),
                );
            }
            if self.leave_rejected {
                return self.finish(
                    "err_leave_failed",
                    st,
                    events,
                    format!("Server từ chối rời bang [{}]", st.clan_name.trim()),
                );
            }
            if self.leave_started_ms == 0 {
                self.leave_started_ms = now_ms;
            }
            if self.leave_attempts >= 3 && now_ms - self.last_leave_ms >= 4_000 {
                return self.finish(
                    "err_leave_failed",
                    st,
                    events,
                    format!("Rời bang cũ [{}] quá hạn", st.clan_name.trim()),
                );
            }
            if self.last_leave_ms == 0 || now_ms - self.last_leave_ms >= 4_000 {
                self.last_leave_ms = now_ms;
                self.leave_attempts = self.leave_attempts.saturating_add(1);
                out.push(tx::leave_clan());
            }
            return format!(
                "Đang rời bang cũ [{}] ({}/3)...",
                st.clan_name.trim(),
                self.leave_attempts
            );
        }

        // Case 3: Free (no clan) -> resolve target clan ID if needed, then send join request `-51`.
        if self.feedback_full {
            return self.finish(
                "full",
                st,
                events,
                format!("Bang [{}] đã đầy thành viên", self.target_clan_name),
            );
        }
        if self.target_clan_id <= 0 {
            let want = self.target_clan_name.to_lowercase();
            if let Some((cid, name, cur, max)) = st
                .clan_candidates
                .iter()
                .find(|(_, n, _, _)| n.trim().to_lowercase() == want)
            {
                if *max > 0 && *cur >= *max {
                    return self.finish(
                        "full",
                        st,
                        events,
                        format!("Bang [{}] đầy ({}/{})", name, cur, max),
                    );
                }
                self.target_clan_id = *cid;
            } else {
                if self.search_attempts >= 4 && now_ms - self.last_search_ms >= 4_000 {
                    return self.finish(
                        "not_found",
                        st,
                        events,
                        format!("Không tìm thấy bang [{}]", self.target_clan_name),
                    );
                }
                if self.last_search_ms == 0 || now_ms - self.last_search_ms >= 4_000 {
                    self.last_search_ms = now_ms;
                    self.search_attempts = self.search_attempts.saturating_add(1);
                    out.push(tx::search_clan(&self.target_clan_name));
                }
                return format!(
                    "Tìm bang [{}] ({}/4)...",
                    self.target_clan_name, self.search_attempts
                );
            }
        }

        if self.req_started_ms == 0 {
            self.req_started_ms = now_ms;
        }
        if now_ms - self.req_started_ms >= 95_000 {
            return self.finish(
                "timeout",
                st,
                events,
                format!("Chờ chủ bang [{}] duyệt quá 95s", self.target_clan_name),
            );
        }

        if !self.req_sent || now_ms - self.last_req_ms >= 14_000 {
            self.last_req_ms = now_ms;
            out.push(tx::clan_message(2, None, self.target_clan_id));
            if !self.req_sent {
                self.req_sent = true;
                events.push(BotEvent::Custom(
                    "clan_request_sent".into(),
                    format!(
                        "{}|{}|{}",
                        self.target_clan_name,
                        self.target_clan_id,
                        st.char_name.trim()
                    ),
                ));
            }
        }
        format!(
            "Đã xin vào bang [{}] — chờ chủ bang duyệt...",
            self.target_clan_name
        )
    }
}

/// Guard for Tab 3 (`Setup Tới Win DT`): returns `Some(msg)` and emits `windt_prereq_not_met` + `RequestExit`
/// when an account enters with `task_id < 17` (hasn't finished NV #16 Thách Đấu thắng 10 người yet).
pub fn check_windt_prereq_violation(
    is_windt: bool,
    st: &SessionState,
    world_ms: i64,
    events: &mut Vec<BotEvent>,
) -> Option<String> {
    if !is_windt || st.is_training_map() {
        return None;
    }
    if st.task.task_id > 0 && st.task.task_id < 17 && world_ms >= 2_000 {
        let msg = format!(
            "Acc mới NV #{} — Setup Tới Win DT chỉ áp dụng cho acc đã xong NV #16 (Thách Đấu 10 người)!",
            st.task.task_id
        );
        events.push(BotEvent::Custom("windt_prereq_not_met".into(), msg.clone()));
        events.push(BotEvent::RequestExit);
        return Some(msg);
    }
    None
}
