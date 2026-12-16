use std::collections::VecDeque;

use crate::bot::combat_helper::{
    can_tdlt_stand_still_for_mob, choose_combat_skill, compute_cluster_stand_x,
    compute_combat_stand_y, compute_effective_vertical_range, compute_flying_stand_x,
    count_mob_neighbors, effective_skill_range, instant_blink_to, is_fly_mob_type,
    is_mob_alive_for_combat, is_tdlt_blink_paused, pick_fallback_unblacklisted_zone,
    pick_safe_best_zone_seeded, should_crowd_switch_zone, should_hover_keep_nudge, should_skip_super_mob,
    AIR_GLIDE_STEP_PX, HOVER_KEEP_PX, MIN_SKILL_SWITCH_GAP_MS, SKILL_SWITCH_COOLDOWN_MS,
};
use crate::bot::loot_pick::{LootPickState, LootStepResult};
use crate::bot::tuner::AutoPacer;
#[cfg(test)]
pub use crate::bot::combat_helper::{can_tdlt_stand_still, estimate_conservative_hit_damage};
pub use crate::bot::combat_helper::{
    compute_effective_skill_cooldown_ms, MIN_GLOBAL_ATTACK_GAP_MS,
};
use crate::bot::profile::FarmProfile;
use crate::bot::quest::QuestEngine;
use crate::bot::survival::SurvivalEngine;
use crate::bot::watchdog::{HitWatchdog, HitWatchdogAction};
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::{MobState, SessionState};
use crate::world::shared::SharedWorld;
use crate::world::xmap::move_toward;

/// Target priority tier when picking a new mob after the locked mob dies:
/// 0 = 1-HP mob, 1 = already wounded mob (e.g. AoE splash), 2 = full-HP mob.
pub fn mob_priority_tier(hp: i64, max_hp: i64) -> u8 {
    if hp <= 1 {
        0
    } else if max_hp > 0 && hp < max_hp {
        1
    } else {
        2
    }
}

pub fn should_run_zone_watchdog(
    task_id: i32,
    map_id: u16,
    home_map_id: u16,
    is_training_map: bool,
) -> bool {
    if task_id < 1 || map_id == home_map_id || is_training_map {
        return false;
    }
    if task_id == 1 && matches!(map_id, 0 | 7 | 14) {
        return true;
    }
    !crate::bot::combat_helper::is_safe_town_or_npc_map(map_id)
}

pub fn effective_no_exp_restart_sec(task_id: i32, configured_sec: i32) -> i32 {
    if task_id == 1 && configured_sec > 30 {
        configured_sec.min(90)
    } else {
        configured_sec
    }
}

#[derive(Default)]
pub struct CombatEngine {
    pub watchdog: HitWatchdog,
    pub pacer: AutoPacer,
    pub target_mob_name: String,
    pub active_skill_name: String,
    pub hit_timestamps: VecDeque<i64>,
    pub last_exp_ms: i64,
    pub last_power_seen: i64,
    pub last_pot_seen: i64,
    pub last_attack_ms: i64,
    pub last_skill_switch_ms: i64,
    pub last_move_ms: i64,
    pub last_zone_req_ms: i64,
    pub last_zone_switch_ms: i64,
    pub zone_req_attempts: u8,
    pub pending_zone: Option<i8>, // Some(-1) = auto empty zone; Some(z>=0) = specific zone
    pub pending_force_store: bool,
    pub pending_force_sell: bool,
    pub last_store_ms: i64,
    pub last_sell_ms: i64,
    pub sell_started_ms: i64,
    pub sell_travel_started_ms: i64,
    pub sell_backoff_until_ms: i64,
    pub last_shop_npc_ms: i64,
    pub sell_quoted_idx: Option<i8>,
    pub sell_quoted_at_ms: i64,
    pub locked_mob_id: Option<u8>,
    pub last_attacked_mob_id: Option<u8>,
    pub same_mob_miss_count: u32,
    pub loot: LootPickState,
    pub last_combat_map_id: u16,
    pub last_combat_zone_id: i8,
    pub has_thu_hut_active: bool,
    pub empty_mob_since_ms: i64,
    pub empty_mob_resync_sent: bool,
    pub last_air_move_ms: i64,
    pub last_air_x: i16,
    pub last_air_y: i16,
    pub hover_dir: i16,
    pub in_quest_combat: bool,
    pub last_quest_prog_sig: u64,
    pub last_quest_prog_ms: i64,
    pub approach_esc: crate::world::move_helper::ApproachEscState,
    pub ss_guards: crate::bot::store_sell::StoreSellGuards,
    pub zone_bounce_pinned: bool,
    pub blacklisted_zones_map: u16,
    pub blacklisted_zones: Vec<i8>,
}

