use std::collections::{HashMap, VecDeque};

use crate::bot::combat_helper::{
    choose_combat_skill, classify_loot_priority, compute_cluster_stand_x, compute_combat_stand_y,
    compute_loot_pick_y, count_mob_neighbors, effective_skill_range, instant_blink_to,
    is_fly_mob_type, is_loot_owner_accessible, is_mob_alive_for_combat, is_tdlt_blink_paused,
    pick_safe_best_zone, should_crowd_switch_zone, should_try_remote_loot_pick, MIN_SKILL_SWITCH_GAP_MS,
    SKILL_SWITCH_COOLDOWN_MS,
};
use crate::bot::tuner::AutoPacer;
#[cfg(test)]
pub use crate::bot::combat_helper::estimate_conservative_hit_damage;
pub use crate::bot::combat_helper::{
    can_tdlt_stand_still, compute_effective_skill_cooldown_ms, MIN_GLOBAL_ATTACK_GAP_MS,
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
    pub last_pick_ms: i64,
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
    pub lag_loot_skip_until: HashMap<i16, i64>,
    pub loot_first_seen_ms: HashMap<i16, i64>,
    pub loot_last_try_ms: HashMap<i16, i64>,
    pub loot_try_count: HashMap<i16, u8>,
    pub last_combat_map_id: u16,
    pub last_combat_zone_id: i8,
    pub has_thu_hut_active: bool,
}

