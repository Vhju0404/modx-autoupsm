use std::collections::{HashMap, VecDeque};

use crate::bot::profile::FarmProfile;
use crate::bot::quest_catalog::is_current_quest_target_boss;
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::{OtherCharState, SessionState};
use crate::text::fold_vi;
use crate::world::shared::SharedWorld;
use crate::world::xmap::{move_toward, Navigator};

/// Mirror `UpSmSurvival.cs`: zero-gem home recovery, wild boss dodge (5m zone lock),
/// death/tier penalty, and 3-planet x 7-tier Dynamic Power Ladder.
#[derive(Default)]
pub struct SurvivalEngine {
    pub need_home_recovery: bool,
    pub home_recovery_start_ms: i64,
    pub home_arrived_at_ms: i64,
    pub home_recovery_cooldown_until_ms: i64,
    pub last_pea_harvest_ms: i64,
    pub last_box_withdraw_ms: i64,
    pub last_chicken_pick_ms: i64,
    pub last_move_ms: i64,
    pub last_bean_use_ms: i64,
    pub last_revive_ms: i64,
    pub last_tdlt_use_ms: i64,
    pub last_flag_req_ms: i64,
    pub manual_flag_override: Option<i8>,
    pub was_dead_flag_track: bool,
    pub flag_death_times: VecDeque<i64>,
    pub flag_pause_until_ms: i64,

    pub tdlt_travel_started_ms: i64,
    pub tdlt_arrived_shop_ms: i64,
    pub tdlt_last_buy_ms: i64,
    pub tdlt_last_npc_ms: i64,
    pub tdlt_shop_map_id: u16,
    pub tdlt_shop_npc_id: i16,
    pub tdlt_shop_is_santa: bool,
    pub tdlt_buy_attempts: u32,
    pub tdlt_gems_before_buy: i32,
    pub tdlt_buy_backoff_until_ms: i64,

    pub was_dead_last_tick: bool,
    pub last_death_at_ms: i64,
    pub recent_field_deaths: u32,
    pub map_tier_penalty: i32,
    pub map_penalty_reset_ms: i64,
    pub boss_power_gate: i64,
    pub boss_fail_count: u32,

    pub boss_blacklisted_zones: HashMap<(u16, i8), i64>,
    pub locked_maps_until_task: HashMap<u16, i32>,
    pub last_boss_switch_ms: i64,
}

impl SurvivalEngine {
    pub fn mark_map_locked(&mut self, map_id: u16, unlock_task_id: i32) {
        self.locked_maps_until_task.insert(map_id, unlock_task_id);
    }

    pub fn is_map_locked(&mut self, map_id: u16, cur_task_id: i32) -> bool {
        if let Some(&unlock) = self.locked_maps_until_task.get(&map_id) {
            if cur_task_id < unlock {
                return true;
            }
            self.locked_maps_until_task.remove(&map_id);
        }
        false
    }

    pub fn mark_boss_zone(&mut self, map_id: u16, zone_id: i8, until_ms: i64) {
        if zone_id < 0 {
            return;
        }
        if self.boss_blacklisted_zones.len() > 128 {
            self.boss_blacklisted_zones.clear();
        }
        self.boss_blacklisted_zones.insert((map_id, zone_id), until_ms);
    }

    pub fn is_zone_blacklisted(&mut self, map_id: u16, zone_id: i8, now_ms: i64) -> bool {
        if let Some(&until) = self.boss_blacklisted_zones.get(&(map_id, zone_id)) {
            if now_ms < until {
                return true;
            }
            self.boss_blacklisted_zones.remove(&(map_id, zone_id));
        }
        false
    }

    pub fn set_boss_power_gate(&mut self, target_power: i64) {
        if target_power > self.boss_power_gate {
            self.boss_power_gate = target_power;
        }
    }

