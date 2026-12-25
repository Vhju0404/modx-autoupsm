//! Bò Mộng Thành Tích (Achievements) gem claimer via TeaMobi `cmd = -76`.
//! Ground truth: `Controller.cs:1211-1244`, `Service.cs:349-355`, `Panel.cs:7953`.

use std::collections::HashSet;

use crate::bot::daily::{BO_MONG_MAP_ID, BO_MONG_NPC_ID};
use crate::bot::fsm::BotEvent;
use crate::bot::profile::FarmProfile;
use crate::bot::survival::SurvivalEngine;
use crate::proto::codec::{Packet, Reader};
use crate::proto::tx;
use crate::state::SessionState;
use crate::text::fold_vi;
use crate::world::xmap::{move_toward, Navigator};

const SESSION_TIMEOUT_MS: i64 = 45_000;
const CLAIM_PACE_MS: i64 = 380;
const BACKOFF_MS: i64 = 300_000;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AchievementItem {
    pub info1: String,
    pub info2: String,
    pub money: i16,
    pub is_finish: bool,
    pub is_received: bool,
}

/// Decode `cmd = -76` (mirrors `Controller.cs:1211-1244` 1-to-1).
pub fn parse_achievement_packet(rd: &mut Reader<'_>, st: &mut SessionState) -> Result<(), ()> {
    let sub = rd.read_i8().map_err(|_| ())?;
    if sub == 0 {
        let count = rd.read_i8().map_err(|_| ())?;
        st.achievements.clear();
        if count > 0 {
            for _ in 0..(count as usize) {
                let info1 = rd.read_utf().map_err(|_| ())?;
                let info2 = rd.read_utf().map_err(|_| ())?;
                let money = rd.read_i16().map_err(|_| ())?;
                let is_finish = rd.read_bool().map_err(|_| ())?;
                let is_received = rd.read_bool().map_err(|_| ())?;
                st.achievements.push(AchievementItem {
                    info1,
                    info2,
                    money,
                    is_finish,
                    is_received,
                });
            }
        }
        st.achievements_loaded = true;
    } else if sub == 1 {
        let idx = rd.read_u8().map_err(|_| ())? as usize;
        if let Some(a) = st.achievements.get_mut(idx) {
            a.is_received = true;
        }
    }
    Ok(())
}

pub fn power_achievement_tier(power: i64) -> u8 {
    if power >= 500_000_000 {
        5
    } else if power >= 150_000_000 {
        4
    } else if power >= 50_000_000 {
        3
    } else if power >= 15_000_000 {
        2
    } else if power >= 1_500_000 {
        1
    } else {
        0
    }
}

pub fn pick_achievement_menu_option(options: &[String]) -> Option<usize> {
    for (i, raw) in options.iter().enumerate() {
        let f = fold_vi(raw);
        if f.contains("thanhtich") || (f.contains("nhanngoc") && !f.contains("nhiemvu")) {
            return Some(i);
        }
    }
    None
}

#[derive(Default)]
pub struct AchievementEngine {
    pub active: bool,
    pub for_milestone: bool,
    pub milestone_claimed: bool,
    pub last_claimed_tier: u8,
    session_started_ms: i64,
    last_act_ms: i64,
    last_move_ms: i64,
    last_claim_sent_ms: i64,
    backoff_until_ms: i64,
    no_option_tries: u8,
    sent_indices: HashSet<usize>,
    claimed_count: u32,
    claimed_gems: i32,
}

impl AchievementEngine {
    pub fn on_reconnect(&mut self) {
        self.active = false;
        self.session_started_ms = 0;
        self.last_act_ms = 0;
        self.last_move_ms = 0;
        self.last_claim_sent_ms = 0;
        self.no_option_tries = 0;
        self.sent_indices.clear();
    }

    pub fn wants_milestone_claim(
        &self,
        st: &SessionState,
        prof: &FarmProfile,
        survival: &mut SurvivalEngine,
    ) -> bool {
        let tid = st.task.task_id as i32;
        prof.auto_claim_bo_mong_gems
            && !self.milestone_claimed
            && tid >= 9
            && !survival.is_map_locked(BO_MONG_MAP_ID, tid)
            && !st.is_die
            && st.hp > 0
    }

    pub fn begin_milestone_claim(&mut self, st: &mut SessionState, now_ms: i64) {
        self.start_session(st, true, now_ms);
    }

