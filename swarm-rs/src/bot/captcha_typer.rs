//! Non-blocking, Mod-PC-paced Captcha typing & anti-double-API coordinator.
//! Shared SSOT by both `nro-swarm` (headless IOCP) and `nro-client` (30 FPS client).
//!
//! Root-cause invariants (verified against Mod PC `AutoCaptchaModule.cs:419-463` & live Super 3 logs):
//! 1. TeaMobi silently drops captcha keystrokes typed too soon after `cmd=-85 sub=0` (~<2.5s);
//!    wait at least `CAPTCHA_MIN_SETTLE_FROM_SPAWN_MS` (2600ms) from captcha spawn AND
//!    `CAPTCHA_MIN_SETTLE_AFTER_ANSWER_MS` (350ms) after the answer arrives before char #0.
//! 2. Emit 1 char every `CAPTCHA_CHAR_INTERVAL_MS` (200ms) WITHOUT blocking the TCP receive loop,
//!    and abort immediately the instant `st.captcha` clears (`cmd=-85 sub=2`).
//! 3. If the captcha still has not cleared after typing finishes and NO `sub=1` (wrong) verdict
//!    arrived, retype the exact same local answer ONCE after `CAPTCHA_LOCAL_RETYPE_WAIT_MS` (5500ms)
//!    with ZERO extra Captcha API calls. Only re-request the API after `sub=1` wrong verdict or
//!    after local retype also failed (`>= 12.5s` since request).

use std::collections::VecDeque;

use crate::state::{CaptchaState, SessionState};

pub const CAPTCHA_MIN_SETTLE_FROM_SPAWN_MS: i64 = 2_600;
pub const CAPTCHA_MIN_SETTLE_AFTER_ANSWER_MS: i64 = 350;
pub const CAPTCHA_CHAR_INTERVAL_MS: i64 = 200;
pub const CAPTCHA_LOCAL_RETYPE_WAIT_MS: i64 = 5_500;
pub const CAPTCHA_API_RETRY_WAIT_MS: i64 = 12_500;
pub const CAPTCHA_MAX_API_RETRIES: u8 = 4;

#[derive(Default, Debug)]
pub struct CaptchaTyper {
    sent_seq: u64,
    sent_at_ms: i64,
    api_retries: u8,
    typing_seq: u64,
    queue: VecDeque<char>,
    ready_at_ms: i64,
    last_char_ms: i64,
    cached_seq: u64,
    cached_answer: String,
    local_retyped: bool,
    finished_at_ms: i64,
}

impl CaptchaTyper {
    pub fn reset(&mut self) {
        self.sent_seq = 0;
        self.sent_at_ms = 0;
        self.api_retries = 0;
        self.typing_seq = 0;
        self.queue.clear();
        self.ready_at_ms = 0;
        self.last_char_ms = 0;
        self.cached_seq = 0;
        self.cached_answer.clear();
        self.local_retyped = false;
        self.finished_at_ms = 0;
    }

    /// Call whenever `st.captcha.is_none()` to drop stale typing queue immediately.
    pub fn on_captcha_cleared(&mut self) {
        if self.sent_seq != 0 || !self.queue.is_empty() || !self.cached_answer.is_empty() {
            self.reset();
        }
    }

    /// Call if TeaMobi reports `cmd=-85 sub=1` (explicitly wrong answer) so we drop the bad cached
    /// answer and allow a fresh solve request after a short 600ms grace (so `captcha_result:wrong`
    /// always reaches QLTK before the next `captcha` solve request!).
    pub fn on_wrong_verdict(&mut self, seq: u64, now_ms: i64) {
        if self.typing_seq == seq {
            self.queue.clear();
            self.typing_seq = 0;
        }
        if self.cached_seq == seq {
            self.cached_answer.clear();
            self.cached_seq = 0;
            self.local_retyped = true;
            self.finished_at_ms = 0;
        }
        if self.sent_seq == seq {
            self.sent_at_ms = now_ms.saturating_sub(CAPTCHA_API_RETRY_WAIT_MS).saturating_add(600);
        }
    }

