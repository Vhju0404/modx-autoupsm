use std::collections::HashSet;

use crate::bot::clan_create::pick_any_attack_skill_tpl;
use crate::bot::fsm::BotEvent;
use crate::bot::profile::FarmProfile;
use crate::bot::quest::QuestEngine;
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::{OtherCharState, SessionState, ZoneEntry};
use crate::text::fold_vi;
use crate::world::shared::SharedWorld;
use crate::world::xmap::{move_toward, Navigator};

const CHALLENGE_ZONE_SETTLE_MS: i64 = 1_800;
const CHALLENGE_STAND_SETTLE_MS: i64 = 450;
const CHALLENGE_POS_HEARTBEAT_MS: i64 = 4_000;
const CHALLENGE_GHOST_RESYNC_MS: i64 = 18_000;
const CHALLENGE_GHOST_BOUNCE_MS: i64 = 28_000;

/// Mirror `UpSmChallenge.cs` + hỗ trợ chế độ tự trị `account_role == "pvp_dummy"` (Mốc 1 User -101 & Mốc 2 acc phụ):
/// - Target chạy qua tutorial 0.0..0.5 (nếu acc mới tạo), ra Làng (0/7/14), chọn khu vắng (chờ settle 1800ms), bật Cờ Đen (8),
///   chạy tới đúng `stand_x` (420) rồi mới báo `challenge_dummy_ready` + nhích ±4px mỗi 4s để mọi thợ săn không bao giờ lệch tọa độ.
/// - Tắt hoàn toàn ăn đậu & đùi gà ở nhà trong lúc làm bia để hồi sinh 1 HP chạy thẳng 1 cổng ra lại Làng.
/// - Hunter bật cờ != 0 (Cờ Xanh = 1 nếu đang 0, giữ nguyên nếu đã bật cờ), chờ settle 1800ms trước khi đổi khu, tự hồi nếu ghost-zone zp=0, và chỉ đánh đúng tên Target.
#[derive(Default)]
pub struct ChallengeEngine {
    pub role: String, // "" | "hunter" | "target"
    pub no_home_bean: bool,
    pub is_pvp_dummy: bool,
    dummy_gender: i8,

    assigned_map_id: i32,
    assigned_zone_id: i8,
    picked_target_zone: i8,
    target_chars: HashSet<String>,

    was_in_challenge_step: bool,
    last_need_sent_ms: i64,
    last_ready_sent_ms: i64,
    last_ready_map: i32,
    last_ready_zone: i8,
    last_zone_req_ms: i64,
    last_flag_req_ms: i64,
    last_move_ms: i64,
    last_stand_move_ms: i64,
    last_pos_heartbeat_ms: i64,
    stand_nudge_bit: bool,
    empty_zone_since_ms: i64,
    ghost_resync_sent: bool,
    last_attack_ms: i64,
    last_skill_switch_ms: i64,
    dead_at_ms: i64,
    last_sent_skill_tpl: Option<i16>,
    last_attack_loc: (u16, i8),
    last_reported_count: i16,
    last_whiff_char_id: i32,
    last_whiff_hp: i64,
    last_whiff_count: i16,
    whiff_streak: u8,
    whiff_resync_cycles: u8,
    use_alternate_skill: bool,
}

impl ChallengeEngine {
    pub fn configure_pvp_dummy(&mut self, is_dummy: bool, preferred_gender: i8) {
        self.is_pvp_dummy = is_dummy;
        self.dummy_gender = preferred_gender.clamp(0, 2);
        if is_dummy {
            self.role = "target".into();
            self.no_home_bean = true;
            self.assigned_map_id = (self.dummy_gender as i32) * 7;
            self.assigned_zone_id = -1;
            self.picked_target_zone = -1;
            self.last_ready_map = -1;
            self.last_ready_zone = -1;
        }
    }

    pub fn is_target_role(&self) -> bool {
        self.is_pvp_dummy || self.role == "target"
    }

    pub fn is_active(&self) -> bool {
        self.is_pvp_dummy || self.role == "hunter" || self.role == "target"
    }

    pub fn no_home_bean_active(&self) -> bool {
        self.is_pvp_dummy || (self.no_home_bean && self.is_active())
    }