impl CombatEngine {
    pub fn track_exp_progress(&mut self, st: &SessionState, now_ms: i64) {
        if self.last_exp_ms == 0 {
            self.last_exp_ms = now_ms;
            self.last_power_seen = st.power;
            self.last_pot_seen = st.potential;
            return;
        }
        if st.power > self.last_power_seen || st.potential > self.last_pot_seen {
            self.last_exp_ms = now_ms;
            self.last_power_seen = st.power;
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
        let pinned = zone_mode == "fixed" && fixed_zone >= 0 && (group_zone_pinned || !group_farm_enabled);
        let blacklisted = !pinned && surv.is_zone_blacklisted(st.map_id, st.zone_id, now_ms);
        let no_exp = self.last_exp_sec(now_ms);
        let cur_others = st.count_other_players() as i32;
        let no_exp_switch = !group_farm_enabled && zone_mode != "fixed" && prof.no_exp_switch_sec > 10 && no_exp >= prof.no_exp_switch_sec;
        let forced_switch = self.pending_zone.is_some()
            || blacklisted
            || (zone_mode == "fixed" && fixed_zone >= 0 && st.zone_id != fixed_zone)
            || no_exp_switch;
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
        if now_ms - self.last_zone_switch_ms < 4000 {
            return None;
        }
        if zone_mode == "fixed" && fixed_zone >= 0 {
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
                    let next_z = (st.zone_id.max(0) + 1) % 15;
                    self.last_zone_switch_ms = now_ms;
                    self.last_exp_ms = now_ms;
                    out.push(tx::request_change_zone(next_z));
                    return Some(format!("Chuyển thẳng sang khu K{}", next_z));
                }
                self.last_zone_switch_ms = now_ms + 8_000;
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
        if let Some(bz) = pick_safe_best_zone(
            st.zone_id,
            prof.max_players_in_zone,
            cur_others,
            forced_switch,
            &zone_tuples,
        ) {
            if no_exp_switch && cur_others > 0 {
                surv.mark_boss_zone(st.map_id, st.zone_id, now_ms + 90_000);
            }
            self.last_zone_switch_ms = now_ms;
            self.last_exp_ms = now_ms;
            out.push(tx::request_change_zone(bz));
            return Some(format!("Đổi sang khu vắng K{}", bz));
        }
        if !forced_switch {
            self.last_zone_switch_ms = now_ms + 8_000;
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
            self.last_attacked_mob_id = None;
            self.same_mob_miss_count = 0;
            self.lag_loot_skip_until.clear();
            self.loot_first_seen_ms.clear();
            self.loot_last_try_ms.clear();
            self.loot_try_count.clear();
            self.pacer.on_zone_change();
            st.selected_skill_tpl = -1;
        }
        self.watchdog.sync_location(st.map_id, st.zone_id);

        let tdlt_active = SurvivalEngine::is_tdlt_active(st, now_ms);
        let tdlt_blink_avail = tdlt_active && !is_tdlt_blink_paused(st, now_ms);
        let Some(target) = self.pick_target_mob(st, quest, world, now_ms, forced_mob_tpl, tdlt_blink_avail) else {
            self.locked_mob_id = None;
            self.target_mob_name.clear();
            self.pacer.clear_pending_preserve_confirmed(st.last_hit_confirm_ms);
            self.try_pick_loot(st, prof, world, now_ms, tdlt_active, false, out);
            return "Chờ quái hồi sinh...".into();
        };
        self.locked_mob_id = Some(target.mob_id);

        // Pick nearby loot / gold / dragon balls (blink or hop into <=42px pick range when needed)
        let has_mob_near = (st.cx - if target.x_first > 0 { target.x_first } else { target.x }).abs() <= 120;
        let moved_for_loot = self.try_pick_loot(st, prof, world, now_ms, tdlt_active, has_mob_near, out);
        if moved_for_loot && !tdlt_active {
            return "Nhặt vật phẩm...".into();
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
        let tdlt_stand_still = can_tdlt_stand_still(
            tdlt_active,
            prof.tele_to_mob_tdlt,
            target.template_id,
            self.watchdog.whiff_hits(),
            dx,
            dy,
            range_x,
            range_y,
        );

        // Ghost-mob guard: only ghost-kill when actually in close range (<=48px) AND >=8 unconfirmed hits AND >=3.5s
        // without confirm — never ghost-kill a living flying/far mob while TĐLT stand-still is whiffing from across the map!
        let same_mob = self.last_attacked_mob_id == Some(target.mob_id);
        if !same_mob || (self.last_attack_ms > 0 && st.last_hit_confirm_ms >= self.last_attack_ms) {
            self.same_mob_miss_count = 0;
        }
        if same_mob
            && self.same_mob_miss_count >= 8
            && now_ms - st.last_hit_confirm_ms >= 3_500
            && dx <= 48
            && dy <= 48
        {
            if let Some(gm) = st.mobs.iter_mut().find(|m| m.mob_id == target.mob_id) {
                gm.is_die = true;
                gm.status = 0;
            }
            self.pacer.clear_pending_preserve_confirmed(st.last_hit_confirm_ms);
            self.pacer.reset_miss_streak();
            self.locked_mob_id = None;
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
            return format!("Bỏ qua quái ảo {}", self.target_mob_name);
        }

        if !tdlt_stand_still && (dx > range_x || dy > range_y) {
            let tdlt_blink = tdlt_blink_avail;
            // TĐLT Zero-Chase: do not chase while cooling down; once ready, 1-packet instant blink + attack same tick!
            if tdlt_blink
                && (ready_skill.is_none()
                    || (self.last_attack_ms > 0 && now_ms - self.last_attack_ms < 290))
            {
                return format!("Đánh {} ({} HP)", self.target_mob_name, target.hp);
            }
            let stand_x = if (tdlt_blink && self.watchdog.whiff_hits() >= 1) || is_fly {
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
                move_toward(st, stand_x, stand_y, 108, true, now_ms, &mut self.last_move_ms, out);
            }
            self.same_mob_miss_count = 0;
            if (st.cx - anchor_x).abs() > range_x || (st.cy - anchor_y).abs() > range_y {
                self.pacer.clear_pending_preserve_confirmed(st.last_hit_confirm_ms);
                return format!("Áp sát {}", self.target_mob_name);
            }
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
        let in_attack_range = (st.cx - anchor_x).abs() <= range_x && (st.cy - anchor_y).abs() <= range_y;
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
        let mob_ids = self.collect_attack_targets(
            st,
            &target,
            quest,
            world,
            range_x,
            range_y,
            sk.max_fight.max(1),
            now_ms,
            tdlt_stand_still,
            forced_mob_tpl,
        );
        out.push(tx::attack_mobs(&mob_ids, st.cdir));
        st.total_hits += 1;
        self.hit_timestamps.push_back(now_ms);
        let wd = self.watchdog.record_attack(target.mob_id, target.hp, st.power, now_ms);
        if !tdlt_stand_still && (self.watchdog.whiff_hits() == 3 || wd == HitWatchdogAction::ResyncMove) {
            st.selected_skill_tpl = sk_tpl;
            out.push(tx::select_skill(sk_tpl));
            let r_floor = st
                .map_grid
                .as_ref()
                .map(|g| g.find_floor_y(&st.tile_types, target.x, target.y))
                .unwrap_or(target.y);
            let r_stand_y = compute_combat_stand_y(target.y, r_floor, is_fly);
            let r_snap = !is_fly && r_stand_y == r_floor;
            if tdlt_active && !is_tdlt_blink_paused(st, now_ms) {
                instant_blink_to(st, target.x, r_stand_y, r_snap, now_ms, out);
            } else {
                st.cx = target.x;
                st.cy = r_stand_y;
                st.cx_send = target.x;
                st.cy_send = r_stand_y;
                out.push(tx::char_move(is_fly, target.x, Some(r_stand_y)));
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
        format!("Đánh {} ({} HP{})", self.target_mob_name, target.hp, suffix)
    }

    fn try_pick_loot(
        &mut self,
        st: &mut SessionState,
        prof: &FarmProfile,
        world: &SharedWorld,
        now_ms: i64,
        tdlt_active: bool,
        has_mob_near: bool,
        out: &mut Vec<Packet>,
    ) -> bool {
        if self.lag_loot_skip_until.len() > 64 {
            self.lag_loot_skip_until.clear();
        }
        if self.loot_first_seen_ms.len() > 128 {
            self.loot_first_seen_ms.clear();
        }
        if self.loot_last_try_ms.len() > 128 {
            self.loot_last_try_ms.clear();
        }
        if self.loot_try_count.len() > 128 {
            self.loot_try_count.clear();
        }
        let bag_full = st.free_bag_slots() == 0;
        let can_tdlt_blink = tdlt_active && !is_tdlt_blink_paused(st, now_ms);
        let mut best: Option<(u8, u8, i32, i16, i16, i16, u8)> = None;
        for it in &st.items {
            if self.lag_loot_skip_until.get(&it.item_map_id).copied().unwrap_or(0) > now_ms {
                continue;
            }
            if let Some(&last_try) = self.loot_last_try_ms.get(&it.item_map_id) {
                if now_ms - last_try < 450 {
                    continue;
                }
            }
            let first_seen = *self.loot_first_seen_ms.entry(it.item_map_id).or_insert(now_ms);
            if !is_loot_owner_accessible(it.player_id, st.char_id, now_ms - first_seen) {
                continue;
            }
            let item_tp = world.item_type(it.template_id);
            let prio = classify_loot_priority(
                bag_full,
                prof.pick_all,
                prof.auto_drop_items,
                &prof.drop_item_ids,
                &prof.pick_item_ids,
                it.template_id as i32,
                item_tp,
                it.player_id,
            );
            if prio == 0 {
                continue;
            }
            let dist = (st.cx - it.x).abs() as i32 + (st.cy - it.y).abs() as i32;
            let max_dist = if tdlt_active || !has_mob_near {
                10_000
            } else if prio >= 3 {
                700
            } else {
                180
            };
            if dist > max_dist {
                continue;
            }
            let own_rank = if it.player_id == st.char_id
                || it.player_id == -st.char_id
                || it.player_id == -1
                || it.player_id == 0
            {
                1
            } else {
                0
            };
            let tries = self.loot_try_count.get(&it.item_map_id).copied().unwrap_or(0);
            let better = best
                .map(|(bp, bo, bd, _, _, _, _)| {
                    prio > bp || (prio == bp && (own_rank > bo || (own_rank == bo && dist < bd)))
                })
                .unwrap_or(true);
            if better {
                best = Some((prio, own_rank, dist, it.item_map_id, it.x, it.y, tries));
            }
        }
        let Some((_, _, _, item_map_id, ix, iy, tries)) = best else {
            return false;
        };
        let dx_loot = (st.cx - ix).abs();
        let dy_loot = (st.cy - iy).abs();
        let direct_pick = should_try_remote_loot_pick(tdlt_active, self.has_thu_hut_active, dx_loot, dy_loot, tries);
        let mut moved = false;
        if !direct_pick {
            if can_tdlt_blink && now_ms - self.last_pick_ms < 260 {
                return false;
            }
            let floor_y = st
                .map_grid
                .as_ref()
                .map(|g| g.find_floor_y(&st.tile_types, ix, iy))
                .unwrap_or(iy);
            let (pick_y, snap) = compute_loot_pick_y(iy, floor_y);
            if can_tdlt_blink {
                instant_blink_to(st, ix, pick_y, snap, now_ms, out);
            } else {
                move_toward(st, ix, pick_y, 108, snap, now_ms, &mut self.last_move_ms, out);
            }
            moved = true;
            if (st.cx - ix).abs() > 60 || (st.cy - iy).abs() > 65 {
                return true;
            }
        }
        if now_ms - self.last_pick_ms < 260 {
            return moved;
        }
        self.last_pick_ms = now_ms;
        self.loot_last_try_ms.insert(item_map_id, now_ms);
        let next_tries = tries.saturating_add(1);
        if next_tries >= 6 {
            self.lag_loot_skip_until.insert(item_map_id, now_ms + 10_000);
            self.loot_try_count.insert(item_map_id, 0);
        } else {
            self.loot_try_count.insert(item_map_id, next_tries);
        }
        out.push(tx::pick_item(item_map_id));
        moved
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

    /// Đánh dứt điểm từng con một ("đánh con nào ra con đó"): chỉ gửi đúng 1 mục tiêu primary để không rỉa lan nửa máu khắp map.
    #[allow(clippy::too_many_arguments)]
    fn collect_attack_targets(
        &mut self,
        _st: &SessionState,
        primary: &MobState,
        _quest: &QuestEngine,
        _world: &SharedWorld,
        _range_x: i16,
        _range_y: i16,
        _max_fight: i8,
        _now_ms: i64,
        _tdlt_wide: bool,
        _forced_mob_tpl: Option<i16>,
    ) -> Vec<u8> {
        vec![primary.mob_id]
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
        if forced_mob_tpl.is_none() && filter && !quest.strict_preferred_mob {
            return st.mobs.iter().filter(|m| is_mob_alive_for_combat(m)).cloned().next();
        }
        None
    }
}