impl CombatEngine {
    pub fn track_exp_progress(&mut self, st: &SessionState, now_ms: i64) {
        if self.last_exp_ms == 0 {
            self.last_exp_ms = now_ms;
            self.last_power_seen = st.power;
            self.last_pot_seen = st.potential;
            return;
        }
        // Only real SM growth resets NoExp watchdog (passive TĐLT TN ticks must NEVER mask a deadlocked zone!).
        let real_gain = st.power > self.last_power_seen
            || (st.power >= 40_000_000_000 && st.potential > self.last_pot_seen);
        if real_gain {
            self.last_exp_ms = now_ms;
            self.last_power_seen = st.power;
            self.last_pot_seen = st.potential;
        } else if st.potential < self.last_pot_seen {
            self.last_pot_seen = st.potential;
        }
    }

    pub fn last_exp_sec(&self, now_ms: i64) -> i32 {
        if self.last_exp_ms > 0 {
            ((now_ms - self.last_exp_ms).max(0) / 1000) as i32
        } else {
            0
        }
    }

    pub fn hits_per_min(&mut self, now_ms: i64) -> i32 {
        while let Some(&t) = self.hit_timestamps.front() {
            if now_ms - t > 60_000 {
                self.hit_timestamps.pop_front();
            } else {
                break;
            }
        }
        self.hit_timestamps.len() as i32
    }

    pub fn request_zone_switch(&mut self, zone_id: i8) {
        self.pending_zone = Some(zone_id);
    }

