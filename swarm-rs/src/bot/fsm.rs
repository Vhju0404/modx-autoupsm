use crate::bot::clan::ClanCoordinator;
use crate::bot::combat::{effective_no_exp_restart_sec, should_run_zone_watchdog, CombatEngine};
use crate::bot::potential::{choose_next_stat, compute_potential_batch, tick_auto_equip};
use crate::bot::profile::{evaluate_milestone_with_overrides, is_clan_quest_reached, FarmProfile};
use crate::bot::quest::{should_restart_stalled_quest_step, QuestEngine};
use crate::bot::quest_catalog::task_title;
use crate::bot::survival::SurvivalEngine;
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::SessionState;
use crate::text::{classify_maintenance, fold_vi, MaintenanceKind};
use crate::world::graph::MapGraph;
use crate::world::shared::SharedWorld;
use crate::world::xmap::Navigator;

#[derive(Debug, Clone)]
pub enum BotEvent {
    QuestInfo(String),
    MaintNotice(String),
    ServerMaintenance(String),
    MilestoneDone(String),
    StuckRestart(String),
    Custom(String, String),
    RequestExit,
}

/// Pure, deterministic per-account UpSm FSM (zero network I/O; 100% DST-testable).
pub struct BotFsm {
    pub profile: FarmProfile,
    pub override_map_id: Option<u16>,
    pub override_zone_mode: String,
    pub override_zone_id: i8,
    pub target_task_override: i32,
    pub target_power_override: i64,
    pub paused: bool,

    pub clan: ClanCoordinator,
    pub survival: SurvivalEngine,
    pub quest: QuestEngine,
    pub combat: CombatEngine,
    pub nav: Navigator,

    pub fsm_state: String,
    pub status_text: String,
    pub milestone_sent: bool,
    pub last_task_sig: String,
    pub last_pot_ms: i64,
    pub pot_backoff_until_ms: i64,
    pub last_equip_ms: i64,
    pub session_start_power: i64,
    pub session_start_ms: i64,
    pub power_per_min: i64,
}

impl BotFsm {
    pub fn new(profile: FarmProfile) -> Self {
        let zm = profile.zone_strategy.clone();
        let zid = profile.fixed_zone_id as i8;
        Self {
            profile,
            override_map_id: None,
            override_zone_mode: zm,
            override_zone_id: zid,
            target_task_override: 0,
            target_power_override: 0,
            paused: false,
            clan: ClanCoordinator::default(),
            survival: SurvivalEngine::default(),
            quest: QuestEngine::default(),
            combat: CombatEngine::default(),
            nav: Navigator::default(),
            fsm_state: "LOGIN".into(),
            status_text: "Khởi động IOCP...".into(),
            milestone_sent: false,
            last_task_sig: String::new(),
            last_pot_ms: 0,
            pot_backoff_until_ms: 0,
            last_equip_ms: 0,
            session_start_power: -1,
            session_start_ms: 0,
            power_per_min: 0,
        }
    }

    pub fn on_map_loaded(&mut self, map_id: u16, now_ms: i64) {
        self.nav.on_map_loaded(map_id, now_ms);
    }

    pub fn effective_target_power(&self) -> i64 {
        if self.target_power_override > 0 {
            self.target_power_override
        } else if self.target_task_override > 0 {
            0
        } else {
            self.profile.effective_target_power()
        }
    }

    pub fn on_reconnect(&mut self) {
        self.clan.on_reconnect();
        self.nav.cancel();
        self.combat.last_exp_ms = 0;
        self.combat.pending_zone = None;
        self.combat.zone_req_attempts = 0;
        self.combat.last_zone_switch_ms = 0;
        self.combat.sell_started_ms = 0;
        self.combat.sell_quoted_idx = None;
        self.combat.locked_mob_id = None;
        self.combat.watchdog.reset();
        self.quest.last_step_sig.clear();
        self.quest.step_entered_ms = 0;
        self.survival.need_home_recovery = false;
        self.survival.home_recovery_start_ms = 0;
        self.survival.home_arrived_at_ms = 0;
        self.survival.tdlt_travel_started_ms = 0;
        self.survival.tdlt_arrived_shop_ms = 0;
        self.survival.tdlt_buy_attempts = 0;
    }

