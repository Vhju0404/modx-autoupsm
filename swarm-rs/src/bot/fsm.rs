use crate::bot::charm::CharmEngine;
use crate::bot::clan::ClanCoordinator;
use crate::bot::clan_bean::ClanBeanEngine;
use crate::bot::clan_create::ClanCreateEngine;
use crate::bot::combat::{effective_no_exp_restart_sec, should_run_zone_watchdog, CombatEngine};
use crate::bot::daily::DailyEngine;
use crate::bot::group_drop::GroupDropEngine;
use crate::bot::potential::{choose_next_stat, compute_potential_batch, resolve_effective_potential_config, PotentialPending};
use crate::bot::profile::{evaluate_milestone_with_overrides, is_clan_quest_reached, FarmProfile};
use crate::bot::quest::{should_restart_stalled_quest_step, QuestEngine};
use crate::bot::quest_catalog::task_title;
use crate::bot::skill3::Skill3Engine;
use crate::bot::skill_learn::SkillLearnEngine;
use crate::bot::survival::SurvivalEngine;
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::SessionState;
use crate::text::{classify_maintenance, fold_vi, is_guest_protect_wall_notice, MaintenanceKind};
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
    FatalExit(String),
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
    pub clan_create: ClanCreateEngine,
    pub daily: DailyEngine,
    pub challenge: crate::bot::challenge::ChallengeEngine,
    pub charm: CharmEngine,
    pub skill3: Skill3Engine,
    pub skill_learn: SkillLearnEngine,
    pub shop_gear: crate::bot::shop_gear::ShopGearEngine,
    pub group_drop: GroupDropEngine,
    pub clan_bean: ClanBeanEngine,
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
    pub pot_pending: PotentialPending,
    pub captcha_active_since_ms: i64,
    pub captcha_clear_hold_until_ms: i64,
    pub last_equip_ms: i64,
    pub session_start_power: i64,
    pub session_start_ms: i64,
    pub power_per_min: i64,
}

