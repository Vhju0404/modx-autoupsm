//! Integrated Đại Hội Võ Thuật (ĐHVT) sub-engine for Win DT Stage 3 (`NV #20.1` -> `NV #20.2` -> `NV #21`).
//! Runs seamlessly inside `BotFsm` (shared by both headless `nro-swarm.exe` and visible `nro-client.exe`).

use crate::bot::dhvt_combat::{find_nearest_opponent, DhvtRingCombat};
use crate::bot::dhvt_rules::{
    active_tournament_for_hour, classify_server_text_for_type, find_dhvt_menu_index,
    is_on_task20_dhvt, is_pre_wake_for_selected, local_wall_clock_vn,
    menu_shows_already_registered, next_slot_label_for_types, normalize_tournament_types,
    tournament_name, DhvtTextSignal, WallClock, ANTI_AFK_INTERVAL_MS, BACK_MIN,
    FEEDER_TIEBREAK_DELAY_MS, MAP_DHVT, MAP_RING, NPC_GHI_DANH, REG_END_MIN, RING_Y,
    START_WAIT_MAX_MS, WAIT_RING_GIVEUP_MIN,
};
use crate::bot::fsm::BotEvent;
use crate::bot::profile::FarmProfile;
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::SessionState;
use crate::world::graph::MapGraph;
use crate::world::shared::SharedWorld;
use crate::world::xmap::{teleport_to, Navigator};

pub struct DhvtEngine {
    pub registered_slot: String,
    pub attempted_slot: String,
    pub lost_slot: String,
    pub closed_slot: String,
    pub champion_days: [String; 5],
    pub active_slot_type: usize,
    pub current_round: i32,
    pub wins: i32,
    pub losses: i32,
    pub in_ring: bool,

    ring_entered_ms: i64,
    ring_started_at_ms: i64,
    ring_initial_hp: i64,
    ring_started: bool,
    ring_y_aligned: bool,
    slot_entered_ring: String,

    combat: DhvtRingCombat,
    last_open_npc_ms: i64,
    last_menu_pick_ms: i64,
    last_move_ms: i64,
    last_anti_afk_ms: i64,
    anti_afk_dir: i16,
    npc_open_attempts: u8,
    menu_steps: u8,
    reg_slot_key: String,
    reg_slot_picks: u8,
    last_npc_msg: String,
    in_register_step: bool,
    last_types_sig: Vec<usize>,
    /// Optional deterministic clock override for DST unit tests.
    pub test_clock_override: Option<WallClock>,
}

impl Default for DhvtEngine {
    fn default() -> Self {
        Self {
            registered_slot: String::new(),
            attempted_slot: String::new(),
            lost_slot: String::new(),
            closed_slot: String::new(),
            champion_days: Default::default(),
            active_slot_type: 4,
            current_round: 0,
            wins: 0,
            losses: 0,
            in_ring: false,
            ring_entered_ms: 0,
            ring_started_at_ms: 0,
            ring_initial_hp: 0,
            ring_started: false,
            ring_y_aligned: false,
            slot_entered_ring: String::new(),
            combat: DhvtRingCombat::default(),
            last_open_npc_ms: -10_000,
            last_menu_pick_ms: -10_000,
            last_move_ms: -10_000,
            last_anti_afk_ms: 0,
            anti_afk_dir: 1,
            npc_open_attempts: 0,
            menu_steps: 0,
            reg_slot_key: String::new(),
            reg_slot_picks: 0,
            last_npc_msg: String::new(),
            in_register_step: false,
            last_types_sig: Vec::new(),
            test_clock_override: None,
        }
    }
}

impl DhvtEngine {
    pub fn clock(&self) -> WallClock {
        self.test_clock_override.unwrap_or_else(local_wall_clock_vn)
    }