    /// Returns `true` when the caller should send `cap.png_bytes` to QLTK for API solving.
    /// Never double-sends while an answer is queued, being typed, or eligible for 0-cost local retype.
    pub fn should_request_solve(&mut self, cap: &CaptchaState, now_ms: i64) -> bool {
        if cap.seq != self.sent_seq {
            self.sent_seq = cap.seq;
            self.sent_at_ms = now_ms;
            self.api_retries = 0;
            self.queue.clear();
            self.typing_seq = 0;
            self.cached_seq = 0;
            self.cached_answer.clear();
            self.local_retyped = false;
            self.finished_at_ms = 0;
            return true;
        }
        if self.api_retries >= CAPTCHA_MAX_API_RETRIES {
            return false;
        }
        // Never re-call paid API while still typing current answer or waiting for local retype!
        if !self.queue.is_empty() {
            return false;
        }
        if self.cached_seq == cap.seq && !self.cached_answer.is_empty() && !self.local_retyped {
            return false;
        }
        let elapsed_req = if self.sent_at_ms <= 0 {
            CAPTCHA_API_RETRY_WAIT_MS
        } else {
            now_ms.saturating_sub(self.sent_at_ms)
        };
        let elapsed_fin = if self.finished_at_ms <= 0 {
            CAPTCHA_LOCAL_RETYPE_WAIT_MS
        } else {
            now_ms.saturating_sub(self.finished_at_ms)
        };
        if elapsed_req >= CAPTCHA_API_RETRY_WAIT_MS && elapsed_fin >= CAPTCHA_LOCAL_RETYPE_WAIT_MS {
            self.api_retries = self.api_retries.saturating_add(1);
            self.sent_at_ms = now_ms;
            return true;
        }
        false
    }

    /// Enqueue an answer returned by QLTK without blocking the network/UI loop.
    pub fn on_answer_received(
        &mut self,
        st: &mut SessionState,
        answer: &str,
        now_ms: i64,
    ) {
        let clean = answer.trim();
        let Some(cap) = st.captcha.as_ref() else {
            return;
        };
        if clean.is_empty() || cap.seq == 0 {
            return;
        }
        let seq = cap.seq;
        let spawn_ready = if cap.received_at_ms > 0 {
            cap.received_at_ms.saturating_add(CAPTCHA_MIN_SETTLE_FROM_SPAWN_MS)
        } else {
            now_ms.saturating_add(CAPTCHA_MIN_SETTLE_AFTER_ANSWER_MS)
        };
        let ans_ready = now_ms.saturating_add(CAPTCHA_MIN_SETTLE_AFTER_ANSWER_MS);
        self.typing_seq = seq;
        self.queue.clear();
        for ch in clean.chars() {
            self.queue.push_back(ch);
        }
        self.ready_at_ms = spawn_ready.max(ans_ready);
        self.last_char_ms = 0;
        self.finished_at_ms = 0;
        if self.cached_seq != seq || self.cached_answer != clean {
            self.cached_seq = seq;
            self.cached_answer = clean.to_string();
            self.local_retyped = false;
        }
        st.captcha_answer_started_seq = seq;
    }