    pub fn apply_assign(
        &mut self,
        role: &str,
        map_id: i32,
        zone_id: i8,
        targets: Vec<String>,
        no_home_bean: bool,
        nav: &mut Navigator,
    ) {
        let nr = role.trim().to_ascii_lowercase();
        let route_changed = self.role != nr
            || self.assigned_map_id != map_id
            || (zone_id >= 0 && self.assigned_zone_id != zone_id);
        self.role = nr;
        self.assigned_map_id = map_id;
        self.assigned_zone_id = zone_id;
        self.no_home_bean = no_home_bean || self.is_pvp_dummy;
        self.target_chars.clear();
        for t in targets {
            let cl = clean_char_name(&t).to_lowercase();
            if !cl.is_empty() {
                self.target_chars.insert(cl);
            }
        }
        if route_changed {
            self.picked_target_zone = -1;
            self.last_ready_sent_ms = 0;
            self.last_ready_map = -1;
            self.last_ready_zone = -1;
            self.dead_at_ms = 0;
            self.last_sent_skill_tpl = None;
            self.last_skill_switch_ms = 0;
            self.last_stand_move_ms = 0;
            self.last_pos_heartbeat_ms = 0;
            self.empty_zone_since_ms = 0;
            self.ghost_resync_sent = false;
            self.whiff_streak = 0;
            self.whiff_resync_cycles = 0;
            self.use_alternate_skill = false;
            nav.cancel();
        }
    }

    pub fn on_reconnect(&mut self) {
        self.last_ready_sent_ms = 0;
        self.last_ready_map = -1;
        self.last_ready_zone = -1;
        self.dead_at_ms = 0;
        self.last_sent_skill_tpl = None;
        self.last_skill_switch_ms = 0;
        self.last_stand_move_ms = 0;
        self.last_pos_heartbeat_ms = 0;
        self.empty_zone_since_ms = 0;
        self.ghost_resync_sent = false;
        self.last_attack_loc = (0, -1);
        self.whiff_streak = 0;
        self.whiff_resync_cycles = 0;
        self.use_alternate_skill = false;
    }

    pub fn clear(&mut self) {
        if self.is_pvp_dummy {
            return;
        }
        self.role.clear();
        self.no_home_bean = false;
        self.assigned_map_id = -1;
        self.assigned_zone_id = -1;
        self.picked_target_zone = -1;
        self.target_chars.clear();
        self.dead_at_ms = 0;
        self.last_ready_sent_ms = 0;
        self.last_ready_map = -1;
        self.last_ready_zone = -1;
        self.last_sent_skill_tpl = None;
        self.last_skill_switch_ms = 0;
        self.last_stand_move_ms = 0;
        self.last_pos_heartbeat_ms = 0;
        self.empty_zone_since_ms = 0;
        self.ghost_resync_sent = false;
        self.last_attack_loc = (0, -1);
        self.last_reported_count = -1;
        self.last_whiff_char_id = -1;
        self.last_whiff_hp = -1;
        self.last_whiff_count = -1;
        self.whiff_streak = 0;
        self.whiff_resync_cycles = 0;
        self.use_alternate_skill = false;
    }