impl BotFsm {
    pub fn new(profile: FarmProfile) -> Self {
        let zm = profile.zone_strategy.clone();
        let zid = profile.fixed_zone_id as i8;
        let mut charm = CharmEngine::default();
        charm.on_profile_changed(&profile);
        let mut shop_gear = crate::bot::shop_gear::ShopGearEngine::default();
        shop_gear.on_profile_changed(&profile);
        Self {
            profile,
            override_map_id: None,
            override_zone_mode: zm,
            override_zone_id: zid,
            target_task_override: 0,
            target_power_override: 0,
            paused: false,
            clan: ClanCoordinator::default(),
            clan_create: ClanCreateEngine::default(),
            daily: DailyEngine::default(),
            challenge: crate::bot::challenge::ChallengeEngine::default(),
            charm,
            skill3: Skill3Engine::default(),
            skill_learn: SkillLearnEngine::default(),
            shop_gear,
            group_drop: GroupDropEngine::new(),
            clan_bean: ClanBeanEngine::default(),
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
            pot_pending: PotentialPending { stat: -1, prev_val: 0, prev_tn: 0, sent_at_ms: 0 },
            captcha_active_since_ms: 0,
            captcha_clear_hold_until_ms: 0,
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
        self.pot_pending.clear();
        self.captcha_active_since_ms = 0;
        self.captcha_clear_hold_until_ms = 0;
        self.charm.on_disconnected();
        self.skill3.on_reconnect();
        self.skill_learn.on_reconnect();
        self.shop_gear.on_reconnect();
        self.nav.cancel();
        self.nav.same_map_travel_since_ms = 0;
        self.combat.last_exp_ms = 0;
        self.combat.pending_zone = None;
        self.combat.zone_req_attempts = 0;
        self.combat.last_zone_switch_ms = 0;
        self.combat.sell_started_ms = 0;
        self.combat.sell_travel_started_ms = 0;
        self.combat.sell_quoted_idx = None;
        self.combat.ss_guards.on_reconnect();
        self.combat.locked_mob_id = None;
        self.combat.approach_esc.reset();
        self.combat.watchdog.reset();
        self.quest.last_step_sig.clear(); self.quest.step_entered_ms = 0; self.quest.was_fighting_quest_boss = false;
        self.challenge.on_reconnect(); self.daily.on_reconnect(); self.clan_create.on_reconnect();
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
        if is_guest_protect_wall_notice(text) && st.power >= 1_450_000 {
            self.nav.cancel();
            events.push(BotEvent::FatalExit("Acc Guest (-101) đạt mốc 1.5M SM bị TeaMobi khóa chuyển map — cần đăng ký bảo vệ tài khoản hoặc dùng acc email/MK".into()));
            return;
        }
        if crate::bot::i18n::is_need_potential_notice(&f) { self.pot_pending.clear(); self.pot_backoff_until_ms = now_ms + 10_000; }
        if crate::bot::i18n::is_locked_map_notice(&f) {
            let cur_task = st.task.task_id as i32;
            let unlock = cur_task + 1;
            let goal = self.nav.target_map;
            if goal.map(|m| (42..=44).contains(&m)).unwrap_or(false) {
                self.charm.abort_on_locked_map(&mut self.nav, now_ms);
            }
            if let Some(step_to) = self.nav.current_step_to_map() {
                if Some(step_to) != goal {
                    self.nav.penalize_current_edge(st.map_id, now_ms, 60_000);
                    self.survival.mark_map_locked(step_to, unlock.max(crate::bot::daily_db::min_task_for_map(step_to)));
                    if let Some(g) = goal {
                        if !crate::bot::daily_db::is_map_accessible_for_task(g, cur_task) {
                            self.survival.mark_map_locked(g, unlock.max(crate::bot::daily_db::min_task_for_map(g)));
                            self.nav.cancel();
                        }
                    }
                } else {
                    self.survival.mark_map_locked(step_to, unlock.max(crate::bot::daily_db::min_task_for_map(step_to)));
                    self.nav.cancel();
                }
            } else if let Some(g) = goal {
                self.survival.mark_map_locked(g, unlock.max(crate::bot::daily_db::min_task_for_map(g)));
                self.nav.cancel();
            }
        }
        if let Some(qmsg) = self.quest.on_server_info(text, st) {
            events.push(BotEvent::QuestInfo(qmsg));
        }
        self.clan.on_server_notice(text);
        self.charm.on_server_notice(text);
        self.clan_create.on_server_notice(text);
        self.survival.on_server_notice_with_gems(text, crate::bot::survival::SurvivalEngine::available_gems(st), now_ms);
        self.group_drop.on_server_notice(text, now_ms);
        self.clan_bean.on_server_notice(text, now_ms);
        self.skill_learn.on_server_notice(text, now_ms, events);
        self.shop_gear.on_server_notice(text);
        self.daily.on_server_notice(text, st.map_id, now_ms, events);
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
        world.ensure_session_tile_types(st);

        // Leader, Gold Mule & PvP Sparring Target Isolation Invariants
        if self.clan.is_clan_leader {
            self.combat.last_exp_ms = now_ms;
            let lmsg = self.clan.tick_leader(st, now_ms, &mut out, &mut events);
            self.set_state("CLAN_LEADER", &lmsg);
            return (out, events);
        }
        if self.clan_create.is_gold_mule {
            self.combat.last_exp_ms = now_ms;
            if self.nav.is_busy() {
                let dst = self.nav.target_map.unwrap_or(st.map_id);
                out.extend(self.nav.tick(st, graph, world, now_ms));
                self.set_state("TRAVEL", &format!("Đi map {}", dst));
                return (out, events);
            }
            let mmsg = self.clan_create.tick_gold_mule(st, world, &mut self.nav, now_ms, &mut out, &mut events);
            if self.nav.is_busy() {
                out.extend(self.nav.tick(st, graph, world, now_ms));
            }
            self.set_state("GOLD_MULE", &mmsg);
            return (out, events);
        }
        if self.daily.is_sparring_target() || self.challenge.is_target_role() {
            self.combat.last_exp_ms = now_ms;
            if self.nav.is_busy() {
                let dst = self.nav.target_map.unwrap_or(st.map_id);
                out.extend(self.nav.tick(st, graph, world, now_ms));
                self.set_state("TRAVEL", &format!("Đi map {}", dst));
                return (out, events);
            }
            let pmsg = if self.challenge.is_target_role() {
                self.challenge.tick_target(st, &mut self.quest, world, &mut self.nav, now_ms, &mut out, &mut events)
            } else { self.daily.tick_sparring_target(st, &mut self.nav, now_ms, &mut out) };
            if let Some(m) = pmsg {
                if self.nav.is_busy() { out.extend(self.nav.tick(st, graph, world, now_ms)); }
                self.set_state("PVP", &m);
                return (out, events);
            }
        }

        // Power rate + EXP watchdog + death tracking
        self.sample_power_rate(st.power, now_ms);
        self.combat.track_exp_progress(st, now_ms);
        let pvp_or_boss = self.quest.was_fighting_quest_boss || self.daily.is_pvp_active() || self.challenge.is_active();
        if pvp_or_boss {
            self.combat.last_exp_ms = now_ms;
        }
        let (dmsg_opt, wild_boss_kill) = self.survival.track_death_and_penalty(st, now_ms, pvp_or_boss);
        if let Some(dmsg) = dmsg_opt {
            events.push(BotEvent::QuestInfo(dmsg));
        }
        if wild_boss_kill {
            events.push(BotEvent::Custom("boss_zone".into(), format!("{}:{}", st.map_id, st.zone_id)));
        }
        if let Some(fmsg) = self.survival.track_flag_death(st, now_ms, pvp_or_boss) {
            events.push(BotEvent::QuestInfo(fmsg));
        }

        // Dead -> free return town
        if self.survival.try_auto_revive(st, now_ms, &mut out) {
            self.skill3.abort_charge(st, now_ms, &mut out);
            self.set_state("DEAD", "Đang hồi sinh về nhà...");
            return (out, events);
        }

        // Captcha pause (khóa cứng đổi khu/combat + giữ timer no-exp 55s + chờ ổn định 450ms sau khi nổ)
        if st.captcha.is_some() {
            if self.captcha_active_since_ms == 0 {
                self.captcha_active_since_ms = now_ms;
            }
            self.skill3.abort_charge(st, now_ms, &mut out);
            if now_ms - self.captcha_active_since_ms < 55_000 {
                self.combat.last_exp_ms = now_ms;
            }
            self.set_state("BUFF", "Đang chờ QLTK giải Captcha...");
            return (out, events);
        }
        if self.captcha_active_since_ms > 0 {
            self.captcha_active_since_ms = 0;
            self.captcha_clear_hold_until_ms = now_ms + 450;
        }
        if self.captcha_clear_hold_until_ms > 0 && now_ms < self.captcha_clear_hold_until_ms {
            self.set_state("BUFF", "Captcha đã giải -> ổn định...");
            return (out, events);
        }
        self.captcha_clear_hold_until_ms = 0;

        // Milestone completion check (phải chạy TRƯỚC clan pipeline để Mốc 2 NV#12 ngưng ngay, không tạo/xin bang)
        if self.handle_milestone(st, &mut events) {
            if self.nav.is_busy() { out.extend(self.nav.tick(st, graph, world, now_ms)); }
            return (out, events);
        }

        // Clone Clan Pipeline coordination once NV #12 is reached (skip when elected as SLL Auto-Creator)
        if !self.clan_create.auto_create_active && self.clan.is_clone_pipeline_active() {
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

        // Skill 3 auto-learn & hotbar attach + clan bean + TDLT / PK flag
        self.skill3.tick_learn_and_attach(st, &self.profile, world, now_ms, &mut out, &mut events);
        self.clan_bean.tick(st, &self.profile, world, now_ms, &mut out, &mut events);
        if let Some(tmsg) = self.survival.try_auto_use_tdlt(st, &self.profile, now_ms, &mut out) {
            events.push(BotEvent::QuestInfo(tmsg));
        }
        if !self.challenge.is_active() {
            if let Some(fmsg) = self.survival.try_auto_enable_flag(st, &self.profile, now_ms, &mut out) { events.push(BotEvent::QuestInfo(fmsg)); }
        }

        // Wild boss dodge (suppressed while Daily PvP / Challenge NV#16 exclusively owns its assigned sparring zone)
        let (eff_zm_top, eff_zid_top, is_group_top) = self.resolve_effective_zone_config(st);
        let group_zone_pinned = self.group_drop.is_group_zone_pinned(&self.profile);
        let pvp_zone_own = self.daily.is_pvp_active() || self.challenge.is_active();
        if !pvp_zone_own {
            if let Some((label, want_sw)) = self.survival.handle_wild_boss_dodge(st, &self.nav, false, now_ms, &mut out) {
                self.skill3.abort_charge(st, now_ms, &mut out);
                if want_sw {
                    if is_group_top {
                        if eff_zid_top >= 0 && st.zone_id != eff_zid_top { self.combat.request_zone_switch(eff_zid_top); }
                        else { events.push(BotEvent::Custom("boss_zone".into(), format!("{}:{}", st.map_id, st.zone_id))); }
                    } else { self.combat.request_zone_switch(-1); }
                }
                self.combat.in_quest_combat = false;
                if let Some(zmsg) = self.combat.process_zone_switch(st, &self.profile, &mut self.survival, &eff_zm_top, eff_zid_top, is_group_top, group_zone_pinned, now_ms, &mut out) {
                    self.set_state("ZONE", &zmsg); return (out, events);
                }
                self.set_state("ZONE", &label); return (out, events);
            }
        }

        // Skill 3 support (XD TTNL / NM Trị thương) & beans (Bùa Bất tử skips HP-only healing/beans)
        let has_bat_tu = self.charm.is_charm_active(217, crate::bot::charm::now_unix_ms());
        if let Some(s3_label) = self.skill3.tick_support(st, &self.profile, world, self.nav.is_busy(), has_bat_tu, now_ms, &mut out) {
            if self.skill3.charging_ttnl && self.nav.is_busy() {
                self.nav.cancel();
            }
            self.set_state("BUFF", &s3_label);
            return (out, events);
        }

        // Stamina recovery via Nho xanh (212) / Nho tím (211) before burning beans (prevents -50% SM exhaustion penalty)
        let ate_grape = self.survival.try_eat_grape_if_low_stamina(st, &self.profile, now_ms, &mut out);
        // Beans (deferred when Skill 3 is ready unless HP <= 15%) & Zero-gem home recovery
        if !ate_grape && !self.challenge.no_home_bean_active() && !self.skill3.should_defer_bean(st, &self.profile, world, now_ms) {
            self.survival.try_eat_bean(st, &self.profile, world, has_bat_tu, now_ms, &mut out);
        }
        if !self.challenge.no_home_bean_active() {
            if let Some(label) = self.survival.handle_zero_gem_home_recovery(st, &self.profile, world, &mut self.nav, now_ms, &mut out) {
                self.clan_bean.notify_home_bean_activity();
                if self.nav.is_busy() { out.extend(self.nav.tick(st, graph, world, now_ms)); }
                self.set_state("BUFF", label);
                return (out, events);
            }
        }

        // Smart potential & auto-equip (nhường TN cho Sư Phụ nếu đang bật prioritize_skill)
        if !self.skill_learn.should_reserve_potential(st, &self.profile, world, now_ms) {
            self.tick_smart_potential(st, now_ms, &mut out);
        }
        if self.profile.auto_equip_gear || self.profile.auto_use_punch_book || self.profile.auto_use_blast_book {
            crate::bot::potential::tick_auto_equip_with_guards(
                st, world, self.profile.auto_equip_gear, self.quest.hold_armor_off_for_pay_pay,
                self.profile.auto_use_punch_book, self.profile.auto_use_blast_book,
                &self.quest.capsule_blocked_tids, Some(&mut self.skill3.book_cooldown_until),
                now_ms, &mut self.last_equip_ms, &mut out,
            );
        }
        self.shop_gear.tick_post_purchase_equip(st, world, self.quest.hold_armor_off_for_pay_pay, now_ms, &mut out);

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

        // Abort stalled TĐLT / Charm shop travel > 60s before nav early-return
        if let Some(ev) = self.survival.abort_timed_out_tdlt_travel(st, &mut self.nav, now_ms) {
            events.push(BotEvent::QuestInfo(ev));
        }
        if let Some(ev) = self.charm.abort_timed_out_travel(st, &mut self.nav, now_ms) {
            events.push(BotEvent::QuestInfo(ev));
        }
        if let Some(ev) = self.skill_learn.abort_timed_out_travel(&mut self.nav, now_ms) { events.push(BotEvent::QuestInfo(ev)); }
        if let Some(ev) = self.shop_gear.abort_timed_out_travel(&mut self.nav, now_ms) { events.push(BotEvent::QuestInfo(ev)); }
        self.combat.abort_timed_out_sell_travel(st, &mut self.nav, now_ms);
        if self.nav.is_busy() {
            let dst = self.nav.target_map.unwrap_or(st.map_id);
            let stuck_sec = self.nav.get_stuck_travel_sec(st.map_id, now_ms);
            let lim = self.profile.no_exp_restart_sec.max(75);
            if !st.is_training_map() && st.captcha.is_none() && self.profile.no_exp_restart_sec > 30
                && stuck_sec >= 75 && self.combat.last_exp_sec(now_ms) >= lim {
                events.push(BotEvent::StuckRestart(format!("Kẹt di chuyển {}s tại map {} -> {} ({},{})", stuck_sec, st.map_id, dst, st.cx, st.cy)));
                return (out, events);
            }
            out.extend(self.nav.tick(st, graph, world, now_ms));
            self.set_state("TRAVEL", &format!("Đi map {}", dst));
            return (out, events);
        }

        let hold_quest_for_group = self.group_drop.should_hold_quest_for_group_stats(&self.profile, st.task.task_id as i32, st.task.index as i32, st.power, st.has_clan(), st.hp_goc, st.mp_goc, st.dam_goc);
        let active_main_quest = self.quest.is_active_main_quest_step(st, &self.profile, &self.survival, self.target_task_override, hold_quest_for_group);
        let event_busy = self.quest.was_fighting_quest_boss || self.clan_create.auto_create_active || self.daily.is_pvp_active() || self.challenge.is_active();
        let side_blocked = event_busy || active_main_quest;
        let bag_emergency = st.free_bag_slots() == 0 || self.combat.pending_force_store || self.combat.pending_force_sell;
        let mut tdlt_busy = self.survival.tdlt_travel_started_ms > 0;
        if (!side_blocked || (!event_busy && bag_emergency)) && !tdlt_busy && !self.charm.buy_active && !self.skill_learn.active_session && !self.shop_gear.active_session {
            if let Some((fstate, label)) = self.combat.handle_store_and_sell(st, &self.profile, world, &mut self.nav, now_ms, &mut out, &mut events) {
                if self.nav.is_busy() { out.extend(self.nav.tick(st, graph, world, now_ms)); }
                self.set_state(fstate, &label);
                return (out, events);
            }
        }
        if !side_blocked && !self.skill_learn.active_session && !self.charm.buy_active && !self.shop_gear.active_session {
            if let Some((label, ev_opt)) = self.survival.handle_auto_buy_tdlt(st, &self.profile, graph, &mut self.nav, now_ms, &mut out) {
                if let Some(ev) = ev_opt { events.push(BotEvent::QuestInfo(ev)); }
                if self.nav.is_busy() { out.extend(self.nav.tick(st, graph, world, now_ms)); }
                self.set_state(if self.nav.is_busy() { "TRAVEL" } else { "BUFF" }, &label);
                return (out, events);
            }
        }
        tdlt_busy = self.survival.tdlt_travel_started_ms > 0;
        if !side_blocked && !self.skill_learn.active_session && !tdlt_busy && !self.shop_gear.active_session {
            if let Some((label, ev_opt)) = self.charm.try_opportunistic_free_charm(st, now_ms, &mut out) {
                if let Some(ev) = ev_opt { events.push(BotEvent::QuestInfo(ev)); }
                self.set_state("BUFF", &label);
                return (out, events);
            }
            let charm_map_locked = self.survival.is_map_locked(crate::bot::charm::ba_hat_mit_map(st.gender), st.task.task_id as i32);
            if let Some((label, ev_opt)) = self.charm.handle_auto_buy_charm(st, &self.profile, world, &mut self.nav, charm_map_locked, now_ms, &mut out) {
                if let Some(ev) = ev_opt { events.push(BotEvent::QuestInfo(ev)); }
                if self.nav.is_busy() { out.extend(self.nav.tick(st, graph, world, now_ms)); }
                self.set_state(if self.nav.is_busy() { "TRAVEL" } else { "BUFF" }, &label);
                return (out, events);
            }
        }
        if !side_blocked && !tdlt_busy && !self.charm.buy_active && !self.shop_gear.active_session {
            if let Some(label) = self.skill_learn.tick_learn_skills(st, &self.profile, &mut self.survival, graph, world, &mut self.nav, now_ms, &mut out, &mut events) {
                if self.nav.is_busy() { out.extend(self.nav.tick(st, graph, world, now_ms)); }
                st.last_exp_ms = now_ms; self.combat.last_exp_ms = now_ms; self.set_state(if self.nav.is_busy() { "TRAVEL" } else { "BUFF" }, &label);
                return (out, events);
            }
        }
        let surv_gear_rescue = !event_busy && self.shop_gear.wants_survival_gear_rescue(st, &self.profile, self.survival.map_tier_penalty, now_ms);
        if (!side_blocked || surv_gear_rescue) && !tdlt_busy && !self.charm.buy_active && !self.skill_learn.active_session {
            if let Some(label) = self.shop_gear.tick(st, &self.profile, world, &mut self.nav, self.quest.hold_armor_off_for_pay_pay, self.survival.map_tier_penalty, now_ms, &mut out, &mut events) {
                if self.nav.is_busy() { out.extend(self.nav.tick(st, graph, world, now_ms)); }
                st.last_exp_ms = now_ms; self.combat.last_exp_ms = now_ms; self.set_state(if self.nav.is_busy() { "TRAVEL" } else { "SELL" }, &label);
                return (out, events);
            }
        }

        // Tự Tạo Bang (SLL Pipeline hoặc Profile NV #12) + NV Hằng Ngày Bò Mộng
        if let Some((fstate, label)) = self.clan_create.tick_founder(st, &self.profile, world, &mut self.nav, &mut self.clan, now_ms, &mut out, &mut events) {
            if self.nav.is_busy() { out.extend(self.nav.tick(st, graph, world, now_ms)); }
            self.set_state(if self.nav.is_busy() { "TRAVEL" } else { fstate }, &label);
            return (out, events);
        }
        if active_main_quest && self.daily.pvp_role == "hunter" {
            events.push(BotEvent::Custom("daily_kill_done".into(), "preempt".into())); self.daily.clear_pvp_sparring();
        }
        let daily_gold_need = self.clan_create.wants_daily_quest_for_gold(st, &self.profile, self.clan.is_clone_pipeline_active());
        if !self.quest.was_fighting_quest_boss && !self.challenge.is_active() && (!active_main_quest || daily_gold_need) {
            if let Some((fstate, label)) = self.daily.tick_daily(
                st, &self.profile, &mut self.survival, &self.clan_create, &mut self.combat, &self.quest, world,
                &mut self.nav, self.clan.is_clone_pipeline_active(), active_main_quest,
                now_ms, &mut out, &mut events,
            ) {
                if self.nav.is_busy() { out.extend(self.nav.tick(st, graph, world, now_ms)); }
                self.set_state(if self.nav.is_busy() { "TRAVEL" } else { fstate }, &label);
                return (out, events);
            }
        }

        self.combat.has_thu_hut_active = self.charm.is_charm_active(219, crate::bot::charm::now_unix_ms());
        // Main Quest Engine
        if !hold_quest_for_group && !self.quest.was_fighting_quest_boss {
            if let Some(cmsg) = self.challenge.tick_hunter(st, &self.profile, world, &mut self.nav, now_ms, &mut out, &mut events) {
                if self.nav.is_busy() { out.extend(self.nav.tick(st, graph, world, now_ms)); }
                self.combat.last_exp_ms = now_ms; self.set_state(if self.nav.is_busy() { "TRAVEL" } else { "QUEST" }, &cmsg);
                return (out, events);
            }
        }
        if !hold_quest_for_group && self.quest.should_run_quest_now_with_override(st, &self.profile, self.target_task_override) {
            let (handled, want_combat, label, want_sw) =
                self.quest.run_quest_step(st, &self.profile, world, &mut self.survival, &mut self.nav, &mut self.combat.loot, now_ms, &mut out);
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
                        let map_grace_ready = st.map_entered_ms <= 0 || now_ms - st.map_entered_ms >= 45_000;
                        if eff_restart > 30 && no_exp >= eff_restart && map_grace_ready {
                            events.push(BotEvent::StuckRestart(format!(
                                "Không nhảy TN {}s tại map {} K{} ({})",
                                no_exp, st.map_id, st.zone_id, label
                            )));
                            return (out, events);
                        }
                    }
                    if want_combat || self.combat.pending_zone.is_some() {
                        self.combat.in_quest_combat = want_combat;
                        let (q_zm, q_zid, q_grp) = self.resolve_effective_zone_config(st);
                        if let Some(zmsg) = self.combat.process_zone_switch(
                            st, &self.profile, &mut self.survival, &q_zm, q_zid, q_grp, group_zone_pinned, now_ms, &mut out
                        ) {
                            self.set_state("ZONE", &zmsg);
                            return (out, events);
                        }
                    }
                    if want_combat {
                        self.group_drop.tick_auto_drop(st, &self.profile, world, self.nav.is_busy(), now_ms, &mut out);
                        self.group_drop.tick_satellite(st, &self.profile, world, self.nav.is_busy(), self.combat.pending_zone.is_some(), now_ms, &mut out, &mut events);
                        let cmsg = self.combat.tick_combat(st, &self.profile, &self.quest, world, now_ms, None, &mut out);
                        self.set_state("QUEST", &format!("{} · {}", label, cmsg));
                        return (out, events);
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

        // Dynamic / Custom / Group grind map (chỉ thu đậu/nâng đậu khi chết hoặc tiện đường về nhà, không tự bỏ bãi chạy về)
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
            let map_grace_ready = st.map_entered_ms <= 0 || now_ms - st.map_entered_ms >= 45_000;
            if eff_restart > 30 && no_exp >= eff_restart && map_grace_ready {
                events.push(BotEvent::StuckRestart(format!(
                    "Không nhảy TN {}s tại map {} K{}",
                    no_exp, st.map_id, st.zone_id
                )));
                return (out, events);
            }
        }

        // Zone switch (respects Group Farm shared zone & Profile FarmZoneID)
        self.combat.in_quest_combat = false;
        let (eff_zm, eff_zid, is_group) = self.resolve_effective_zone_config(st);
        if let Some(zmsg) = self.combat.process_zone_switch(
            st, &self.profile, &mut self.survival, &eff_zm, eff_zid, is_group, group_zone_pinned, now_ms, &mut out
        ) {
            self.set_state("ZONE", &zmsg);
            return (out, events);
        }

        // Auto-drop trash & ordered satellite planting
        self.group_drop.tick_auto_drop(st, &self.profile, world, self.nav.is_busy(), now_ms, &mut out);
        self.group_drop.tick_satellite(st, &self.profile, world, self.nav.is_busy(), self.combat.pending_zone.is_some(), now_ms, &mut out, &mut events);

        // Standard combat (xóa filter mob NV cũ để bãi FARM không bị lọc nhầm quái NV đã xong)
        self.quest.clear_mob_filter();
        let clabel = self.combat.tick_combat(st, &self.profile, &self.quest, world, now_ms, None, &mut out);
        self.set_state("FARM", &clabel);
        (out, events)
    }

    fn tick_smart_potential(&mut self, st: &SessionState, now_ms: i64, out: &mut Vec<Packet>) {
        if !self.profile.auto_up_potential || st.is_loading_map || st.captcha.is_some()
            || now_ms < self.pot_backoff_until_ms || now_ms - self.last_pot_ms < 1150
        {
            return;
        }
        if self.pot_pending.check_in_flight(st, now_ms, &mut self.pot_backoff_until_ms) {
            return;
        }
        let (eff_mode, eff_hp, eff_ki, eff_sd) = resolve_effective_potential_config(&self.profile);
        let stat = choose_next_stat(st.hp_goc, st.mp_goc, st.dam_goc, eff_mode, eff_hp, eff_ki, eff_sd);
        if stat < 0 { return; }
        let batch = compute_potential_batch(st.potential, st.hp_goc, st.mp_goc, st.dam_goc, st.exp_for_one_add, stat, eff_mode, eff_hp, eff_ki, eff_sd);
        if batch > 0 {
            self.last_pot_ms = now_ms;
            self.pot_pending.arm(st, stat, now_ms);
            out.push(tx::up_potential(stat, batch));
        }
    }

    fn resolve_effective_zone_config(&self, st: &SessionState) -> (String, i8, bool) {
        crate::bot::combat_helper::resolve_effective_zone_config_pure(
            self.profile.group_farm_enabled,
            self.profile.group_by_clan,
            st.has_clan(),
            self.group_drop.group_enabled,
            self.group_drop.group_map_id,
            self.group_drop.group_zone_id,
            self.profile.farm_map_id,
            self.profile.farm_zone_id,
            st.map_id as i32,
            &self.override_zone_mode,
            self.override_zone_id,
        )
    }

    fn can_use_grind_map(&mut self, map_id: u16, cur_task: i32) -> bool {
        crate::bot::daily_db::is_map_accessible_for_task(map_id, cur_task) && !self.survival.is_map_locked(map_id, cur_task)
    }

    fn resolve_grind_map(&mut self, st: &SessionState) -> u16 {
        let cur_task = st.task.task_id as i32;
        let pre_clan_solo = self.profile.group_farm_enabled && self.profile.group_by_clan && !st.has_clan();
        if !pre_clan_solo && self.group_drop.group_enabled && self.group_drop.group_map_id >= 0 {
            let gm = self.group_drop.group_map_id as u16;
            if self.can_use_grind_map(gm, cur_task) { return gm; }
            if let Some(sd) = crate::bot::daily_db::step_down_unlocked_group_map(gm, cur_task, |m| self.survival.is_map_locked(m, cur_task)) {
                return sd;
            }
        }
        if self.profile.is_map12k_pipeline() && cur_task >= 17 {
            let pm = self.profile.effective_post_quest_map_id();
            if self.can_use_grind_map(pm, cur_task) { return pm; }
        }
        if self.profile.farm_map_id >= 0 {
            let fm = self.profile.farm_map_id as u16;
            if self.can_use_grind_map(fm, cur_task) { return fm; }
            if self.profile.group_farm_enabled && !pre_clan_solo {
                if let Some(sd) = crate::bot::daily_db::step_down_unlocked_group_map(fm, cur_task, |m| self.survival.is_map_locked(m, cur_task)) {
                    return sd;
                }
            }
        }
        if let Some(om) = self.override_map_id {
            if self.can_use_grind_map(om, cur_task) { return om; }
        }
        if !self.profile.dynamic_power_map {
            let def = match st.gender { 1 => self.profile.default_map_nm, 2 => self.profile.default_map_xd, _ => self.profile.default_map_td };
            if def >= 0 && self.can_use_grind_map(def as u16, cur_task) { return def as u16; }
        }
        self.survival.select_dynamic_power_map(st.gender, st.power, cur_task)
    }

    fn handle_milestone(&mut self, st: &SessionState, events: &mut Vec<BotEvent>) -> bool {
        if self.clan_create.auto_create_active || self.clan_create.should_activate_profile_auto_create(st, &self.profile, self.clan.is_clone_pipeline_active()) { return false; }
        if self.clan.is_clone_pipeline_active() && !self.clan.is_clone_pipeline_done(st) { return false; }
        let (sub, main) = (st.task.current_sub_name().to_lowercase(), st.task.name.to_lowercase());
        let effective_has_clan = st.has_clan() || (self.clan.is_clone_pipeline_active() && self.clan.is_clone_pipeline_done(st));
        if !evaluate_milestone_with_overrides(&self.profile, self.target_task_override, self.target_power_override, st.power, st.task.task_id as i32, effective_has_clan, &sub, &main) { return false; }
        if !self.milestone_sent {
            self.milestone_sent = true;
            events.push(BotEvent::MilestoneDone(format!("Đạt mốc {} — SM={} | {}", self.profile.milestone_mode, st.power, task_title(st))));
        }
        if self.profile.on_milestone_done == "keep_farming" { return false; }
        if self.profile.on_milestone_done == "stand_home" {
            let home = st.gender as u16 + 21;
            if st.map_id != home { self.nav.goto(home, st.map_id); self.set_state("STORE", "Đạt mốc -> về nhà đứng nghỉ"); return true; }
            if self.nav.is_busy() { self.nav.cancel(); }
            self.set_state("DONE", &format!("HOÀN THÀNH MỐC ({} SM)", st.power)); return true;
        }
        self.set_state("DONE", &format!("Đạt mốc {} SM -> xoay acc", st.power));
        events.push(BotEvent::RequestExit);
        true
    }

    fn sample_power_rate(&mut self, power: i64, now_ms: i64) {
        if power <= 0 { return; }
        if self.session_start_ms == 0 || self.session_start_power <= 0 || power < self.session_start_power {
            self.session_start_ms = now_ms; self.session_start_power = power; return;
        }
        let elapsed = now_ms - self.session_start_ms;
        if elapsed >= 10_000 && power > self.session_start_power {
            self.power_per_min = (power - self.session_start_power) * 60_000 / elapsed;
        }
    }

    pub fn set_state(&mut self, state: &str, text: &str) { self.fsm_state = state.to_string(); self.status_text = text.to_string(); }
}