    pub fn process_zone_switch(
        &mut self,
        st: &SessionState,
        prof: &FarmProfile,
        surv: &mut SurvivalEngine,
        zone_mode: &str,
        fixed_zone: i8,
        group_farm_enabled: bool,
        group_zone_pinned: bool,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) -> Option<String> {
        if self.last_combat_map_id != st.map_id && self.pending_zone == Some(-1) {
            self.pending_zone = None;
        }
        if !should_run_zone_watchdog(
            st.task.task_id as i32,
            st.map_id,
            st.gender as u16 + 21,
            st.is_training_map(),
        ) {
            return None;
        }
        if st.task.task_id < 2 && self.pending_zone.is_none() {
            return None;
        }
        // Group mode lets Go QLTK coordinate boss evacuation; solo fixed mode still dodges lethal Broly/death-blacklisted zones!
        let pinned = group_farm_enabled && zone_mode == "fixed" && fixed_zone >= 0 && group_zone_pinned;
        let blacklisted = !pinned && surv.is_zone_blacklisted(st.map_id, st.zone_id, now_ms);
        let no_exp = self.last_exp_sec(now_ms);
        let cur_others = st.count_other_players() as i32;
        crate::bot::combat_bounce::sync_zone_bounce_state(
            surv, st.map_id, zone_mode, group_farm_enabled, now_ms,
            &mut self.zone_bounce_pinned, &mut self.blacklisted_zones_map, &mut self.blacklisted_zones,
        );
        let quest_stall_switch = if self.in_quest_combat {
            let q_sig = ((st.map_id as u64) << 40)
                | (((st.zone_id as u8) as u64) << 32)
                | (((st.task.task_id as u8) as u64) << 24)
                | (((st.task.index as u8) as u64) << 16)
                | (st.task.count as u16 as u64);
            if q_sig != self.last_quest_prog_sig || self.last_quest_prog_ms <= 0 {
                self.last_quest_prog_sig = q_sig;
                self.last_quest_prog_ms = now_ms;
            }
            crate::bot::combat_helper::should_switch_zone_for_quest_kill_stall(
                group_farm_enabled, zone_mode, true, cur_others, now_ms - self.last_quest_prog_ms,
            )
        } else {
            self.last_quest_prog_ms = 0;
            false
        };
        let no_exp_switch = !group_farm_enabled
            && zone_mode != "fixed"
            && prof.no_exp_switch_sec > 10
            && no_exp >= prof.no_exp_switch_sec
            && (self.last_zone_switch_ms <= 0
                || now_ms - self.last_zone_switch_ms >= (prof.no_exp_switch_sec as i64) * 1000);
        let forced_switch = self.pending_zone.is_some()
            || blacklisted
            || (zone_mode == "fixed" && fixed_zone >= 0 && st.zone_id != fixed_zone && !surv.is_zone_blacklisted(st.map_id, fixed_zone, now_ms))
            || no_exp_switch || quest_stall_switch;
        let crowded = !group_farm_enabled && zone_mode != "fixed" && should_crowd_switch_zone(prof.max_players_in_zone, cur_others);
        if !forced_switch && !crowded {
            return None;
        }
        if let Some(pz) = self.pending_zone {
            if pz >= 0 && pz == st.zone_id {
                self.pending_zone = None;
                if !blacklisted {
                    return None;
                }
            }
        }
        // Respect TeaMobi post-map-enter settle window (~1.8s) so requestChangeZone never races finishLoadMap into a ghost zp=0 zone.
        if (st.map_entered_ms > 0 && now_ms - st.map_entered_ms < 1800) || now_ms - self.last_zone_switch_ms < 4000 {
            return None;
        }
        if zone_mode == "fixed" && fixed_zone >= 0 && !blacklisted && !surv.is_zone_blacklisted(st.map_id, fixed_zone, now_ms) {
            self.pending_zone = None;
            if st.zone_id == fixed_zone {
                return None;
            }
            self.last_zone_switch_ms = now_ms;
            out.push(tx::request_change_zone(fixed_zone));
            return Some(if group_farm_enabled {
                format!("Vào khu chung K{}", fixed_zone)
            } else {
                format!("Chuyển khu cố định K{}", fixed_zone)
            });
        }
        if let Some(pz) = self.pending_zone {
            if pz >= 0 && pz != st.zone_id {
                self.pending_zone = None;
                self.last_zone_switch_ms = now_ms;
                out.push(tx::request_change_zone(pz));
                return Some(format!("Chuyển sang khu {}", pz));
            }
        }
        if group_farm_enabled {
            self.pending_zone = None;
            return None;
        }
        if now_ms - st.zones_updated_ms > 5000 {
            if self.zone_req_attempts >= 2 && now_ms - self.last_zone_req_ms >= 2500 {
                self.zone_req_attempts = 0;
                self.pending_zone = None;
                if forced_switch {
                    let next_z = pick_fallback_unblacklisted_zone(st.zone_id, |z| {
                        surv.is_zone_blacklisted(st.map_id, z, now_ms)
                    });
                    self.last_zone_switch_ms = now_ms;
                    out.push(tx::request_change_zone(next_z));
                    return Some(format!("Chuyển thẳng sang khu K{}", next_z));
                }
                self.last_zone_switch_ms = now_ms + 56_000;
                return None;
            }
            if now_ms - self.last_zone_req_ms >= 2500 {
                self.last_zone_req_ms = now_ms;
                self.zone_req_attempts = self.zone_req_attempts.saturating_add(1);
                out.push(tx::open_ui_zone());
            }
            return Some("Đang tải danh sách khu...".into());
        }
        self.zone_req_attempts = 0;
        let zone_tuples: Vec<(i8, i8, i8, bool)> = st
            .zones
            .iter()
            .map(|z| {
                let bl = surv.is_zone_blacklisted(st.map_id, z.zone_id, now_ms);
                (z.zone_id, z.num_players, z.max_players, bl)
            })
            .collect();
        self.pending_zone = None;
        let zone_seed = (st.char_id as usize).wrapping_add((now_ms.max(0) as usize) / 10_000);
        if let Some(bz) = pick_safe_best_zone_seeded(
            st.zone_id,
            prof.max_players_in_zone,
            cur_others,
            forced_switch,
            &zone_tuples,
            zone_seed,
        ) {
            if (no_exp_switch || quest_stall_switch) && cur_others > 0 {
                surv.mark_boss_zone(st.map_id, st.zone_id, now_ms + 90_000);
            }
            self.last_zone_switch_ms = now_ms;
            self.last_quest_prog_ms = now_ms;
            out.push(tx::request_change_zone(bz));
            return Some(format!("Đổi sang khu vắng K{}", bz));
        }
        if !forced_switch {
            self.last_zone_switch_ms = now_ms + 56_000;
        }
        None
    }