    pub fn select_dynamic_power_map(&mut self, gender: i8, power: i64, task_id: i32) -> u16 {
        let ladder: [u16; 9] = match gender {
            1 => [7, 8, 9, 11, 12, 33, 34, 10, 68],
            2 => [14, 15, 16, 17, 18, 37, 38, 19, 68],
            _ => [0, 1, 2, 3, 4, 29, 30, 6, 68],
        };
        let min_task: [i32; 9] = [0, 2, 4, 7, 8, 9, 15, 17, 21];

        let mut tier: i32 = if power < 1_600 {
            0
        } else if power < 12_000 {
            1
        } else if power < 45_000 {
            2
        } else if power < 135_000 {
            3
        } else if power < 290_000 {
            4
        } else if power < 950_000 {
            5
        } else if power < 2_500_000 {
            6
        } else if power < 7_000_000 {
            7
        } else {
            8
        };
        tier = (tier - self.map_tier_penalty.max(0)).max(0);
        if power >= 1_600 && tier == 0 && task_id >= 2 {
            tier = 1;
        }
        for i in (0..=tier as usize).rev() {
            if task_id >= min_task[i] && !self.is_map_locked(ladder[i], task_id) {
                return ladder[i];
            }
        }
        ladder[0]
    }

    pub fn track_death_and_penalty(
        &mut self,
        st: &SessionState,
        now_ms: i64,
        was_fighting_boss: bool,
    ) -> Option<String> {
        let mut msg = None;
        let dead_now = st.is_die || st.hp <= 0;
        if dead_now && !self.was_dead_last_tick {
            if let Some(boss) = find_dangerous_wild_boss(st) {
                self.mark_boss_zone(st.map_id, st.zone_id, now_ms + 300_000);
                msg = Some(format!("Bị {} hạ tại K{} -> khóa khu 5p", boss.name, st.zone_id));
            } else if was_fighting_boss || st.map_id == 46 || st.map_id == 47 {
                self.boss_fail_count += 1;
                let floor_gate = if self.boss_fail_count == 1 { 260_000 } else { 320_000 };
                let bump = (st.power + 45_000).max(floor_gate);
                self.set_boss_power_gate(bump);
                msg = Some(format!("Chưa đủ lực hạ Boss NV -> up lên {} SM", bump));
            } else if !self.need_home_recovery {
                self.recent_field_deaths = if now_ms - self.last_death_at_ms <= 90_000 {
                    self.recent_field_deaths + 1
                } else {
                    1
                };
                self.last_death_at_ms = now_ms;
                if self.recent_field_deaths >= 2 {
                    self.recent_field_deaths = 0;
                    self.map_tier_penalty = (self.map_tier_penalty + 1).min(3);
                    self.map_penalty_reset_ms = now_ms + 300_000;
                }
            }
        }
        self.was_dead_last_tick = dead_now;
        if self.map_tier_penalty > 0 && now_ms >= self.map_penalty_reset_ms {
            self.map_tier_penalty = 0;
        }
        if self.boss_power_gate > 0 && (st.task.task_id >= 11 || st.power >= self.boss_power_gate) {
            self.boss_power_gate = 0;
        }
        msg
    }

    pub fn try_auto_revive(&mut self, st: &mut SessionState, now_ms: i64, out: &mut Vec<Packet>) -> bool {
        let home_map = st.gender as u16 + 21;
        if st.hp > 0 && st.map_id == home_map {
            st.is_die = false;
            return false;
        }
        if !st.is_die && st.hp > 0 {
            return false;
        }
        if now_ms - self.last_revive_ms >= 2200 {
            self.last_revive_ms = now_ms;
            out.push(tx::return_town_from_dead());
        }
        true
    }

    pub fn try_eat_bean(
        &mut self,
        st: &SessionState,
        prof: &FarmProfile,
        world: &SharedWorld,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) {
        if !st.has_bean_in_bag() || now_ms - self.last_bean_use_ms < 4500 {
            return;
        }
        if st.hp_percent() <= prof.auto_bean_hp.max(15)
            || st.mp_percent() <= prof.auto_bean_mp.max(12)
            || st.mp < 15
        {
            if let Some(bean_tpl) = st.find_bean_template_id(world) {
                self.last_bean_use_ms = now_ms;
                out.push(tx::use_item(0, 1, -1, bean_tpl));
            }
        }
    }

