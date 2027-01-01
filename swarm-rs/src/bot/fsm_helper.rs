//! Clean FSM helpers (`resolve_grind_map`, `handle_milestone`, `sample_power_rate`) split out of `fsm.rs`
//! to keep every source module well under the 800-line modularity limit.

use crate::bot::fsm::{BotEvent, BotFsm};
use crate::bot::profile::evaluate_milestone_with_overrides;
use crate::bot::quest_catalog::task_title;
use crate::proto::codec::Packet;
use crate::state::SessionState;
use crate::world::graph::MapGraph;
use crate::world::shared::SharedWorld;

impl BotFsm {
    /// Apply launch-time `SessionConfig` overrides + pre-hydrate persisted charm expiries at 0ms
    /// (BEFORE tick #1 so the bot never travels to Bà Hạt Mít just to re-check active charms).
    pub fn apply_session_config(&mut self, cfg: &crate::session_conn::SessionConfig) {
        self.override_map_id = cfg.override_map_id;
        self.override_zone_mode = cfg.override_zone_mode.clone();
        self.override_zone_id = cfg.override_zone_id;
        self.target_task_override = cfg.target_task_override;
        self.target_power_override = cfg.target_power_override;
        self.configure_clan_roles(
            &cfg.account_role,
            cfg.assigned_clan_id,
            &cfg.assigned_clan_name,
            &cfg.clan_join_mode,
        );
        self.challenge.configure_pvp_dummy(cfg.account_role == "pvp_dummy", cfg.preferred_gender);
        if !cfg.initial_charm_expiries.is_empty() {
            self.charm.apply_synced_expiries(
                &cfg.initial_charm_expiries,
                crate::bot::charm::now_unix_ms(),
            );
        }
    }

    /// Home-first recovery & support dispatch:
    /// - On Home Map (21/22/23): runs `handle_zero_gem_home_recovery` FIRST so free Home Chicken Leg is eaten
    ///   BEFORE spending a Magic Bean or casting TTNL!
    /// - Outside Home: runs `skill3.tick_support` -> `try_eat_bean` -> `handle_zero_gem_home_recovery` (also clears visit state).
    pub(crate) fn tick_home_and_survival(
        &mut self,
        st: &mut SessionState,
        graph: &MapGraph,
        world: &SharedWorld,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) -> bool {
        let has_bat_tu = self.charm.is_charm_active(217, crate::bot::charm::now_unix_ms());
        if let Some(glabel) = crate::world::ground_guard::try_recover_underground(
            st,
            now_ms,
            &mut self.survival.last_ground_recover_ms,
            out,
        ) {
            self.set_state("TRAVEL", &glabel);
            return true;
        }
        let on_home_map = st.map_id == st.gender as u16 + 21;
        if on_home_map && !self.challenge.no_home_bean_active() {
            if let Some(label) = self.survival.handle_zero_gem_home_recovery(
                st, &self.profile, world, &mut self.nav, has_bat_tu, now_ms, out,
            ) {
                self.clan_bean.notify_home_bean_activity();
                if self.nav.is_busy() {
                    out.extend(self.nav.tick(st, graph, world, now_ms));
                }
                self.set_state("BUFF", label);
                return true;
            }
        }
        if let Some(s3_label) = self.skill3.tick_support(
            st, &self.profile, world, self.nav.is_busy(), has_bat_tu, now_ms, out,
        ) {
            if self.skill3.charging_ttnl && self.nav.is_busy() {
                self.nav.cancel();
            }
            self.set_state("BUFF", &s3_label);
            return true;
        }
        if !on_home_map && !self.challenge.no_home_bean_active() {
            if !self.skill3.should_defer_bean(st, &self.profile, world, now_ms) {
                self.survival.try_eat_bean(st, &self.profile, world, has_bat_tu, now_ms, out);
            }
            if let Some(label) = self.survival.handle_zero_gem_home_recovery(
                st, &self.profile, world, &mut self.nav, has_bat_tu, now_ms, out,
            ) {
                self.clan_bean.notify_home_bean_activity();
                if self.nav.is_busy() {
                    out.extend(self.nav.tick(st, graph, world, now_ms));
                }
                self.set_state("BUFF", label);
                return true;
            }
        }
        false
    }

