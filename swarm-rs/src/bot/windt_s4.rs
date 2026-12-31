//! Win DT Stage 4 Engine — Doanh Trại Trung Úy Trắng (`NV #21.1 -> NV #21.2 -> NV #22`).
//! Real TeaMobi v250 NV #21 substeps (verified live on Super 3):
//! - `NV #21.0`: "Đạt 25 triệu sức mạnh" -> MUST NOT enter camp yet; auto-farms SM to 25M first!
//! - `NV #21.1`: "Diệt Trung Úy Trắng (Trại Độc Nhãn)" -> Stage 4 gathers clan at Rừng Bamboo M27!
//! - `NV #21.2`: "Báo cáo với Quy Lão / Trưởng lão Guru / Vua Vegeta" -> ABORT camp immediately & report!
//! Strict user-specified flow:
//! 1. NEVER enter before NV #20.2 (ĐHVT report) AND NV #21.0 (25M SM) are finished (`is_nv21_kill_step`!).
//! 2. All same-clan accounts gather at Rừng Bamboo (`Map 27`) on the same clan zone beside NPC 25 (Lính Canh).
//! 3. Elected opener opens free Doanh Trại (`0` gems by default); clan mates press `"Tham gia"` to enter together.
//! 4. Inside camp: clear M53 (Tường thành 1) -> clear M58 (Tường thành 2) -> enter M59 (Tường thành 3).
//! 5. On M59: SKIP regular mobs -> focus 2 Bulons (`tpl=22`) first -> once both dead, gang up on Trung Úy Trắng!
//! 6. The instant Trung Úy Trắng dies (`is_nv21_kill_completed`: `NV #21.2` or `NV #22+`):
//!    ABORT remaining camp rooms immediately (NEVER go to M60), exit camp (Capsule or FastRelog),
//!    and hand straight back to `QuestEngine` to turn in NV #21.2 -> NV #22!

use crate::bot::combat::CombatEngine;
use crate::bot::fsm::BotEvent;
use crate::bot::profile::FarmProfile;
use crate::bot::windt_s4_combat::{
    has_paid_blue_gem_option, is_camp_map, move_camp_to, parse_blue_gem_cost,
    parse_camp_minutes_left, CampCombatTracker,
};
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::SessionState;
use crate::text::fold_vi;
use crate::world::graph::MapGraph;
use crate::world::shared::SharedWorld;
use crate::world::xmap::Navigator;

pub const GATE_MAP: u16 = 27;
pub const GATE_NPC: i8 = 25;
pub const GATE_X: i16 = 1462;
pub const GATE_Y: i16 = 336;
pub const MATE_DX: i16 = 160;
pub const MATE_DY: i16 = 96;

#[derive(Clone, Debug, Default)]
pub struct Stage4ClanSync {
    pub synced: bool,
    pub zone_27: i8,
    pub is_opener: bool,
    pub camp_open: bool,
    pub m59_boss_done: bool,
    pub clan_online: i32,
}

#[derive(Default)]
pub struct WinDtStage4Engine {
    pub sync: Stage4ClanSync,
    pub combat: CampCombatTracker,

    pub(crate) last_map_id: u16,
    pub(crate) map_entered_ms: i64,
    pub(crate) m27_arrived_ms: i64,
    pub(crate) last_zone_req_ms: i64,
    pub(crate) last_open_npc_ms: i64,
    pub(crate) last_menu_pick_ms: i64,
    pub(crate) last_pet_ms: i64,
    pub(crate) last_bean_ms: i64,
    pub(crate) last_buff_cast_ms: i64,
    pub(crate) last_heal_cast_ms: i64,
    pub(crate) last_resync_ms: i64,
    pub(crate) last_flag_off_ms: i64,
    pub(crate) capsule_used_ms: i64,
    pub(crate) exit_started_ms: i64,
    pub(crate) full_retry_until_ms: i64,
    pub(crate) full_spam_count: u32,
    pub(crate) pending_yes_ms: i64,
    pub(crate) pending_yes_cost: i32,
    pub(crate) no_pass_until_ms: i64,
    pub(crate) portal_missing_enemy: u8,
    pub(crate) clan_wait_since_ms: i64,
    pub(crate) opener_skipped: bool,
    pub(crate) clan_free_exhausted: bool,
    pub(crate) solo_sleep_emitted: bool,
    pub(crate) last_gate_notice: String,
    pub(crate) last_gate_notice_ms: i64,
    pub(crate) missed_camp_until_ms: i64,
    pub(crate) seen_boss_in_m59: bool,
    pub(crate) m59_boss_missed_exit: bool,
    pub(crate) healing_edge: bool,
    pub(crate) heal_x: i16,
    pub(crate) heal_y: i16,
    pub(crate) heal_started_ms: i64,
    pub(crate) ttnl_charging: bool,
    pub(crate) ttnl_start_ms: i64,
    pub(crate) ttnl_last_tick_ms: i64,
}