    pub fn tick_combat(
        &mut self,
        st: &mut SessionState,
        prof: &FarmProfile,
        quest: &QuestEngine,
        world: &SharedWorld,
        now_ms: i64,
        forced_mob_tpl: Option<i16>,
        out: &mut Vec<Packet>,
    ) -> String {
        if st.map_id != self.last_combat_map_id || st.zone_id != self.last_combat_zone_id {
            self.last_combat_map_id = st.map_id;
            self.last_combat_zone_id = st.zone_id;
            self.locked_mob_id = None;
            self.approach_esc.reset();
            self.last_attacked_mob_id = None;
            self.same_mob_miss_count = 0;
            self.loot.clear();
            self.pacer.on_zone_change();
            self.empty_mob_since_ms = 0;
            self.empty_mob_resync_sent = false;
            self.last_air_move_ms = 0;
            self.last_air_x = i16::MIN;
            self.last_air_y = i16::MIN;
            st.selected_skill_tpl = -1;
        }
        self.watchdog.sync_location(st.map_id, st.zone_id);

        let tdlt_active = SurvivalEngine::is_tdlt_active(st, now_ms);
        let tdlt_blink_avail = tdlt_active && !is_tdlt_blink_paused(st, now_ms);
        let Some(target) = self.pick_target_mob(st, quest, world, now_ms, forced_mob_tpl, tdlt_blink_avail) else {
            self.locked_mob_id = None;
            self.target_mob_name.clear();
            self.pacer.clear_pending_preserve_confirmed(st.last_hit_confirm_ms);
            if !st.mobs.is_empty() && forced_mob_tpl.is_none() && quest.preferred_mob_ids.is_empty() && quest.preferred_mob_keyword.is_empty() {
                if self.empty_mob_since_ms == 0 { self.empty_mob_since_ms = now_ms; }
                let empty_ms = now_ms - self.empty_mob_since_ms;
                if empty_ms >= 22_000 && !self.empty_mob_resync_sent {
                    self.empty_mob_resync_sent = true;
                    out.push(tx::finish_load_map());
                } else if empty_ms >= 38_000 && now_ms - self.last_zone_switch_ms >= 10_000 {
                    self.empty_mob_since_ms = now_ms;
                    self.empty_mob_resync_sent = false;
                    if let Some(bounce_z) = crate::bot::combat_bounce::pick_safe_bounce_zone(
                        prof, self.zone_bounce_pinned, self.blacklisted_zones_map,
                        &self.blacklisted_zones, st.map_id, st.zone_id, st.zones.len(),
                    ) {
                        self.last_zone_switch_ms = now_ms;
                        out.push(tx::request_change_zone(bounce_z));
                        return format!("Resync khu K{} (quái kẹt không hồi sinh)...", bounce_z);
                    }
                }
            }
            let lres = self.loot.tick_combat_loot(
                st, prof, world, now_ms, tdlt_active, self.has_thu_hut_active, false, out,
            );
            return if lres.is_busy() {
                "Nhặt vật phẩm...".into()
            } else {
                "Chờ quái hồi sinh...".into()
            };
        };
        self.empty_mob_since_ms = 0;
        self.empty_mob_resync_sent = false;
        self.locked_mob_id = Some(target.mob_id);

        // Unified 2-tick loot pickup: NEVER combine move + pick_item + attack in one tick (even under TĐLT!)
        let has_mob_near = (st.cx - if target.x_first > 0 { target.x_first } else { target.x }).abs() <= 120;
        let loot_res = self.loot.tick_combat_loot(
            st, prof, world, now_ms, tdlt_active, self.has_thu_hut_active, has_mob_near, out,
        );
        if loot_res.is_busy() {
            return match loot_res {
                LootStepResult::Moved => "Áp sát nhặt vật phẩm...".into(),
                _ => "Nhặt vật phẩm...".into(),
            };
        }

        self.target_mob_name = world.mob_name(target.template_id);
        let allow_switch = self.last_skill_switch_ms == 0
            || now_ms - self.last_skill_switch_ms >= SKILL_SWITCH_COOLDOWN_MS;
        let (ready_skill, range_skill, any_has_mp) = choose_combat_skill(
            st,
            prof,
            world,
            &target,
            now_ms,
            self.watchdog.whiff_hits(),
            allow_switch,
            Some(&self.pacer),
        );
        let ref_skill = ready_skill.as_ref().or(range_skill.as_ref());
        if let Some(rs) = ref_skill {
            if !rs.name.is_empty() {
                self.active_skill_name = rs.name.clone();
            }
        }
        if !any_has_mp {
            self.pacer.clear_pending_preserve_confirmed(st.last_hit_confirm_ms);
            return "Hết KI chờ hồi lực...".into();
        }

        let (range_x, range_y) = effective_skill_range(ref_skill);
        let use_anchor = self.watchdog.whiff_hits() < 2;
        let anchor_x = if use_anchor && target.x_first > 0 { target.x_first } else { target.x };
        let anchor_y = if use_anchor && target.y_first > 0 { target.y_first } else { target.y };
        let dx = (st.cx - anchor_x).abs();
        let dy = (st.cy - anchor_y).abs();

        let is_fly = is_fly_mob_type(world.mob_type(target.template_id));
        let eff_range_y = compute_effective_vertical_range(range_y, is_fly);
        let tdlt_stand_still = can_tdlt_stand_still_for_mob(
            tdlt_active,
            prof.tele_to_mob_tdlt,
            target.template_id,
            is_fly,
            self.watchdog.whiff_hits(),
            dx,
            dy,
            range_x,
            range_y,
        );

        // Server-Authoritative Recovery (Rule 14): NEVER mutate `m.is_die = true / status = 0` outside proto/rx*.rs!
        // Unconfirmed hits -> first resync directly onto actual (target.x, target.y), then temporary HitWatchdog blacklist + zone switch.
        let same_mob = self.last_attacked_mob_id == Some(target.mob_id);
        if !same_mob || (self.last_attack_ms > 0 && st.last_hit_confirm_ms >= self.last_attack_ms) {
            self.same_mob_miss_count = 0;
        }
        if same_mob
            && self.same_mob_miss_count == 5
            && now_ms - st.last_hit_confirm_ms >= 2_500
        {
            let map_w = st.map_grid.as_ref().map(|g| g.pxw()).unwrap_or(2000);
            let r_stand_x = if is_fly { compute_flying_stand_x(st.cx, target.x, map_w, true) } else { target.x };
            let r_floor = st
                .map_grid
                .as_ref()
                .map(|g| g.find_floor_y(&st.tile_types, r_stand_x, target.y))
                .unwrap_or(target.y);
            let r_stand_y = compute_combat_stand_y(target.y, r_floor, is_fly);
            let r_snap = !is_fly && r_stand_y == r_floor;
            if let Some(rs) = ready_skill.as_ref() {
                st.selected_skill_tpl = rs.template_id as i16;
                out.push(tx::select_skill(rs.template_id as i16));
            }
            if tdlt_blink_avail {
                instant_blink_to(st, r_stand_x, r_stand_y, r_snap, now_ms, out);
            } else {
                let hop = if r_snap { 96 } else { AIR_GLIDE_STEP_PX };
                move_toward(st, r_stand_x, r_stand_y, hop, true, now_ms, &mut self.last_move_ms, out);
            }
            self.same_mob_miss_count = 6;
            return format!("Đồng bộ vị trí {}", self.target_mob_name);
        }
        if same_mob
            && self.same_mob_miss_count >= 8
            && now_ms - st.last_hit_confirm_ms >= 4_000
        {
            self.watchdog.blacklist_mob(target.mob_id, now_ms, 12_000);
            self.pacer.clear_pending_preserve_confirmed(st.last_hit_confirm_ms);
            self.pacer.reset_miss_streak();
            self.locked_mob_id = None;
            self.approach_esc.reset();
            self.last_attacked_mob_id = None;
            self.same_mob_miss_count = 0;
            let filter = forced_mob_tpl.is_none()
                && (!quest.preferred_mob_ids.is_empty() || !quest.preferred_mob_keyword.is_empty());
            let other_avail = st.mobs.iter().any(|m| {
                m.mob_id != target.mob_id
                    && is_mob_alive_for_combat(m)
                    && forced_mob_tpl.map(|f| m.template_id == f).unwrap_or(true)
                    && (!filter || quest.matches_preferred_mob(m, world))
                    && !self.watchdog.is_blacklisted(m.mob_id, now_ms)
            });
            if !other_avail && self.pending_zone.is_none() {
                self.pending_zone = Some(-1);
            }
            return format!(
                "Tạm né {} ({}/{}HP lv{} st{} m=({},{}) f=({},{}) p=({},{}) mg={}ms)",
                self.target_mob_name, target.hp, target.max_hp, target.level_boss, target.status,
                target.x, target.y, target.x_first, target.y_first, st.cx, st.cy, self.pacer.extra_margin_ms
            );
        }

        if !tdlt_stand_still && (dx > range_x || dy > eff_range_y) {
            let tdlt_blink = tdlt_blink_avail;
            // TĐLT Zero-Chase: do not chase while cooling down; once ready, 1-packet instant blink + attack same tick!
            if tdlt_blink
                && (ready_skill.is_none()
                    || (self.last_attack_ms > 0 && now_ms - self.last_attack_ms < 290))
            {
                return format!("Đánh {} ({} HP)", self.target_mob_name, target.hp);
            }
            let map_w = st.map_grid.as_ref().map(|g| g.pxw()).unwrap_or(2000);
            let stand_x = if is_fly {
                compute_flying_stand_x(st.cx, anchor_x, map_w, false)
            } else if tdlt_blink && self.watchdog.whiff_hits() >= 1 {
                anchor_x
            } else {
                let others = self.collect_cluster_anchors(st, target.mob_id, quest, world, now_ms);
                compute_cluster_stand_x(anchor_x, anchor_y, range_x, range_y, &others)
            };
            let floor_y = st
                .map_grid
                .as_ref()
                .map(|g| g.find_floor_y(&st.tile_types, stand_x, anchor_y))
                .unwrap_or(anchor_y);
            let stand_y = compute_combat_stand_y(anchor_y, floor_y, is_fly);
            let snap_floor = !is_fly && stand_y == floor_y;
            if tdlt_blink {
                instant_blink_to(st, stand_x, stand_y, snap_floor, now_ms, out);
            } else {
                use crate::world::move_helper::{fly_over_step, ApproachMode};
                let dist_m = (st.cx - stand_x).abs() as i32 + (st.cy - stand_y).abs() as i32;
                match self.approach_esc.evaluate(target.mob_id, dist_m, st.reset_point_count, now_ms) {
                    ApproachMode::Ground if is_fly => {
                        let cur_air = st
                            .map_grid
                            .as_ref()
                            .map(|g| g.tile_type_at_pixel(&st.tile_types, st.cx, st.cy) == 0)
                            .unwrap_or(false);
                        let gfy = st
                            .map_grid
                            .as_ref()
                            .map(|g| g.find_floor_y(&st.tile_types, stand_x, st.cy))
                            .unwrap_or(st.cy);
                        if !cur_air && (st.cx - stand_x).abs() > 48 && gfy <= st.cy + 48 {
                            move_toward(st, stand_x, gfy, 72, false, now_ms, &mut self.last_move_ms, out);
                        } else {
                            move_toward(st, stand_x, stand_y, AIR_GLIDE_STEP_PX, true, now_ms, &mut self.last_move_ms, out);
                        }
                    }
                    ApproachMode::Ground => {
                        move_toward(st, stand_x, stand_y, 96, false, now_ms, &mut self.last_move_ms, out);
                    }
                    ApproachMode::FlyOver => {
                        fly_over_step(st, stand_x, stand_y, &mut self.approach_esc.top_y, now_ms, &mut self.last_move_ms, out);
                    }
                    ApproachMode::Unreachable => {
                        self.watchdog.blacklist_mob(target.mob_id, now_ms, 45_000);
                        self.locked_mob_id = None;
                        self.approach_esc.reset();
                        return format!("Bỏ qua {} (kẹt địa hình)", self.target_mob_name);
                    }
                }
            }
            self.same_mob_miss_count = 0;
            if (st.cx - anchor_x).abs() > range_x || (st.cy - anchor_y).abs() > eff_range_y {
                self.pacer.clear_pending_preserve_confirmed(st.last_hit_confirm_ms);
                return format!("Áp sát {}", self.target_mob_name);
            }
        }

        // Anti-air-hover guard (`ModTrain hoverKeep ±4px / 2.5s`): prevents TeaMobi RESET_POINT drops mid-air.
        let airborne_now = !crate::world::shared::is_air_map(st.map_id)
            && st.map_grid.as_ref().map(|g| {
                g.tile_type_at_pixel(&st.tile_types, st.cx, st.cy) == 0
                    && st.cy < g.find_floor_y(&st.tile_types, st.cx, st.cy) - 12
            }).unwrap_or(false);
        if !airborne_now || st.cx != self.last_air_x || st.cy != self.last_air_y || self.last_air_move_ms <= 0 {
            self.last_air_x = st.cx;
            self.last_air_y = st.cy;
            self.last_air_move_ms = if airborne_now { now_ms } else { 0 };
        } else if should_hover_keep_nudge(true, st.cx, st.cy, self.last_air_x, self.last_air_y, self.last_air_move_ms, now_ms) {
            if self.hover_dir == 0 { self.hover_dir = HOVER_KEEP_PX; }
            let max_w = st.map_grid.as_ref().map(|g| (g.pxw() - 2).max(20)).unwrap_or(2000);
            let mut nx = (st.cx + self.hover_dir).clamp(2, max_w);
            if nx == st.cx { nx = (st.cx - self.hover_dir).clamp(2, max_w); }
            self.hover_dir = -self.hover_dir;
            st.cdir = if nx >= st.cx { 1 } else { -1 };
            st.cx = nx;
            st.cx_send = nx;
            st.cy_send = st.cy;
            self.last_air_x = nx;
            self.last_air_y = st.cy;
            self.last_air_move_ms = now_ms;
            out.push(tx::char_move(true, nx, Some(st.cy)));
        }

        let Some(sk) = ready_skill else {
            return format!("Đánh {} ({} HP)", self.target_mob_name, target.hp);
        };
        let sk_tpl = sk.template_id as i16;
        let will_switch = st.selected_skill_tpl != sk_tpl;
        let eff_cd = self.pacer.compute_cooldown_ms(sk.template_id, sk.skill_type, sk.cooldown_ms);
        let min_gap = if will_switch {
            MIN_SKILL_SWITCH_GAP_MS.max(eff_cd)
        } else {
            MIN_GLOBAL_ATTACK_GAP_MS.min(eff_cd).max(220)
        };
        if self.last_attack_ms > 0 && now_ms - self.last_attack_ms < min_gap {
            return format!("Đánh {} ({} HP)", self.target_mob_name, target.hp);
        }

        if will_switch {
            st.selected_skill_tpl = sk_tpl;
            self.last_skill_switch_ms = now_ms;
            out.push(tx::select_skill(sk_tpl));
        }

        let solo_zone = st.count_other_players() == 0;
        let in_warmup = st.map_entered_ms > 0 && now_ms - st.map_entered_ms < 2_000;
        let prev_conf = self.pacer.confirmed_hits;
        let prev_miss = self.pacer.missed_hits;
        self.pacer.on_attack_sent(now_ms, st.last_hit_confirm_ms, eff_cd, solo_zone, in_warmup);
        let in_attack_range = (st.cx - anchor_x).abs() <= range_x && (st.cy - anchor_y).abs() <= eff_range_y;
        if same_mob && self.last_attack_ms > 0 {
            if self.pacer.confirmed_hits > prev_conf {
                self.same_mob_miss_count = 0;
            } else if in_attack_range && self.pacer.missed_hits > prev_miss {
                self.same_mob_miss_count = self.same_mob_miss_count.saturating_add(1);
            }
        } else {
            self.same_mob_miss_count = 0;
        }

        self.last_attack_ms = now_ms;
        self.last_attacked_mob_id = Some(target.mob_id);
        st.cdir = if anchor_x >= st.cx { 1 } else { -1 };
        st.skill_last_use_ms.insert(sk_tpl, now_ms);
        let mob_ids = vec![target.mob_id];
        out.push(tx::attack_mobs(&mob_ids, st.cdir));
        st.total_hits += 1;
        self.hit_timestamps.push_back(now_ms);
        let wd = self.watchdog.record_attack(target.mob_id, target.hp, st.power, now_ms);
        if !tdlt_stand_still && (self.watchdog.whiff_hits() == 3 || wd == HitWatchdogAction::ResyncMove) {
            st.selected_skill_tpl = sk_tpl;
            out.push(tx::select_skill(sk_tpl));
            let map_w = st.map_grid.as_ref().map(|g| g.pxw()).unwrap_or(2000);
            let r_stand_x = if is_fly { compute_flying_stand_x(st.cx, target.x, map_w, true) } else { target.x };
            let r_floor = st
                .map_grid
                .as_ref()
                .map(|g| g.find_floor_y(&st.tile_types, r_stand_x, target.y))
                .unwrap_or(target.y);
            let r_stand_y = compute_combat_stand_y(target.y, r_floor, is_fly);
            let r_snap = !is_fly && r_stand_y == r_floor;
            if tdlt_active && !is_tdlt_blink_paused(st, now_ms) {
                instant_blink_to(st, r_stand_x, r_stand_y, r_snap, now_ms, out);
            } else {
                let hop = if r_snap { 96 } else { AIR_GLIDE_STEP_PX };
                move_toward(st, r_stand_x, r_stand_y, hop, true, now_ms, &mut self.last_move_ms, out);
            }
        } else if wd == HitWatchdogAction::SkipMob {
            let filter = forced_mob_tpl.is_none()
                && (!quest.preferred_mob_ids.is_empty() || !quest.preferred_mob_keyword.is_empty());
            let other_avail = st.mobs.iter().any(|m| {
                m.mob_id != target.mob_id
                    && is_mob_alive_for_combat(m)
                    && forced_mob_tpl.map(|f| m.template_id == f).unwrap_or(true)
                    && (!filter || quest.matches_preferred_mob(m, world))
                    && !self.watchdog.is_blacklisted(m.mob_id, now_ms)
            });
            if !other_avail && self.pending_zone.is_none() {
                self.pending_zone = Some(-1);
            }
        } else if wd == HitWatchdogAction::SwitchZone && self.pending_zone.is_none() {
            self.pending_zone = Some(-1);
        }
        let suffix = if tdlt_stand_still { " · TĐLT Đứng im" } else { "" };
        format!("Đánh {} ({}/{} HP lv{} mg={}ms{})", self.target_mob_name, target.hp, target.max_hp, target.level_boss, self.pacer.extra_margin_ms, suffix)
    }