    pub fn try_silent_harvest_home_pea(
        &mut self,
        st: &mut SessionState,
        prof: &FarmProfile,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) {
        if st.map_id != (st.gender as u16 + 21) {
            return;
        }
        if let Some(menu) = st.menu.as_ref() {
            if menu.is_magic_tree {
                if now_ms - self.last_pea_harvest_ms >= 450 {
                    let idx = menu
                        .options
                        .iter()
                        .position(|o| fold_vi(o).contains("thuhoach"))
                        .unwrap_or(0) as i8;
                    st.menu = None;
                    self.last_pea_harvest_ms = now_ms;
                    out.push(tx::menu(4, idx, 0));
                }
                return;
            }
        }
        if !prof.auto_harvest_pea || st.task.task_id < 1 || st.free_bag_slots() == 0 || st.menu.is_some() {
            return;
        }
        let need_beans = !st.has_bean_in_bag()
            || (st.magic_tree.max_peas > 0 && st.magic_tree.curr_peas >= st.magic_tree.max_peas);
        if st.magic_tree.present && st.magic_tree.curr_peas > 0 && need_beans && now_ms - self.last_pea_harvest_ms >= 3500 {
            self.last_pea_harvest_ms = now_ms;
            out.push(tx::magic_tree(1));
        }
    }