    /// Non-blocking tick: returns at most 1 character to transmit right now (`tx::mob_captcha_char`).
    pub fn poll_next_char(&mut self, st: &mut SessionState, now_ms: i64) -> Option<char> {
        let Some(cap) = st.captcha.as_ref() else {
            self.on_captcha_cleared();
            return None;
        };
        let seq = cap.seq;
        if let Some((1, _)) = st.captcha_verdict {
            // TeaMobi explicitly rejected answer -> stop typing/retyping this bad answer!
            self.on_wrong_verdict(seq, now_ms);
            return None;
        }
        if self.typing_seq != seq && !self.queue.is_empty() {
            self.queue.clear();
            self.typing_seq = 0;
        }
        // Zero-cost local retype ONCE if typing finished >= 5.5s ago, captcha is still present,
        // and TeaMobi did NOT report sub=1 (likely an early/dropped packet over proxy).
        if self.queue.is_empty()
            && self.cached_seq == seq
            && !self.cached_answer.is_empty()
            && !self.local_retyped
            && self.finished_at_ms > 0
            && now_ms.saturating_sub(self.finished_at_ms) >= CAPTCHA_LOCAL_RETYPE_WAIT_MS
        {
            self.local_retyped = true;
            self.typing_seq = seq;
            for ch in self.cached_answer.chars() {
                self.queue.push_back(ch);
            }
            self.ready_at_ms = now_ms;
            self.last_char_ms = 0;
            self.finished_at_ms = 0;
            st.captcha_answer_started_seq = seq;
        }
        if self.queue.is_empty() || now_ms < self.ready_at_ms {
            return None;
        }
        if self.last_char_ms > 0 && now_ms.saturating_sub(self.last_char_ms) < CAPTCHA_CHAR_INTERVAL_MS {
            return None;
        }
        let ch = self.queue.pop_front()?;
        self.last_char_ms = now_ms;
        if self.queue.is_empty() {
            self.finished_at_ms = now_ms;
            if st.captcha_seq == seq {
                st.captcha_answer_sent_seq = seq;
            }
        }
        Some(ch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_state(seq: u64, received_at_ms: i64) -> SessionState {
        let mut st = SessionState::default();
        st.captcha_seq = seq;
        st.captcha = Some(CaptchaState {
            png_bytes: vec![1, 2, 3],
            challenge: String::new(),
            seq,
            received_at_ms,
        });
        st
    }

    #[test]
    fn waits_modpc_settle_before_first_char_and_paces_200ms_without_double_api() {
        let mut typer = CaptchaTyper::default();
        let mut st = mk_state(1, 10_000);

        // T=10_000: new captcha -> exactly 1 API request
        assert!(typer.should_request_solve(st.captcha.as_ref().unwrap(), 10_000));
        assert!(!typer.should_request_solve(st.captcha.as_ref().unwrap(), 11_000));

        // T=11_400: API responds fast (1.4s). First char MUST wait until >= 12_600 (2.6s from spawn)!
        typer.on_answer_received(&mut st, "37111", 11_400);
        assert_eq!(typer.poll_next_char(&mut st, 11_500), None);
        assert_eq!(typer.poll_next_char(&mut st, 12_599), None);
        assert_eq!(typer.poll_next_char(&mut st, 12_600), Some('3'));
        // 200ms cadence per character
        assert_eq!(typer.poll_next_char(&mut st, 12_799), None);
        assert_eq!(typer.poll_next_char(&mut st, 12_800), Some('7'));
        assert_eq!(typer.poll_next_char(&mut st, 13_000), Some('1'));
        assert_eq!(typer.poll_next_char(&mut st, 13_200), Some('1'));
        assert_eq!(typer.poll_next_char(&mut st, 13_400), Some('1'));
        assert_eq!(st.captcha_answer_sent_seq, 1);

        // T=17_000 (7s after first request — old bug called API a 2nd time here!): MUST NOT call API!
        assert!(!typer.should_request_solve(st.captcha.as_ref().unwrap(), 17_000));

        // T=18_900 (5.5s after finish, still no sub=2 and no sub=1): local retype fires with 0 API calls!
        assert_eq!(typer.poll_next_char(&mut st, 18_900), Some('3'));
        assert!(!typer.should_request_solve(st.captcha.as_ref().unwrap(), 19_000));

        // Mid-retype, TeaMobi clears captcha (`sub=2`) -> immediately aborts queue!
        st.captcha = None;
        assert_eq!(typer.poll_next_char(&mut st, 19_100), None);
    }

    #[test]
    fn explicit_wrong_verdict_drops_local_cache_and_allows_fresh_api_solve() {
        let mut typer = CaptchaTyper::default();
        let mut st = mk_state(2, 20_000);
        assert!(typer.should_request_solve(st.captcha.as_ref().unwrap(), 20_000));
        typer.on_answer_received(&mut st, "99999", 21_500);
        assert_eq!(typer.poll_next_char(&mut st, 22_600), Some('9'));

        // TeaMobi returns sub=1 (wrong) -> stops typing old bad answer & permits fresh API retry after 600ms grace
        st.captcha_verdict = Some((1, 22_700));
        assert_eq!(typer.poll_next_char(&mut st, 22_700), None);
        assert!(!typer.should_request_solve(st.captcha.as_ref().unwrap(), 22_750));
        assert!(typer.should_request_solve(st.captcha.as_ref().unwrap(), 23_350));
    }
}