    /// Vòng chạy Target (dùng chung cho Mốc 1 User -101, Mốc 2 acc phụ, và Mốc 3 tự đấm nhau).
    pub fn tick_target(
        &mut self,
        st: &mut SessionState,
        quest: &mut QuestEngine,
        world: &SharedWorld,
        nav: &mut Navigator,
        now_ms: i64,
        out: &mut Vec<Packet>,
        events: &mut Vec<BotEvent>,
    ) -> Option<String> {
        if !self.is_target_role() {
            return None;
        }

        if st.is_die || st.hp <= 0 {
            if self.dead_at_ms == 0 {
                self.dead_at_ms = now_ms;
            }
            if now_ms - self.dead_at_ms >= 650 {
                self.dead_at_ms = now_ms;
                out.push(tx::return_town_from_dead());
            }
            return Some("Bia Thách Đấu: hồi sinh 1 HP (không ăn đậu)...".into());
        }
        self.dead_at_ms = 0;

        // Acc User mới tạo (-101): hoàn tất nhanh chuỗi NV 0.0 -> 0.5 để mở cổng ra Làng (0/7/14)
        if st.task.task_id == 0 {
            let msg = quest.run_tutorial_zero(st, nav, world, now_ms, out);
            return Some(format!("Bia NV0: {}", msg));
        }

        let eff_map: u16 = if self.assigned_map_id >= 0 {
            self.assigned_map_id as u16
        } else {
            (st.gender.clamp(0, 2) as u16) * 7
        };

        if st.map_id != eff_map {
            if !nav.is_busy() || nav.target_map != Some(eff_map) {
                nav.goto(eff_map, st.map_id);
            }
            return Some(format!("Bia Thách Đấu: ra Làng Map {} (1 HP)...", eff_map));
        }

        let mut eff_zone = if self.assigned_zone_id >= 0 {
            self.assigned_zone_id
        } else {
            self.picked_target_zone
        };

        if eff_zone < 0 {
            if !st.zones.is_empty() && now_ms - st.zones_updated_ms <= 12_000 {
                if let Some(z) = pick_empty_village_zone(&st.zones) {
                    self.picked_target_zone = z;
                    eff_zone = z;
                }
            }
            if eff_zone < 0 {
                if now_ms - self.last_zone_req_ms >= 1600 {
                    self.last_zone_req_ms = now_ms;
                    out.push(tx::open_ui_zone());
                }
                return Some(format!("Bia Thách Đấu: tìm khu vắng tại Làng Map {}...", eff_map));
            }
        }

        if st.zone_id != eff_zone {
            if should_wait_challenge_zone_settle(now_ms, st.map_entered_ms) {
                return Some(format!("Bia Thách Đấu: ổn định map trước khi sang K{}...", eff_zone));
            }
            if now_ms - self.last_zone_req_ms >= 2500 {
                self.last_zone_req_ms = now_ms;
                out.push(tx::request_change_zone(eff_zone));
            }
            return Some(format!("Bia Thách Đấu: sang khu vắng K{}...", eff_zone));
        }

        if st.c_flag != 8 {
            if now_ms - self.last_flag_req_ms >= 2500 {
                self.last_flag_req_ms = now_ms;
                out.push(tx::get_flag(1, 8));
            }
            return Some(format!("Bia Thách Đấu: bật Cờ Đen tại K{}...", eff_zone));
        }

        let map_w = st.map_grid.as_ref().map(|g| g.pxw()).unwrap_or(1000);
        let stand_x = 420i16.clamp(120, (map_w - 160).max(200));
        let fy = st
            .map_grid
            .as_ref()
            .map(|g| g.find_floor_y(&st.tile_types, stand_x, st.cy))
            .unwrap_or(st.cy);
        if (st.cx - stand_x).abs() > 48 {
            self.last_stand_move_ms = now_ms;
            move_toward(st, stand_x, fy, 120, false, now_ms, &mut self.last_move_ms, out);
            // Pass 16: KHÔNG báo ready khi đang đi giữa đường (684->588->492->420) để thợ săn không ăn tọa độ cũ!
            return Some(format!("Bia Thách Đấu: di chuyển vào vị trí K{}...", st.zone_id));
        }
        if !is_dummy_settled_at_stand_x(st.cx, stand_x, self.last_stand_move_ms, now_ms) {
            return Some(format!("Bia Thách Đấu: ổn định tọa độ K{}...", st.zone_id));
        }
        if self.last_pos_heartbeat_ms == 0 {
            self.last_pos_heartbeat_ms = now_ms;
        } else if now_ms - self.last_pos_heartbeat_ms >= CHALLENGE_POS_HEARTBEAT_MS {
            self.last_pos_heartbeat_ms = now_ms;
            self.stand_nudge_bit = !self.stand_nudge_bit;
            let hb_x = if self.stand_nudge_bit { stand_x + 4 } else { stand_x };
            st.cx = hb_x;
            st.cy = fy;
            st.cx_send = hb_x;
            st.cy_send = fy;
            out.push(tx::char_move(false, hb_x, Some(fy)));
        }

        if self.last_ready_map != st.map_id as i32
            || self.last_ready_zone != st.zone_id
            || now_ms - self.last_ready_sent_ms >= 18_000
        {
            self.last_ready_map = st.map_id as i32;
            self.last_ready_zone = st.zone_id;
            self.last_ready_sent_ms = now_ms;
            let cname = clean_char_name(&st.char_name);
            events.push(BotEvent::Custom(
                "challenge_dummy_ready".into(),
                format!("{}|{}|{}", st.map_id, st.zone_id, cname),
            ));
        }
        Some(format!("Bia Thách Đấu (Cờ Đen): đứng im K{}", st.zone_id))
    }

