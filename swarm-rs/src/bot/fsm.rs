use crate::bot::charm::CharmEngine;
use crate::bot::clan::ClanCoordinator;
use crate::bot::clan_bean::ClanBeanEngine;
use crate::bot::clan_create::ClanCreateEngine;
use crate::bot::combat::{effective_no_exp_restart_sec, should_run_zone_watchdog, CombatEngine};
use crate::bot::daily::DailyEngine;
use crate::bot::dhvt::DhvtEngine;
use crate::bot::group_drop::GroupDropEngine;
use crate::bot::potential::{choose_next_stat, compute_potential_batch, resolve_effective_potential_config_for_task, tick_auto_equip, PotentialPending};
use crate::bot::profile::{is_clan_quest_reached, FarmProfile};
use crate::bot::quest::{should_restart_stalled_quest_step, QuestEngine};
use crate::bot::skill3::Skill3Engine;
use crate::bot::skill_learn::SkillLearnEngine;
use crate::bot::survival::SurvivalEngine;
use crate::bot::windt_s4::WinDtStage4Engine;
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
    FastRelog(String),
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
    pub clan_join: crate::bot::clan_join::ClanJoinMemberEngine,
    pub clan_create: ClanCreateEngine,
    pub daily: DailyEngine,
    pub dhvt: DhvtEngine,
    pub windt_s4: WinDtStage4Engine,
    pub achievement: crate::bot::achievement::AchievementEngine,
    pub challenge: crate::bot::challenge::ChallengeEngine,
    pub charm: CharmEngine,
    pub skill3: Skill3Engine,
    pub skill_learn: SkillLearnEngine,
    pub shop_gear: crate::bot::shop_gear::ShopGearEngine,
    pub group_drop: GroupDropEngine,
    pub clan_bean: ClanBeanEngine,
    pub survival: SurvivalEngine,
    pub stamina_wd: crate::bot::maint_stamina::StaminaWatchdog,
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
    pub acc_equip: crate::bot::accessory::AccessoryEquipState,
    pub session_start_power: i64,
    pub session_start_ms: i64,
    pub power_per_min: i64,
    pub world_entered_ms: i64,
    pub stats: crate::bot::stats::TrainStatsTracker,
    pub pending_stats_reset: bool,
}

impl BotFsm {
    pub fn new(profile: FarmProfile) -> Self {
        let zm = profile.zone_strategy.clone();
        let zid = profile.fixed_zone_id as i8;
        let mut charm = CharmEngine::default();
        charm.on_profile_changed(&profile);
        let mut shop_gear = crate::bot::shop_gear::ShopGearEngine::default();
        shop_gear.on_profile_changed(&profile);
        let mut dhvt = DhvtEngine::default();
        dhvt.sync_from_profile(&profile);
        Self {
            profile, override_map_id: None, override_zone_mode: zm, override_zone_id: zid,
            target_task_override: 0, target_power_override: 0, paused: false,
            clan: ClanCoordinator::default(), clan_join: crate::bot::clan_join::ClanJoinMemberEngine::default(), clan_create: ClanCreateEngine::default(),
            daily: DailyEngine::default(), dhvt, windt_s4: WinDtStage4Engine::default(), achievement: crate::bot::achievement::AchievementEngine::default(),
            challenge: crate::bot::challenge::ChallengeEngine::default(), charm,
            skill3: Skill3Engine::default(), skill_learn: SkillLearnEngine::default(),
            shop_gear, group_drop: GroupDropEngine::new(), clan_bean: ClanBeanEngine::default(),
            survival: SurvivalEngine::default(), stamina_wd: Default::default(), quest: QuestEngine::default(),
            combat: CombatEngine::default(), nav: Navigator::default(),
            fsm_state: "LOGIN".into(), status_text: "Khởi động IOCP...".into(),
            milestone_sent: false, last_task_sig: String::new(),
            last_pot_ms: 0, pot_backoff_until_ms: 0,
            pot_pending: PotentialPending { stat: -1, prev_val: 0, prev_tn: 0, sent_at_ms: 0 },
            captcha_active_since_ms: 0, captcha_clear_hold_until_ms: 0, last_equip_ms: 0, acc_equip: Default::default(),
            session_start_power: -1, session_start_ms: 0, power_per_min: 0, world_entered_ms: 0,
            stats: Default::default(), pending_stats_reset: false,
        }
    }