    pub fn sync_from_profile(&mut self, prof: &FarmProfile) {
        let next_types = normalize_tournament_types(&prof.dhvt_tournament_types);
        for (k, day) in &prof.dhvt_champion_days {
            if let Ok(idx) = k.trim().parse::<usize>() {
                if idx <= 4 && !day.trim().is_empty() {
                    self.champion_days[idx] = day.trim().to_string();
                }
            }
        }
        let reg = prof.dhvt_registered_slot.trim();
        if !reg.is_empty() && self.registered_slot.is_empty() {
            self.registered_slot = reg.to_string();
        }
        if !self.last_types_sig.is_empty() && self.last_types_sig != next_types {
            let keep_reg = self
                .registered_slot
                .rsplit('#')
                .next()
                .and_then(|s| s.parse::<usize>().ok())
                .map_or(false, |t| next_types.contains(&t));
            if !keep_reg {
                self.registered_slot.clear();
            }
            self.attempted_slot.clear();
            self.closed_slot.clear();
            self.reg_slot_key.clear();
            self.reg_slot_picks = 0;
            self.last_npc_msg.clear();
        }
        if !next_types.contains(&self.active_slot_type) {
            self.active_slot_type = next_types[0];
        }
        self.last_types_sig = next_types;
    }

    pub fn on_reconnect(&mut self) {
        self.in_ring = false;
        self.ring_started = false;
        self.ring_y_aligned = false;
        self.in_register_step = false;
        self.npc_open_attempts = 0;
        self.menu_steps = 0;
        self.combat.reset_round();
    }

    pub fn on_map_loaded_clear_heal(&mut self, now_ms: i64) {
        self.combat.clear_pending_heal();
        self.last_anti_afk_ms = now_ms;
    }

    pub fn on_map_loaded(&mut self, map_id: u16, prof: &FarmProfile, now_ms: i64, events: &mut Vec<BotEvent>) {
        self.combat.clear_pending_heal();
        self.last_anti_afk_ms = now_ms;
        let clock = self.clock();
        self.handle_map_transition(map_id, prof, clock, now_ms, events);
    }

    pub fn is_engaged(&self, st: &SessionState, prof: &FarmProfile) -> bool {
        if st.map_id == MAP_RING {
            return true;
        }
        if !prof.is_windt_dhvt_enabled() {
            return false;
        }
        if !is_on_task20_dhvt(st.task.task_id, st.task.index, st.task.current_sub_name()) {
            return false;
        }
        let clock = self.clock();
        let selected = normalize_tournament_types(&prof.dhvt_tournament_types);
        let today = clock.day_key();
        let champ_mask = self.champion_mask_for_day(&today);
        if prof.dhvt_wait_mode == "farm" {
            return self.needs_map52_now(&selected, clock, prof.dhvt_wake_before_min, &champ_mask);
        }
        true
    }

    pub fn observe_ring_death(
        &mut self,
        st: &SessionState,
        prof: &FarmProfile,
        events: &mut Vec<BotEvent>,
    ) {
        if st.map_id != MAP_RING || (!st.is_die && st.hp > 0) {
            return;
        }
        let clock = self.clock();
        let t_type = self.resolve_active_type(prof, clock.hour);
        let slot = clock.slot_key(t_type);
        if self.lost_slot != slot {
            self.lost_slot = slot.clone();
            self.losses += 1;
            self.emit_dhvt_event(
                events,
                "round_loss",
                &slot,
                t_type,
                &format!("Bị hạ trên đài (vòng {})", self.current_round),
            );
        }
    }

