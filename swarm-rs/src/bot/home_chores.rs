//! Home Map recovery & chores (`handle_home_chores_ex`) for `SurvivalEngine`:
//! 1) Reset visit state cleanly on leave-home, `map_seq` change (respawn at home), and reconnect.
//! 2) Priority #1: Eat free Home Chicken Leg (`73/74/75`) BEFORE beans, Magic Tree, or TTNL,
//!    using TeaMobi ground-truth pickup bounds (`GameScr.cs:4328`: `dx <= 40 && dy < 40`, floor-safe
//!    target Y for elevated tables like Nhà Gohan), strict 2-tick `char_move -> pick_item` separation,
//!    and one-shot `finish_load_map (-39)` coordinate resync if picks stall.
//! 3) Priority #2: Harvest Magic Tree / upgrade Lv2 / withdraw box bean.
//! 4) Priority #3 (fallback ONLY when no chicken leg exists on home map and HP/KI is still low):
//!    Xayda TTNL right at Home (always sends `skill_not_focus(3)` on finish/timeout/exit),
//!    Namek Trị thương, or bag Magic Bean — so no account ever walks out of Home at `HP = 1`!

use crate::bot::profile::FarmProfile;
use crate::bot::skill3::{Skill3Engine, SKILL_TRI_THUONG, SKILL_TTNL, TTNL_MAX_DURATION_MS, TTNL_TICK_INTERVAL_MS};
use crate::bot::survival::SurvivalEngine;
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::{ItemMapState, SessionState};
use crate::world::shared::SharedWorld;
use crate::world::xmap::{move_toward, Navigator};

/// Ground-truth TeaMobi v250 pickup range (`GameScr.cs:4328`: `dx <= 40 && dy < 40`).
pub const HOME_CHICKEN_PICK_DX: i16 = 38;
pub const HOME_CHICKEN_PICK_DY: i16 = 38;
pub const HOME_CHICKEN_FLOOR_SNAP_TOL: i16 = 36;
pub const HOME_CHICKEN_RESYNC_MS: i64 = 8_000;
pub const HOME_CHORE_TIMEOUT_MS: i64 = 25_000;

/// Compute safe stand Y for home chicken leg: prefer floor Y when within TeaMobi's `< 40px`
/// vertical pick range (`<= 36px`) so elevated table drops (Nhà Gohan) never trigger air RESET_POINT.
pub fn compute_home_chicken_stand_y(item_y: i16, floor_y: i16) -> i16 {
    if floor_y > 0 && (floor_y - item_y).abs() <= HOME_CHICKEN_FLOOR_SNAP_TOL {
        floor_y
    } else {
        item_y
    }
}

pub fn is_in_home_chicken_range(cx: i16, cy: i16, item_x: i16, item_y: i16) -> bool {
    (cx - item_x).abs() <= HOME_CHICKEN_PICK_DX && (cy - item_y).abs() <= HOME_CHICKEN_PICK_DY
}

pub fn should_eat_home_chicken(st: &SessionState, has_chicken: bool) -> bool {
    if !has_chicken || st.task.task_id < 1 {
        return false;
    }
    let need_hp = st.hp <= 1 || (st.hp_max > 0 && st.hp < st.hp_max);
    let need_mp = st.mp_max > 0 && st.mp < st.mp_max;
    let need_stamina = st.max_stamina > 0 && st.stamina < st.max_stamina;
    need_hp || need_mp || need_stamina
}

impl SurvivalEngine {
    /// Reset all per-visit Home Map state (must run when leaving Home, re-entering Home via new `map_seq`, or reconnecting).
    pub fn reset_home_visit_state(&mut self, st_opt: Option<&mut SessionState>, out: &mut Vec<Packet>) {
        if self.home_ttnl_charging {
            if let Some(st) = st_opt {
                if !st.is_die && st.hp > 0 && st.in_world() {
                    out.push(tx::skill_not_focus(3));
                }
                st.is_charge = false;
            }
            self.home_ttnl_charging = false;
        }
        self.home_entered_at_ms = 0;
        self.home_entered_seq = 0;
        self.home_chore_started_at_ms = 0;
        self.home_chore_cooldown_until_ms = 0;
        self.chicken_pick_pending_until_ms = 0;
        self.chicken_pick_tries = 0;
        self.chicken_giveup_until_ms = 0;
        self.chicken_last_move_ms = 0;
        self.chicken_last_pick_ms = 0;
        self.chicken_resynced = false;
        self.pea_upgrade_confirm_pending = false;
        self.pea_upgrade_confirm_sent_at_ms = 0;
        self.home_ttnl_started_ms = 0;
        self.home_ttnl_start_hp = 0;
        self.home_ttnl_start_mp = 0;
        self.home_ttnl_last_tick_ms = 0;
        self.home_ttnl_done_until_ms = 0;
        self.home_heal_last_ms = 0;
        self.home_loot.clear();
    }

