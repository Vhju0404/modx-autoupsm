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
    pub empty_ki_since_ms: i64,
    pub home_recovery_start_ms: i64,
    pub home_recovery_cooldown_until_ms: i64,
    pub home_arrived_at_ms: i64,
    pub home_entered_at_ms: i64,
    pub home_chore_started_at_ms: i64,
    pub home_chore_cooldown_until_ms: i64,
    pub last_pea_harvest_ms: i64,
    pub pea_harvest_backoff_until_ms: i64,
    pub pea_harvest_tries: u32,
    pub last_pea_count_seen: i16,
    pub last_pea_upgrade_ms: i64,
    pub pea_upgrade_backoff_until_ms: i64,
    pub pea_upgrade_tries: u32,
    pub pea_upgrade_confirm_pending: bool,
    pub pea_upgrade_confirm_sent_at_ms: i64,
    pub known_tree_level: i8,
    pub known_tree_updating: bool,
    pub last_box_withdraw_ms: i64,
    pub home_loot: crate::bot::loot_pick::LootPickState,
    pub chicken_pick_pending_until_ms: i64,
    pub chicken_pick_tries: u32,
    pub chicken_giveup_until_ms: i64,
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
    pub tdlt_last_failed_gems: Option<i32>,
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
    pub last_zone_death_key: (u16, i8),
    pub last_zone_death_ms: i64,
    pub zone_death_streak: u8,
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
        let min_task: [i32; 9] = [0, 2, 4, 7, 8, 14, 15, 17, 21];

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
    ) -> (Option<String>, bool) {
        let mut msg = None;
        let mut killed_by_wild_boss = false;
        let dead_now = st.is_die || st.hp <= 0;
        if dead_now && !self.was_dead_last_tick {
            if let Some(boss) = find_dangerous_wild_boss(st) {
                self.mark_boss_zone(st.map_id, st.zone_id, now_ms + 600_000);
                killed_by_wild_boss = true;
                msg = Some(format!("Bị {} hạ tại K{} -> khóa khu 10p", boss.name, st.zone_id));
            } else if was_fighting_boss || st.map_id == 46 || st.map_id == 47 {
                self.boss_fail_count += 1;
                let floor_gate = if self.boss_fail_count == 1 { 260_000 } else { 320_000 };
                let bump = (st.power + 45_000).max(floor_gate);
                self.set_boss_power_gate(bump);
                msg = Some(format!("Chưa đủ lực hạ Boss NV -> up lên {} SM", bump));
            } else if !self.need_home_recovery {
                self.recent_field_deaths = if now_ms - self.last_death_at_ms <= 90_000 { self.recent_field_deaths + 1 } else { 1 };
                self.last_death_at_ms = now_ms;
                if self.recent_field_deaths >= 2 {
                    self.recent_field_deaths = 0;
                    self.map_tier_penalty = (self.map_tier_penalty + 1).min(3);
                    self.map_penalty_reset_ms = now_ms + 300_000;
                }
                msg = self.record_zone_death_and_check_blacklist(st.map_id, st.zone_id, st.gender as u16 + 21, now_ms);
            }
        }
        self.was_dead_last_tick = dead_now;
        if self.map_tier_penalty > 0 && now_ms >= self.map_penalty_reset_ms {
            self.map_tier_penalty = 0;
        }
        if self.boss_power_gate > 0 && (st.task.task_id >= 11 || st.power >= self.boss_power_gate) {
            self.boss_power_gate = 0;
        }
        (msg, killed_by_wild_boss)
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
        has_bat_tu: bool,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) {
        if !st.has_bean_in_bag() || now_ms - self.last_bean_use_ms < 4500 {
            return;
        }
        let eff_bean_hp = if has_bat_tu { 5 } else { crate::bot::combat_helper::effective_low_hp_threshold_pct(prof.auto_bean_hp.max(15), st.hp_max) };
        let low_stam = st.max_stamina > 0 && st.stamina <= 20;
        if st.hp <= 1
            || st.hp_percent() <= eff_bean_hp
            || st.mp_percent() <= prof.auto_bean_mp.max(12)
            || st.mp < 15
            || low_stam
        {
            if let Some(bean_tpl) = st.find_bean_template_id(world) {
                self.last_bean_use_ms = now_ms;
                out.push(tx::use_item(0, 1, -1, bean_tpl));
            }
        }
    }

    pub fn on_server_notice_with_gems(&mut self, text: &str, avail_gems: i32, now_ms: i64) {
        let f = fold_vi(text);
        if f.contains("khongduvang") || f.contains("thieuvang") || (f.contains("nangcap") && f.contains("khongdu")) {
            self.pea_upgrade_backoff_until_ms = now_ms + 180_000;
        }
        if f.contains("hanhtrangday") || f.contains("dauday") || f.contains("khongthethuhoach") || (f.contains("toida") && f.contains("dau")) {
            self.pea_harvest_backoff_until_ms = now_ms + 60_000;
        }
        if self.tdlt_travel_started_ms > 0
            && (f.contains("khongdungoc") || f.contains("thieungoc") || f.contains("khongduhongngoc") || f.contains("khongduluong") || f.contains("khongthemua"))
        {
            if avail_gems >= 0 {
                self.tdlt_last_failed_gems = Some(avail_gems);
            }
            self.tdlt_buy_backoff_until_ms = now_ms + 300_000;
            self.tdlt_travel_started_ms = 0;
            self.tdlt_arrived_shop_ms = 0;
        }
    }

    pub fn observe_home_magic_tree(&mut self, st: &SessionState) {
        if st.map_id != (st.gender as u16 + 21) || !st.magic_tree.present {
            return;
        }
        self.known_tree_level = st.magic_tree.level;
        self.known_tree_updating = st.magic_tree.is_update;
        if self.last_pea_count_seen > 0 && st.magic_tree.curr_peas < self.last_pea_count_seen {
            self.pea_harvest_tries = 0;
        }
        self.last_pea_count_seen = st.magic_tree.curr_peas;
        if st.magic_tree.level >= 2 || st.magic_tree.is_update {
            self.pea_upgrade_tries = 0;
            self.pea_upgrade_confirm_pending = false;
            self.pea_upgrade_confirm_sent_at_ms = 0;
        }
    }

    fn step_magic_tree_action(
        &mut self,
        st: &mut SessionState,
        want_harvest: bool,
        want_upgrade: bool,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) -> bool {
        if st.map_id != (st.gender as u16 + 21) || !st.magic_tree.present {
            return false;
        }
        let is_tree_menu = st.menu.as_ref().map(|m| m.is_magic_tree).unwrap_or(false);
        let is_confirm_menu = !is_tree_menu
            && want_upgrade
            && self.pea_upgrade_confirm_pending
            && now_ms - self.last_pea_upgrade_ms <= 6_500
            && st.menu.is_some();

        if is_tree_menu || is_confirm_menu {
            if let Some(menu) = st.menu.clone() {
                let confirm_safe = !is_confirm_menu || is_safe_magic_tree_confirm_chat(&menu.chat);
                if confirm_safe {
                    if let Some(idx) = pick_magic_tree_menu_option(&menu.options, want_harvest, want_upgrade, is_confirm_menu) {
                        if now_ms - self.last_pea_harvest_ms >= 350 && now_ms - self.last_pea_upgrade_ms >= 350 {
                            let chosen = fold_vi(&menu.options[idx]);
                            st.menu = None;
                            out.push(if menu.use_cmd22 { tx::menu(menu.npc_id as i8, idx as i8, 0) } else { tx::confirm_menu(menu.npc_id, idx as i8) });
                            if !is_confirm_menu && chosen.contains("thuhoach") {
                                self.last_pea_harvest_ms = now_ms;
                                self.pea_harvest_tries += 1;
                                if self.pea_harvest_tries >= 3 { self.pea_harvest_backoff_until_ms = now_ms + 60_000; self.pea_harvest_tries = 0; }
                            } else if is_confirm_menu {
                                self.pea_upgrade_confirm_pending = false;
                                self.pea_upgrade_confirm_sent_at_ms = now_ms;
                                self.last_pea_upgrade_ms = now_ms;
                            } else {
                                self.last_pea_upgrade_ms = now_ms;
                                self.pea_upgrade_confirm_pending = true;
                                self.pea_upgrade_tries += 1;
                                if self.pea_upgrade_tries >= 4 {
                                    self.pea_upgrade_backoff_until_ms = now_ms + 180_000;
                                    self.pea_upgrade_tries = 0;
                                    self.pea_upgrade_confirm_pending = false;
                                }
                            }
                        }
                        return true;
                    }
                }
                st.menu = None;
                self.pea_upgrade_confirm_pending = false;
                if want_harvest { self.pea_harvest_backoff_until_ms = now_ms + 30_000; }
                if want_upgrade { self.pea_upgrade_backoff_until_ms = now_ms + 120_000; }
                return false;
            }
        }
        if st.menu.is_some() {
            return false;
        }
        if want_upgrade && self.pea_upgrade_confirm_pending && now_ms - self.last_pea_upgrade_ms < 4_500 {
            return true;
        }
        if want_upgrade && self.pea_upgrade_confirm_sent_at_ms > 0 && now_ms - self.pea_upgrade_confirm_sent_at_ms < 3_000 {
            return true;
        }
        if self.pea_upgrade_confirm_pending && now_ms - self.last_pea_upgrade_ms >= 4_500 {
            self.pea_upgrade_confirm_pending = false;
        }
        if want_harvest && now_ms - self.last_pea_harvest_ms >= 1600 {
            self.last_pea_harvest_ms = now_ms;
            out.push(tx::magic_tree(1));
            return true;
        }
        if want_upgrade && now_ms - self.last_pea_upgrade_ms >= 1800 {
            self.last_pea_upgrade_ms = now_ms;
            out.push(tx::magic_tree(1));
            return true;
        }
        want_harvest || want_upgrade
    }

    /// Xử lý việc ở Nhà mỗi lần về nhà (sau khi chết hồi sinh / mới login / về nâng đậu):
    /// 1) Ăn Đùi gà (74) nếu chưa đầy HP/KI
    /// 2) Thu hoạch đậu thần (chọn đúng "Thu hoạch", cấm bấm dòng tốn ngọc)
    /// 3) Nâng cấp Cây Đậu Thần Lv2 nếu bật `auto_upgrade_pea_lv2` & đủ 5.000 vàng
    /// 4) Rút đậu rương nếu hành trang hết đậu.
    /// KHÔNG BAO GIỜ chủ động bỏ bãi giữa chừng khi đang up để chạy về nhà ăn đùi gà!
    pub fn handle_home_chores(
        &mut self,
        st: &mut SessionState,
        prof: &FarmProfile,
        world: &SharedWorld,
        nav: &mut Navigator,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) -> Option<&'static str> {
        let home_map = st.gender as u16 + 21;
        if st.map_id != home_map {
            self.home_entered_at_ms = 0;
            self.home_chore_started_at_ms = 0;
            self.home_chore_cooldown_until_ms = 0;
            self.chicken_pick_pending_until_ms = 0;
            self.chicken_pick_tries = 0;
            self.chicken_giveup_until_ms = 0;
            self.pea_upgrade_confirm_pending = false;
            self.pea_upgrade_confirm_sent_at_ms = 0;
            return None;
        }
        if self.home_entered_at_ms == 0 {
            self.home_entered_at_ms = now_ms;
        }
        self.observe_home_magic_tree(st);
        if st.task.task_id < 1 {
            return None;
        }
        let tree_menu_open = st.menu.as_ref().map(|m| m.is_magic_tree).unwrap_or(false);
        let upgrade_busy = (self.pea_upgrade_confirm_pending && now_ms - self.last_pea_upgrade_ms <= 6_500)
            || (self.pea_upgrade_confirm_sent_at_ms > 0 && now_ms - self.pea_upgrade_confirm_sent_at_ms < 3_000);
        if now_ms < self.home_chore_cooldown_until_ms && !tree_menu_open && !upgrade_busy {
            return None;
        }

        let chicken = st.items.iter().find(|i| matches!(i.template_id, 73 | 74 | 75)).cloned();
        let wait_chicken_finish = self.chicken_pick_pending_until_ms > 0
            && now_ms < self.chicken_pick_pending_until_ms
            && (st.hp < st.hp_max || st.mp < st.mp_max);
        let want_chicken = now_ms >= self.chicken_giveup_until_ms
            && chicken.is_some()
            && (st.hp < st.hp_max || st.mp < st.mp_max);
        let bag_beans = st.count_beans_in_bag(world);
        let can_accept_bean = st.bag.is_empty() || st.free_bag_slots() > 0 || (bag_beans > 0 && bag_beans < 10);
        let want_harvest = prof.auto_harvest_pea
            && st.magic_tree.present
            && st.magic_tree.curr_peas > 0
            && !st.magic_tree.is_update
            && (can_accept_bean || tree_menu_open)
            && now_ms >= self.pea_harvest_backoff_until_ms;
        let reserve_for_clan = !st.has_clan()
            && st.task.task_id >= 12
            && prof.profile_clan_mode.starts_with("auto_create_");
        let want_upgrade = st.magic_tree.present
            && should_upgrade_pea_lv2(
                prof.auto_upgrade_pea_lv2,
                st.magic_tree.level as i32,
                st.magic_tree.is_update,
                st.xu,
                now_ms,
                self.pea_upgrade_backoff_until_ms,
                reserve_for_clan,
            );
        let box_pea = if !st.has_bean_in_bag() && st.free_bag_slots() > 0 {
            st.box_items
                .iter()
                .flatten()
                .find(|it| world.item_type(it.template_id) == 6 && it.quantity > 0)
                .map(|it| it.index_ui)
        } else {
            None
        };

        if !want_chicken && !wait_chicken_finish && !want_harvest && !want_upgrade && box_pea.is_none() {
            let wait_ms = if st.hp <= 1 || st.mp <= 1 { 3_500 } else { 1_500 };
            let still_waiting_home_load = now_ms - self.home_entered_at_ms < wait_ms
                && (st.hp < st.hp_max || st.mp < st.mp_max || !st.magic_tree.present || st.magic_tree.level <= 0);
            if still_waiting_home_load {
                if nav.is_busy() {
                    nav.cancel();
                }
                return Some("Chờ tải Đùi gà & Cây đậu ở nhà...");
            }
            if tree_menu_open {
                st.menu = None;
            }
            self.home_chore_started_at_ms = 0;
            return None;
        }

        if self.home_chore_started_at_ms == 0 {
            self.home_chore_started_at_ms = now_ms;
        }
        if now_ms - self.home_chore_started_at_ms > 15_000 {
            if tree_menu_open {
                st.menu = None;
            }
            self.home_chore_started_at_ms = 0;
            self.pea_upgrade_confirm_pending = false;
            self.pea_upgrade_confirm_sent_at_ms = 0;
            self.chicken_pick_pending_until_ms = 0;
            self.home_chore_cooldown_until_ms = now_ms + 18_000;
            return None;
        }
        if nav.is_busy() {
            nav.cancel();
        }

        if let Some(ch) = chicken {
            if want_chicken {
                if st.cy <= 24 {
                    let fy = st
                        .map_grid
                        .as_ref()
                        .map(|g| g.find_floor_y(&st.tile_types, st.cx, 336))
                        .unwrap_or(336);
                    move_toward(st, st.cx, fy, 240, true, now_ms, &mut self.last_move_ms, out);
                    return Some("Đáp đất ở nhà ăn Đùi gà...");
                }
                let lres = self.home_loot.step_pick_item(
                    st, &ch, now_ms, false, false, 120, 550, 500, 6, 15_000, out,
                );
                if lres == crate::bot::loot_pick::LootStepResult::Picked {
                    self.chicken_pick_pending_until_ms = now_ms + 1_800;
                    self.chicken_pick_tries += 1;
                    if self.chicken_pick_tries >= 6 {
                        self.chicken_giveup_until_ms = now_ms + 15_000;
                        self.chicken_pick_tries = 0;
                    }
                }
                return Some("Đang ăn Đùi gà nướng ở nhà...");
            }
        }
        if wait_chicken_finish {
            return Some("Chờ Đùi gà nướng hồi máu/KI...");
        }

        if want_harvest || want_upgrade {
            self.step_magic_tree_action(st, want_harvest, want_upgrade, now_ms, out);
            return Some(if want_harvest {
                "Đang thu hoạch Đậu thần ở nhà..."
            } else {
                "Đang nâng Cây Đậu Thần lên Cấp 2..."
            });
        }

        if let Some(b_idx) = box_pea {
            if now_ms - self.last_box_withdraw_ms >= 1200 {
                self.last_box_withdraw_ms = now_ms;
                out.push(tx::get_item(0, b_idx));
            }
            return Some("Rút đậu từ rương nhà...");
        }
        Some("Đang hoàn tất việc ở nhà...")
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
        let home_map = st.gender as u16 + 21;
        if st.map_id == home_map {
            if self.need_home_recovery {
                self.finish_home_recovery(now_ms + 60_000);
            }
            self.empty_ki_since_ms = 0;
            return self.handle_home_chores(st, prof, world, nav, now_ms, out);
        }
        if st.is_die || st.hp <= 0 {
            self.empty_ki_since_ms = 0;
            if self.need_home_recovery {
                self.finish_home_recovery(0);
            }
            return None;
        }
        let in_boss_or_train = st.is_training_map() || matches!(st.map_id, 45 | 46 | 47);
        let has_bean = st.count_beans_in_bag(world) > 0;
        let has_atk_mp = has_any_offensive_skill_with_mp(st, prof, world);
        let can_ttnl = prof.auto_skill3 && st.gender == 2 && can_cast_ttnl_now(st, world);
        let hp_pct = st.hp_percent();
        if !self.need_home_recovery {
            if st.menu.is_some() || st.shop_open || nav.is_busy() || in_boss_or_train || st.task.task_id < 2 || has_atk_mp || has_bean || can_ttnl || hp_pct <= 25 {
                self.empty_ki_since_ms = 0;
                return None;
            }
            if self.empty_ki_since_ms == 0 {
                self.empty_ki_since_ms = now_ms;
            }
            if !should_recover_empty_ki_at_home(
                st.task.task_id as i32, st.map_id, home_map, in_boss_or_train,
                has_atk_mp, has_bean, can_ttnl, hp_pct,
                now_ms - self.empty_ki_since_ms, now_ms, self.home_recovery_cooldown_until_ms,
            ) {
                return None;
            }
            self.need_home_recovery = true;
            self.home_recovery_start_ms = now_ms;
        }
        let ki_refilled = st.mp_max > 0 && st.mp >= ((st.mp_max * 35) / 100).max(20);
        if has_bean || ki_refilled || now_ms - self.home_recovery_start_ms > 55_000 {
            if nav.target_map == Some(home_map) {
                nav.cancel();
            }
            self.finish_home_recovery(now_ms + 45_000);
            return None;
        }
        if nav.target_map != Some(home_map) {
            nav.goto(home_map, st.map_id);
        }
        Some("Hết KI không còn đậu -> về nhà ăn Đùi gà & thu đậu...")
    }

    fn finish_home_recovery(&mut self, cooldown_until_ms: i64) {
        self.need_home_recovery = false;
        self.empty_ki_since_ms = 0;
        self.home_recovery_start_ms = 0;
        self.home_arrived_at_ms = 0;
        if cooldown_until_ms > 0 {
            self.home_recovery_cooldown_until_ms = cooldown_until_ms;
        }
    }

    pub fn handle_wild_boss_dodge(
        &mut self,
        st: &mut SessionState,
        nav: &Navigator,
        _hold_pinned_zone: bool,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) -> Option<(String, bool)> {
        if nav.is_busy() {
            return None;
        }
        let boss = find_dangerous_wild_boss(st)?.clone();
        if (st.cx - boss.x).abs() <= 320 {
            let map_w = st.map_grid.as_ref().map(|g| g.pxw()).unwrap_or(1200);
            let safe_x = if boss.x > map_w / 2 { 96 } else { (map_w - 96).max(96) };
            let fy = st.map_grid.as_ref().map(|g| g.find_floor_y(&st.tile_types, safe_x, st.cy)).unwrap_or(st.cy);
            move_toward(st, safe_x, fy, 180, false, now_ms, &mut self.last_move_ms, out);
        }
        if st.task.task_id >= 2 {
            self.mark_boss_zone(st.map_id, st.zone_id, now_ms + 600_000);
            let want_sw = now_ms - self.last_boss_switch_ms >= 6000;
            if want_sw { self.last_boss_switch_ms = now_ms; }
            return Some((format!("Né {} -> đổi khu", boss.name), want_sw));
        }
        if (st.cx - boss.x).abs() <= 320 { return Some((format!("Tránh {}", boss.name), false)); }
        None
    }
}