    pub(crate) fn try_tick_windt_stage4(
        &mut self,
        st: &mut SessionState,
        graph: &MapGraph,
        world: &SharedWorld,
        now_ms: i64,
        out: &mut Vec<Packet>,
        events: &mut Vec<BotEvent>,
    ) -> bool {
        if !self.windt_s4.is_engaged(st, &self.profile) {
            return false;
        }
        if let Some(glabel) = crate::world::ground_guard::try_recover_underground(
            st,
            now_ms,
            &mut self.survival.last_ground_recover_ms,
            out,
        ) {
            self.set_state("TRAVEL", &glabel);
            return true;
        }
        let in_camp = crate::bot::windt_s4_combat::is_camp_map(st.map_id);
        if !in_camp && self.nav.is_busy() && self.nav.target_map != Some(crate::bot::windt_s4::GATE_MAP) {
            self.nav.cancel();
        }
        if let Some((fstate, label)) = self.windt_s4.tick(
            st, &self.profile, &mut self.combat, world, graph, &mut self.nav, now_ms, out, events,
        ) {
            self.combat.last_exp_ms = now_ms;
            self.set_state(fstate, &label);
            return true;
        }
        false
    }

    pub(crate) fn try_tick_skill_standalone(
        &mut self,
        st: &mut SessionState,
        graph: &MapGraph,
        world: &SharedWorld,
        now_ms: i64,
        out: &mut Vec<Packet>,
        events: &mut Vec<BotEvent>,
    ) -> bool {
        if !self.profile.is_skill_learn_standalone() {
            return false;
        }
        self.combat.last_exp_ms = now_ms;
        if let Some((fstate, label)) = self.skill_learn.tick_standalone(
            st,
            &self.profile,
            &mut self.survival,
            graph,
            world,
            &mut self.nav,
            now_ms,
            now_ms - self.world_entered_ms,
            out,
            events,
        ) {
            if self.nav.is_busy() {
                out.extend(self.nav.tick(st, graph, world, now_ms));
            }
            self.set_state(if self.nav.is_busy() { "TRAVEL" } else { fstate }, &label);
            return true;
        }
        false
    }

    pub(crate) fn effective_farm_spot_for_zone(&self, st: &SessionState) -> (i32, i32) {
        if self.profile.is_windt_stage4_up25_phase(st.task.task_id as i32, st.task.index as i32, st.power) {
            let m = if self.profile.stage4_up25_map_id >= 0 {
                self.profile.stage4_up25_map_id
            } else {
                self.profile.farm_map_id
            };
            let z = if self.profile.stage4_up25_map_id >= 0 || self.profile.stage4_up25_zone_id >= 0 {
                self.profile.stage4_up25_zone_id
            } else {
                self.profile.farm_zone_id
            };
            return (m, z);
        }
        (self.profile.farm_map_id, self.profile.farm_zone_id)
    }

    pub(crate) fn can_use_grind_map(&mut self, map_id: u16, cur_task: i32) -> bool {
        crate::bot::daily_db::is_map_accessible_for_task(map_id, cur_task)
            && !self.survival.is_map_locked(map_id, cur_task)
    }