    /// Backwards-compatible wrapper (`has_bat_tu = false`) used by existing callers & unit tests.
    pub fn handle_home_chores(
        &mut self,
        st: &mut SessionState,
        prof: &FarmProfile,
        world: &SharedWorld,
        nav: &mut Navigator,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) -> Option<&'static str> {
        self.handle_home_chores_ex(st, prof, world, nav, false, now_ms, out)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn handle_home_chores_ex(
        &mut self,
        st: &mut SessionState,
        prof: &FarmProfile,
        world: &SharedWorld,
        nav: &mut Navigator,
        has_bat_tu: bool,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) -> Option<&'static str> {
        let home_map = st.gender as u16 + 21;
        if st.map_id != home_map {
            self.reset_home_visit_state(Some(st), out);
            return None;
        }
        // Detect fresh Home visit OR re-entry (e.g. respawn after death while home_entered_at_ms held old session value).
        let reentered = self.home_entered_at_ms == 0
            || (st.map_seq > 0 && self.home_entered_seq != st.map_seq);
        if reentered {
            self.reset_home_visit_state(Some(st), out);
            self.home_entered_at_ms = now_ms;
            self.home_entered_seq = st.map_seq;
        }
        let target_pea_lvl = crate::bot::magic_tree::effective_pea_upgrade_target_level(prof);
        self.observe_home_magic_tree(st, target_pea_lvl, now_ms);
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
        let need_hp_mp = st.hp <= 1
            || (st.hp_max > 0 && st.hp < st.hp_max)
            || (st.mp_max > 0 && st.mp < st.mp_max);
        let wait_chicken_finish = self.chicken_pick_pending_until_ms > 0
            && now_ms < self.chicken_pick_pending_until_ms
            && need_hp_mp;
        let want_chicken = now_ms >= self.chicken_giveup_until_ms
            && should_eat_home_chicken(st, chicken.is_some());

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
            && crate::bot::magic_tree::should_upgrade_pea_to_level(
                target_pea_lvl,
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

        // Initial wait window on fresh Home entry BEFORE concluding chicken/tree is absent or spending beans/TTNL.
        let wait_ms = if st.hp <= 1 || st.mp <= 1 { 3_500 } else { 1_500 };
        let still_waiting_home_load = !want_chicken
            && !wait_chicken_finish
            && !want_harvest
            && !want_upgrade
            && box_pea.is_none()
            && now_ms - self.home_entered_at_ms < wait_ms
            && (need_hp_mp || !st.magic_tree.present || st.magic_tree.level <= 0);
        if still_waiting_home_load {
            if nav.is_busy() {
                nav.cancel();
            }
            return Some("Chờ tải Đùi gà & Cây đậu ở nhà...");
        }

        // Fallback Home Recovery ONLY when chicken leg is absent/already eaten and HP/KI is still low.
        let need_hp_fallback = !has_bat_tu && (st.hp <= 1 || (st.hp_max > 0 && st.hp_percent() < 75));
        let need_mp_fallback = st.mp_max > 0 && st.mp_percent() < 50;
        let need_fallback = !want_chicken && !wait_chicken_finish && (need_hp_fallback || need_mp_fallback);
        let can_home_ttnl = self.home_ttnl_charging
            || (need_fallback
                && prof.auto_skill3
                && st.gender == 2
                && now_ms >= self.home_ttnl_done_until_ms
                && Self::is_home_skill3_ready(st, world, SKILL_TTNL, now_ms));
        let can_home_nm_heal = need_fallback
            && prof.auto_skill3
            && st.gender == 1
            && Self::is_home_skill3_ready(st, world, SKILL_TRI_THUONG, now_ms);
        let want_fallback_bean = need_fallback
            && !can_home_ttnl
            && !can_home_nm_heal
            && st.has_bean_in_bag()
            && (st.hp <= 1
                || st.hp_percent() <= prof.auto_bean_hp.max(30)
                || st.mp_percent() <= prof.auto_bean_mp.max(20));

        if !want_chicken
            && !wait_chicken_finish
            && !want_harvest
            && !want_upgrade
            && box_pea.is_none()
            && !can_home_ttnl
            && !can_home_nm_heal
            && !want_fallback_bean
        {
            if tree_menu_open {
                st.menu = None;
            }
            self.home_chore_started_at_ms = 0;
            return None;
        }

        if self.home_chore_started_at_ms == 0 {
            self.home_chore_started_at_ms = now_ms;
        }
        let max_chore_ms = if want_chicken && st.hp <= 1 { 35_000 } else { HOME_CHORE_TIMEOUT_MS };
        if now_ms - self.home_chore_started_at_ms > max_chore_ms {
            if self.home_ttnl_charging {
                out.push(tx::skill_not_focus(3));
                st.is_charge = false;
                self.home_ttnl_charging = false;
            }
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

        // Priority #1: Eat free Home Chicken Leg (73/74/75) BEFORE beans/tree/TTNL!
        if let Some(ch) = chicken {
            if want_chicken {
                return Some(self.step_eat_home_chicken(st, &ch, now_ms, out));
            }
        }
        if wait_chicken_finish {
            return Some("Chờ Đùi gà nướng hồi máu/KI...");
        }

        // Priority #2: Magic Tree harvest & Lv2 upgrade
        if want_harvest || want_upgrade {
            self.step_magic_tree_action(st, want_harvest, want_upgrade, now_ms, out);
            return Some(if want_harvest {
                "Đang thu hoạch Đậu thần ở nhà..."
            } else {
                crate::bot::magic_tree::upgrade_status_label(st.magic_tree.level as i32, target_pea_lvl)
            });
        }

        // Priority #3: Withdraw Magic Bean from Home Box
        if let Some(b_idx) = box_pea {
            if now_ms - self.last_box_withdraw_ms >= 1_200 {
                self.last_box_withdraw_ms = now_ms;
                out.push(tx::get_item(0, b_idx));
            }
            return Some("Rút đậu từ rương nhà...");
        }

        // Priority #4: Fallback recovery when no chicken leg exists on home map (TTNL / Trị thương / Bean)
        if can_home_ttnl {
            return self.step_home_ttnl(st, now_ms, out);
        }
        if can_home_nm_heal {
            return Some(self.step_home_namek_heal(st, now_ms, out));
        }
        if want_fallback_bean {
            let prev_ts = self.last_bean_use_ms;
            self.try_eat_bean(st, prof, world, has_bat_tu, now_ms, out);
            if self.last_bean_use_ms != prev_ts || st.hp <= 1 {
                return Some("Ăn Đậu thần hồi phục ở nhà...");
            }
            return None;
        }
        Some("Đang hoàn tất việc ở nhà...")
    }

    fn step_eat_home_chicken(
        &mut self,
        st: &mut SessionState,
        ch: &ItemMapState,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) -> &'static str {
        if self.home_ttnl_charging {
            out.push(tx::skill_not_focus(3));
            st.is_charge = false;
            self.home_ttnl_charging = false;
        }
        if st.cy <= 24 {
            let fy = st
                .map_grid
                .as_ref()
                .map(|g| g.find_floor_y(&st.tile_types, st.cx, 336))
                .unwrap_or(336);
            move_toward(st, st.cx, fy, 240, true, now_ms, &mut self.last_move_ms, out);
            self.chicken_last_move_ms = now_ms;
            return "Đáp đất ở nhà ăn Đùi gà...";
        }

        let floor_y = st
            .map_grid
            .as_ref()
            .map(|g| g.find_floor_y(&st.tile_types, ch.x, ch.y))
            .unwrap_or(ch.y);
        let stand_y = compute_home_chicken_stand_y(ch.y, floor_y);
        let in_range = is_in_home_chicken_range(st.cx, st.cy, ch.x, ch.y);

        // Tick N: Move ONLY (strict 2-tick separation — never emit char_move + pick_item in same tick!)
        if !in_range {
            if !self.chicken_resynced && now_ms - self.home_entered_at_ms >= HOME_CHICKEN_RESYNC_MS {
                self.chicken_resynced = true;
                self.chicken_last_move_ms = now_ms;
                out.push(tx::finish_load_map());
                return "Đồng bộ lại tọa độ nhà để ăn Đùi gà...";
            }
            let _ = move_toward(st, ch.x, stand_y, 120, true, now_ms, &mut self.last_move_ms, out);
            self.chicken_last_move_ms = now_ms;
            return "Đang ăn Đùi gà nướng ở nhà...";
        }

        // Wait >= 100ms after move / >= 400ms after RESET_POINT before sending pick_item
        let rp_settling = st.last_reset_point_ms > 0 && now_ms - st.last_reset_point_ms < 400;
        let move_settling = self.chicken_last_move_ms > 0 && now_ms - self.chicken_last_move_ms < 100;
        if rp_settling || move_settling {
            return "Đang ăn Đùi gà nướng ở nhà...";
        }
        if self.chicken_last_pick_ms > 0 && now_ms - self.chicken_last_pick_ms < 550 {
            return "Đang ăn Đùi gà nướng ở nhà...";
        }

        // If 3 consecutive pick_item attempts didn't consume chicken, resync once & align exact (ch.x, ch.y)
        if self.chicken_pick_tries == 3 && !self.chicken_resynced {
            self.chicken_resynced = true;
            self.chicken_last_move_ms = now_ms;
            out.push(tx::finish_load_map());
            if st.cx != ch.x || st.cy != ch.y {
                let _ = move_toward(st, ch.x, ch.y, 120, true, now_ms, &mut self.last_move_ms, out);
            }
            return "Đồng bộ lại vị trí ăn Đùi gà...";
        }

        // Tick N+1: Pick ONLY (`cmd = -20`)
        self.chicken_last_pick_ms = now_ms;
        self.chicken_pick_pending_until_ms = now_ms + 1_800;
        self.chicken_pick_tries += 1;
        if self.chicken_pick_tries >= 6 {
            self.chicken_giveup_until_ms = now_ms + 15_000;
            self.chicken_pick_tries = 0;
        }
        st.pick_tx = st.pick_tx.saturating_add(1);
        out.push(tx::pick_item(ch.item_map_id));
        "Đang ăn Đùi gà nướng ở nhà..."
    }