    /// Vòng chạy Hunter làm NV #16.0 (Thách đấu thắng 10 người).
    pub fn tick_hunter(
        &mut self,
        st: &mut SessionState,
        prof: &FarmProfile,
        world: &SharedWorld,
        nav: &mut Navigator,
        now_ms: i64,
        out: &mut Vec<Packet>,
        events: &mut Vec<BotEvent>,
    ) -> Option<String> {
        if self.is_target_role() {
            return None;
        }
        let mode = normalize_challenge_mode(&prof.challenge_quest_mode);
        if mode == "off" {
            if self.role == "hunter" {
                events.push(BotEvent::Custom("challenge_done".into(), "mode_off".into()));
                self.clear();
            }
            self.was_in_challenge_step = false;
            return None;
        }

        let sub_fold = fold_vi(st.task.current_sub_name());
        let on_step = is_challenge_quest_step(st.task.task_id, st.task.index, &sub_fold);
        if !on_step {
            if self.was_in_challenge_step || self.role == "hunter" {
                self.was_in_challenge_step = false;
                events.push(BotEvent::Custom("challenge_done".into(), "completed".into()));
                self.clear();
            }
            return None;
        }

        self.was_in_challenge_step = true;
        let cnt = st.task.count;
        let count_advanced = self.last_reported_count >= 0 && cnt != self.last_reported_count;
        let assigned = self.role == "hunter"
            && self.assigned_map_id >= 0
            && self.assigned_zone_id >= 0
            && !self.target_chars.is_empty();
        let need_gap = if assigned { 14_000 } else { 5_000 };
        if count_advanced || now_ms - self.last_need_sent_ms >= need_gap {
            self.last_need_sent_ms = now_ms;
            self.last_reported_count = cnt;
            events.push(BotEvent::Custom(
                "challenge_need".into(),
                format!("{}|{}|{}|{}", st.gender, clean_char_name(&st.char_name), cnt, mode),
            ));
        }

        if !assigned {
            return Some(format!("NV #16 ({}/10): chờ QLTK gọi bia ra Làng...", cnt));
        }

        let dst_map = self.assigned_map_id as u16;
        if st.map_id != dst_map {
            if !nav.is_busy() || nav.target_map != Some(dst_map) {
                nav.goto(dst_map, st.map_id);
            }
            return Some(format!("NV #16 ({}/10): tới Làng Map {}...", cnt, dst_map));
        }
        if st.zone_id != self.assigned_zone_id {
            if should_wait_challenge_zone_settle(now_ms, st.map_entered_ms) {
                return Some(format!("NV #16 ({}/10): ổn định map trước khi vào K{}...", cnt, self.assigned_zone_id));
            }
            if now_ms - self.last_zone_req_ms >= 2500 {
                self.last_zone_req_ms = now_ms;
                out.push(tx::request_change_zone(self.assigned_zone_id));
            }
            return Some(format!("NV #16 ({}/10): vào khu K{}...", cnt, self.assigned_zone_id));
        }

        if st.c_flag == 0 {
            if now_ms - self.last_flag_req_ms >= 2500 {
                self.last_flag_req_ms = now_ms;
                out.push(tx::get_flag(1, 1));
            }
            return Some(format!("NV #16 ({}/10): bật cờ thách đấu...", cnt));
        }

        if self.last_attack_loc != (st.map_id, st.zone_id) {
            self.last_attack_loc = (st.map_id, st.zone_id);
            self.last_sent_skill_tpl = None;
            self.whiff_streak = 0;
            self.whiff_resync_cycles = 0;
            self.empty_zone_since_ms = 0;
            self.ghost_resync_sent = false;
        }

        if let Some(victim) = self.find_assigned_target(st) {
            self.empty_zone_since_ms = 0;
            self.ghost_resync_sent = false;
            let fy = st
                .map_grid
                .as_ref()
                .map(|g| g.find_floor_y(&st.tile_types, victim.x, victim.y))
                .unwrap_or(victim.y);
            if (st.cx - victim.x).abs() > 24 || (st.cy - fy).abs() > 28 {
                move_toward(st, victim.x, fy, 120, true, now_ms, &mut self.last_move_ms, out);
            } else if let Some((mut sk, mut sk_cd)) = pick_challenge_attack_skill(st, world, self.use_alternate_skill) {
                let gap = (sk_cd.max(500) + 120).max(450);
                if now_ms - self.last_skill_switch_ms >= 220 && now_ms - self.last_attack_ms >= gap {
                    if victim.char_id == self.last_whiff_char_id
                        && victim.hp == self.last_whiff_hp
                        && cnt == self.last_whiff_count
                    {
                        self.whiff_streak = self.whiff_streak.saturating_add(1);
                        if self.whiff_streak >= 2 {
                            self.whiff_streak = 0;
                            self.whiff_resync_cycles = self.whiff_resync_cycles.saturating_add(1);
                            self.use_alternate_skill = !self.use_alternate_skill;
                            self.last_sent_skill_tpl = None;
                            if let Some((alt_sk, alt_cd)) = pick_challenge_attack_skill(st, world, self.use_alternate_skill) {
                                sk = alt_sk;
                                sk_cd = alt_cd;
                                let _ = sk_cd;
                            }
                            if self.whiff_resync_cycles >= 2 {
                                self.whiff_resync_cycles = 0;
                                let map_w = st.map_grid.as_ref().map(|g| g.pxw()).unwrap_or(1000);
                                let stand_x = 420i16.clamp(120, (map_w - 160).max(200));
                                if (st.cx - stand_x).abs() > 36 {
                                    let sfy = st.map_grid.as_ref().map(|g| g.find_floor_y(&st.tile_types, stand_x, st.cy)).unwrap_or(st.cy);
                                    move_toward(st, stand_x, sfy, 120, true, now_ms, &mut self.last_move_ms, out);
                                }
                                if now_ms - self.last_flag_req_ms >= 2500 {
                                    self.last_flag_req_ms = now_ms;
                                    out.push(tx::get_flag(1, if st.c_flag != 0 { st.c_flag } else { 1 }));
                                }
                                out.push(tx::finish_load_map());
                            } else {
                                move_toward(st, victim.x, fy, 120, true, now_ms, &mut self.last_move_ms, out);
                                out.push(tx::char_move(false, st.cx, Some(st.cy)));
                            }
                        }
                    } else {
                        self.last_whiff_char_id = victim.char_id;
                        self.last_whiff_hp = victim.hp;
                        self.last_whiff_count = cnt;
                        self.whiff_streak = 0;
                        self.whiff_resync_cycles = 0;
                    }
                    let cdir = if victim.x >= st.cx { 1 } else { -1 };
                    st.cdir = cdir;
                    if st.selected_skill_tpl != sk || self.last_sent_skill_tpl != Some(sk) {
                        st.selected_skill_tpl = sk;
                        self.last_sent_skill_tpl = Some(sk);
                        self.last_skill_switch_ms = now_ms;
                        out.push(tx::select_skill(sk));
                    } else {
                        self.last_attack_ms = now_ms;
                        out.push(tx::attack_char(victim.char_id, cdir));
                    }
                }
            }
            return Some(format!("NV #16 ({}/10): đánh bia {} (K{})", cnt, clean_char_name(&victim.name), st.zone_id));
        }
        self.whiff_streak = 0;
        self.whiff_resync_cycles = 0;

        if st.others.is_empty() {
            if self.empty_zone_since_ms == 0 {
                self.empty_zone_since_ms = now_ms;
                self.ghost_resync_sent = false;
            }
            match classify_challenge_ghost_recovery(self.empty_zone_since_ms, self.ghost_resync_sent, now_ms) {
                1 => {
                    self.ghost_resync_sent = true;
                    out.push(tx::finish_load_map());
                    return Some(format!("NV #16 ({}/10): đồng bộ lại khu K{} (zp=0)...", cnt, st.zone_id));
                }
                2 => {
                    self.empty_zone_since_ms = 0;
                    self.ghost_resync_sent = false;
                    self.last_zone_req_ms = now_ms;
                    let alt_z = if self.assigned_zone_id == 0 { 1 } else { 0 };
                    out.push(tx::request_change_zone(alt_z));
                    return Some(format!("NV #16 ({}/10): thoát ghost-zone K{} -> vào lại...", cnt, st.zone_id));
                }
                _ => {}
            }
        } else {
            self.empty_zone_since_ms = 0;
            self.ghost_resync_sent = false;
        }

        Some(format!("NV #16 ({}/10): chờ bia ra K{}...", cnt, st.zone_id))
    }