impl WinDtStage4Engine {
    pub fn apply_sync(
        &mut self,
        zone_27: i8,
        is_opener: bool,
        camp_open: bool,
        m59_boss_done: bool,
        clan_online: i32,
    ) {
        self.sync = Stage4ClanSync {
            synced: true,
            zone_27,
            is_opener,
            camp_open,
            m59_boss_done,
            clan_online,
        };
        if is_opener {
            self.opener_skipped = false;
        }
        if clan_online >= 2 {
            self.solo_sleep_emitted = false;
        }
    }

    pub fn apply_sync_json(&mut self, data: &serde_json::Value) {
        let z = data.get("zone_27").and_then(|v| v.as_i64()).unwrap_or(-1) as i8;
        let opener = data.get("is_opener").and_then(|v| v.as_bool()).unwrap_or(false);
        let open = data.get("camp_open").and_then(|v| v.as_bool()).unwrap_or(false);
        let m59_done = data.get("m59_boss_done").and_then(|v| v.as_bool()).unwrap_or(false);
        let online = data.get("clan_online").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
        self.apply_sync(z, opener, open, m59_done, online);
    }

    pub fn on_reconnect(&mut self) {
        self.last_open_npc_ms = 0;
        self.last_menu_pick_ms = 0;
        self.last_zone_req_ms = 0;
        self.pending_yes_ms = 0;
        self.pending_yes_cost = 0;
        self.solo_sleep_emitted = false;
        self.exit_started_ms = 0;
        self.capsule_used_ms = 0;
        self.healing_edge = false;
        self.ttnl_charging = false;
        self.seen_boss_in_m59 = false;
        self.m59_boss_missed_exit = false;
        self.combat.reset_map();
    }

    /// True ONLY on the actual "Diệt Trung Úy Trắng" kill step (`NV #21.1` on TeaMobi v250).
    /// Returns `false` on `NV #20.2` (ĐHVT report), `NV #21.0` ("Đạt 25 triệu sức mạnh"), and `NV #21.2` (Report)!
    pub fn is_nv21_kill_step(st: &SessionState) -> bool {
        if st.task.task_id != 21 {
            return false;
        }
        let f = fold_vi(st.task.current_sub_name()).replace(' ', "");
        if f.contains("baocao")
            || f.contains("noichuyen")
            || f.contains("quylao")
            || f.contains("guru")
            || f.contains("vegeta")
        {
            return false;
        }
        if f.contains("sucmanh") || f.contains("25trieu") {
            return false;
        }
        if f.contains("trunguy") || f.contains("docnhan") {
            return true;
        }
        st.task.index == 1
    }

    /// True ONLY after Trung Úy Trắng is dead (`NV #21.2` Report, `NV #21.3+`, or `NV #22+`), NEVER on `NV #21.0` / `NV #21.1`!
    pub fn is_nv21_kill_completed(st: &SessionState) -> bool {
        if st.task.task_id > 21 || (st.task.task_id == 21 && st.task.index >= 3) {
            return true;
        }
        if st.task.task_id != 21 {
            return false;
        }
        let f = fold_vi(st.task.current_sub_name()).replace(' ', "");
        if f.contains("baocao")
            || f.contains("quylao")
            || f.contains("guru")
            || f.contains("vegeta")
        {
            return true;
        }
        if f.contains("trunguy") || f.contains("docnhan") || f.contains("sucmanh") || f.contains("25trieu") {
            return false;
        }
        st.task.index >= 2
    }