    fn is_home_skill3_ready(st: &SessionState, world: &SharedWorld, tpl_id: i8, now_ms: i64) -> bool {
        let Some(sk) = Skill3Engine::find_learned_skill(st, world, tpl_id) else {
            return false;
        };
        let need_mp = match sk.mana_use_type {
            2 => 1,
            1 => (st.mp_max * sk.mana_use as i64) / 100,
            _ => sk.mana_use as i64,
        };
        if st.mp < need_mp {
            return false;
        }
        let last = st.skill_last_use_ms.get(&(tpl_id as i16)).copied().unwrap_or(0);
        let eff_cd = (sk.cooldown_ms as i64 + 400).max(1_500);
        last == 0 || now_ms - last >= eff_cd
    }

    fn step_home_ttnl(&mut self, st: &mut SessionState, now_ms: i64, out: &mut Vec<Packet>) -> Option<&'static str> {
        if self.home_ttnl_charging {
            let elapsed = now_ms - self.home_ttnl_started_ms;
            let server_stopped = !st.is_charge && elapsed >= 450;
            let stalled = elapsed >= 2_800 && st.hp <= self.home_ttnl_start_hp && st.mp <= self.home_ttnl_start_mp;
            let recovered = st.hp_max > 0 && st.mp_max > 0 && st.hp_percent() >= 90 && st.mp_percent() >= 90;
            if server_stopped || stalled || recovered || elapsed >= TTNL_MAX_DURATION_MS {
                if st.is_charge || !server_stopped {
                    out.push(tx::skill_not_focus(3));
                }
                st.is_charge = false;
                self.home_ttnl_charging = false;
                self.home_ttnl_done_until_ms = now_ms + 8_000;
                return None;
            }
            if now_ms - self.home_ttnl_last_tick_ms >= TTNL_TICK_INTERVAL_MS {
                self.home_ttnl_last_tick_ms = now_ms;
                out.push(tx::skill_not_focus(2));
            }
            return Some("Nạp TTNL hồi đầy máu/KI ở nhà...");
        }