    pub fn on_server_text(
        &mut self,
        raw: &str,
        st: &SessionState,
        prof: &FarmProfile,
        now_ms: i64,
        events: &mut Vec<BotEvent>,
    ) {
        if !prof.is_windt_dhvt_enabled() && st.map_id != MAP_RING && st.map_id != MAP_DHVT {
            return;
        }
        let clock = self.clock();
        let on_ring = st.map_id == MAP_RING || self.in_ring;
        let t_type = self.resolve_active_type(prof, clock.hour);
        self.active_slot_type = t_type;
        let sig = classify_server_text_for_type(raw, on_ring, &st.char_name, Some(t_type));
        let slot = clock.slot_key(t_type);
        let short_msg: String = raw.trim().chars().take(120).collect();
        if !short_msg.is_empty() && self.in_register_step {
            self.last_npc_msg = short_msg.clone();
        }
        match sig {
            DhvtTextSignal::MatchStarted => {
                self.ring_started = true;
                self.ring_started_at_ms = now_ms;
            }
            DhvtTextSignal::RoundWin => {
                self.wins += 1;
                self.emit_dhvt_event(
                    events,
                    "round_win",
                    &slot,
                    t_type,
                    &format!("Thắng vòng {}: {}", self.current_round, short_msg),
                );
            }
            DhvtTextSignal::RoundLoss => {
                if self.lost_slot != slot {
                    self.lost_slot = slot.clone();
                    self.losses += 1;
                    self.emit_dhvt_event(
                        events,
                        "round_loss",
                        &slot,
                        t_type,
                        &format!("Thua vòng {}: {}", self.current_round, short_msg),
                    );
                }
            }
            DhvtTextSignal::RegisteredOk => {
                self.attempted_slot = slot.clone();
                self.registered_slot = slot.clone();
                self.npc_open_attempts = 0;
                self.menu_steps = 0;
                self.reg_slot_picks = 0;
                self.emit_dhvt_event(
                    events,
                    "registered",
                    &slot,
                    t_type,
                    &format!("Đã ghi danh {} ({})", tournament_name(t_type), short_msg),
                );
            }
            DhvtTextSignal::RegisterFailed => {
                self.attempted_slot = slot.clone();
                self.npc_open_attempts = 0;
                self.menu_steps = 0;
                self.reg_slot_picks = 0;
                self.emit_dhvt_event(
                    events,
                    "register_failed",
                    &slot,
                    t_type,
                    &format!("Bỏ khung ĐHVT này: {}", short_msg),
                );
            }
            DhvtTextSignal::ChampionToday => {
                let day = clock.day_key();
                self.champion_days[t_type.min(4)] = day;
                self.attempted_slot = slot.clone();
                self.emit_dhvt_event(
                    events,
                    "champion",
                    &slot,
                    t_type,
                    &format!("Đã vô địch {} hôm nay: {}", tournament_name(t_type), short_msg),
                );
            }
            DhvtTextSignal::None => {}
        }
    }