    pub(crate) fn resolve_grind_map(&mut self, st: &SessionState) -> u16 {
        let cur_task = st.task.task_id as i32;
        let pre_clan_solo = self.profile.group_farm_enabled && self.profile.group_by_clan && !st.has_clan();
        if !pre_clan_solo && self.group_drop.group_enabled && self.group_drop.group_map_id >= 0 {
            let gm = self.group_drop.group_map_id as u16;
            if self.can_use_grind_map(gm, cur_task) {
                return gm;
            }
            if let Some(sd) = crate::bot::daily_db::step_down_unlocked_group_map(gm, cur_task, |m| {
                self.survival.is_map_locked(m, cur_task)
            }) {
                return sd;
            }
        }
        if self.profile.is_map12k_pipeline() && cur_task >= 17 {
            let pm = self.profile.effective_post_quest_map_id();
            if self.can_use_grind_map(pm, cur_task) {
                return pm;
            }
        }
        if self.profile.is_windt_pipeline() {
            if let Some(om) = self.override_map_id {
                if self.can_use_grind_map(om, cur_task) {
                    return om;
                }
            }
            if self.profile.is_windt_stage4_up25_phase(cur_task, st.task.index as i32, st.power)
                && self.profile.stage4_up25_map_id >= 0
            {
                let u25 = self.profile.stage4_up25_map_id as u16;
                if self.can_use_grind_map(u25, cur_task) {
                    return u25;
                }
            }
        }
        if self.profile.is_windt_pipeline() && cur_task >= 20 && !self.profile.stage2_use_stage1 && self.profile.stage2_farm_map_id >= 0 {
            let sm = self.profile.stage2_farm_map_id as u16;
            if self.can_use_grind_map(sm, cur_task) {
                return sm;
            }
            if let Some(sd) = crate::bot::daily_db::step_down_unlocked_group_map(sm, cur_task, |m| {
                self.survival.is_map_locked(m, cur_task)
            }) {
                return sd;
            }
        }
        if self.profile.farm_map_id >= 0 {
            let fm = self.profile.farm_map_id as u16;
            if self.can_use_grind_map(fm, cur_task) {
                return fm;
            }
            if self.profile.group_farm_enabled && !pre_clan_solo {
                if let Some(sd) = crate::bot::daily_db::step_down_unlocked_group_map(fm, cur_task, |m| {
                    self.survival.is_map_locked(m, cur_task)
                }) {
                    return sd;
                }
            }
        }
        if let Some(om) = self.override_map_id {
            if self.can_use_grind_map(om, cur_task) {
                return om;
            }
        }
        if !self.profile.dynamic_power_map {
            let def = match st.gender {
                1 => self.profile.default_map_nm,
                2 => self.profile.default_map_xd,
                _ => self.profile.default_map_td,
            };
            if def >= 0 && self.can_use_grind_map(def as u16, cur_task) {
                return def as u16;
            }
        }
        self.survival.select_dynamic_power_map(st.gender, st.power, cur_task)
    }