        if st.selected_skill_tpl != SKILL_TTNL as i16 {
            st.selected_skill_tpl = SKILL_TTNL as i16;
            out.push(tx::select_skill(SKILL_TTNL as i16));
        }
        out.push(tx::skill_not_focus(1));
        st.skill_last_use_ms.insert(SKILL_TTNL as i16, now_ms);
        st.is_charge = true;
        self.home_ttnl_charging = true;
        self.home_ttnl_started_ms = now_ms;
        self.home_ttnl_start_hp = st.hp;
        self.home_ttnl_start_mp = st.mp;
        self.home_ttnl_last_tick_ms = now_ms;
        Some("Nạp TTNL hồi đầy máu/KI ở nhà...")
    }

    fn step_home_namek_heal(&mut self, st: &mut SessionState, now_ms: i64, out: &mut Vec<Packet>) -> &'static str {
        if st.selected_skill_tpl != SKILL_TRI_THUONG as i16 {
            st.selected_skill_tpl = SKILL_TRI_THUONG as i16;
            out.push(tx::select_skill(SKILL_TRI_THUONG as i16));
            self.home_heal_last_ms = now_ms;
            return "Namek tự buff Trị thương ở nhà...";
        }
        if now_ms - self.home_heal_last_ms >= 500 {
            self.home_heal_last_ms = now_ms;
            st.skill_last_use_ms.insert(SKILL_TRI_THUONG as i16, now_ms);
            out.push(tx::self_heal_char(st.char_id));
        }
        "Namek tự buff Trị thương ở nhà..."
    }
}