pub fn is_safe_magic_tree_confirm_chat(chat: &str) -> bool {
    let f = fold_vi(chat);
    if f.is_empty() { return true; }
    if f.contains("ngoc") || f.contains("luong") || f.contains("nhanh") { return false; }
    f.contains("nangcap") || f.contains("caydau") || f.contains("dauthan")
}

pub fn pick_magic_tree_menu_option(
    options: &[String],
    want_harvest: bool,
    want_upgrade: bool,
    is_confirm_step: bool,
) -> Option<usize> {
    if !is_confirm_step && want_harvest {
        for (i, o) in options.iter().enumerate() {
            let f = fold_vi(o);
            if f.contains("ngoc") || f.contains("luong") || f.contains("nhanh") {
                continue;
            }
            if f.contains("thuhoach") {
                return Some(i);
            }
        }
    }
    if want_upgrade {
        for (i, o) in options.iter().enumerate() {
            let f = fold_vi(o);
            if f.is_empty() || f.contains("ngoc") || f.contains("luong") || f.contains("nhanh") {
                continue;
            }
            if is_confirm_step {
                if matches!(f.as_str(), "khong" | "huy" | "tuchoi" | "dong") || f.starts_with("khong") {
                    continue;
                }
                if f.contains("dongy")
                    || f.contains("xacnhan")
                    || f.contains("nangcap")
                    || f == "ok"
                    || f == "co"
                    || f.starts_with("co ")
                {
                    return Some(i);
                }
            } else if f.contains("nangcap") || f.contains("dongy") {
                return Some(i);
            }
        }
    }
    None
}