    /// Returns `Some((fsm_state, status_text))` when DHVT owns this tick, or `None` to yield to Quest/Farm.
    #[allow(clippy::too_many_arguments)]
    pub fn tick(
        &mut self,
        st: &mut SessionState,
        prof: &FarmProfile,
        world: &SharedWorld,
        graph: &MapGraph,
        nav: &mut Navigator,
        now_ms: i64,
        out_pkts: &mut Vec<Packet>,
        events: &mut Vec<BotEvent>,
    ) -> Option<(&'static str, String)> {
        self.in_register_step = false;
        let clock = self.clock();

        // Sync ring transitions even if map_id updated without explicit on_map_loaded (e.g. DST)
        if st.map_id == MAP_RING && !self.in_ring {
            self.handle_map_transition(MAP_RING, prof, clock, now_ms, events);
        } else if st.map_id != MAP_RING && self.in_ring {
            self.handle_map_transition(st.map_id, prof, clock, now_ms, events);
        }

        // 1. On Map 51 (Đấu trường): NEVER allow Xmap out of Map 51 (no waypoints; server warps back to 52).
        if st.map_id == MAP_RING {
            nav.cancel();
            let still_task20_dhvt = !prof.is_windt_dhvt_enabled()
                || is_on_task20_dhvt(st.task.task_id, st.task.index, st.task.current_sub_name());
            if prof.is_windt_dhvt_enabled() && !still_task20_dhvt {
                return Some((
                    "DHVT",
                    format!(
                        "Đã qua NV #20.1 (NV #{}.{}) — chờ server đưa về Map 52 để báo cáo...",
                        st.task.task_id, st.task.index
                    ),
                ));
            }
            return Some(self.tick_on_ring(st, prof, world, now_ms, out_pkts));
        }

        if !prof.is_windt_dhvt_enabled() {
            return None;
        }
        if !is_on_task20_dhvt(st.task.task_id, st.task.index, st.task.current_sub_name()) {
            return None;
        }

        let selected = normalize_tournament_types(&prof.dhvt_tournament_types);
        let today = clock.day_key();
        let champ_mask = self.champion_mask_for_day(&today);
        let active_opt = active_tournament_for_hour(&selected, clock.hour);
        let t_type = active_opt.unwrap_or(selected[0]);
        if active_opt.is_some() {
            self.active_slot_type = t_type;
        }
        let t_name = tournament_name(t_type);
        let slot = clock.slot_key(t_type);
        let in_slot_hour = active_opt.is_some();
        let champ_this_type = in_slot_hour && champ_mask[t_type.min(4)];
        let reg_ok = in_slot_hour && self.registered_slot == slot;
        let reg_tried = in_slot_hour && self.attempted_slot == slot;
        let lost_this_slot = in_slot_hour && self.lost_slot == slot;

        // If user selected `farm` wait mode and we do NOT need Map 52 right now -> yield to normal Win DT Farm!
        // If user selected `sleep` wait mode and we do NOT need Map 52 right now -> stay idle & let QLTK put acc OFF!
        let need_map52_now = self.needs_map52_now(&selected, clock, prof.dhvt_wake_before_min, &champ_mask);
        if prof.dhvt_wait_mode == "farm" && !need_map52_now {
            return None;
        }
        if prof.dhvt_wait_mode == "sleep" && !need_map52_now {
            nav.cancel();
            return Some((
                "SLEEP",
                format!(
                    "ĐHVT: ngoài giờ giải — chờ QLTK tắt ngủ ({})",
                    next_slot_label_for_types(&selected, clock, in_slot_hour, &champ_mask)
                ),
            ));
        }

        // Self-care on Map 52 (bean + Namek heal)
        let _ = self.combat.maybe_eat_bean(st, world, now_ms, out_pkts);
        if self.combat.tick_namek_self_heal(st, world, now_ms, 85, out_pkts) {
            return Some((
                "DHVT",
                format!("ĐHVT: Namek tự Trị thương (HP {}% · KI {}%)", st.hp_percent(), st.mp_percent()),
            ));
        }

        // 2. Travel to Map 52 (Đại hội võ thuật)
        if st.map_id != MAP_DHVT {
            nav.goto(MAP_DHVT, st.map_id);
            out_pkts.extend(nav.tick(st, graph, world, now_ms));
            return Some(("TRAVEL", format!("ĐHVT: đi tới Đại hội võ thuật [52] (hiện M{})", st.map_id)));
        }
        nav.cancel();

        // 3. All selected tournaments championed today
        if selected.iter().all(|&t| champ_mask[t.min(4)]) {
            self.stand_near_npc23(st, now_ms, out_pkts);
            return Some(("DHVT", "ĐHVT: đã vô địch hết giải đã chọn hôm nay — chờ ngày mai".into()));
        }

        // 4. Outside tournament hour / already championed / lost / failed this slot
        if !in_slot_hour {
            self.stand_near_npc23(st, now_ms, out_pkts);
            return Some((
                "DHVT",
                format!("ĐHVT: chờ giải {}", next_slot_label_for_types(&selected, clock, false, &champ_mask)),
            ));
        }
        if champ_this_type {
            self.stand_near_npc23(st, now_ms, out_pkts);
            return Some((
                "DHVT",
                format!("ĐHVT: đã vô địch {} — chờ {}", t_name, next_slot_label_for_types(&selected, clock, true, &champ_mask)),
            ));
        }
        if lost_this_slot {
            self.stand_near_npc23(st, now_ms, out_pkts);
            return Some((
                "DHVT",
                format!("ĐHVT: thua {} {:02}h — chờ {}", t_name, clock.hour, next_slot_label_for_types(&selected, clock, true, &champ_mask)),
            ));
        }
        if reg_tried && !reg_ok {
            self.stand_near_npc23(st, now_ms, out_pkts);
            return Some((
                "DHVT",
                format!("ĐHVT: bỏ {} {:02}h — chờ {}", t_name, clock.hour, next_slot_label_for_types(&selected, clock, true, &champ_mask)),
            ));
        }

        // 5. Already registered for this slot -> wait near NPC 23 until summoned at HH:30 (give up at HH:45)
        if reg_ok {
            self.stand_near_npc23(st, now_ms, out_pkts);
            if clock.minute >= WAIT_RING_GIVEUP_MIN && self.slot_entered_ring != slot {
                let msg = format!(
                    "Quá {:02}:45 chưa lên đài — chờ {}",
                    clock.hour,
                    next_slot_label_for_types(&selected, clock, true, &champ_mask)
                );
                self.emit_slot_closed_once(events, &slot, t_type, &msg);
                return Some(("DHVT", format!("ĐHVT: {}", msg)));
            }
            if clock.minute >= BACK_MIN {
                return Some((
                    "DHVT",
                    format!("ĐHVT: đã ghi danh {} {:02}h — chờ lên đài ({:02}:30)", t_name, clock.hour, clock.hour),
                ));
            }
            return Some((
                "DHVT",
                format!("ĐHVT: đã ghi danh {} {:02}h — chờ tới {:02}:25 tập kết", t_name, clock.hour, clock.hour),
            ));
        }

        // 6. Registration closed (>= HH:25)
        if clock.minute >= REG_END_MIN {
            self.stand_near_npc23(st, now_ms, out_pkts);
            let msg = format!(
                "Quá giờ ghi danh {:02}:24 — chờ {}",
                clock.hour,
                next_slot_label_for_types(&selected, clock, true, &champ_mask)
            );
            self.emit_slot_closed_once(events, &slot, t_type, &msg);
            return Some(("DHVT", format!("ĐHVT: {}", msg)));
        }

        // 7. Register at nearest NPC 23 during HH:00..HH:24
        self.in_register_step = true;
        let msg = self.tick_register_npc23(st, t_type, &slot, now_ms, out_pkts, events);
        Some(("DHVT", msg))
    }