    fn find_assigned_target(&self, st: &SessionState) -> Option<OtherCharState> {
        if self.target_chars.is_empty() {
            return None;
        }
        st.others
            .iter()
            .find(|c| {
                c.char_id > 0
                    && c.char_id != st.char_id
                    && !c.is_die
                    && c.hp > 0
                    && self.target_chars.contains(&clean_char_name(&c.name).to_lowercase())
            })
            .cloned()
    }
}

pub fn should_wait_challenge_zone_settle(now_ms: i64, map_entered_ms: i64) -> bool {
    map_entered_ms > 0 && now_ms.saturating_sub(map_entered_ms) < CHALLENGE_ZONE_SETTLE_MS
}

pub fn is_dummy_settled_at_stand_x(cx: i16, stand_x: i16, last_stand_move_ms: i64, now_ms: i64) -> bool {
    (cx - stand_x).abs() <= 48
        && (last_stand_move_ms == 0 || now_ms.saturating_sub(last_stand_move_ms) >= CHALLENGE_STAND_SETTLE_MS)
}

/// 0 = wait, 1 = send finish_load_map (18s empty zone), 2 = bounce zone (28s empty zone).
pub fn classify_challenge_ghost_recovery(empty_since_ms: i64, resync_sent: bool, now_ms: i64) -> u8 {
    if empty_since_ms <= 0 {
        return 0;
    }
    let elapsed = now_ms.saturating_sub(empty_since_ms);
    if elapsed >= CHALLENGE_GHOST_BOUNCE_MS {
        2
    } else if !resync_sent && elapsed >= CHALLENGE_GHOST_RESYNC_MS {
        1
    } else {
        0
    }
}