    /// Stage 4 owns this tick ONLY when:
    /// - Currently inside a Doanh Trại map (`53..=62`) — even after kill completion so it exits camp cleanly!
    /// - OR Stage 4 is enabled AND NV #20.2 (ĐHVT report) + NV #21.0 (25M SM) are ALREADY finished (`NV #21.1`)!
    /// NEVER engages during `NV #20.2` (ĐHVT report) or `NV #21.0` (25M SM farm) outside camp!
    pub fn is_engaged(&self, st: &SessionState, prof: &FarmProfile) -> bool {
        if is_camp_map(st.map_id) {
            return prof.is_windt_pipeline();
        }
        prof.is_windt_stage4_enabled() && Self::is_nv21_kill_step(st)
    }

    pub fn on_server_notice(
        &mut self,
        raw: &str,
        st: &SessionState,
        prof: &FarmProfile,
        now_ms: i64,
        events: &mut Vec<BotEvent>,
    ) {
        self.on_server_notice_inner(raw, false, st, prof, now_ms, events);
    }

    fn on_server_notice_inner(
        &mut self,
        raw: &str,
        has_paid_gem_opt: bool,
        st: &SessionState,
        prof: &FarmProfile,
        now_ms: i64,
        events: &mut Vec<BotEvent>,
    ) {
        if !self.is_engaged(st, prof) && st.map_id != GATE_MAP {
            return;
        }
        let f = fold_vi(raw).replace(' ', "");
        if f.is_empty() {
            return;
        }
        if f.contains("doanhtraidaday")
            || ((f.contains("traidocnhan") || f.contains("doanhtrai"))
                && (f.contains("quadong") || f.contains("daday")))
        {
            self.full_retry_until_ms = now_ms + 90_000;
            self.full_spam_count = self.full_spam_count.saturating_add(1);
            return;
        }
        if is_camp_map(st.map_id) && (f.contains("chuahahetdoi") || f.contains("defeatallopp")) {
            self.portal_missing_enemy = self.portal_missing_enemy.saturating_add(1);
            self.combat.ghost_mobs.clear();
            return;
        }
        if is_camp_map(st.map_id) && (f.contains("chuathedenkhuvuc") || f.contains("khongthedenkhuvuc")) {
            self.no_pass_until_ms = now_ms + 3_500;
            return;
        }
        if st.map_id == GATE_MAP {
            let trimmed: String = raw.trim().chars().take(100).collect();
            if !trimmed.is_empty() {
                self.last_gate_notice = trimmed.clone();
                self.last_gate_notice_ms = now_ms;
            }
            if f.contains("khongdu") && f.contains("ngoc") {
                if !self.opener_skipped {
                    self.opener_skipped = true;
                    events.push(BotEvent::Custom(
                        "s4_opener_skip".into(),
                        format!("Không đủ ngọc xanh (còn {})", st.luong),
                    ));
                }
                return;
            }
            // Mirror auto-win-dt dt_gate.rs:299: NEVER trigger limit-skip when menu offers `[Vào ngay 5/10 ngọc xanh]`
            // and user explicitly enabled `stage4_allow_gems` (Turn 2/3 paid option)!
            if has_paid_gem_opt && prof.stage4_allow_gems {
                return;
            }
            let is_clan_free_limit = f.contains("davao1lan")
                || f.contains("dadi1lan")
                || f.contains("banghoidadi")
                || f.contains("banghoidathamgia")
                || (f.contains("homnay") && f.contains("banghoi") && (f.contains("doanhtrai") || f.contains("davao")));
            let is_personal_limit = f.contains("homnaybandathamgia")
                || f.contains("joinedacamptoday")
                || f.contains("khongthevaoduocnua")
                || f.contains("hetluot")
                || f.contains("chua48gio")
                || f.contains("chuaqua48gio")
                || (f.contains("gianhapbanghoi") && (f.contains("2ngay") || f.contains("48gio")));
            if is_clan_free_limit && !prof.stage4_allow_gems {
                if !self.clan_free_exhausted {
                    self.clan_free_exhausted = true;
                    events.push(BotEvent::Custom("s4_clan_free_exhausted".into(), trimmed.clone()));
                }
                if !self.opener_skipped {
                    self.opener_skipped = true;
                    events.push(BotEvent::Custom("s4_opener_skip".into(), trimmed));
                }
            } else if (is_clan_free_limit || is_personal_limit) && !self.opener_skipped {
                self.opener_skipped = true;
                events.push(BotEvent::Custom("s4_opener_skip".into(), trimmed));
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn tick(
        &mut self,
        st: &mut SessionState,
        prof: &FarmProfile,
        combat: &mut CombatEngine,
        world: &SharedWorld,
        graph: &MapGraph,
        nav: &mut Navigator,
        now_ms: i64,
        out: &mut Vec<Packet>,
        events: &mut Vec<BotEvent>,
    ) -> Option<(&'static str, String)> {
        if !self.is_engaged(st, prof) {
            return None;
        }

        // Consume cmd=38 NpcChat popups at M27 / inside Doanh Trại (TeaMobi Lính Canh sends
        // "Hôm nay bạn đã tham gia...", "chưa đủ 2 ngày", "Doanh trại đã đầy" via cmd=38!).
        if st.map_id == GATE_MAP || is_camp_map(st.map_id) {
            if let Some((_, pop)) = st.popup_text.take() {
                self.on_server_notice(&pop, st, prof, now_ms, events);
            }
        }

        if st.map_id != self.last_map_id {
            self.last_map_id = st.map_id;
            self.map_entered_ms = now_ms;
            self.portal_missing_enemy = 0;
            self.no_pass_until_ms = 0;
            self.healing_edge = false;
            self.ttnl_charging = false;
            self.combat.reset_map();
            if st.map_id == GATE_MAP {
                self.m27_arrived_ms = now_ms;
            } else {
                self.m27_arrived_ms = 0;
            }
            if st.map_id == 59 {
                self.seen_boss_in_m59 = false;
                self.m59_boss_missed_exit = false;
            }
            if !is_camp_map(st.map_id) {
                self.exit_started_ms = 0;
            }
        }

        // 1. Inside Doanh Trại (`53..=62`)
        if is_camp_map(st.map_id) {
            // Immediately abort & exit camp if Trung Úy Trắng kill is completed (`NV #21.2` / `NV #22+`),
            // OR if accidentally entered camp before reaching `NV #21.1` (e.g. still `NV #21.0` 25M SM)!
            if Self::is_nv21_kill_completed(st) || self.m59_boss_missed_exit || !Self::is_nv21_kill_step(st) {
                nav.cancel();
                let why = if Self::is_nv21_kill_completed(st) {
                    "Xong Trung Úy Trắng -> bỏ DT về báo cáo NV #21.2"
                } else if !Self::is_nv21_kill_step(st) {
                    "Chưa tới bước Diệt Trung Úy Trắng (NV #21.1) -> rời DT up đủ 25M SM"
                } else {
                    "T.Úy Trắng phòng này đã chết -> rời DT chờ lượt mới"
                };
                return Some(self.tick_exit_camp(st, world, why, now_ms, out, events));
            }
            return Some(self.tick_inside_camp(st, prof, combat, world, graph, nav, now_ms, out, events));
        }

        // 2. Outside Doanh Trại with NV #21.1 active -> gather clan at Map 27 Rừng Bamboo & enter!
        Some(self.tick_gate_m27(st, prof, world, graph, nav, now_ms, out, events))
    }

    #[allow(clippy::too_many_arguments)]
    fn tick_gate_m27(
        &mut self,
        st: &mut SessionState,
        prof: &FarmProfile,
        world: &SharedWorld,
        graph: &MapGraph,
        nav: &mut Navigator,
        now_ms: i64,
        out: &mut Vec<Packet>,
        events: &mut Vec<BotEvent>,
    ) -> (&'static str, String) {
        if st.clan_id <= 0 || (st.clan_curr_member > 0 && st.clan_curr_member < 3) {
            if self.clan_wait_since_ms == 0 {
                self.clan_wait_since_ms = now_ms;
            }
            if now_ms - self.clan_wait_since_ms >= 15_000 {
                let msg = if st.clan_id <= 0 {
                    "Chặng 4: chưa vào Bang hội — cần vào bang >= 3 thành viên"
                } else {
                    "Chặng 4: bang < 3 thành viên — chưa đủ điều kiện vào Doanh Trại"
                };
                return ("DT_S4", msg.into());
            }
            return ("DT_S4", "Chặng 4: chờ đọc thông tin Bang hội...".into());
        }
        self.clan_wait_since_ms = 0;

        // Travel to Rừng Bamboo (Map 27)
        if st.map_id != GATE_MAP {
            nav.goto(GATE_MAP, st.map_id);
            out.extend(nav.tick(st, graph, world, now_ms));
            return ("TRAVEL", format!("Chặng 4: tới Rừng Bamboo (M27) hội quân Bang (hiện M{})", st.map_id));
        }
        nav.cancel();

        // Switch to clan's shared M27 zone if explicitly configured or QLTK has synced one
        let target_zone = if prof.stage4_zone27 >= 0 {
            prof.stage4_zone27 as i8
        } else if self.sync.synced {
            self.sync.zone_27
        } else {
            -1
        };
        if target_zone >= 0 && st.zone_id != target_zone {
            if now_ms - self.last_zone_req_ms >= 2_500 {
                out.push(tx::request_change_zone(target_zone));
                self.last_zone_req_ms = now_ms;
            }
            return ("ZONE", format!("Chặng 4: sang K{} M27 tập kết cùng Bang...", target_zone));
        }

        // Clear leftover Black/PK flag at M27 so clanmates never get PK'd to 1 HP while gathering
        if st.c_flag != 0 && now_ms - self.last_flag_off_ms >= 5_000 {
            out.push(tx::get_flag(1, 0));
            self.last_flag_off_ms = now_ms;
        }

        // Walk right beside NPC 25 (Lính Canh) with exact=true (tol=12 < 30 -> 0px dead-zone!)
        let (nx, ny) = st
            .npcs
            .iter()
            .find(|n| n.template_id == GATE_NPC)
            .map(|n| (n.x, n.y))
            .unwrap_or((GATE_X, GATE_Y));
        let spread = ((st.char_id.abs() % 5) as i16 - 2) * 8;
        let stand_x = (nx - 24 + spread).max(40);
        let stand_y = st
            .map_grid
            .as_ref()
            .map(|g| g.find_floor_y(&st.tile_types, stand_x, ny))
            .unwrap_or(ny);
        if (st.cx - stand_x).abs() > 30 || (st.cy - stand_y).abs() > 36 {
            move_camp_to(st, stand_x, stand_y, false, true, now_ms, &mut self.combat.last_move_ms, out);
            return ("DT_S4", format!("Chặng 4: chạy sát Lính Canh M27 K{}...", st.zone_id));
        }

        // Count same-clan teammates standing right beside Lính Canh
        let mut near_mate_ids: Vec<i32> = st
            .others
            .iter()
            .filter(|c| {
                !c.is_die
                    && c.char_id > 0
                    && c.clan_id == st.clan_id
                    && (c.x - nx).abs() <= MATE_DX
                    && (c.y - ny).abs() <= MATE_DY
            })
            .map(|c| c.char_id)
            .collect();
        let mates_near = near_mate_ids.len();
        let total_at_gate = mates_near + 1;
        let camp_live = self.sync.camp_open || st.camp_timer_left_secs(now_ms).unwrap_or(0) > 15;

        // Handle currently open Lính Canh menu
        let crowded = now_ms < self.full_retry_until_ms;
        if let Some(menu) = st.menu.clone() {
            let pick_gap = if crowded { 200 } else { 420 };
            if now_ms - self.last_menu_pick_ms < pick_gap {
                return ("DT_S4", "Chặng 4: xử lý menu Lính Canh...".into());
            }
            let opts: Vec<String> = menu
                .options
                .iter()
                .map(|o| fold_vi(o).replace(' ', ""))
                .collect();
            let has_paid_opt = has_paid_blue_gem_option(&opts);
            if !menu.chat.is_empty() {
                self.on_server_notice_inner(&menu.chat, has_paid_opt, st, prof, now_ms, events);
            }
            // 1) Confirm "Đồng ý"
            if now_ms - self.pending_yes_ms <= 12_000 {
                if let Some(idx) = opts.iter().position(|f| f.contains("dongy") && !f.contains("khong")) {
                    let chat_f = fold_vi(&menu.chat).replace(' ', "");
                    let parsed_cost = parse_blue_gem_cost(&chat_f).unwrap_or(self.pending_yes_cost);
                    let asks_gems = parsed_cost > 0
                        || ((chat_f.contains("ngoc") || chat_f.contains("gems"))
                            && !chat_f.contains("mienphi")
                            && !chat_f.contains("0ngoc"));
                    if asks_gems && !prof.stage4_allow_gems {
                        st.menu = None;
                        self.pending_yes_ms = 0;
                        self.pending_yes_cost = 0;
                        let why = format!("Hết lượt miễn phí (lượt kế tốn {} ngọc)", parsed_cost.max(5));
                        if !self.clan_free_exhausted {
                            self.clan_free_exhausted = true;
                            events.push(BotEvent::Custom("s4_clan_free_exhausted".into(), why.clone()));
                        }
                        if !self.opener_skipped {
                            self.opener_skipped = true;
                            events.push(BotEvent::Custom("s4_opener_skip".into(), why));
                        }
                        return ("DT_S4", "Chặng 4: hết lượt miễn phí (0 ngọc) -> nghỉ chờ 04:05...".into());
                    }
                    if asks_gems && st.luong < parsed_cost.max(5) {
                        st.menu = None;
                        self.pending_yes_ms = 0;
                        self.pending_yes_cost = 0;
                        if !self.opener_skipped {
                            self.opener_skipped = true;
                            events.push(BotEvent::Custom(
                                "s4_opener_skip".into(),
                                format!("Thiếu {} ngọc xanh (còn {})", parsed_cost.max(5), st.luong),
                            ));
                        }
                        return ("DT_S4", format!("Chặng 4: thiếu ngọc xanh (còn {}) -> nhường đồng đội mở...", st.luong));
                    }
                    out.push(reply_menu(&menu, idx as i8));
                    st.menu = None;
                    self.last_menu_pick_ms = now_ms;
                    self.pending_yes_ms = 0;
                    self.pending_yes_cost = 0;
                    return ("DT_S4", "Chặng 4: xác nhận mở Doanh Trại cùng Bang!".into());
                }
            }
            // 2) "Tham gia" (clan camp already open -> ALL members jump in for 0 gems,
            //    UNLESS Trung Úy Trắng in this camp instance already died and we're waiting for camp close!)
            if let Some(idx) = opts.iter().position(|f| {
                (f.contains("thamgia") || f.contains("join")) && !f.contains("ngoc") && !f.contains("gems")
            }) {
                let f_chat = fold_vi(&menu.chat).replace(' ', "");
                let zero_left = f_chat.contains("thoigianconlaila0")
                    || f_chat.contains("conlaila0.")
                    || f_chat.contains("conlaila0phut");
                let dead_boss_camp = zero_left || now_ms < self.missed_camp_until_ms || self.sync.m59_boss_done;
                if dead_boss_camp {
                    if let Some(no_idx) = opts.iter().position(|f| f == "khong" || f == "dong" || f == "ok" || f == "tuchoi") {
                        out.push(reply_menu(&menu, no_idx as i8));
                    }
                    st.menu = None;
                    self.last_menu_pick_ms = now_ms;
                    if let Some(mins) = parse_camp_minutes_left(&f_chat) {
                        self.missed_camp_until_ms = self.missed_camp_until_ms.max(now_ms + (mins as i64) * 60_000);
                    }
                    return ("DT_S4", "Chặng 4: T.Úy Trắng lượt này đã chết -> chờ trại cũ đóng...".into());
                }
                out.push(reply_menu(&menu, idx as i8));
                st.menu = None;
                self.last_menu_pick_ms = now_ms;
                return ("DT_S4", "Chặng 4: bấm Tham gia Doanh Trại Bang!".into());
            }
            // 3) Free open ("Vào" / "Miễn phí" / "Phụ bản", strictly no gems!)
            if let Some(idx) = opts.iter().position(|f| {
                f.contains("mienphi")
                    || f.contains("free")
                    || ((f == "vao" || f.starts_with("vaodoanhtrai") || f.starts_with("vao(") || f.contains("phuban"))
                        && !f.contains("ngoc")
                        && !f.contains("gems")
                        && !f.contains("huongdan")
                        && !f.contains("tuchoi"))
            }) {
                self.missed_camp_until_ms = 0; // Fresh camp available!
                out.push(reply_menu(&menu, idx as i8));
                st.menu = None;
                self.last_menu_pick_ms = now_ms;
                self.pending_yes_ms = now_ms;
                return (
                    "DT_S4",
                    if crowded {
                        format!("Chặng 4: trại đông — spam mở vào (#{})...", self.full_spam_count)
                    } else {
                        "Chặng 4: chọn mở Doanh Trại miễn phí (0 ngọc)...".into()
                    },
                );
            }
            // 4) Optional paid blue-gem Turn 2 (5 gems) / Turn 3 (10 gems) ONLY when `stage4_allow_gems == true`
            if let Some(idx) = opts.iter().position(|f| {
                (f.contains("ngoc") || f.contains("gems"))
                    && !f.contains("ngocrong")
                    && !f.contains("hong")
                    && !f.contains("thamgia")
            }) {
                let cost = parse_blue_gem_cost(&opts[idx]).unwrap_or(5);
                if prof.stage4_allow_gems {
                    if st.luong >= cost {
                        self.missed_camp_until_ms = 0;
                        out.push(reply_menu(&menu, idx as i8));
                        st.menu = None;
                        self.last_menu_pick_ms = now_ms;
                        self.pending_yes_ms = now_ms;
                        self.pending_yes_cost = cost;
                        return ("DT_S4", format!("Chặng 4: mở Doanh Trại bằng {} ngọc xanh (cho cả Bang vào ké)...", cost));
                    }
                    if !self.opener_skipped {
                        self.opener_skipped = true;
                        events.push(BotEvent::Custom(
                            "s4_opener_skip".into(),
                            format!("Thiếu {} ngọc xanh (còn {})", cost, st.luong),
                        ));
                    }
                    st.menu = None;
                    return ("DT_S4", format!("Chặng 4: thiếu {} ngọc xanh (còn {}) -> nhường đồng đội mở...", cost, st.luong));
                }
                let why = format!("Bang hết lượt miễn phí hôm nay (lượt kế cần {} ngọc)", cost);
                if !self.clan_free_exhausted {
                    self.clan_free_exhausted = true;
                    events.push(BotEvent::Custom("s4_clan_free_exhausted".into(), why.clone()));
                }
                if !self.opener_skipped {
                    self.opener_skipped = true;
                    events.push(BotEvent::Custom("s4_opener_skip".into(), why));
                }
                st.menu = None;
                return ("DT_S4", "Chặng 4: hết lượt miễn phí hôm nay (0 ngọc) -> nghỉ chờ 04:05...".into());
            }
            // 5) Dismiss OK / Đóng dialog (including crowded "[OK | Hướng dẫn thêm]")
            let is_ok = |s: &str| s == "ok" || s == "dong";
            if (opts.len() == 1 && is_ok(&opts[0])) || (crowded && !opts.is_empty() && is_ok(&opts[0])) {
                out.push(reply_menu(&menu, 0));
                st.menu = None;
                self.last_menu_pick_ms = now_ms;
                if crowded {
                    self.last_open_npc_ms = 0;
                    return ("DT_S4", format!("Chặng 4: trại đông — bấm tranh slot (#{})...", self.full_spam_count));
                }
                let hint = if !self.last_gate_notice.is_empty() {
                    format!("Chặng 4: Lính Canh báo: {}", self.last_gate_notice)
                } else {
                    format!("Chặng 4: đóng thông báo Lính Canh K{} ({} người Bang)", st.zone_id, total_at_gate)
                };
                return ("DT_S4", hint);
            }
            // Close unrecognized dialog safely & surface chat text if any
            st.menu = None;
            let hint = if !self.last_gate_notice.is_empty() && now_ms - self.last_gate_notice_ms < 60_000 {
                format!("Chặng 4: Lính Canh: {}", self.last_gate_notice)
            } else {
                format!("Chặng 4: đứng cạnh Lính Canh K{} ({} người Bang)", st.zone_id, total_at_gate)
            };
            return ("DT_S4", hint);
        }

        // Camp already open -> spam open NPC 25 to press "Tham gia" immediately (unless dead-boss camp!)
        let wait_old_camp = now_ms < self.missed_camp_until_ms || self.sync.m59_boss_done;
        if camp_live && !wait_old_camp {
            if now_ms - self.last_open_npc_ms >= 1_400 {
                out.push(tx::open_menu(GATE_NPC as i16));
                st.last_opened_npc_id = GATE_NPC as i16;
                self.last_open_npc_ms = now_ms;
            }
            return ("DT_S4", format!("Chặng 4: trại Bang đã mở -> gọi Lính Canh Tham gia (K{})!", st.zone_id));
        }

        // Wait for at least 1 clanmate beside Lính Canh (anti-ban: solo 1-member clan sleeps after 60s instead of idling!)
        if mates_near == 0 {
            if self.sync.synced
                && self.sync.clan_online < 2
                && !camp_live
                && self.m27_arrived_ms > 0
                && now_ms - self.m27_arrived_ms >= 60_000
                && !self.solo_sleep_emitted
            {
                self.solo_sleep_emitted = true;
                events.push(BotEvent::Custom(
                    "s4_solo_wait_sleep".into(),
                    "Chưa có đồng đội cùng Bang đủ 25M tại M27".into(),
                ));
            }
            let probe_gap = if self.sync.synced && self.sync.is_opener && !self.opener_skipped && self.sync.clan_online >= 2 {
                3_500
            } else if self.solo_sleep_emitted || self.opener_skipped {
                15_000
            } else {
                6_000
            };
            if now_ms - self.last_open_npc_ms >= probe_gap {
                out.push(tx::open_menu(GATE_NPC as i16));
                st.last_opened_npc_id = GATE_NPC as i16;
                self.last_open_npc_ms = now_ms;
            }
            if !self.last_gate_notice.is_empty() && now_ms - self.last_gate_notice_ms < 30_000 {
                return ("DT_S4", format!("Chặng 4 (K{}): {}", st.zone_id, self.last_gate_notice));
            }
            return ("DT_S4", format!("Chặng 4: chờ đồng đội cùng Bang tới cạnh Lính Canh M27 K{}...", st.zone_id));
        }

        // Wait briefly for remaining online clanmates to gather so everyone enters together
        let desired_party = if self.sync.clan_online >= 2 {
            prof.stage4_min_party.clamp(2, 10).min(self.sync.clan_online) as usize
        } else {
            prof.stage4_min_party.clamp(2, 10) as usize
        };
        let wait_ms = (prof.stage4_wait_party_sec.clamp(5, 120) as i64) * 1000;
        let arrived_elapsed = if self.m27_arrived_ms > 0 { now_ms - self.m27_arrived_ms } else { wait_ms };
        if total_at_gate < desired_party && arrived_elapsed < wait_ms {
            let rem = ((wait_ms - arrived_elapsed) / 1000).max(1);
            return (
                "DT_S4",
                format!(
                    "Chặng 4: gom đủ đội Bang tại M27 K{} ({}/{} người · chờ {}s)...",
                    st.zone_id, total_at_gate, desired_party, rem
                ),
            );
        }

        // Determine if we are the elected opener (QLTK election, or lowest char_id fallback if unsynced)
        let am_opener = if self.sync.synced {
            self.sync.is_opener && !self.opener_skipped
        } else {
            near_mate_ids.push(st.char_id);
            !self.opener_skipped && near_mate_ids.into_iter().min() == Some(st.char_id)
        };
        if !am_opener {
            // Non-openers poll NPC 25 calmly (relaxed 15s once skipped so zero M27 spam while QLTK puts clan to sleep!)
            let poll_gap = if self.opener_skipped || self.clan_free_exhausted { 15_000 } else { 3_500 };
            if now_ms - self.last_open_npc_ms >= poll_gap {
                out.push(tx::open_menu(GATE_NPC as i16));
                st.last_opened_npc_id = GATE_NPC as i16;
                self.last_open_npc_ms = now_ms;
            }
            if !self.last_gate_notice.is_empty() && now_ms - self.last_gate_notice_ms < 60_000 {
                return (
                    "DT_S4",
                    format!("Chặng 4 ({} người K{}): {}", total_at_gate, st.zone_id, self.last_gate_notice),
                );
            }
            return (
                "DT_S4",
                format!("Chặng 4: đứng kẹp cùng Bang ({} người K{}) — chờ mở trại để Tham gia...", total_at_gate, st.zone_id),
            );
        }

        let open_gap = if crowded { 1_200 } else { 1_800 };
        if now_ms - self.last_open_npc_ms >= open_gap {
            out.push(tx::open_menu(GATE_NPC as i16));
            st.last_opened_npc_id = GATE_NPC as i16;
            self.last_open_npc_ms = now_ms;
        }
        (
            "DT_S4",
            if crowded {
                format!("Chặng 4: Doanh trại đông — spam mở Lính Canh (#{})...", self.full_spam_count)
            } else if !self.last_gate_notice.is_empty() && now_ms - self.last_gate_notice_ms < 15_000 {
                format!("Chặng 4 (K{}): {}", st.zone_id, self.last_gate_notice)
            } else {
                format!("Chặng 4: mở Doanh Trại cho cả Bang ({} người K{})...", total_at_gate, st.zone_id)
            },
        )
    }
}

fn reply_menu(menu: &crate::state::MenuState, sel: i8) -> Packet {
    if menu.use_cmd22 {
        tx::menu(menu.npc_id as i8, sel, 0)
    } else {
        tx::confirm_menu(menu.npc_id, sel)
    }
}