    fn needs_map52_now(
        &self,
        selected: &[usize],
        clock: WallClock,
        wake_before_min: u8,
        champ_mask: &[bool; 5],
    ) -> bool {
        if is_pre_wake_for_selected(selected, clock, wake_before_min.clamp(1, 15), champ_mask).is_some() {
            return true;
        }
        let Some(t) = active_tournament_for_hour(selected, clock.hour) else {
            return false;
        };
        if champ_mask[t.min(4)] {
            return false;
        }
        let slot = clock.slot_key(t);
        if self.lost_slot == slot || self.closed_slot == slot {
            return false;
        }
        if self.registered_slot == slot {
            return clock.minute < WAIT_RING_GIVEUP_MIN || self.slot_entered_ring == slot;
        }
        if self.attempted_slot == slot {
            return false;
        }
        clock.minute < REG_END_MIN
    }

    fn resolve_active_type(&self, prof: &FarmProfile, hour: u8) -> usize {
        let selected = normalize_tournament_types(&prof.dhvt_tournament_types);
        active_tournament_for_hour(&selected, hour).unwrap_or_else(|| {
            if selected.contains(&self.active_slot_type) {
                self.active_slot_type
            } else {
                selected[0]
            }
        })
    }

    fn champion_mask_for_day(&self, day: &str) -> [bool; 5] {
        let mut mask = [false; 5];
        if day.is_empty() {
            return mask;
        }
        for i in 0..5 {
            mask[i] = self.champion_days[i] == day;
        }
        mask
    }