pub fn normalize_challenge_mode(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "custom_helper" => "custom_helper",
        "self_spar" => "self_spar",
        "off" => "off",
        _ => "auto_guest_user",
    }
}

pub fn is_challenge_quest_step(task_id: i16, task_index: i8, sub_fold: &str) -> bool {
    if task_id == 16 && task_index == 0 {
        return true;
    }
    if sub_fold.is_empty() || ["thanmeo", "karin", "korin", "pay", "taopaipai"].iter().any(|k| sub_fold.contains(k)) {
        return false;
    }
    ["thachdau", "challenge", "tantang"].iter().any(|k| sub_fold.contains(k))
        && ["nguoi", "thang", "player", "win", "pemain", "menang"].iter().any(|k| sub_fold.contains(k))
}

pub fn clean_char_name(raw: &str) -> String {
    let mut s = raw.trim().trim_start_matches('$').trim();
    if s.starts_with('[') {
        if let Some(pos) = s.find(']') {
            s = s[pos + 1..].trim();
        }
    }
    s.trim_start_matches('$').trim().to_string()
}

pub fn pick_empty_village_zone(zones: &[ZoneEntry]) -> Option<i8> {
    if let Some(z) = zones.iter().rev().find(|z| z.zone_id >= 2 && z.num_players == 0) {
        return Some(z.zone_id);
    }
    if let Some(z) = zones.iter().rev().find(|z| z.num_players == 0) {
        return Some(z.zone_id);
    }
    zones
        .iter()
        .rev()
        .filter(|z| z.num_players < z.max_players.max(1))
        .min_by_key(|z| z.num_players)
        .map(|z| z.zone_id)
}