    fn collect_cluster_anchors(
        &mut self,
        st: &SessionState,
        primary_id: u8,
        quest: &QuestEngine,
        world: &SharedWorld,
        now_ms: i64,
    ) -> Vec<(i16, i16)> {
        let filter = !quest.preferred_mob_ids.is_empty() || !quest.preferred_mob_keyword.is_empty();
        let mut out = Vec::with_capacity(st.mobs.len());
        for m in &st.mobs {
            if m.mob_id == primary_id || !is_mob_alive_for_combat(m) {
                continue;
            }
            if filter && quest.strict_preferred_mob && !quest.matches_preferred_mob(m, world) {
                continue;
            }
            if self.watchdog.is_blacklisted(m.mob_id, now_ms) {
                continue;
            }
            let ox = if m.x_first > 0 { m.x_first } else { m.x };
            let oy = if m.y_first > 0 { m.y_first } else { m.y };
            out.push((ox, oy));
        }
        out
    }

    fn pick_target_mob(
        &mut self,
        st: &SessionState,
        quest: &QuestEngine,
        world: &SharedWorld,
        now_ms: i64,
        forced_mob_tpl: Option<i16>,
        tdlt_blink: bool,
    ) -> Option<MobState> {
        let filter = forced_mob_tpl.is_none()
            && (!quest.preferred_mob_ids.is_empty() || !quest.preferred_mob_keyword.is_empty());
        let mut candidates: Vec<&MobState> = Vec::with_capacity(st.mobs.len());
        let mut anchors: Vec<(i16, i16)> = Vec::with_capacity(st.mobs.len());
        let mut locked: Option<MobState> = None;
        let mut super_fallback: Option<(i32, MobState)> = None;
        let mut fallback: Option<(i32, MobState)> = None;
        for m in &st.mobs {
            if !is_mob_alive_for_combat(m) {
                continue;
            }
            if let Some(ft) = forced_mob_tpl {
                if m.template_id != ft {
                    continue;
                }
            }
            if filter && !quest.matches_preferred_mob(m, world) {
                continue;
            }
            let mx = if m.x_first > 0 { m.x_first } else { m.x };
            let my = if m.y_first > 0 { m.y_first } else { m.y };
            let d = (st.cx - mx).abs() as i32 + (st.cy - my).abs() as i32;
            if should_skip_super_mob(m.level_boss, st.hp_max) {
                if super_fallback.as_ref().map(|(bd, _)| d < *bd).unwrap_or(true) {
                    super_fallback = Some((d, m.clone()));
                }
                continue;
            }
            if self.watchdog.is_blacklisted(m.mob_id, now_ms) {
                if fallback.as_ref().map(|(bd, _)| d < *bd).unwrap_or(true) {
                    fallback = Some((d, m.clone()));
                }
                continue;
            }
            // Lock-Until-Dead invariant: never abandon an alive locked mob before server confirms death.
            if self.locked_mob_id == Some(m.mob_id) {
                locked = Some(m.clone());
                continue;
            }
            candidates.push(m);
            anchors.push((mx, my));
        }
        if let Some(lm) = locked {
            return Some(lm);
        }
        if !candidates.is_empty() {
            // Tier 0 (1 HP) -> Tier 1 (wounded) -> Tier 2 (2-phase cluster score from auto-up-sm-pro)
            let mut best: Option<(u8, i64, &MobState)> = None;
            for &m in &candidates {
                let tier = mob_priority_tier(m.hp, m.max_hp);
                let mx = if m.x_first > 0 { m.x_first } else { m.x };
                let my = if m.y_first > 0 { m.y_first } else { m.y };
                let dx = (st.cx - mx).abs();
                let dy = (st.cy - my).abs();
                let dist = dx as i64 + dy as i64;
                let cluster = count_mob_neighbors(mx, my, 96, 64, &anchors) as i64;
                let score = if tier < 2 {
                    -dist
                } else if dx <= 64 && dy <= 52 {
                    100_000 + cluster * 500 - dist
                } else {
                    cluster * if tdlt_blink { 320 } else { 90 } - dist
                };
                if best.map(|(bt, bs, _)| tier < bt || (tier == bt && score > bs)).unwrap_or(true) {
                    best = Some((tier, score, m));
                }
            }
            if let Some((_, _, m)) = best {
                return Some(m.clone());
            }
        }
        if let Some((_, m)) = fallback {
            return Some(m);
        }
        if let Some((_, m)) = super_fallback {
            return Some(m);
        }
        if forced_mob_tpl.is_none() && filter && !quest.strict_preferred_mob {
            return st.mobs.iter().filter(|m| is_mob_alive_for_combat(m)).cloned().next();
        }
        None
    }
}