    pub fn maybe_start_tier_claim(
        &mut self,
        st: &mut SessionState,
        prof: &FarmProfile,
        survival: &mut SurvivalEngine,
        now_ms: i64,
    ) -> bool {
        if self.active || !prof.auto_claim_bo_mong_gems || now_ms < self.backoff_until_ms {
            return false;
        }
        let tid = st.task.task_id as i32;
        if tid < 12 || st.is_die || st.hp <= 0 || survival.is_map_locked(BO_MONG_MAP_ID, tid) {
            return false;
        }
        let tier = power_achievement_tier(st.power);
        if tier == 0 || tier <= self.last_claimed_tier {
            return false;
        }
        self.start_session(st, false, now_ms);
        true
    }

    fn start_session(&mut self, st: &mut SessionState, for_milestone: bool, now_ms: i64) {
        self.active = true;
        self.for_milestone = for_milestone;
        self.session_started_ms = now_ms;
        self.last_act_ms = 0;
        self.last_claim_sent_ms = 0;
        self.no_option_tries = 0;
        self.sent_indices.clear();
        self.claimed_count = 0;
        self.claimed_gems = 0;
        st.achievements.clear();
        st.achievements_loaded = false;
    }

    fn finish_session(&mut self, st: &mut SessionState, now_ms: i64, events: &mut Vec<BotEvent>, note: Option<String>) {
        self.active = false;
        if self.for_milestone {
            self.milestone_claimed = true;
        }
        self.last_claimed_tier = self.last_claimed_tier.max(power_achievement_tier(st.power));
        self.backoff_until_ms = now_ms + BACKOFF_MS;
        self.session_started_ms = 0;
        st.menu = None;
        if let Some(msg) = note {
            events.push(BotEvent::QuestInfo(msg));
        } else if self.claimed_count > 0 {
            events.push(BotEvent::QuestInfo(format!(
                "Bò Mộng Thành Tích: đã nhận +{} ngọc ({} mốc)",
                self.claimed_gems, self.claimed_count
            )));
        }
    }