    pub fn configure_clan_roles(&mut self, role: &str, clan_id: i32, clan_name: &str, mode: &str) {
        let is_leader = role.eq_ignore_ascii_case("clan_leader") || role.eq_ignore_ascii_case("clan_join_leader");
        self.clan.configure(if is_leader { "clan_leader" } else { role }, clan_id, clan_name, mode);
        self.clan_join.configure(role, clan_id, clan_name, mode);
        self.clan_create.configure_role(role);
    }

    pub fn on_map_loaded(&mut self, map_id: u16, now_ms: i64) {
        self.nav.on_map_loaded(map_id, now_ms);
        self.dhvt.on_map_loaded_clear_heal(now_ms);
    }

    pub fn effective_target_power(&self) -> i64 {
        if self.target_power_override > 0 { self.target_power_override }
        else if self.target_task_override > 0 { 0 }
        else { self.profile.effective_target_power() }
    }

    pub fn on_reconnect(&mut self) {
        self.clan.on_reconnect();
        self.clan_join.on_reconnect();
        self.dhvt.on_reconnect();
        self.windt_s4.on_reconnect();
        self.world_entered_ms = 0;
        self.achievement.on_reconnect();
        self.pot_pending.clear();
        self.captcha_active_since_ms = 0; self.captcha_clear_hold_until_ms = 0;
        self.charm.on_disconnected(); self.skill3.on_reconnect();
        self.skill_learn.on_reconnect(); self.shop_gear.on_reconnect();
        self.nav.cancel(); self.nav.same_map_travel_since_ms = 0;
        self.combat.last_exp_ms = 0; self.combat.pending_zone = None;
        self.combat.zone_req_attempts = 0; self.combat.last_zone_switch_ms = 0;
        self.combat.sell_started_ms = 0; self.combat.sell_quoted_idx = None;
        self.combat.locked_mob_id = None; self.combat.watchdog.reset();
        self.quest.last_step_sig.clear(); self.quest.step_entered_ms = 0;
        self.survival.on_reconnect(); self.stamina_wd.on_reconnect();
    }