    pub fn on_server_notice(&mut self, text: &str, st: &SessionState, now_ms: i64, events: &mut Vec<BotEvent>) {
        if text.trim().is_empty() {
            return;
        }
        match classify_maintenance(text) {
            MaintenanceKind::AdvanceWarning => {
                events.push(BotEvent::MaintNotice(text.to_string()));
                return;
            }
            MaintenanceKind::Imminent => {
                events.push(BotEvent::ServerMaintenance(format!("imminent|{}", text)));
                return;
            }
            MaintenanceKind::Active => {
                events.push(BotEvent::ServerMaintenance(text.to_string()));
                return;
            }
            MaintenanceKind::None => {}
        }
        let f = fold_vi(text);
        if f.contains("canitnhat") && f.contains("tiemnang") {
            self.pot_backoff_until_ms = now_ms + 4000;
        }
        if f.contains("khongthevao") || f.contains("chuahoanthanhnhiemvu") || f.contains("chuatheden") {
            if let Some(step_to) = self.nav.current_step_to_map() {
                if Some(step_to) != self.nav.target_map {
                    self.nav.penalize_current_edge(st.map_id, now_ms, 60_000);
                    self.survival.mark_map_locked(step_to, st.task.task_id as i32 + 1);
                } else {
                    self.survival.mark_map_locked(step_to, st.task.task_id as i32 + 1);
                }
            }
        }
        if let Some(qmsg) = self.quest.on_server_info(text, st) {
            events.push(BotEvent::QuestInfo(qmsg));
        }
        self.clan.on_server_notice(text);
    }