    pub fn tick(
        &mut self,
        st: &mut SessionState,
        nav: &mut Navigator,
        now_ms: i64,
        out: &mut Vec<Packet>,
        events: &mut Vec<BotEvent>,
    ) -> Option<String> {
        if !self.active {
            return None;
        }
        if st.is_die || st.hp <= 0 {
            self.finish_session(st, now_ms, events, Some("Bò Mộng Thành Tích: chết giữa đường -> bỏ qua".into()));
            return None;
        }
        if self.session_started_ms > 0 && now_ms - self.session_started_ms >= SESSION_TIMEOUT_MS {
            nav.cancel();
            self.finish_session(st, now_ms, events, Some("Bò Mộng Thành Tích: quá giờ 45s -> tiếp tục".into()));
            return None;
        }
        if st.map_id != BO_MONG_MAP_ID {
            nav.goto(BO_MONG_MAP_ID, st.map_id);
            return Some("Bò Mộng Thành Tích: bay tới Rừng Karin nhận ngọc...".into());
        }

        if st.achievements_loaded {
            let next_idx = st
                .achievements
                .iter()
                .enumerate()
                .find(|(i, a)| a.is_finish && !a.is_received && !self.sent_indices.contains(i))
                .map(|(i, a)| (i, a.money));
            if let Some((idx, money)) = next_idx {
                if now_ms - self.last_claim_sent_ms >= CLAIM_PACE_MS {
                    self.last_claim_sent_ms = now_ms;
                    self.sent_indices.insert(idx);
                    self.claimed_count += 1;
                    self.claimed_gems += money.max(0) as i32;
                    out.push(tx::get_achievement(idx as i8));
                }
                return Some(format!("Bò Mộng Thành Tích: đang nhận ngọc mục #{}...", idx + 1));
            }
            if self.last_claim_sent_ms > 0 && now_ms - self.last_claim_sent_ms < 650 {
                return Some("Bò Mộng Thành Tích: chờ server xác nhận ngọc...".into());
            }
            self.finish_session(st, now_ms, events, None);
            return None;
        }

        if let Some(menu) = st.menu.clone() {
            if now_ms - self.last_act_ms < 500 {
                return Some("Bò Mộng Thành Tích: đang mở menu...".into());
            }
            self.last_act_ms = now_ms;
            st.menu = None;
            if let Some(idx) = pick_achievement_menu_option(&menu.options) {
                out.push(if menu.use_cmd22 {
                    tx::menu(menu.npc_id as i8, idx as i8, 0)
                } else {
                    tx::confirm_menu(menu.npc_id, idx as i8)
                });
                return Some("Bò Mộng Thành Tích: mở Bảng Thành Tích...".into());
            }
            self.no_option_tries += 1;
            if self.no_option_tries >= 2 {
                self.finish_session(st, now_ms, events, Some("Bò Mộng: chưa có mục Thành tích -> bỏ qua".into()));
                return None;
            }
            return Some("Bò Mộng Thành Tích: thử mở lại NPC 17...".into());
        }

        if let Some(npc) = st.npcs.iter().find(|n| n.template_id as i16 == BO_MONG_NPC_ID).cloned() {
            let arrived = move_toward(st, npc.x, npc.y, 180, true, now_ms, &mut self.last_move_ms, out);
            if (arrived || (st.cx - npc.x).abs() + (st.cy - npc.y).abs() <= 48)
                && now_ms - self.last_act_ms >= 1_000
            {
                self.last_act_ms = now_ms;
                st.last_opened_npc_id = BO_MONG_NPC_ID;
                out.push(tx::open_menu(BO_MONG_NPC_ID));
            }
        }
        Some("Bò Mộng Thành Tích: gặp Bò Mộng (Map 47)...".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::codec::Writer;
    use crate::state::{MenuState, NpcState};

    #[test]
    fn decodes_cmd_minus76_and_claims_only_finished_unreceived_items() {
        let mut w = Writer::with_capacity(64);
        w.write_i8(0); // sub = 0 (list)
        w.write_i8(3); // 3 items
        // item 0: finished & already received -> skip
        w.write_utf("Gia nhập siêu cấp");
        w.write_utf("1.5Tr SM");
        w.write_i16(2);
        w.write_bool(true);
        w.write_bool(true);
        // item 1: finished & NOT received -> MUST claim
        w.write_utf("Nông dân chăm chỉ");
        w.write_utf("15Tr SM");
        w.write_i16(5);
        w.write_bool(true);
        w.write_bool(false);
        // item 2: NOT finished -> skip
        w.write_utf("Huyền thoại");
        w.write_utf("150Tr SM");
        w.write_i16(20);
        w.write_bool(false);
        w.write_bool(false);

        let mut st = SessionState::default();
        st.map_id = BO_MONG_MAP_ID;
        st.hp = 1000;
        st.task.task_id = 12;
        st.npcs.push(NpcState { template_id: BO_MONG_NPC_ID as i8, x: 100, y: 336, status: 1 });
        st.cx = 100;
        st.cy = 336;

        let mut eng = AchievementEngine::default();
        let mut nav = Navigator::default();
        let mut out = Vec::new();
        let mut events = Vec::new();
        eng.begin_milestone_claim(&mut st, 1_000);

        // Step 1: open NPC 17 menu
        let _ = eng.tick(&mut st, &mut nav, 1_500, &mut out, &mut events);
        assert!(out.iter().any(|p| p.cmd == 33));
        out.clear();

        // Step 2: pick "Bảng thành tích" option
        st.menu = Some(MenuState {
            npc_id: BO_MONG_NPC_ID,
            chat: "Ngươi muốn gì?".into(),
            options: vec!["Nhiệm vụ hằng ngày".into(), "Bảng thành tích".into(), "Từ chối".into()],
            sub_options: Vec::new(),
            is_magic_tree: false,
            use_cmd22: false,
        });
        let _ = eng.tick(&mut st, &mut nav, 2_200, &mut out, &mut events);
        let m = out.iter().find(|p| p.cmd == 32).expect("confirm_menu expected");
        assert_eq!(m.data, vec![0, 17, 1]);
        out.clear();

        // Step 3: receive cmd=-76 sub=0 list
        let bytes = w.into_bytes();
        let mut rd = Reader::new(&bytes);
        parse_achievement_packet(&mut rd, &mut st).unwrap();
        assert!(st.achievements_loaded);
        assert_eq!(st.achievements.len(), 3);

        // Step 4: tick claims ONLY index 1
        let _ = eng.tick(&mut st, &mut nav, 2_700, &mut out, &mut events);
        let claim = out.iter().find(|p| p.cmd == -76).expect("cmd -76 claim expected");
        assert_eq!(claim.data, vec![1]);
        out.clear();

        // Step 5: receive cmd=-76 sub=1 ACK for index 1
        let ack = vec![1u8, 1u8];
        let mut rd2 = Reader::new(&ack);
        parse_achievement_packet(&mut rd2, &mut st).unwrap();
        assert!(st.achievements[1].is_received);

        // Step 6: after settle window, engine completes & marks milestone_claimed
        assert!(eng.tick(&mut st, &mut nav, 3_500, &mut out, &mut events).is_none());
        assert!(!eng.active);
        assert!(eng.milestone_claimed);
        assert!(events.iter().any(|e| matches!(e, BotEvent::QuestInfo(s) if s.contains("+5 ngọc"))));
    }
}