fn pick_challenge_attack_skill(st: &SessionState, world: &SharedWorld, prefer_ranged: bool) -> Option<(i16, i64)> {
    let mut melee: Option<(i16, i64)> = None;
    let mut ranged: Option<(i16, i64)> = None;
    if let Ok(meta) = world.meta.read() {
        for &sid in &st.skill_ids {
            if let Some(sk) = meta.skills.get(&sid) {
                let cd = (sk.cooldown_ms as i64).max(380);
                if matches!(sk.template_id, 0 | 2 | 4) && melee.is_none() {
                    melee = Some((sk.template_id as i16, cd));
                } else if matches!(sk.template_id, 1 | 3 | 5) && ranged.is_none() {
                    ranged = Some((sk.template_id as i16, cd));
                }
            }
        }
    }
    if prefer_ranged {
        ranged.or(melee).or_else(|| pick_any_attack_skill_tpl(st, world).map(|t| (t, 500)))
    } else {
        melee.or(ranged).or_else(|| pick_any_attack_skill_tpl(st, world).map(|t| (t, 500)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_nv16_challenge_step_and_excludes_karin() {
        assert!(is_challenge_quest_step(16, 0, "thachdauthang10nguoi"));
        assert!(!is_challenge_quest_step(16, 1, "baocaovoi"));
        assert!(!is_challenge_quest_step(10, 0, "thachdauthanmeokarin"));
        assert!(is_challenge_quest_step(99, 0, "thachdauthang10nguoi"));
    }

    #[test]
    fn strips_clan_brackets_and_dollar_from_char_name() {
        assert_eq!(clean_char_name("[rrk] hero02"), "hero02");
        assert_eq!(clean_char_name("$hero03"), "hero03");
        assert_eq!(clean_char_name(" [abc] $hero01 "), "hero01");
    }

    #[test]
    fn picks_high_empty_village_zone_first() {
        let zones = vec![
            ZoneEntry { zone_id: 0, num_players: 0, max_players: 15 },
            ZoneEntry { zone_id: 1, num_players: 3, max_players: 15 },
            ZoneEntry { zone_id: 5, num_players: 0, max_players: 15 },
            ZoneEntry { zone_id: 12, num_players: 0, max_players: 15 },
        ];
        assert_eq!(pick_empty_village_zone(&zones), Some(12));
    }

    #[test]
    fn pvp_dummy_disables_home_bean_and_revives_fast() {
        let mut eng = ChallengeEngine::default();
        eng.configure_pvp_dummy(true, 2);
        assert!(eng.is_target_role());
        assert!(eng.no_home_bean_active());
        let world = SharedWorld::load(std::path::Path::new("nonexistent"));
        let mut quest = QuestEngine::default();
        let mut nav = Navigator::default();
        let mut st = SessionState::default();
        st.is_die = true;
        st.hp = 0;
        let mut out = Vec::new();
        let mut evs = Vec::new();
        let _ = eng.tick_target(&mut st, &mut quest, &world, &mut nav, 1000, &mut out, &mut evs);
        assert!(out.is_empty()); // waits 650ms before return_town
        let _ = eng.tick_target(&mut st, &mut quest, &world, &mut nav, 1700, &mut out, &mut evs);
        assert!(out.iter().any(|p| p.cmd == -15));
    }

    #[test]
    fn hunter_approaches_within_24px_sends_select_skill_and_resyncs_on_whiff() {
        let mut eng = ChallengeEngine::default();
        let world = SharedWorld::load(std::path::Path::new("nonexistent"));
        let mut nav = Navigator::default();
        eng.apply_assign("hunter", 14, 12, vec!["biasj8".into()], true, &mut nav);

        let mut st = SessionState::default();
        st.map_id = 14;
        st.zone_id = 12;
        st.c_flag = 8;
        st.cx = 468;
        st.cy = 408;
        st.cdir = 1;
        st.task.task_id = 16;
        st.task.index = 0;
        st.others.push(OtherCharState {
            char_id: 777,
            clan_id: 0,
            name: "biasj8".into(),
            gender: 2,
            type_pk: 0,
            x: 420,
            y: 408,
            hp: 100,
            max_hp: 100,
            c_flag: 8,
            is_die: false,
        });
        let prof = FarmProfile::default();
        let mut out = Vec::new();
        let mut evs = Vec::new();

        // At 48px distance (468 vs 420), hunter MUST approach closer instead of whiffing!
        let _ = eng.tick_hunter(&mut st, &prof, &world, &mut nav, 1000, &mut out, &mut evs);
        assert!((st.cx - 420).abs() <= 24, "expected hunter to move within 24px, cx={}", st.cx);
        assert!(!out.iter().any(|p| p.cmd == -60), "must not attack from 48px away before moving closer");
    }

    #[test]
    fn pvp_dummy_waits_zone_settle_and_stand_x_before_ready_and_heartbeats_pos() {
        let mut eng = ChallengeEngine::default();
        eng.configure_pvp_dummy(true, 2);
        let world = SharedWorld::load(std::path::Path::new("nonexistent"));
        let mut quest = QuestEngine::default();
        let mut nav = Navigator::default();
        let mut st = SessionState::default();
        st.task.task_id = 1;
        st.gender = 2;
        st.map_id = 14;
        st.zone_id = 0;
        st.map_entered_ms = 10_000;
        st.zones = vec![ZoneEntry { zone_id: 13, num_players: 0, max_players: 15 }];
        st.zones_updated_ms = 10_500;
        st.char_name = "biatest".into();
        st.cx = 684;
        st.cy = 408;
        st.hp = 100;

        let mut out = Vec::new();
        let mut evs = Vec::new();
        // Before 1800ms settle, MUST NOT request zone switch (prevents ghost zone!)
        let _ = eng.tick_target(&mut st, &mut quest, &world, &mut nav, 10_900, &mut out, &mut evs);
        assert!(!out.iter().any(|p| p.cmd == 21), "must wait 1800ms settle before switching zone");
        // After 1800ms settle, requests zone 13
        let _ = eng.tick_target(&mut st, &mut quest, &world, &mut nav, 12_000, &mut out, &mut evs);
        assert!(out.iter().any(|p| p.cmd == 21));

        // Now in K13 with Black Flag at door x=684: MUST walk to stand_x (420) BEFORE emitting challenge_dummy_ready!
        st.zone_id = 13;
        st.c_flag = 8;
        out.clear();
        evs.clear();
        let _ = eng.tick_target(&mut st, &mut quest, &world, &mut nav, 13_000, &mut out, &mut evs);
        assert!(evs.is_empty(), "must NOT emit challenge_dummy_ready while still walking at cx={}", st.cx);
        let _ = eng.tick_target(&mut st, &mut quest, &world, &mut nav, 13_200, &mut out, &mut evs);
        assert!(evs.is_empty(), "must NOT emit challenge_dummy_ready at mid-hop cx={}", st.cx);
        let mut t_walk = 13_400;
        for _ in 0..5 {
            let _ = eng.tick_target(&mut st, &mut quest, &world, &mut nav, t_walk, &mut out, &mut evs);
            if (st.cx - 420).abs() <= 48 {
                break;
            }
            t_walk += 220;
        }
        assert!((st.cx - 420).abs() <= 48);
        assert!(evs.is_empty(), "must wait 450ms settle after reaching stand_x");

        // After 450ms settle at 420, emits challenge_dummy_ready!
        let _ = eng.tick_target(&mut st, &mut quest, &world, &mut nav, t_walk + 600, &mut out, &mut evs);
        assert!(evs.iter().any(|e| matches!(e, BotEvent::Custom(k, _) if k == "challenge_dummy_ready")));

        // 4s later, emits a ±4px char_move heartbeat so any hunter with stale position resyncs!
        out.clear();
        let _ = eng.tick_target(&mut st, &mut quest, &world, &mut nav, t_walk + 4_700, &mut out, &mut evs);
        assert!(out.iter().any(|p| p.cmd == -7), "expected periodic char_move position heartbeat");
    }

    #[test]
    fn hunter_waits_zone_settle_and_recovers_from_ghost_zone() {
        let mut eng = ChallengeEngine::default();
        let world = SharedWorld::load(std::path::Path::new("nonexistent"));
        let mut nav = Navigator::default();
        eng.apply_assign("hunter", 14, 14, vec!["biatest".into()], true, &mut nav);

        let mut st = SessionState::default();
        st.map_id = 14;
        st.zone_id = 0;
        st.map_entered_ms = 20_000;
        st.c_flag = 8;
        st.task.task_id = 16;
        st.task.index = 0;
        let prof = FarmProfile::default();
        let mut out = Vec::new();
        let mut evs = Vec::new();

        // Must wait 1800ms after entering Map 14 before switching to K14
        let _ = eng.tick_hunter(&mut st, &prof, &world, &mut nav, 20_800, &mut out, &mut evs);
        assert!(!out.iter().any(|p| p.cmd == 21));
        let _ = eng.tick_hunter(&mut st, &prof, &world, &mut nav, 22_000, &mut out, &mut evs);
        assert!(out.iter().any(|p| p.cmd == 21));

        // Now in K14 with zp=0 (ghost zone): 18s -> finish_load_map (-39), 28s -> bounce zone (21)
        st.zone_id = 14;
        out.clear();
        let _ = eng.tick_hunter(&mut st, &prof, &world, &mut nav, 25_000, &mut out, &mut evs);
        assert!(!out.iter().any(|p| p.cmd == -39 || p.cmd == 21));
        let _ = eng.tick_hunter(&mut st, &prof, &world, &mut nav, 43_500, &mut out, &mut evs);
        assert!(out.iter().any(|p| p.cmd == -39), "expected finish_load_map resync at 18s empty zone");
        out.clear();
        let _ = eng.tick_hunter(&mut st, &prof, &world, &mut nav, 53_500, &mut out, &mut evs);
        assert!(out.iter().any(|p| p.cmd == 21), "expected ghost-zone bounce at 28s empty zone");
    }
}