    pub fn on_server_notice(&mut self, text: &str, st: &SessionState, now_ms: i64, events: &mut Vec<BotEvent>) {
        if text.trim().is_empty() { return; }
        if let Some(rem_secs) = crate::bot::maint_stamina::parse_maintenance_remaining_secs(text) {
            if rem_secs > 0 { events.push(BotEvent::Custom("maint_countdown".into(), format!("{}|{}", rem_secs, text))); }
            else { events.push(BotEvent::ServerMaintenance(text.to_string())); }
            return;
        }
        match classify_maintenance(text) {
            MaintenanceKind::AdvanceWarning => { events.push(BotEvent::MaintNotice(text.to_string())); return; }
            MaintenanceKind::Imminent => { events.push(BotEvent::ServerMaintenance(format!("imminent|{}", text))); return; }
            MaintenanceKind::Active => { events.push(BotEvent::ServerMaintenance(text.to_string())); return; }
            MaintenanceKind::None => {}
        }
        let f = fold_vi(text);
        if is_guest_protect_wall_notice(text) && st.power >= 1_450_000 {
            self.nav.cancel();
            events.push(BotEvent::Custom("fatal_error".into(), "Acc Guest (-101) đạt mốc 1.5M SM bị TeaMobi khóa chuyển map — cần đăng ký bảo vệ tài khoản hoặc dùng acc email/MK".into()));
            events.push(BotEvent::RequestExit);
            return;
        }
        if f.contains("canitnhat") && f.contains("tiemnang") { self.pot_pending.clear(); self.pot_backoff_until_ms = now_ms + 10_000; }
        if f.contains("khongthevao") || f.contains("chuahoanthanhnhiemvu") || f.contains("chuatheden") {
            crate::world::xmap_reset::handle_locked_map_notice(
                &mut self.nav, &mut self.survival, &mut self.charm, st.map_id, st.task.task_id as i32, now_ms,
            );
        }
        if let Some(qmsg) = self.quest.on_server_info(text, st) {
            events.push(BotEvent::QuestInfo(qmsg));
        }
        self.clan.on_server_notice(text);
        self.clan_join.on_server_notice(text);
        self.charm.on_server_notice(text);
        self.clan_create.on_server_notice(text);
        self.survival.on_server_notice_with_gems(text, crate::bot::survival::SurvivalEngine::available_gems(st), now_ms);
        self.stamina_wd.on_server_notice(text, now_ms);
        self.group_drop.on_server_notice(text, now_ms);
        self.clan_bean.on_server_notice(text, now_ms);
        self.skill_learn.on_server_notice(text, now_ms, events);
        self.shop_gear.on_server_notice(text);
        self.daily.on_server_notice(text, st.map_id, now_ms, events);
        self.dhvt.on_server_text(text, st, &self.profile, now_ms, events);
        self.windt_s4.on_server_notice(text, st, &self.profile, now_ms, events);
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
        let npc_texts: Vec<String> = st.pending_npc_texts.drain(..).collect();
        for txt in npc_texts {
            self.dhvt.on_server_text(&txt, st, &self.profile, now_ms, &mut events);
        }

        if let Some(msg) = self.quest.tick_client_input(st, now_ms, &mut out) {
            events.push(BotEvent::QuestInfo(msg));
        }

        if self.paused {
            self.set_state("PAUSED", "Đã tạm dừng");
            return (out, events);
        }
        // Instant spaceship travel skip (`cmd = -105`, 0 gems): runs even while `is_loading_map == true`
        if st.transport_pending && (st.phase == crate::state::ScreenPhase::InWorld || st.char_id > 0) {
            if now_ms - st.transport_sent_ms >= 900 {
                st.transport_sent_ms = now_ms;
                out.push(tx::transport_now());
            }
            self.set_state("TRAVEL", "Skip tàu vũ trụ (-105)...");
            return (out, events);
        }
        if !st.in_world() {
            return (out, events);
        }
        if self.world_entered_ms == 0 {
            self.world_entered_ms = now_ms;
        }
        if self.group_drop.tick_pending_drop_confirm(st, now_ms, &mut out) {
            return (out, events);
        }
        // Tab 2 Standalone Clan Join Member Isolation
        if self.clan_join.active {
            self.combat.last_exp_ms = now_ms;
            let jmsg = self.clan_join.tick(st, now_ms, &mut out, &mut events);
            self.set_state("CLAN", &jmsg);
            return (out, events);
        }
        // Tab 3 Setup Tới Win DT Prerequisite Guard (requires NV #16 complete -> task_id >= 17)
        if let Some(wmsg) = crate::bot::clan_join::check_windt_prereq_violation(
            self.profile.is_windt_pipeline(),
            st,
            now_ms - self.world_entered_ms,
            &mut events,
        ) {
            self.set_state("ERROR", &wmsg);
            return (out, events);
        }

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
        self.sync_train_stats(st, now_ms);
        self.combat.track_exp_progress(st, now_ms);
        let dhvt_active = self.dhvt.is_engaged(st, &self.profile);
        let s4_active = self.windt_s4.is_engaged(st, &self.profile);
        let in_camp = crate::bot::windt_s4_combat::is_camp_map(st.map_id);
        let on_dhvt_ring = st.map_id == crate::bot::dhvt_rules::MAP_RING;
        let pvp_or_boss = self.quest.was_fighting_quest_boss || self.daily.is_pvp_active() || self.challenge.is_active() || dhvt_active || s4_active;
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
        if let Some((fm, fz)) = self.group_drop.pending_full_zone_evac.take() {
            events.push(BotEvent::Custom("boss_zone".into(), format!("{}:{}", fm, fz)));
        }
        if let Some(fmsg) = self.survival.track_flag_death(st, now_ms, pvp_or_boss) {
            events.push(BotEvent::QuestInfo(fmsg));
        }

        // Dead -> free return town (record ĐHVT ring loss first before try_auto_revive returns)
        self.dhvt.observe_ring_death(st, &self.profile, &mut events);
        if self.survival.try_auto_revive(st, now_ms, &mut out) {
            self.skill3.abort_charge(st, now_ms, &mut out);
            self.set_state("DEAD", "Đang hồi sinh về nhà...");
            return (out, events);
        }

        // Zone 4 Standalone Auto Học Skill isolation (zero quest/farm/spend interference)
        if self.try_tick_skill_standalone(st, graph, world, now_ms, &mut out, &mut events) {
            return (out, events);
        }

        if let Some((sub, _)) = st.captcha_verdict.take() {
            if sub == 2 && st.captcha_answer_started_seq > 0 && st.captcha_answer_started_seq == st.captcha_seq {
                events.push(BotEvent::Custom("captcha_result".into(), "ok".into()));
                st.captcha_answer_started_seq = 0; st.captcha_answer_sent_seq = 0;
            } else if sub == 1 && st.captcha_answer_sent_seq > 0 && st.captcha_answer_sent_seq == st.captcha_seq {
                events.push(BotEvent::Custom("captcha_result".into(), "wrong".into()));
                st.captcha_answer_started_seq = 0; st.captcha_answer_sent_seq = 0;
            }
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

        // Active Bò Mộng Thành Tích gem-claim session (must run before milestone exit)
        if self.achievement.active {
            if let Some(amsg) = self.achievement.tick(st, &mut self.nav, now_ms, &mut out, &mut events) {
                if self.nav.is_busy() { out.extend(self.nav.tick(st, graph, world, now_ms)); }
                self.combat.last_exp_ms = now_ms;
                self.set_state(if self.nav.is_busy() { "TRAVEL" } else { "DAILY" }, &amsg);
                return (out, events);
            }
        }

        // Milestone completion check (wait off Map 51 ring & Doanh Trại first so stand_home/report never Xmap from ring/camp)
        if !on_dhvt_ring && !in_camp && self.handle_milestone(st, graph, world, now_ms, &mut out, &mut events) {
            return (out, events);
        }
        if in_camp && self.try_tick_windt_stage4(st, graph, world, now_ms, &mut out, &mut events) {
            return (out, events);
        }
        if on_dhvt_ring {
            if let Some((fstate, label)) = self.dhvt.tick(st, &self.profile, world, graph, &mut self.nav, now_ms, &mut out, &mut events) {
                self.set_state(fstate, &label);
                return (out, events);
            }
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

        // Skill 3 auto-learn & hotbar attach + clan bean + TDLT / PK flag (suppressed while ĐHVT owns Map 52)
        self.skill3.tick_learn_and_attach(st, &self.profile, world, now_ms, &mut out, &mut events);
        self.clan_bean.tick(st, &self.profile, world, now_ms, &mut out, &mut events);
        if !dhvt_active {
            if let Some(tmsg) = self.survival.try_auto_use_tdlt(st, &self.profile, now_ms, &mut out) {
                events.push(BotEvent::QuestInfo(tmsg));
            }
            if !self.challenge.is_active() && !s4_active {
                if let Some(fmsg) = self.survival.try_auto_enable_flag(st, &self.profile, now_ms, &mut out) { events.push(BotEvent::QuestInfo(fmsg)); }
            }
        }

        // Wild boss dodge (suppressed while Daily PvP / Challenge NV#16 / ĐHVT / Stage 4 owns its map)
        let (eff_zm_top, eff_zid_top, is_group_top) = self.resolve_effective_zone_config(st);
        let group_zone_pinned = self.group_drop.is_group_zone_pinned(&self.profile);
        let pvp_zone_own = self.daily.is_pvp_active() || self.challenge.is_active() || dhvt_active || s4_active;
        if !pvp_zone_own {
            if let Some((label, want_sw)) = self.survival.handle_wild_boss_dodge(st, &self.nav, false, now_ms, &mut out) {
                self.skill3.abort_charge(st, now_ms, &mut out);
                if want_sw {
                    if is_group_top && eff_zid_top >= 0 && st.zone_id == eff_zid_top {
                        events.push(BotEvent::Custom("boss_zone".into(), format!("{}:{}", st.map_id, st.zone_id)));
                    }
                    if is_group_top && group_zone_pinned && eff_zid_top >= 0 {
                        if st.zone_id != eff_zid_top { self.combat.request_zone_switch(eff_zid_top); }
                    } else { self.combat.request_zone_switch(-1); }
                }
                self.combat.in_quest_combat = false;
                if let Some(zmsg) = self.combat.process_zone_switch(st, &self.profile, &mut self.survival, &eff_zm_top, eff_zid_top, is_group_top, group_zone_pinned, &self.group_drop.avoid_zones, now_ms, &mut out) {
                    self.set_state("ZONE", &zmsg); return (out, events);
                }
                self.set_state("ZONE", &label); return (out, events);
            }
        }

        // Home-first recovery (eat free chicken leg before beans/TTNL) & outside-home Skill3/Bean
        if self.tick_home_and_survival(st, graph, world, now_ms, &mut out) {
            return (out, events);
        }
        if !on_dhvt_ring && !in_camp {
            if let Some(smsg) = self.stamina_wd.tick(st, &self.profile, self.world_entered_ms, now_ms) {
                self.set_state("OFFLINE", &smsg);
                events.push(BotEvent::Custom("zero_stamina_stop".into(), smsg));
                events.push(BotEvent::RequestExit);
                return (out, events);
            }
        }

        // Smart potential & auto-equip (nhường TN cho Sư Phụ nếu đang bật prioritize_skill)
        if !self.skill_learn.should_reserve_potential(st, &self.profile, world, now_ms) {
            self.tick_smart_potential(st, now_ms, &mut out);
        }
        self.quest.lock_pay_pay_armor_if_staging(st, self.nav.target_map, self.nav.is_busy(), self.survival.boss_power_gate);
        if self.profile.auto_equip_gear || self.profile.auto_equip_accessories || self.profile.auto_use_punch_book || self.profile.auto_use_blast_book {
            tick_auto_equip(
                st, world, &self.profile, self.quest.hold_armor_off_for_pay_pay,
                now_ms, &mut self.last_equip_ms, &mut self.acc_equip, &mut out,
            );
        }
        self.shop_gear.tick_post_purchase_equip(st, world, self.quest.hold_armor_off_for_pay_pay, now_ms, &mut out);
        // Run explicit auto-drop early so items drop immediately across ALL states (QUEST, FARM, HOLD), not only FARM!
        self.group_drop.tick_auto_drop(st, &self.profile, world, self.nav.is_busy(), now_ms, &mut out);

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
        // Cancel farm travel immediately when ĐHVT window or Stage 4 M27 gather engages
        if (dhvt_active && self.nav.is_busy() && self.nav.target_map != Some(crate::bot::dhvt_rules::MAP_DHVT))
            || (s4_active && !in_camp && self.nav.is_busy() && self.nav.target_map != Some(crate::bot::windt_s4::GATE_MAP))
        {
            self.nav.cancel();
        }
        if self.nav.is_busy() {
            let dst = self.nav.target_map.unwrap_or(st.map_id);
            if let Some(msg) = self.quest.try_unequip_armor_before_nav_to_47(st, world, dst, now_ms, &mut out) {
                self.set_state("QUEST", &msg); return (out, events);
            }
            if let Some(rmsg) = crate::world::xmap_reset::try_soft_reset(&mut self.nav, st, now_ms, &mut out) {
                events.push(BotEvent::QuestInfo(rmsg));
                self.set_state("TRAVEL", &format!("Reset Xmap -> M{}", dst));
                return (out, events);
            }
            let stuck_sec = self.nav.get_stuck_travel_sec(st.map_id, now_ms);
            let lim = self.profile.no_exp_restart_sec.max(75);
            let hard_xmap_stuck = crate::world::xmap_reset::should_hard_restart(&self.nav, st, now_ms);
            if hard_xmap_stuck || (!st.is_training_map() && st.captcha.is_none() && self.profile.no_exp_restart_sec > 30
                && stuck_sec >= 75 && self.combat.last_exp_sec(now_ms) >= lim) {
                events.push(BotEvent::StuckRestart(format!("Kẹt di chuyển {}s tại map {} -> {} ({},{})", stuck_sec, st.map_id, dst, st.cx, st.cy)));
                return (out, events);
            }
            out.extend(self.nav.tick(st, graph, world, now_ms));
            self.set_state("TRAVEL", &format!("Đi map {}", dst));
            return (out, events);
        }

        // Integrated Win DT Stage 4 (NV #21.0 Trung Úy Trắng · Doanh Trại — only after NV #20.2 report is done!)
        if self.try_tick_windt_stage4(st, graph, world, now_ms, &mut out, &mut events) {
            return (out, events);
        }

        // Integrated ĐHVT (Win DT Stage 3/4 — NV #20.1 -> Map 52 NPC 23 -> Map 51 Ring -> NV #20.2 report)
        if let Some((fstate, label)) = self.dhvt.tick(st, &self.profile, world, graph, &mut self.nav, now_ms, &mut out, &mut events) {
            self.combat.last_exp_ms = now_ms;
            self.set_state(fstate, &label);
            return (out, events);
        }

        let hold_quest_for_group = self.group_drop.should_hold_quest_for_group_stats(&self.profile, st.task.task_id as i32, st.task.index as i32, st.power, st.has_clan(), st.hp_goc, st.mp_goc, st.dam_goc);
        let active_main_quest = self.quest.is_active_main_quest_step(st, &self.profile, &self.survival, self.target_task_override, hold_quest_for_group);
        let event_busy = self.quest.was_fighting_quest_boss || self.clan_create.auto_create_active || self.daily.is_pvp_active() || self.challenge.is_active();
        let side_blocked = event_busy || active_main_quest;
        let bag_emergency = st.free_bag_slots() == 0 || self.combat.pending_force_store || self.combat.pending_force_sell;
        let mut tdlt_busy = self.survival.tdlt_travel_started_ms > 0;
        if (!side_blocked || (!event_busy && bag_emergency)) && !tdlt_busy && !self.charm.buy_active && !self.skill_learn.active_session && !self.shop_gear.active_session {
            if let Some((fstate, label)) = self.combat.handle_store_and_sell(st, &self.profile, world, &mut self.nav, now_ms, &mut out) {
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
        if !side_blocked && !tdlt_busy && !self.charm.buy_active && !self.skill_learn.active_session && !self.shop_gear.active_session {
            if self.achievement.maybe_start_tier_claim(st, &self.profile, &mut self.survival, now_ms) {
                if let Some(amsg) = self.achievement.tick(st, &mut self.nav, now_ms, &mut out, &mut events) {
                    if self.nav.is_busy() { out.extend(self.nav.tick(st, graph, world, now_ms)); }
                    self.combat.last_exp_ms = now_ms; self.set_state(if self.nav.is_busy() { "TRAVEL" } else { "DAILY" }, &amsg);
                    return (out, events);
                }
            }
            if let Some(plabel) = crate::bot::magic_tree::handle_proactive_pea_upgrade(&mut self.survival, st, &self.profile, &mut self.nav, now_ms) {
                if self.nav.is_busy() { out.extend(self.nav.tick(st, graph, world, now_ms)); }
                self.set_state("TRAVEL", plabel);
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
        if !self.quest.was_fighting_quest_boss && !self.challenge.is_active() && !active_main_quest {
            if let Some((fstate, label)) = self.daily.tick_daily(
                st, &self.profile, &mut self.survival, &self.clan_create, &mut self.combat, &self.quest, world,
                &mut self.nav, self.clan.is_clone_pipeline_active(), hold_quest_for_group || active_main_quest,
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
                            st, &self.profile, &mut self.survival, &q_zm, q_zid, q_grp, group_zone_pinned, &self.group_drop.avoid_zones, now_ms, &mut out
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
            st, &self.profile, &mut self.survival, &eff_zm, eff_zid, is_group, group_zone_pinned, &self.group_drop.avoid_zones, now_ms, &mut out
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
        let (eff_mode, eff_hp, eff_ki, eff_sd) = resolve_effective_potential_config_for_task(&self.profile, st.task.task_id as i32);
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
        let (eff_fm, eff_fz) = self.effective_farm_spot_for_zone(st);
        crate::bot::combat_helper::resolve_effective_zone_config_pure(
            self.profile.group_farm_enabled, self.profile.group_by_clan, st.has_clan(),
            self.group_drop.group_enabled, self.group_drop.group_map_id, self.group_drop.group_zone_id,
            eff_fm, eff_fz, st.map_id as i32, &self.override_zone_mode, self.override_zone_id,
        )
    }

    pub fn set_state(&mut self, state: &str, text: &str) { self.fsm_state = state.to_string(); self.status_text = text.to_string(); }
}