    pub(crate) fn handle_milestone(
        &mut self,
        st: &mut SessionState,
        graph: &MapGraph,
        world: &SharedWorld,
        now_ms: i64,
        out: &mut Vec<Packet>,
        events: &mut Vec<BotEvent>,
    ) -> bool {
        if self.clan_create.auto_create_active
            || self
                .clan_create
                .should_activate_profile_auto_create(st, &self.profile, self.clan.is_clone_pipeline_active())
        {
            return false;
        }
        if self.clan.is_clone_pipeline_active() && !self.clan.is_clone_pipeline_done(st) {
            return false;
        }
        let (sub, main) = (st.task.current_sub_name().to_lowercase(), st.task.name.to_lowercase());
        let effective_has_clan =
            st.has_clan() || (self.clan.is_clone_pipeline_active() && self.clan.is_clone_pipeline_done(st));
        let eff_pow_goal = self.effective_target_power();
        let s4_trung_uy_done = self.profile.is_windt_stage4_enabled()
            && self.target_task_override <= 0
            && crate::bot::profile::is_stage4_trung_uy_done(st.task.task_id as i32, st.task.index as i32)
            && (eff_pow_goal <= 0 || st.power >= eff_pow_goal);
        if !s4_trung_uy_done
            && !evaluate_milestone_with_overrides(
                &self.profile,
                self.target_task_override,
                self.target_power_override,
                st.power,
                st.task.task_id as i32,
                effective_has_clan,
                &sub,
                &main,
            )
        {
            return false;
        }
        let immediate_tab1_handoff = self.profile.is_map12k_pipeline()
            && st.task.task_id >= 17
            && self.profile.effective_target_power() == 0;
        if !immediate_tab1_handoff && self.achievement.wants_milestone_claim(st, &self.profile, &mut self.survival) {
            self.achievement.begin_milestone_claim(st, now_ms);
            if let Some(amsg) = self.achievement.tick(st, &mut self.nav, now_ms, out, events) {
                if self.nav.is_busy() {
                    out.extend(self.nav.tick(st, graph, world, now_ms));
                }
                self.set_state(if self.nav.is_busy() { "TRAVEL" } else { "DAILY" }, &amsg);
                return true;
            }
        }
        if !self.milestone_sent {
            self.milestone_sent = true;
            let label = if self.profile.is_windt_pipeline() {
                let tt = self.profile.effective_target_task_id();
                let tp = self.profile.effective_target_power();
                if tt >= 22 { "Win DT · NV#21 Trung Úy" }
                else if tt >= 21 { "Win DT · NV#20 ĐHVT" }
                else if tp >= 15_000_000 { "Win DT · NV#20 15M" }
                else { "Win DT · NV#19" }
            } else if self.profile.milestone_mode == "free_farm" {
                "Trạm 5 · Up Tự Do"
            } else {
                self.profile.milestone_mode.as_str()
            };
            events.push(BotEvent::MilestoneDone(format!(
                "Đạt mốc {} — SM={} | {}",
                label,
                st.power,
                task_title(st)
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

    pub(crate) fn sample_power_rate(&mut self, power: i64, now_ms: i64) {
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

    pub(crate) fn sync_train_stats(&mut self, st: &mut SessionState, now_ms: i64) {
        if self.pending_stats_reset {
            self.pending_stats_reset = false;
            st.analytics.reset();
            st.total_hits = 0;
            st.mobs_killed = 0;
            st.deaths = 0;
            st.gained_power_accum = 0;
            st.gained_potential_accum = 0;
            st.gained_gold_accum = 0;
            self.stats.reset(now_ms, st.power, st.potential, st.xu);
            self.session_start_ms = now_ms;
            self.session_start_power = st.power;
            self.power_per_min = 0;
            return;
        }
        self.stats.ensure_baseline(now_ms, st.power, st.potential, st.xu);
        self.stats.gained_power_accum = st.gained_power_accum;
        self.stats.gained_potential_accum = st.gained_potential_accum;
        self.stats.gained_gold_accum = st.gained_gold_accum;
        self.stats.total_hits = st.total_hits as i64;
        self.stats.mobs_killed = st.mobs_killed as i64;
        self.stats.deaths = st.deaths as i32;
        self.stats.hit_accuracy_pct = self.combat.pacer.accuracy_pct() as f64;
        self.stats.effective_cd_ms = self.combat.pacer.last_effective_cd_ms;
        self.stats.extra_margin_ms = self.combat.pacer.display_margin_ms();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bot::potential::resolve_effective_potential_config_for_task;
    use crate::bot::profile::FarmProfile;

    #[test]
    fn stage4_up25_map_zone_and_stats_apply_only_on_nv21_sub0_below_25m() {
        let mut prof = FarmProfile::default();
        prof.id = "windt_profile".into();
        prof.milestone_mode = "windt_nv17".into();
        prof.target_task_id = 22;
        prof.farm_map_id = 37;
        prof.farm_zone_id = 2;
        prof.target_hp = 10_000;
        prof.target_ki = 1_000;
        prof.target_sd = 300;
        prof.stage4_up25_map_id = 19;
        prof.stage4_up25_zone_id = 5;
        prof.stage4_up25_hp = 25_000;
        prof.stage4_up25_ki = 3_000;
        prof.stage4_up25_sd = 700;

        let mut fsm = BotFsm::new(prof.clone());
        let mut st = SessionState::default();
        st.task.task_id = 21;
        st.task.index = 0;
        st.power = 18_500_000;

        assert_eq!(fsm.resolve_grind_map(&st), 19);
        assert_eq!(fsm.effective_farm_spot_for_zone(&st), (19, 5));
        let (_, hp, ki, sd) = resolve_effective_potential_config_for_task(&prof, 21);
        assert_eq!((hp, ki, sd), (25_000, 3_000, 700));

        // Once on NV #20, stage4_up25_map_id does NOT hijack Stage 2 map (37)
        st.task.task_id = 20;
        st.power = 12_000_000;
        assert_eq!(fsm.resolve_grind_map(&st), 37);
        assert_eq!(fsm.effective_farm_spot_for_zone(&st), (37, 2));

        // If stage4_up25_map_id == -1, falls back cleanly to Stage 2 farm_map_id (37)
        fsm.profile.stage4_up25_map_id = -1;
        fsm.profile.stage4_up25_zone_id = -1;
        st.task.task_id = 21;
        st.task.index = 0;
        st.power = 19_000_000;
        assert_eq!(fsm.resolve_grind_map(&st), 37);
        assert_eq!(fsm.effective_farm_spot_for_zone(&st), (37, 2));
    }

    #[test]
    fn stage4_trung_uy_completes_on_nv21_sub3_after_reporting_and_never_loops_npc15() {
        let mut prof = FarmProfile::default();
        prof.id = "windt_profile".into();
        prof.milestone_mode = "windt_nv17".into();
        prof.target_task_id = 22;
        prof.on_milestone_done = "stop_rotate".into();

        let mut fsm = BotFsm::new(prof);
        let graph = MapGraph::nro_default();
        let world = SharedWorld::empty();
        let mut st = SessionState::default();
        st.gender = 2;
        st.map_id = 20;
        st.power = 25_075_143;
        st.task.task_id = 21;
        st.task.index = 3;
        st.task.sub_names = vec![
            "Đạt 25 triệu sức mạnh".into(),
            "Diệt Trung Úy Trắng (Trại Độc Nhãn)".into(),
            "Báo cáo với Vua Vegeta".into(),
            "Đạt 30 Tr sức mạnh".into(),
        ];

        let mut out = Vec::new();
        let mut events = Vec::new();
        assert!(fsm.handle_milestone(&mut st, &graph, &world, 5000, &mut out, &mut events));
        assert_eq!(fsm.fsm_state, "DONE");
        assert!(events.iter().any(|e| matches!(e, BotEvent::MilestoneDone(_))));
        assert!(events.iter().any(|e| matches!(e, BotEvent::RequestExit)));
        // And NV #21.5 ("Đến đại hội võ thuật") must NOT trigger DhvtEngine!
        assert!(!crate::bot::dhvt_rules::is_on_task20_dhvt(21, 5, "Đến đại hội võ thuật"));
    }

    #[test]
    fn stage5_free_farm_never_hijacked_by_nv16_challenge_and_emits_boss_zone_in_solo_split() {
        let mut prof = FarmProfile::default();
        prof.id = "windt_profile".into();
        prof.milestone_mode = "free_farm".into();
        prof.do_main_quest = false;
        prof.dynamic_power_map = false;
        prof.target_task_id = 0;
        prof.target_power = 0;
        prof.farm_map_id = 37;
        prof.group_farm_enabled = true;
        prof.group_by_clan = false;
        // Even if challenge_quest_mode is empty/default ("auto_guest_user"), free_farm MUST NEVER enter ChallengeEngine!
        prof.challenge_quest_mode = String::new();

        let mut fsm = BotFsm::new(prof);
        fsm.group_drop.apply_group_farm_sync(true, 37, 3, false, 343, 3, false, false);
        let graph = MapGraph::nro_default();
        let world = SharedWorld::empty();
        let mut st = SessionState::default();
        st.phase = crate::state::ScreenPhase::InWorld;
        st.char_id = 1001;
        st.char_name = "TestS5".into();
        st.gender = 2;
        st.map_id = 37;
        st.zone_id = 3;
        st.cx = 400;
        st.cy = 336;
        st.hp = 5000;
        st.hp_max = 5000;
        st.mp = 2000;
        st.mp_max = 2000;
        st.power = 2_500_000;
        st.task.task_id = 16;
        st.task.index = 0;
        st.task.sub_names = vec!["Thách đấu thắng 10 người".into()];

        assert!(!fsm.quest.should_run_quest_now(&st, &fsm.profile));
        assert!(!fsm.quest.is_active_main_quest_step(&st, &fsm.profile, &fsm.survival, 0, false));
        let (_out1, ev1) = fsm.tick(&mut st, &graph, &world, 10_000);
        assert_ne!(fsm.fsm_state, "QUEST", "free_farm must NOT be hijacked into NV#16 QUEST: {}", fsm.status_text);
        assert!(
            !ev1.iter().any(|e| matches!(e, BotEvent::Custom(k, _) if k == "challenge_need")),
            "free_farm must NEVER request challenge dummy"
        );

        // Now spawn a wild boss (Broly) in solo_split zone K3 (zone_pinned=false):
        // FSM MUST emit `boss_zone:37:3` so QLTK bans K3 and reassigns a clean zone immediately!
        st.others.push(crate::state::OtherCharState {
            char_id: -99,
            clan_id: 0,
            name: "Broly".into(),
            gender: 2,
            type_pk: 5,
            c_flag: 0,
            hp: 500_000,
            max_hp: 500_000,
            x: 420,
            y: 336,
            is_die: false,
        });
        let (_out2, ev2) = fsm.tick(&mut st, &graph, &world, 15_000);
        assert!(
            ev2.iter().any(|e| matches!(e, BotEvent::Custom(k, m) if k == "boss_zone" && m == "37:3")),
            "solo_split wild boss must emit boss_zone=37:3, got {:?}",
            ev2
        );
    }
}