    pub fn tick(
        &mut self,
        st: &mut SessionState,
        graph: &MapGraph,
        world: &SharedWorld,
        now_ms: i64,
    ) -> (Vec<Packet>, Vec<BotEvent>) {
        let mut out = Vec::new();
        let mut events = Vec::new();

        // Drain server notices first (both info -25/94 and in-world dialogs -26)
        let notices: Vec<String> = st
            .pending_info_queue
            .drain(..)
            .chain(st.pending_dialog_queue.drain(..))
            .collect();
        for n in notices {
            self.on_server_notice(&n, st, now_ms, &mut events);
        }

        if let Some(msg) = self.quest.tick_client_input(st, now_ms, &mut out) {
            events.push(BotEvent::QuestInfo(msg));
        }

        if self.paused {
            self.set_state("PAUSED", "Đã tạm dừng");
            return (out, events);
        }
        if !st.in_world() {
            return (out, events);
        }

        // Leader Isolation Invariant: clan_leader accounts NEVER farm/quest/move/spend
        if self.clan.is_clan_leader {
            let lmsg = self.clan.tick_leader(st, now_ms, &mut out, &mut events);
            self.set_state("CLAN_LEADER", &lmsg);
            return (out, events);
        }

        // Power rate + EXP watchdog + death tracking
        self.sample_power_rate(st.power, now_ms);
        self.combat.track_exp_progress(st, now_ms);
        if let Some(dmsg) = self.survival.track_death_and_penalty(st, now_ms, self.quest.was_fighting_quest_boss) {
            events.push(BotEvent::QuestInfo(dmsg));
        }
        if let Some(fmsg) = self.survival.track_flag_death(st, now_ms, self.quest.was_fighting_quest_boss) {
            events.push(BotEvent::QuestInfo(fmsg));
        }

        // Dead -> free return town
        if self.survival.try_auto_revive(st, now_ms, &mut out) {
            self.set_state("DEAD", "Đang hồi sinh về nhà...");
            return (out, events);
        }

        // Captcha pause
        if st.captcha.is_some() {
            self.set_state("BUFF", "Đang chờ QLTK giải Captcha...");
            return (out, events);
        }

        // Clone Clan Pipeline coordination once NV #12 is reached
        if self.clan.is_clone_pipeline_active() {
            let sub = st.task.current_sub_name().to_lowercase();
            let main = st.task.name.to_lowercase();
            if is_clan_quest_reached(st.task.task_id as i32, 12, &sub, &main) {
                if let Some(cmsg) = self.clan.tick_clone(st, now_ms, &mut out, &mut events) {
                    self.combat.last_exp_ms = now_ms;
                    self.set_state("CLAN", &cmsg);
                    return (out, events);
                }
            }
        }

        // Milestone completion check
        if self.handle_milestone(st, &mut events) {
            return (out, events);
        }

        // Beans, home pea, Auto TDLT & Auto PK Flag
        self.survival.try_eat_bean(st, &self.profile, world, now_ms, &mut out);
        self.survival.try_silent_harvest_home_pea(st, &self.profile, now_ms, &mut out);
        if let Some(tmsg) = self.survival.try_auto_use_tdlt(st, &self.profile, now_ms, &mut out) {
            events.push(BotEvent::QuestInfo(tmsg));
        }
        if let Some(fmsg) = self.survival.try_auto_enable_flag(st, &self.profile, now_ms, &mut out) {
            events.push(BotEvent::QuestInfo(fmsg));
        }

        // Zero-gem home recovery
        if let Some(label) = self.survival.handle_zero_gem_home_recovery(st, &self.profile, world, &mut self.nav, now_ms, &mut out) {
            if self.nav.is_busy() {
                out.extend(self.nav.tick(st, graph, world, now_ms));
            }
            self.set_state("BUFF", label);
            return (out, events);
        }

        // Wild boss dodge
        if let Some((label, want_sw)) = self.survival.handle_wild_boss_dodge(st, &self.nav, now_ms, &mut out) {
            if want_sw {
                self.combat.request_zone_switch(-1);
            }
            if let Some(zmsg) = self.combat.process_zone_switch(
                st, &self.profile, &mut self.survival, &self.override_zone_mode, self.override_zone_id, now_ms, &mut out
            ) {
                self.set_state("ZONE", &zmsg);
                return (out, events);
            }
            self.set_state("ZONE", &label);
            return (out, events);
        }

        // Smart potential & auto-equip
        self.tick_smart_potential(st, now_ms, &mut out);
        if self.profile.auto_equip_gear {
            tick_auto_equip(st, world, self.quest.hold_armor_off_for_pay_pay, now_ms, &mut self.last_equip_ms, &mut out);
        }

        // Forced giftcode
        if self.quest.force_giftcode {
            if now_ms - self.quest.force_giftcode_start_ms > 180_000 {
                self.quest.force_giftcode = false;
            } else if let Some(gmsg) = self.quest.run_giftcode_step(st, world, &mut self.nav, now_ms, true, &mut out) {
                if self.nav.is_busy() {
                    out.extend(self.nav.tick(st, graph, world, now_ms));
                }
                self.set_state("QUEST", &gmsg);
                return (out, events);
            } else {
                self.quest.force_giftcode = false;
            }
        }

        // Cancel stale Xmap when task advances
        let cur_sig = format!("{}:{}", st.task.task_id, st.task.index);
        if cur_sig != self.last_task_sig {
            self.last_task_sig = cur_sig;
            if self.nav.is_busy() {
                self.nav.cancel();
            }
        }

        // Abort stalled TĐLT shop travel > 60s before nav early-return
        if let Some(ev) = self.survival.abort_timed_out_tdlt_travel(st, &mut self.nav, now_ms) {
            events.push(BotEvent::QuestInfo(ev));
        }

        // Active Xmap travel
        if self.nav.is_busy() {
            let dst = self.nav.target_map.unwrap_or(st.map_id);
            out.extend(self.nav.tick(st, graph, world, now_ms));
            self.set_state("TRAVEL", &format!("Đi map {}", dst));
            return (out, events);
        }

        // Store SKH/Stars & Sell trash
        if let Some((fstate, label)) = self.combat.handle_store_and_sell(st, &self.profile, world, &mut self.nav, now_ms, &mut out) {
            if self.nav.is_busy() {
                out.extend(self.nav.tick(st, graph, world, now_ms));
            }
            self.set_state(fstate, &label);
            return (out, events);
        }

        // Auto-buy TĐLT at home village shop (or Santa if NV > 11 & strictly closer)
        if let Some((label, ev_opt)) = self.survival.handle_auto_buy_tdlt(st, &self.profile, graph, &mut self.nav, now_ms, &mut out) {
            if let Some(ev) = ev_opt {
                events.push(BotEvent::QuestInfo(ev));
            }
            if self.nav.is_busy() {
                out.extend(self.nav.tick(st, graph, world, now_ms));
            }
            self.set_state(if self.nav.is_busy() { "TRAVEL" } else { "BUFF" }, &label);
            return (out, events);
        }

        // Main Quest Engine
        if self.quest.should_run_quest_now_with_override(st, &self.profile, self.target_task_override) {
            let (handled, want_combat, label, want_sw) =
                self.quest.run_quest_step(st, &self.profile, world, &mut self.survival, &mut self.nav, now_ms, &mut out);
            if want_sw {
                self.combat.request_zone_switch(-1);
            }
            if handled {
                if self.nav.is_busy() {
                    out.extend(self.nav.tick(st, graph, world, now_ms));
                } else {
                    if want_combat
                        && should_run_zone_watchdog(
                            st.task.task_id as i32,
                            st.map_id,
                            st.gender as u16 + 21,
                            st.is_training_map(),
                        )
                    {
                        let no_exp = self.combat.last_exp_sec(now_ms);
                        let eff_restart = effective_no_exp_restart_sec(
                            st.task.task_id as i32,
                            self.profile.no_exp_restart_sec,
                        );
                        if eff_restart > 30 && no_exp >= eff_restart {
                            events.push(BotEvent::StuckRestart(format!(
                                "Không nhảy TN {}s tại map {} K{} ({})",
                                no_exp, st.map_id, st.zone_id, label
                            )));
                            return (out, events);
                        }
                    }
                    if want_combat || self.combat.pending_zone.is_some() {
                        if let Some(zmsg) = self.combat.process_zone_switch(
                            st, &self.profile, &mut self.survival, &self.override_zone_mode, self.override_zone_id, now_ms, &mut out
                        ) {
                            self.set_state("ZONE", &zmsg);
                            return (out, events);
                        }
                    }
                    if want_combat {
                        let _ = self.combat.tick_combat(st, &self.profile, &self.quest, world, now_ms, &mut out);
                    } else if self.quest.step_entered_ms > 0
                        && should_restart_stalled_quest_step(
                            now_ms - self.quest.step_entered_ms,
                            self.combat.last_exp_sec(now_ms),
                            st.reset_point_count,
                            self.quest.was_fighting_quest_boss,
                            st.captcha.is_some(),
                        )
                    {
                        let stuck_s = (now_ms - self.quest.step_entered_ms).max(0) / 1000;
                        events.push(BotEvent::StuckRestart(format!(
                            "Kẹt bước NV {}s tại map {} (RP={}: {})",
                            stuck_s, st.map_id, st.reset_point_count, label
                        )));
                        return (out, events);
                    }
                }
                self.set_state(if self.nav.is_busy() { "TRAVEL" } else { "QUEST" }, &label);
                return (out, events);
            }
        }

        // Dynamic grind map
        let grind_map = self.resolve_grind_map(st);
        if st.map_id != grind_map {
            self.nav.goto(grind_map, st.map_id);
            out.extend(self.nav.tick(st, graph, world, now_ms));
            self.set_state("TRAVEL", &format!("Đi bãi train map {}", grind_map));
            return (out, events);
        }

        // No-EXP hard restart watchdog (includes NV#1.0 Mộc nhân post-KYC capped at 90s)
        if should_run_zone_watchdog(
            st.task.task_id as i32,
            st.map_id,
            st.gender as u16 + 21,
            st.is_training_map(),
        ) {
            let no_exp = self.combat.last_exp_sec(now_ms);
            let eff_restart = effective_no_exp_restart_sec(
                st.task.task_id as i32,
                self.profile.no_exp_restart_sec,
            );
            if eff_restart > 30 && no_exp >= eff_restart {
                events.push(BotEvent::StuckRestart(format!(
                    "Không nhảy TN {}s tại map {} K{}",
                    no_exp, st.map_id, st.zone_id
                )));
                return (out, events);
            }
        }

        // Zone switch
        if let Some(zmsg) = self.combat.process_zone_switch(
            st, &self.profile, &mut self.survival, &self.override_zone_mode, self.override_zone_id, now_ms, &mut out
        ) {
            self.set_state("ZONE", &zmsg);
            return (out, events);
        }

        // Standard combat
        let clabel = self.combat.tick_combat(st, &self.profile, &self.quest, world, now_ms, &mut out);
        self.set_state("FARM", &clabel);
        (out, events)
    }