pub fn find_dangerous_wild_boss(st: &SessionState) -> Option<&OtherCharState> {
    if crate::bot::combat_helper::is_safe_town_or_npc_map(st.map_id) || matches!(st.map_id, 39..=41) {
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
            || fnm.contains("svirus")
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

#[allow(clippy::too_many_arguments)]
pub fn should_recover_empty_ki_at_home(
    task_id: i32,
    map_id: u16,
    home_map_id: u16,
    is_boss_or_training: bool,
    has_attack_mp: bool,
    has_bean_in_bag: bool,
    can_self_recover_ki: bool,
    hp_pct: i32,
    empty_ki_elapsed_ms: i64,
    now_ms: i64,
    cooldown_until_ms: i64,
) -> bool {
    if task_id < 2 || map_id == home_map_id || is_boss_or_training {
        return false;
    }
    if has_attack_mp || has_bean_in_bag || can_self_recover_ki || hp_pct <= 25 {
        return false;
    }
    if now_ms < cooldown_until_ms {
        return false;
    }
    empty_ki_elapsed_ms >= 3_500
}

fn has_enough_mp_for_meta(st: &SessionState, mana_use_type: i8, mana_use: i16) -> bool {
    let need = match mana_use_type {
        2 => 1,
        1 => (st.mp_max * mana_use as i64) / 100,
        _ => mana_use as i64,
    };
    st.mp >= need
}

fn has_any_offensive_skill_with_mp(st: &SessionState, prof: &FarmProfile, world: &SharedWorld) -> bool {
    if st.skill_ids.is_empty() {
        return true;
    }
    let Ok(meta) = world.meta.read() else { return true };
    let filter_slots = prof.attack_skill_mode.trim().eq_ignore_ascii_case("slots") && !prof.attack_skill_ids.is_empty();
    let (mut saw_sel, mut sel_ok, mut saw_any, mut any_ok) = (false, false, false, false);
    for sid in &st.skill_ids {
        let Some(sk) = meta.skills.get(sid) else { continue };
        let is_off = matches!(sk.skill_type, 1 | 4) || matches!(sk.template_id, 10 | 11);
        let is_sup = matches!(sk.template_id, 6 | 7 | 8 | 12 | 13 | 14 | 19 | 20 | 21 | 22 | 23);
        if !is_off || is_sup {
            continue;
        }
        saw_any = true;
        let ok = has_enough_mp_for_meta(st, sk.mana_use_type, sk.mana_use);
        if ok {
            any_ok = true;
        }
        if filter_slots && prof.attack_skill_ids.contains(&(sk.template_id as i32)) {
            saw_sel = true;
            if ok {
                sel_ok = true;
            }
        }
    }
    if saw_sel {
        return sel_ok;
    }
    !saw_any || any_ok
}

fn can_cast_ttnl_now(st: &SessionState, world: &SharedWorld) -> bool {
    let Ok(meta) = world.meta.read() else { return false };
    st.skill_ids.iter().filter_map(|sid| meta.skills.get(sid)).any(|sk| {
        sk.template_id == 8 && has_enough_mp_for_meta(st, sk.mana_use_type, sk.mana_use)
    })
}

pub fn should_upgrade_pea_lv2(
    enabled: bool,
    tree_level: i32,
    is_update: bool,
    gold: i64,
    now_ms: i64,
    backoff_until_ms: i64,
    reserve_gold_for_clan: bool,
) -> bool {
    let min_gold = if reserve_gold_for_clan { 15_000 } else { 5_000 };
    enabled && tree_level == 1 && !is_update && gold >= min_gold && now_ms >= backoff_until_ms
}