    fn handle_map_transition(
        &mut self,
        map_id: u16,
        prof: &FarmProfile,
        clock: WallClock,
        now_ms: i64,
        events: &mut Vec<BotEvent>,
    ) {
        let t_type = self.resolve_active_type(prof, clock.hour);
        self.active_slot_type = t_type;
        if map_id == MAP_RING {
            if !self.in_ring {
                self.in_ring = true;
                self.current_round += 1;
                self.ring_entered_ms = now_ms;
                self.ring_started_at_ms = 0;
                self.ring_initial_hp = 0;
                self.ring_started = false;
                self.ring_y_aligned = false;
                self.slot_entered_ring = clock.slot_key(t_type);
                self.combat.reset_round();
                self.emit_dhvt_event(
                    events,
                    "ring_enter",
                    &clock.slot_key(t_type),
                    t_type,
                    &format!("Lên đài Vòng {} ({})", self.current_round, tournament_name(t_type)),
                );
            }
        } else if self.in_ring {
            self.in_ring = false;
            self.ring_started = false;
            self.ring_started_at_ms = 0;
            self.ring_initial_hp = 0;
            self.combat.reset_round();
        }
    }

    fn tick_on_ring(
        &mut self,
        st: &mut SessionState,
        prof: &FarmProfile,
        world: &SharedWorld,
        now_ms: i64,
        out_pkts: &mut Vec<Packet>,
    ) -> (&'static str, String) {
        // Align floor Y = 312 upon ring entry
        if !self.ring_y_aligned && now_ms - self.ring_entered_ms < 3000 && (st.cy - RING_Y).abs() > 28 {
            if now_ms - self.last_move_ms >= 800 {
                self.last_move_ms = now_ms;
                let _ = teleport_to(st, st.cx, RING_Y, false, out_pkts);
            }
            return ("DHVT", format!("ĐHVT Vòng {} — căn vị trí sàn y=312...", self.current_round));
        }
        self.ring_y_aligned = true;

        // Feeder role: hold still so fighters win round 2 cleanly; tiebreak after 8s if matched vs feeder/AFK
        if prof.is_dhvt_feeder() {
            if self.ring_initial_hp <= 0 && st.hp > 0 {
                self.ring_initial_hp = st.hp;
            }
            let fight_start_ms = if self.ring_started_at_ms > 0 {
                self.ring_started_at_ms
            } else {
                self.ring_entered_ms + START_WAIT_MAX_MS
            };
            let fight_elapsed_ms = now_ms - fight_start_ms;
            let untouched = self.ring_initial_hp <= 0 || st.hp >= self.ring_initial_hp;
            let should_tiebreak = untouched
                && find_nearest_opponent(st).map_or(false, |opp| {
                    (fight_elapsed_ms >= FEEDER_TIEBREAK_DELAY_MS && st.char_id < opp.char_id)
                        || fight_elapsed_ms >= 20_000
                });
            if should_tiebreak {
                let act = self.combat.step_fight(st, prof, world, now_ms, out_pkts);
                return ("DHVT", format!("Kẹp gặp Kẹp/AFK — {}", act));
            }
            return ("DHVT", format!("Acc Kẹp ĐHVT (Vòng {}) — đứng yên trên đài", self.current_round));
        }

        // Wait exact "Trận đấu bắt đầu" (max 25s)
        if !self.ring_started && now_ms - self.ring_entered_ms < START_WAIT_MAX_MS {
            let wait_s = ((START_WAIT_MAX_MS - (now_ms - self.ring_entered_ms)) / 1000).max(1);
            return (
                "DHVT",
                format!("ĐHVT Vòng {} — chờ \"Trận đấu bắt đầu\" ({}s)", self.current_round, wait_s),
            );
        }

        let act = self.combat.step_fight(st, prof, world, now_ms, out_pkts);
        ("DHVT", act)
    }