    fn tick_smart_potential(&mut self, st: &SessionState, now_ms: i64, out: &mut Vec<Packet>) {
        if !self.profile.auto_up_potential || now_ms < self.pot_backoff_until_ms || now_ms - self.last_pot_ms < 800 {
            return;
        }
        let stat = choose_next_stat(st.hp_goc, st.mp_goc, st.dam_goc, self.profile.target_hp, self.profile.target_ki, self.profile.target_sd);
        if stat < 0 {
            return;
        }
        let batch = compute_potential_batch(
            st.potential, st.hp_goc, st.mp_goc, st.dam_goc, stat,
            self.profile.target_hp, self.profile.target_ki, self.profile.target_sd,
        );
        if batch > 0 {
            self.last_pot_ms = now_ms;
            out.push(tx::up_potential(stat, batch));
        }
    }

    fn resolve_grind_map(&mut self, st: &SessionState) -> u16 {
        let cur_task = st.task.task_id as i32;
        if let Some(om) = self.override_map_id {
            if !self.survival.is_map_locked(om, cur_task) {
                return om;
            }
        }
        if !self.profile.dynamic_power_map {
            let def = match st.gender {
                1 => self.profile.default_map_nm,
                2 => self.profile.default_map_xd,
                _ => self.profile.default_map_td,
            };
            if def >= 0 && !self.survival.is_map_locked(def as u16, cur_task) {
                return def as u16;
            }
        }
        self.survival.select_dynamic_power_map(st.gender, st.power, cur_task)
    }

