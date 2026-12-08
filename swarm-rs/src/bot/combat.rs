use std::collections::VecDeque;

use crate::bot::combat_helper::{
    choose_combat_skill, compute_cluster_stand_x, compute_combat_stand_y, effective_skill_range,
    instant_blink_to, is_fly_mob_type, is_mob_alive_for_combat, is_tdlt_blink_paused,
    pick_safe_best_zone, should_crowd_switch_zone, MIN_SKILL_SWITCH_GAP_MS, SKILL_SWITCH_COOLDOWN_MS,
};
#[cfg(test)]
pub use crate::bot::combat_helper::estimate_conservative_hit_damage;
pub use crate::bot::combat_helper::{
    can_tdlt_stand_still, compute_effective_skill_cooldown_ms, MIN_GLOBAL_ATTACK_GAP_MS,
};
use crate::bot::potential::should_keep_for_box;
use crate::bot::profile::FarmProfile;
use crate::bot::quest::QuestEngine;
use crate::bot::survival::SurvivalEngine;
use crate::bot::watchdog::{HitWatchdog, HitWatchdogAction};
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::{MobState, SessionState};
use crate::text::fold_vi;
use crate::world::shared::SharedWorld;
use crate::world::xmap::{move_toward, Navigator};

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
    if task_id < 1 {
        return false;
    }
    if map_id == home_map_id || is_training_map || matches!(map_id, 46 | 47) {
        return false;
    }
    true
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
    pub last_shop_npc_ms: i64,
    pub sell_quoted_idx: Option<i8>,
    pub sell_quoted_at_ms: i64,
    pub locked_mob_id: Option<u8>,
    pub last_combat_map_id: u16,
    pub last_combat_zone_id: i8,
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

    pub fn handle_store_and_sell(
        &mut self,
        st: &mut SessionState,
        prof: &FarmProfile,
        world: &SharedWorld,
        nav: &mut Navigator,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) -> Option<(&'static str, String)> {
        let keep_idx = st.bag.iter().flatten()
            .find(|it| should_keep_for_box(it, world, prof.keep_all_skh, &prof.keep_skh_sets, prof.min_keep_stars))
            .map(|it| it.index_ui);
        if (self.pending_force_store || (prof.auto_store_house && st.free_bag_slots() <= 2)) && keep_idx.is_some() {
            let home_map = st.gender as u16 + 21;
            if st.map_id != home_map {
                nav.goto(home_map, st.map_id);
                return Some(("STORE", "Về nhà cất đồ SKH/Sao vào rương".into()));
            }
            let box_full = !st.box_items.is_empty() && st.box_items.iter().all(|s| s.is_some());
            if box_full {
                self.pending_force_store = false;
                return None;
            }
            if now_ms - self.last_store_ms >= 650 {
                self.last_store_ms = now_ms;
                out.push(tx::get_item(1, keep_idx.unwrap()));
            }
            return Some(("STORE", "Đang cất đồ SKH/Sao vào rương nhà".into()));
        }
        self.pending_force_store = false;

        if (self.pending_force_sell || (prof.auto_sell_trash && st.free_bag_slots() == 0)) && st.task.task_id >= 8 {
            let trash_idx = st.bag.iter().flatten()
                .find(|it| {
                    !should_keep_for_box(it, world, prof.keep_all_skh, &prof.keep_skh_sets, prof.min_keep_stars)
                        && ((0..=4).contains(&world.item_type(it.template_id))
                            || prof.sell_item_ids.contains(&(it.template_id as i32)))
                })
                .map(|it| it.index_ui);
            let Some(ti) = trash_idx else {
                self.finish_sell_session(st);
                return None;
            };
            let shop_map = match st.gender { 1 => 7, 2 => 14, _ => 0 };
            let shop_npc: i16 = match st.gender { 1 => 8, 2 => 9, _ => 7 };
            if st.map_id != shop_map {
                self.sell_started_ms = 0;
                self.sell_quoted_idx = None;
                self.sell_quoted_at_ms = 0;
                st.shop_open = false;
                st.pending_sale_confirm = None;
                nav.goto(shop_map, st.map_id);
                return Some(("SELL", "Về làng bán đồ rác".into()));
            }
            if self.sell_started_ms == 0 {
                self.sell_started_ms = now_ms;
            }
            if now_ms - self.sell_started_ms >= 25_000 {
                self.finish_sell_session(st);
                return None;
            }
            if let Some((sale_type, sale_id)) = st.pending_sale_confirm {
                if now_ms - self.last_sell_ms >= 300 {
                    self.last_sell_ms = now_ms;
                    self.sell_quoted_idx = None;
                    self.sell_quoted_at_ms = 0;
                    st.pending_sale_confirm = None;
                    out.push(tx::sale_item(1, sale_type, sale_id));
                }
                return Some(("SELL", format!("Xác nhận bán rác slot #{}", ti)));
            }
            if !st.shop_open {
                if let Some(menu) = st.menu.clone() {
                    if now_ms - self.last_shop_npc_ms >= 500 {
                        self.last_shop_npc_ms = now_ms;
                        let idx = menu
                            .options
                            .iter()
                            .position(|o| {
                                let f = fold_vi(o);
                                ["cuahang", "shop", "muaban", "ban"].iter().any(|k| f.contains(k))
                                    && !["tuchoi", "dong", "huy"].iter().any(|b| f.contains(b))
                            })
                            .unwrap_or(0) as i8;
                        st.menu = None;
                        out.push(if menu.use_cmd22 {
                            tx::menu(menu.npc_id as i8, idx, 0)
                        } else {
                            tx::confirm_menu(menu.npc_id, idx)
                        });
                    }
                    return Some(("SELL", "Mở Cửa hàng bán rác...".into()));
                }
                if let Some(npc) = st.npcs.iter().find(|n| n.template_id as i16 == shop_npc).cloned() {
                    let arrived = move_toward(st, npc.x, npc.y, 180, true, now_ms, &mut self.last_move_ms, out);
                    if (arrived || (st.cx - npc.x).abs() + (st.cy - npc.y).abs() <= 48)
                        && now_ms - self.last_shop_npc_ms >= 1000
                    {
                        self.last_shop_npc_ms = now_ms;
                        st.last_opened_npc_id = shop_npc;
                        out.push(tx::open_menu(shop_npc));
                    }
                }
                return Some(("SELL", "Mở NPC Cửa hàng bán rác...".into()));
            }
            if self.sell_quoted_idx == Some(ti) && self.sell_quoted_at_ms > 0 && now_ms - self.sell_quoted_at_ms >= 1800 {
                if now_ms - self.last_sell_ms >= 500 {
                    self.last_sell_ms = now_ms;
                    self.sell_quoted_idx = None;
                    self.sell_quoted_at_ms = 0;
                    out.push(tx::sale_item(1, 1, ti as i16));
                }
            } else if self.sell_quoted_idx != Some(ti) && now_ms - self.last_sell_ms >= 750 {
                self.last_sell_ms = now_ms;
                self.sell_quoted_idx = Some(ti);
                self.sell_quoted_at_ms = now_ms;
                out.push(tx::sale_item(0, 1, ti as i16));
            }
            return Some(("SELL", format!("Bán đồ rác slot #{}", ti)));
        }
        if self.pending_force_sell || self.sell_started_ms > 0 {
            self.finish_sell_session(st);
        }
        None
    }

    fn finish_sell_session(&mut self, st: &mut SessionState) {
        self.pending_force_sell = false;
        self.sell_started_ms = 0;
        self.sell_quoted_idx = None;
        self.sell_quoted_at_ms = 0;
        st.shop_open = false;
        st.pending_sale_confirm = None;
    }

    pub fn process_zone_switch(
        &mut self,
        st: &SessionState,
        prof: &FarmProfile,
        surv: &mut SurvivalEngine,
        zone_mode: &str,
        fixed_zone: i8,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) -> Option<String> {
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
        let blacklisted = surv.is_zone_blacklisted(st.map_id, st.zone_id, now_ms);
        let no_exp = self.last_exp_sec(now_ms);
        let cur_others = st.count_other_players() as i32;
        let forced_switch = self.pending_zone.is_some()
            || blacklisted
            || (zone_mode == "fixed" && fixed_zone >= 0 && st.zone_id != fixed_zone)
            || (prof.no_exp_switch_sec > 10 && no_exp >= prof.no_exp_switch_sec);
        let crowded = should_crowd_switch_zone(prof.max_players_in_zone, cur_others);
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
        if let Some(pz) = self.pending_zone {
            if pz >= 0 && pz != st.zone_id {
                self.pending_zone = None;
                self.last_zone_switch_ms = now_ms;
                out.push(tx::request_change_zone(pz));
                return Some(format!("Chuyển sang khu {}", pz));
            }
        }
        if zone_mode == "fixed" && fixed_zone >= 0 && st.zone_id != fixed_zone {
            self.last_zone_switch_ms = now_ms;
            out.push(tx::request_change_zone(fixed_zone));
            return Some(format!("Chuyển khu cố định K{}", fixed_zone));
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
        out: &mut Vec<Packet>,
    ) -> String {
        if st.map_id != self.last_combat_map_id || st.zone_id != self.last_combat_zone_id {
            self.last_combat_map_id = st.map_id;
            self.last_combat_zone_id = st.zone_id;
            self.locked_mob_id = None;
            st.selected_skill_tpl = -1;
        }
        self.watchdog.sync_location(st.map_id, st.zone_id);

        // Pick nearby loot in parallel without cutting off combat cadence
        if st.free_bag_slots() > 0 && now_ms - self.last_pick_ms >= 500 {
            if let Some(im) = st.items.iter().find(|it| {
                let mine = it.player_id == -1 || it.player_id == st.char_id || it.player_id == -st.char_id;
                let want = prof.pick_all
                    || (0..=4).contains(&world.item_type(it.template_id))
                    || prof.pick_item_ids.contains(&(it.template_id as i32));
                mine && want && (st.cx - it.x).abs() + (st.cy - it.y).abs() <= 180
            }).cloned() {
                self.last_pick_ms = now_ms;
                out.push(tx::pick_item(im.item_map_id));
            }
        }

        let Some(target) = self.pick_target_mob(st, quest, world, now_ms) else {
            self.locked_mob_id = None;
            self.target_mob_name.clear();
            return "Chờ quái hồi sinh...".into();
        };
        self.locked_mob_id = Some(target.mob_id);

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
        );
        let ref_skill = ready_skill.as_ref().or(range_skill.as_ref());
        if let Some(rs) = ref_skill {
            if !rs.name.is_empty() {
                self.active_skill_name = rs.name.clone();
            }
        }
        if !any_has_mp {
            return "Hết KI chờ hồi lực...".into();
        }

        let (range_x, range_y) = effective_skill_range(ref_skill);
        let use_anchor = self.watchdog.whiff_hits() < 2;
        let anchor_x = if use_anchor && target.x_first > 0 { target.x_first } else { target.x };
        let anchor_y = if use_anchor && target.y_first > 0 { target.y_first } else { target.y };
        let dx = (st.cx - anchor_x).abs();
        let dy = (st.cy - anchor_y).abs();

        let is_fly = is_fly_mob_type(world.mob_type(target.template_id));
        let tdlt_active = SurvivalEngine::is_tdlt_active(st, now_ms);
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

        if !tdlt_stand_still && (dx > range_x || dy > range_y) {
            let tdlt_blink = tdlt_active && !is_tdlt_blink_paused(st, now_ms);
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
            if (st.cx - anchor_x).abs() > range_x || (st.cy - anchor_y).abs() > range_y {
                return format!("Áp sát {}", self.target_mob_name);
            }
        }

        let Some(sk) = ready_skill else {
            return format!("Đánh {} ({} HP)", self.target_mob_name, target.hp);
        };
        let sk_tpl = sk.template_id as i16;
        let will_switch = st.selected_skill_tpl != sk_tpl;
        let min_gap = if will_switch { MIN_SKILL_SWITCH_GAP_MS } else { MIN_GLOBAL_ATTACK_GAP_MS };
        if self.last_attack_ms > 0 && now_ms - self.last_attack_ms < min_gap {
            return format!("Đánh {} ({} HP)", self.target_mob_name, target.hp);
        }

        if will_switch {
            st.selected_skill_tpl = sk_tpl;
            self.last_skill_switch_ms = now_ms;
            out.push(tx::select_skill(sk_tpl));
        }

        self.last_attack_ms = now_ms;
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
        );
        out.push(tx::attack_mobs(&mob_ids, st.cdir));
        st.total_hits += 1;
        self.hit_timestamps.push_back(now_ms);
        let wd = self.watchdog.record_attack(target.mob_id, target.hp, st.power, now_ms);
        if self.watchdog.whiff_hits() == 3 || wd == HitWatchdogAction::ResyncMove {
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
            let filter = !quest.preferred_mob_ids.is_empty() || !quest.preferred_mob_keyword.is_empty();
            let other_avail = st.mobs.iter().any(|m| {
                m.mob_id != target.mob_id
                    && is_mob_alive_for_combat(m)
                    && (!filter || quest.matches_preferred_mob(m, world))
                    && !self.watchdog.is_blacklisted(m.mob_id, now_ms)
            });
            if !other_avail && self.pending_zone.is_none() {
                self.pending_zone = Some(-1);
            }
        } else if wd == HitWatchdogAction::SwitchZone && self.pending_zone.is_none() {
            self.pending_zone = Some(-1);
        }
        format!("Đánh {} ({} HP)", self.target_mob_name, target.hp)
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

    fn collect_attack_targets(
        &mut self,
        st: &SessionState,
        primary: &MobState,
        quest: &QuestEngine,
        world: &SharedWorld,
        range_x: i16,
        range_y: i16,
        max_fight: i8,
        now_ms: i64,
    ) -> Vec<u8> {
        let cap = (max_fight as usize).clamp(1, 5);
        let mut ids = Vec::with_capacity(cap);
        ids.push(primary.mob_id);
        if cap <= 1 {
            return ids;
        }
        let filter = !quest.preferred_mob_ids.is_empty() || !quest.preferred_mob_keyword.is_empty();
        for m in &st.mobs {
            if ids.len() >= cap {
                break;
            }
            if m.mob_id == primary.mob_id || !is_mob_alive_for_combat(m) {
                continue;
            }
            if filter && quest.strict_preferred_mob && !quest.matches_preferred_mob(m, world) {
                continue;
            }
            if self.watchdog.is_blacklisted(m.mob_id, now_ms) {
                continue;
            }
            let mx = if m.x_first > 0 { m.x_first } else { m.x };
            let my = if m.y_first > 0 { m.y_first } else { m.y };
            if (st.cx - mx).abs() <= range_x + 8 && (st.cy - my).abs() <= range_y + 6 {
                ids.push(m.mob_id);
            }
        }
        ids
    }

    fn pick_target_mob(&mut self, st: &SessionState, quest: &QuestEngine, world: &SharedWorld, now_ms: i64) -> Option<MobState> {
        let filter = !quest.preferred_mob_ids.is_empty() || !quest.preferred_mob_keyword.is_empty();
        let mut best: Option<(u8, i32, MobState)> = None;
        let mut locked: Option<MobState> = None;
        let mut fallback: Option<(i32, MobState)> = None;
        for m in &st.mobs {
            if !is_mob_alive_for_combat(m) {
                continue;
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
            // Lock-Until-Dead invariant (Rule #11): never abandon an alive locked mob before server confirms death.
            if self.locked_mob_id == Some(m.mob_id) {
                locked = Some(m.clone());
                continue;
            }
            let tier = mob_priority_tier(m.hp, m.max_hp);
            if best.as_ref().map(|(bt, bd, _)| (tier, d) < (*bt, *bd)).unwrap_or(true) {
                best = Some((tier, d, m.clone()));
            }
        }
        if let Some(lm) = locked {
            return Some(lm);
        }
        if let Some((_, _, m)) = best {
            return Some(m);
        }
        if let Some((_, m)) = fallback {
            return Some(m);
        }
        if filter && !quest.strict_preferred_mob {
            return st.mobs.iter().filter(|m| is_mob_alive_for_combat(m)).cloned().next();
        }
        None
    }
}