    pub fn handle_zero_gem_home_recovery(
        &mut self,
        st: &mut SessionState,
        prof: &FarmProfile,
        world: &SharedWorld,
        nav: &mut Navigator,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) -> Option<&'static str> {
        if st.task.task_id == 0 && st.task.index < 4 {
            return None;
        }
        let home_map = st.gender as u16 + 21;
        let low = st.hp_percent() <= prof.auto_bean_hp.max(15)
            || st.mp_percent() <= prof.auto_bean_mp.max(12)
            || st.mp < 15;
        let low_in_home = st.map_id == home_map
            && st.task.task_id >= 1
            && now_ms >= self.home_recovery_cooldown_until_ms
            && (st.hp_percent() < 85 || st.mp_percent() < 75);
        if (!st.has_bean_in_bag() && low) || low_in_home {
            self.need_home_recovery = true;
        }
        if !self.need_home_recovery {
            return None;
        }
        if self.home_recovery_start_ms == 0 {
            self.home_recovery_start_ms = now_ms;
        }
        if now_ms - self.home_recovery_start_ms > 40_000 {
            self.finish_home_recovery();
            self.home_recovery_cooldown_until_ms = now_ms + 15_000;
            return None;
        }
        if st.map_id != home_map {
            self.home_arrived_at_ms = 0;
            let safe_town = matches!(st.map_id, 0 | 7 | 14 | 5 | 24 | 25 | 26 | 42 | 43 | 44);
            if !safe_town && now_ms - self.home_recovery_start_ms < 12_000 {
                if let Some(m) = st
                    .mobs
                    .iter()
                    .filter(|m| !m.is_die && m.hp > 0 && m.template_id != 0)
                    .min_by_key(|m| (m.x - st.cx).abs() + (m.y - st.cy).abs())
                    .cloned()
                {
                    nav.cancel();
                    let fy = st.map_grid.as_ref().map(|g| g.find_floor_y(&st.tile_types, m.x, m.y)).unwrap_or(m.y);
                    move_toward(st, m.x, fy, 180, true, now_ms, &mut self.last_move_ms, out);
                    return Some("Hết đậu/KI -> tự sát về nhà");
                }
            }
            nav.goto(home_map, st.map_id);
            return Some("Hết đậu/KI -> về nhà ăn Đùi gà & hái đậu");
        }
        if self.home_arrived_at_ms == 0 {
            self.home_arrived_at_ms = now_ms;
        }
        // Land on floor first after pod-revive spawn in air (e.g. cy=10)
        if st.cy <= 24 {
            let fy = st
                .map_grid
                .as_ref()
                .map(|g| g.find_floor_y(&st.tile_types, st.cx, 336))
                .unwrap_or(336);
            move_toward(st, st.cx, fy, 240, true, now_ms, &mut self.last_move_ms, out);
            return Some("Đáp đất ăn Đùi gà hồi HP/KI...");
        }
        // Pick chicken leg (tpl 74) if present and not full
        if let Some(ch) = st.items.iter().find(|i| i.template_id == 74).cloned() {
            if st.hp < st.hp_max || st.mp < st.mp_max {
                let arrived = move_toward(st, ch.x, ch.y, 180, true, now_ms, &mut self.last_move_ms, out);
                let near = (st.cx - ch.x).abs() + (st.cy - ch.y).abs() <= 48;
                if (arrived || near) && now_ms - self.last_chicken_pick_ms >= 900 {
                    self.last_chicken_pick_ms = now_ms;
                    out.push(tx::pick_item(ch.item_map_id));
                }
            }
        }
        self.try_silent_harvest_home_pea(st, prof, now_ms, out);
        // Withdraw bean from box
        if !st.has_bean_in_bag() && st.free_bag_slots() > 0 && now_ms - self.last_box_withdraw_ms >= 1200 {
            if let Some(b_idx) = st
                .box_items
                .iter()
                .flatten()
                .find(|it| world.item_type(it.template_id) == 6 && it.quantity > 0)
                .map(|it| it.index_ui)
            {
                self.last_box_withdraw_ms = now_ms;
                out.push(tx::get_item(0, b_idx));
                return Some("Rút đậu từ rương nhà...");
            }
        }
        if st.hp_percent() >= 80 && st.mp_percent() >= 75 {
            self.finish_home_recovery();
            return None;
        }
        if now_ms - self.home_arrived_at_ms > 8500 {
            self.finish_home_recovery();
            self.home_recovery_cooldown_until_ms = now_ms + 15_000;
            return None;
        }
        Some("Đang hồi HP/KI & lấy đậu ở nhà...")
    }

    fn finish_home_recovery(&mut self) {
        self.need_home_recovery = false;
        self.home_recovery_start_ms = 0;
        self.home_arrived_at_ms = 0;
    }

    pub fn handle_wild_boss_dodge(
        &mut self,
        st: &mut SessionState,
        nav: &Navigator,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) -> Option<(String, bool)> {
        if nav.is_busy() {
            return None;
        }
        let boss = find_dangerous_wild_boss(st)?.clone();
        // On NV#11 master maps (5 Đảo Kamê / 13 Đảo Guru / 20 Vách núi đen), don't abandon NPC talk for distant Broly.
        if st.task.task_id == 11 && matches!(st.map_id, 5 | 13 | 20) {
            let boss_dist = (st.cx - boss.x).abs() + (st.cy - boss.y).abs();
            if st.menu.is_some() || boss_dist > 220 {
                return None;
            }
        }
        if st.task.task_id >= 2 {
            self.mark_boss_zone(st.map_id, st.zone_id, now_ms + 300_000);
            let want_switch = now_ms - self.last_boss_switch_ms >= 6000;
            if want_switch {
                self.last_boss_switch_ms = now_ms;
            }
            return Some((format!("Né {} -> đổi khu", boss.name), want_switch));
        }
        if (st.cx - boss.x).abs() <= 260 {
            let map_w = st.map_grid.as_ref().map(|g| g.pxw()).unwrap_or(1200);
            let safe_x = if boss.x > map_w / 2 { 96 } else { (map_w - 96).max(96) };
            let fy = st.map_grid.as_ref().map(|g| g.find_floor_y(&st.tile_types, safe_x, st.cy)).unwrap_or(st.cy);
            move_toward(st, safe_x, fy, 180, false, now_ms, &mut self.last_move_ms, out);
            return Some((format!("Tránh {}", boss.name), false));
        }
        None
    }
}

pub fn find_dangerous_wild_boss(st: &SessionState) -> Option<&OtherCharState> {
    if matches!(st.map_id, 45 | 46 | 47 | 21..=26 | 39..=41) {
        return None;
    }
    for ch in &st.others {
        if ch.char_id >= 0 || ch.char_id == -st.char_id || ch.hp <= 0 || ch.is_die {
            continue;
        }
        let raw = ch.name.trim();
        if raw.is_empty() || is_current_quest_target_boss(ch, st) {
            continue;
        }
        let fnm = fold_vi(raw);
        if raw.starts_with('$')
            || raw.starts_with('#')
            || fnm.contains("detu")
            || fnm.contains("trongtai")
            || fnm.contains("karin")
            || fnm.contains("thanmeo")
            || fnm.contains("pay")
            || fnm.contains("bomong")
        {
            continue;
        }
        if ch.type_pk == 5
            || ch.type_pk == 3
            || ["antrom", "trom", "odo", "virut", "virus", "broly", "kuku", "rambo", "fide", "xen", "android", "cooler"]
                .iter()
                .any(|k| fnm.contains(k))
        {
            return Some(ch);
        }
    }
    None
}