    fn stand_near_npc23(&mut self, st: &mut SessionState, now_ms: i64, out_pkts: &mut Vec<Packet>) {
        let max_w = st.map_grid.as_ref().map(|g| (g.pxw() - 40).max(80)).unwrap_or(1200);
        if let Some((nx, ny)) = find_nearest_npc23(st) {
            let floor_ny = st
                .map_grid
                .as_ref()
                .map(|g| g.find_floor_y(&st.tile_types, nx, ny))
                .unwrap_or(ny);
            if (st.cx - nx).abs() > 55 || (st.cy - floor_ny).abs() > 55 {
                if now_ms - self.last_move_ms >= 240 {
                    self.last_move_ms = now_ms;
                    self.last_anti_afk_ms = now_ms;
                    let _ = teleport_to(st, nx, floor_ny, true, out_pkts);
                }
                return;
            }
            if self.last_anti_afk_ms == 0 {
                self.last_anti_afk_ms = now_ms;
            }
            if now_ms - self.last_anti_afk_ms >= ANTI_AFK_INTERVAL_MS {
                self.last_anti_afk_ms = now_ms;
                self.last_move_ms = now_ms;
                self.anti_afk_dir = -self.anti_afk_dir;
                let tx = (nx + self.anti_afk_dir * 24).clamp(40, max_w);
                let _ = teleport_to(st, tx, floor_ny, true, out_pkts);
            }
        }
    }