    fn handle_milestone(&mut self, st: &SessionState, events: &mut Vec<BotEvent>) -> bool {
        if self.clan.is_clone_pipeline_active() && !self.clan.is_clone_pipeline_done(st) {
            return false;
        }
        let sub = st.task.current_sub_name().to_lowercase();
        let main = st.task.name.to_lowercase();
        let effective_has_clan = st.has_clan()
            || (self.clan.is_clone_pipeline_active() && self.clan.is_clone_pipeline_done(st));
        if !evaluate_milestone_with_overrides(
            &self.profile,
            self.target_task_override,
            self.target_power_override,
            st.power,
            st.task.task_id as i32,
            effective_has_clan,
            &sub,
            &main,
        ) {
            return false;
        }
        if !self.milestone_sent {
            self.milestone_sent = true;
            events.push(BotEvent::MilestoneDone(format!(
                "Đạt mốc {} — SM={} | {}",
                self.profile.milestone_mode, st.power, task_title(st)
            )));
        }
        if self.profile.on_milestone_done == "keep_farming" {
            return false;
        }
        if self.profile.on_milestone_done == "stand_home" {
            let home = st.gender as u16 + 21;
            if st.map_id != home {
                self.nav.goto(home, st.map_id);
                self.set_state("STORE", "Đạt mốc -> về nhà đứng nghỉ");
                return true;
            }
            self.set_state("DONE", &format!("HOÀN THÀNH MỐC ({} SM)", st.power));
            return true;
        }
        self.set_state("DONE", &format!("Đạt mốc {} SM -> xoay acc", st.power));
        events.push(BotEvent::RequestExit);
        true
    }

    fn sample_power_rate(&mut self, power: i64, now_ms: i64) {
        if power <= 0 {
            return;
        }
        if self.session_start_ms == 0 || self.session_start_power <= 0 || power < self.session_start_power {
            self.session_start_ms = now_ms;
            self.session_start_power = power;
            return;
        }
        let elapsed = now_ms - self.session_start_ms;
        if elapsed >= 10_000 && power > self.session_start_power {
            self.power_per_min = (power - self.session_start_power) * 60_000 / elapsed;
        }
    }

    pub fn set_state(&mut self, state: &str, text: &str) {
        self.fsm_state = state.to_string();
        self.status_text = text.to_string();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::ScreenPhase;

    #[test]
    fn tutorial_zero_and_potential_backoff_dst() {
        let world = SharedWorld::load(std::path::Path::new("nonexistent"));
        let graph = MapGraph::nro_default();
        let mut fsm = BotFsm::new(FarmProfile::default());
        let mut st = SessionState::default();
        st.phase = ScreenPhase::InWorld;
        st.char_name = "testacc".into();
        st.gender = 0;
        st.map_id = 39; // Vách núi Aru training map
        st.hp = 100;
        st.hp_max = 100;
        st.mp = 100;
        st.mp_max = 100;
        st.potential = 2000;
        st.hp_goc = 100;
        st.waypoints.push(crate::state::Waypoint {
            min_x: 100, min_y: 200, max_x: 140, max_y: 240,
            is_enter: false, is_offline: true, name: "Nhà Gôhan".into(),
        });

        let (pkts, _evs) = fsm.tick(&mut st, &graph, &world, 1000);
        assert_eq!(fsm.fsm_state, "TRAVEL");
        assert!(pkts.iter().any(|p| p.cmd == -7));

        // Potential backoff on server message
        st.pending_info_queue.push("Cần ít nhất 2000 điểm tiềm năng".into());
        let mut evs = Vec::new();
        fsm.on_server_notice("Cần ít nhất 2000 điểm tiềm năng", &st, 2000, &mut evs);
        assert_eq!(fsm.pot_backoff_until_ms, 6000);
    }
}