    fn tick_register_npc23(
        &mut self,
        st: &mut SessionState,
        t_type: usize,
        slot: &str,
        now_ms: i64,
        out_pkts: &mut Vec<Packet>,
        events: &mut Vec<BotEvent>,
    ) -> String {
        if self.reg_slot_key != slot {
            self.reg_slot_key = slot.to_string();
            self.reg_slot_picks = 0;
            self.last_npc_msg.clear();
        }
        let Some((nx, ny)) = find_nearest_npc23(st) else {
            return "ĐHVT: Map 52 — chưa thấy NPC Ghi danh [23]".into();
        };
        let floor_ny = st
            .map_grid
            .as_ref()
            .map(|g| g.find_floor_y(&st.tile_types, nx, ny))
            .unwrap_or(ny);
        if (st.cx - nx).abs() > 55 || (st.cy - floor_ny).abs() > 55 {
            if now_ms - self.last_move_ms >= 220 {
                self.last_move_ms = now_ms;
                let _ = teleport_to(st, nx, floor_ny, true, out_pkts);
            }
            return format!("ĐHVT: áp sát NPC Ghi danh ({},{})", nx, floor_ny);
        }

        if let Some(menu) = st.menu.clone() {
            if self.npc_open_attempts == 0 && self.menu_steps == 0 {
                st.menu = None;
                return "ĐHVT: dọn menu cũ trước khi mở NPC 23...".into();
            }
            if now_ms - self.last_menu_pick_ms < 850 {
                return format!("ĐHVT: chờ xác nhận menu {}...", tournament_name(t_type));
            }
            if menu_shows_already_registered(&menu.options) {
                st.menu = None;
                self.attempted_slot = slot.to_string();
                self.registered_slot = slot.to_string();
                self.npc_open_attempts = 0;
                self.menu_steps = 0;
                self.reg_slot_picks = 0;
                self.emit_dhvt_event(
                    events,
                    "registered",
                    slot,
                    t_type,
                    &format!("Đã ghi danh {} từ trước (giữ nguyên, không bấm Hủy)", tournament_name(t_type)),
                );
                return format!("ĐHVT: đã ghi danh {} từ trước", tournament_name(t_type));
            }
            if let Some(idx) = find_dhvt_menu_index(&menu.options, t_type) {
                self.menu_steps += 1;
                self.reg_slot_picks = self.reg_slot_picks.saturating_add(1);
                if self.menu_steps > 6 || self.reg_slot_picks > 6 {
                    self.attempted_slot = slot.to_string();
                    st.menu = None;
                    self.menu_steps = 0;
                    let note = if self.last_npc_msg.is_empty() {
                        format!("Không thể ghi danh {} sau {} bước", tournament_name(t_type), self.reg_slot_picks)
                    } else {
                        format!("Không thể ghi danh {}: {}", tournament_name(t_type), self.last_npc_msg)
                    };
                    self.emit_dhvt_event(events, "register_failed", slot, t_type, &note);
                    return format!("ĐHVT: {}", note);
                }
                self.last_menu_pick_ms = now_ms;
                self.last_open_npc_ms = now_ms;
                self.npc_open_attempts = 0;
                st.menu = None;
                out_pkts.push(tx::confirm_menu(menu.npc_id, idx as i8));
                return format!("ĐHVT: chọn \"{}\" tại NPC 23", menu.options[idx]);
            }
            let opts = menu.options.join(" | ");
            st.menu = None;
            self.attempted_slot = slot.to_string();
            self.menu_steps = 0;
            let msg = format!("Menu NPC 23 không có {}: {}", tournament_name(t_type), opts);
            self.emit_dhvt_event(events, "register_failed", slot, t_type, &msg);
            return format!("ĐHVT: {}", msg);
        }

        if now_ms - self.last_menu_pick_ms < 2200 {
            return format!("ĐHVT: chờ phản hồi NPC 23 ({})...", tournament_name(t_type));
        }
        if now_ms - self.last_open_npc_ms >= 3200 {
            if self.npc_open_attempts >= 5 {
                self.npc_open_attempts = 0;
                self.attempted_slot = slot.to_string();
                self.emit_dhvt_event(
                    events,
                    "register_failed",
                    slot,
                    t_type,
                    "NPC 23 không phản hồi sau 5 lần mở -> bỏ khung",
                );
                return "ĐHVT: NPC 23 không phản hồi -> bỏ khung".into();
            }
            self.npc_open_attempts += 1;
            self.last_open_npc_ms = now_ms;
            self.menu_steps = 0;
            st.last_opened_npc_id = NPC_GHI_DANH;
            out_pkts.push(tx::open_menu(NPC_GHI_DANH));
            return format!("ĐHVT: mở NPC Ghi danh (lần {})...", self.npc_open_attempts);
        }
        format!("ĐHVT: chuẩn bị ghi danh {}...", tournament_name(t_type))
    }

    fn emit_slot_closed_once(&mut self, events: &mut Vec<BotEvent>, slot: &str, t_type: usize, msg: &str) {
        if self.closed_slot == slot {
            return;
        }
        self.closed_slot = slot.to_string();
        self.emit_dhvt_event(events, "slot_closed", slot, t_type, msg);
    }

    fn emit_dhvt_event(&self, events: &mut Vec<BotEvent>, kind: &str, slot: &str, t_type: usize, msg: &str) {
        let payload = serde_json::json!({
            "kind": kind,
            "slot": slot,
            "tournament_type": t_type.min(4) as u8,
            "round": self.current_round,
            "wins": self.wins,
            "losses": self.losses,
            "message": msg,
        });
        events.push(BotEvent::Custom("dhvt_event".into(), payload.to_string()));
    }
}

fn find_nearest_npc23(st: &SessionState) -> Option<(i16, i16)> {
    st.npcs
        .iter()
        .filter(|n| n.template_id as i16 == NPC_GHI_DANH)
        .min_by_key(|n| (st.cx - n.x).abs() as i32 + (st.cy - n.y).abs() as i32)
        .map(|n| (n.x, n.y))
}
