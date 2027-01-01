use std::collections::{HashMap, HashSet};

use crate::bot::fsm::BotEvent;
use crate::bot::potential::should_keep_for_box;
use crate::bot::profile::FarmProfile;
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::SessionState;
use crate::text::fold_vi;
use crate::world::shared::SharedWorld;
use crate::world::xmap::move_toward;

pub const SAT_TRI_TUE: i32 = 343;

/// Mirror 1-1 `UpSmGroupAndDrop.cs`:
/// - Nhận lệnh đồng bộ `group_farm_sync` từ Go QLTK (map chung, khu chung, lượt cắm Vệ tinh).
/// - Tự cắm Vệ tinh duy trì đủ 1..3 cái trong map theo lượt danh sách.
/// - Auto vứt đồ rác theo ID (2 bước `useItem(1)` -> xác nhận `cmd -43` -> `useItem(2)`) với tốc độ `drop_speed_ms`.
#[derive(Default)]
pub struct GroupDropEngine {
    pub group_enabled: bool,
    pub group_map_id: i32,
    pub group_zone_id: i8,
    pub group_zone_pinned: bool,
    pub avoid_zones: Vec<i8>,
    pub sat_turn: bool,
    pub synced_sat_item_id: i32,
    pub synced_sat_target: i32,
    pub hold_quest: bool,
    full_zone_hits: u8,
    last_full_zone_ms: i64,
    pub pending_full_zone_evac: Option<(i32, i8)>,

    last_sat_use_ms: i64,
    sat_backoff_until_ms: i64,
    sat_last_attempt_bag_cnt: i32,
    sat_no_decrease_streak: u8,
    pending_sat_slot: Option<i8>,
    pending_sat_sent_ms: i64,
    last_sat_loc_map: i32,
    last_sat_loc_zone: i8,
    sat_loc_entered_ms: i64,
    last_sat_step_ms: i64,

    last_drop_done_ms: i64,
    pending_drop_slot: Option<i8>,
    pending_drop_tpl: i16,
    pending_drop_sent_ms: i64,
    drop_fail_counts: HashMap<(i8, i16), u8>,
    undroppable_slots: HashSet<(i8, i16)>,
}

impl GroupDropEngine {
    pub fn new() -> Self {
        Self {
            group_map_id: -1,
            group_zone_id: -1,
            synced_sat_item_id: SAT_TRI_TUE,
            synced_sat_target: 3,
            sat_last_attempt_bag_cnt: -1,
            last_sat_loc_map: -1,
            last_sat_loc_zone: -1,
            ..Default::default()
        }
    }

    pub fn apply_group_farm_sync(
        &mut self,
        enabled: bool,
        map_id: i32,
        zone_id: i8,
        sat_turn: bool,
        sat_item_id: i32,
        sat_target: i32,
        hold_quest: bool,
        zone_pinned: bool,
    ) {
        self.apply_group_farm_sync_ex(enabled, map_id, zone_id, sat_turn, sat_item_id, sat_target, hold_quest, zone_pinned, Vec::new());
    }

    #[allow(clippy::too_many_arguments)]
    pub fn apply_group_farm_sync_ex(
        &mut self,
        enabled: bool,
        map_id: i32,
        zone_id: i8,
        sat_turn: bool,
        sat_item_id: i32,
        sat_target: i32,
        hold_quest: bool,
        zone_pinned: bool,
        avoid_zones: Vec<i8>,
    ) {
        if self.group_zone_id != zone_id || self.group_map_id != map_id {
            self.full_zone_hits = 0;
            self.pending_full_zone_evac = None;
        }
        self.group_enabled = enabled;
        self.group_map_id = map_id;
        self.group_zone_id = zone_id;
        self.group_zone_pinned = enabled && zone_pinned;
        self.avoid_zones = if enabled { avoid_zones } else { Vec::new() };
        self.sat_turn = sat_turn;
        self.synced_sat_item_id = if sat_item_id > 0 { sat_item_id } else { SAT_TRI_TUE };
        self.synced_sat_target = sat_target.clamp(1, 3);
        self.hold_quest = enabled && hold_quest;
    }

    pub fn is_group_zone_pinned(&self, prof: &FarmProfile) -> bool {
        if self.group_enabled {
            self.group_zone_pinned
        } else {
            prof.farm_zone_id >= 0
        }
    }

    pub fn should_hold_quest_for_group(&self, task_id: i32) -> bool {
        self.group_enabled && self.hold_quest && task_id >= 3
    }

    pub fn resolve_power_hold_min_task(eff_map_id: i32, current_task_id: i32, allow_step_down: bool) -> i32 {
        if eff_map_id < 0 {
            return 14;
        }
        let mut req = crate::bot::daily_db::min_task_for_map(eff_map_id as u16);
        if current_task_id < req && allow_step_down {
            if let Some(sd) = crate::bot::daily_db::step_down_unlocked_group_map(eff_map_id as u16, current_task_id, |_| false) {
                req = crate::bot::daily_db::min_task_for_map(sd);
            }
        }
        req.max(3)
    }

    #[cfg(test)]
    pub fn should_hold_quest_for_group_full(
        &self,
        prof: &FarmProfile,
        task_id: i32,
        power: i64,
        has_clan: bool,
    ) -> bool {
        self.should_hold_quest_for_group_stats(prof, task_id, 0, power, has_clan, 0, 0, 0)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn should_hold_quest_for_group_stats(
        &self,
        prof: &FarmProfile,
        task_id: i32,
        task_index: i32,
        power: i64,
        has_clan: bool,
        hp_goc: i32,
        mp_goc: i32,
        sd_goc: i32,
    ) -> bool {
        if prof.is_windt_pipeline() && matches!(task_id, 17..=19) {
            let goal_pow = prof.effective_target_power();
            let stats_ready = prof.is_ready_for_bulon(power, hp_goc, mp_goc, sd_goc);
            // NV#19 completion awards +2,000,000 SM: once stats are ready and power >= goal_pow - 2M
            // (e.g. >= 13M for 15M milestone), release immediately to kill Akkuman/Tambourine/Drum + report!
            let ready_for_nv19_finish = stats_ready
                && goal_pow > 0
                && power >= (goal_pow - 2_000_000).max(6_000_000);
            if task_index >= 4 || (goal_pow > 0 && power >= goal_pow) || ready_for_nv19_finish {
                return false;
            }
        }
        if self.group_enabled {
            // QLTK da dong bo group_farm_sync (ke ca Clan Co-op Quest Sync map 27/32/36/30/34/38):
            // co hold_quest tu Go la SSOT duy nhat — cam local fallback dung group_map_id ghi de
            // HoldQuest=false thanh FARM cuop lai NV#13/NV#15!
            return self.should_hold_quest_for_group(task_id);
        }
        if prof.is_map12k_pipeline() {
            return task_id == 15 && task_index <= 1 && !prof.is_ready_for_bulon(power, hp_goc, mp_goc, sd_goc);
        }
        if prof.is_windt_pipeline() {
            return matches!(task_id, 17..=19) && task_index <= 3 && !prof.is_ready_for_bulon(power, hp_goc, mp_goc, sd_goc);
        }
        if prof.group_farm_target_power_enabled && prof.group_farm_target_power > 0 && power < prof.group_farm_target_power {
            if prof.group_farm_enabled && prof.group_by_clan && !has_clan {
                return false;
            }
            let allow_sd = prof.group_farm_enabled && !(prof.group_by_clan && !has_clan);
            let min_task = Self::resolve_power_hold_min_task(prof.farm_map_id, task_id, allow_sd);
            if task_id >= min_task {
                return true;
            }
        }
        false
    }

    pub fn effective_sat_item_id(&self, prof: &FarmProfile) -> i32 {
        if self.synced_sat_item_id > 0 && (self.group_enabled || self.sat_turn) {
            return self.synced_sat_item_id;
        }
        if prof.satellite_item_id > 0 {
            prof.satellite_item_id
        } else {
            SAT_TRI_TUE
        }
    }

    pub fn effective_sat_target(&self, prof: &FarmProfile) -> i32 {
        let raw = if self.group_enabled || self.sat_turn {
            self.synced_sat_target
        } else {
            prof.satellite_target_count
        };
        raw.clamp(1, 3)
    }

    pub fn is_satellite_turn_active(&self, prof: &FarmProfile) -> bool {
        if !prof.auto_satellite {
            return false;
        }
        if self.group_enabled || prof.group_farm_enabled {
            return self.sat_turn;
        }
        true
    }

    pub fn count_satellites_in_bag(st: &SessionState, sat_item_id: i32) -> i32 {
        if sat_item_id <= 0 {
            return 0;
        }
        st.bag
            .iter()
            .flatten()
            .filter(|it| it.template_id as i32 == sat_item_id && it.quantity > 0)
            .map(|it| it.quantity)
            .sum()
    }

    pub fn count_planted_satellites_in_map(st: &SessionState, world: &SharedWorld) -> i32 {
        st.items
            .iter()
            .filter(|im| matches!(im.template_id, 342..=345) || world.item_type(im.template_id) == 22)
            .count() as i32
    }

    fn try_step_away_from_nearby_satellite(
        &mut self,
        st: &mut SessionState,
        world: &SharedWorld,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) -> bool {
        let Some(near_x) = st
            .items
            .iter()
            .find(|im| {
                (matches!(im.template_id, 342..=345) || world.item_type(im.template_id) == 22)
                    && (st.cx - im.x).abs() <= 56
            })
            .map(|im| im.x)
        else {
            return false;
        };
        let pxw = st.map_grid.as_ref().map(|g| g.pxw()).unwrap_or(1000);
        let max_w = (pxw - 100).max(220);
        let dst_x = if near_x + 84 <= max_w { near_x + 84 } else { (near_x - 84).max(100) };
        let dst_y = st
            .map_grid
            .as_ref()
            .map(|g| g.find_floor_y(&st.tile_types, dst_x, st.cy))
            .unwrap_or(st.cy);
        let _ = move_toward(st, dst_x, dst_y, 96, true, now_ms, &mut self.last_sat_step_ms, out);
        true
    }

    pub fn on_server_notice(&mut self, text: &str, now_ms: i64) {
        let f = fold_vi(text);
        if let Some(pend_slot) = self.pending_drop_slot {
            if f.contains("khongthevut") || f.contains("khongvutduoc") || f.contains("khongthebo") {
                self.undroppable_slots.insert((pend_slot, self.pending_drop_tpl));
                self.pending_drop_slot = None;
                self.pending_drop_tpl = 0;
                self.last_drop_done_ms = now_ms;
            }
        }
        if self.group_enabled && !self.group_zone_pinned && self.group_map_id >= 0 && self.group_zone_id >= 0
            && (f.contains("khuvucdaday") || f.contains("khuvucday"))
        {
            self.full_zone_hits = if now_ms - self.last_full_zone_ms <= 20_000 { self.full_zone_hits.saturating_add(1) } else { 1 };
            self.last_full_zone_ms = now_ms;
            if self.full_zone_hits >= 2 {
                self.full_zone_hits = 0;
                self.pending_full_zone_evac = Some((self.group_map_id, self.group_zone_id));
            }
        }
        let sat_ctx = f.contains("vetinh")
            || (self.last_sat_use_ms > 0 && now_ms - self.last_sat_use_ms <= 4_000);
        if sat_ctx
            && (f.contains("toida")
                || f.contains("khongthe")
                || f.contains("nhieuqua")
                || f.contains("day")
                || f.contains("chiduoc")
                || f.contains("moikhu")
                || f.contains("dadu")
                || f.contains("quagan"))
        {
            self.sat_backoff_until_ms = self.sat_backoff_until_ms.max(now_ms + 30_000);
            self.sat_last_attempt_bag_cnt = -1;
            self.sat_no_decrease_streak = 0;
        }
    }

    pub fn tick_satellite(
        &mut self,
        st: &mut SessionState,
        prof: &FarmProfile,
        world: &SharedWorld,
        nav_busy: bool,
        has_pending_zone: bool,
        now_ms: i64,
        out: &mut Vec<Packet>,
        events: &mut Vec<BotEvent>,
    ) {
        if st.is_die || st.hp <= 0 || nav_busy || has_pending_zone {
            return;
        }
        let cur_map = st.map_id as i32;
        let cur_zone = st.zone_id;
        if cur_map != self.last_sat_loc_map || cur_zone != self.last_sat_loc_zone {
            self.last_sat_loc_map = cur_map;
            self.last_sat_loc_zone = cur_zone;
            self.sat_loc_entered_ms = now_ms;
            self.sat_last_attempt_bag_cnt = -1;
            self.sat_no_decrease_streak = 0;
        }

        // Xác nhận cmd -43 nếu server hỏi khi cắm Vệ tinh (item_action == 0)
        if let Some(pend_slot) = self.pending_sat_slot {
            if now_ms - self.pending_sat_sent_ms < 3500 {
                if let Some((act, wh, idx, _)) = st.pending_item_confirm.clone() {
                    if act == 0 && wh == 1 && idx == pend_slot {
                        st.pending_item_confirm = None;
                        self.pending_sat_slot = None;
                        self.last_sat_use_ms = now_ms;
                        out.push(tx::use_item(3, wh, idx, -1));
                    }
                }
                return;
            }
            self.pending_sat_slot = None;
        }

        let home_map = st.gender as u16 + 21;
        if st.map_id == home_map || st.is_training_map() || matches!(st.map_id, 45 | 46 | 47) {
            return;
        }
        if prof.group_farm_enabled {
            if !self.group_enabled
                || self.group_map_id < 0
                || self.group_zone_id < 0
                || cur_map != self.group_map_id
                || cur_zone != self.group_zone_id
            {
                return;
            }
        } else {
            let eff_solo_map = if prof.is_map12k_pipeline() && st.task.task_id >= 17 {
                prof.effective_post_quest_map_id() as i32
            } else {
                prof.farm_map_id
            };
            if eff_solo_map >= 0 && cur_map != eff_solo_map {
                return;
            }
            if prof.farm_zone_id >= 0 && cur_zone as i32 != prof.farm_zone_id {
                return;
            }
        }
        if now_ms - self.sat_loc_entered_ms < 3500 {
            return;
        }
        if st.menu.is_some() {
            return;
        }

        let sat_id = self.effective_sat_item_id(prof);
        let target = self.effective_sat_target(prof);
        let planted = Self::count_planted_satellites_in_map(st, world);
        let bag_cnt = Self::count_satellites_in_bag(st, sat_id);
        if !should_plant_satellite(
            prof.auto_satellite,
            self.is_satellite_turn_active(prof),
            planted,
            target,
            bag_cnt,
            now_ms,
            self.last_sat_use_ms,
            self.sat_backoff_until_ms,
        ) {
            return;
        }

        // Nếu 2 lần cắm liên tiếp không trừ số lượng Vệ tinh trong túi -> lùi 30s tránh spam!
        if self.sat_last_attempt_bag_cnt > 0 && self.last_sat_use_ms > 0 {
            if bag_cnt < self.sat_last_attempt_bag_cnt {
                self.sat_no_decrease_streak = 0;
                self.sat_last_attempt_bag_cnt = -1;
            } else {
                self.sat_no_decrease_streak = self.sat_no_decrease_streak.saturating_add(1);
                if self.sat_no_decrease_streak >= 2 {
                    self.sat_backoff_until_ms = now_ms + 30_000;
                    self.sat_no_decrease_streak = 0;
                    self.sat_last_attempt_bag_cnt = -1;
                    return;
                }
            }
        }

        if self.try_step_away_from_nearby_satellite(st, world, now_ms, out) {
            return;
        }
        if let Some(slot) = st
            .bag
            .iter()
            .flatten()
            .find(|it| it.template_id as i32 == sat_id && it.quantity > 0)
            .map(|it| it.index_ui)
        {
            self.last_sat_use_ms = now_ms;
            self.sat_last_attempt_bag_cnt = bag_cnt;
            self.pending_sat_slot = Some(slot);
            self.pending_sat_sent_ms = now_ms;
            out.push(tx::use_item(0, 1, slot, -1));
            events.push(BotEvent::QuestInfo(format!(
                "Cắm Vệ tinh #{} ({}/{}) tại map {} K{} (còn {})",
                sat_id,
                planted + 1,
                target,
                st.map_id,
                st.zone_id,
                bag_cnt - 1
            )));
        }
    }

    /// High-priority step-2 confirmation for pending auto-drop dialog (`cmd = -43`).
    /// Must run early in `BotFsm::tick` before nav/quest/combat early-returns so dialogs never hang.
    /// Mirrors `Panel.cs:9418`: `act != 0` -> `useItem(2, where, idx, -1)`, `act == 0` -> `useItem(3, where, idx, -1)`.
    pub fn tick_pending_drop_confirm(
        &mut self,
        st: &mut SessionState,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) -> bool {
        let Some(pend_slot) = self.pending_drop_slot else {
            return false;
        };
        if let Some((act, wh, idx, _)) = st.pending_item_confirm.clone() {
            if wh == 1 && idx == pend_slot {
                st.pending_item_confirm = None;
                self.pending_drop_slot = None;
                self.pending_drop_tpl = 0;
                self.last_drop_done_ms = now_ms;
                let confirm_type: i8 = if act != 0 { 2 } else { 3 };
                out.push(tx::use_item(confirm_type, wh, idx, -1));
                return true;
            }
        }
        if now_ms - self.pending_drop_sent_ms > 5_000 {
            let key = (pend_slot, self.pending_drop_tpl);
            let still_present = st.bag.iter().flatten().any(|it| it.index_ui == pend_slot && it.template_id == self.pending_drop_tpl);
            if still_present && self.pending_drop_tpl > 0 {
                let cnt = self.drop_fail_counts.entry(key).or_insert(0);
                *cnt = cnt.saturating_add(1);
                if *cnt >= 2 {
                    self.undroppable_slots.insert(key);
                }
            }
            self.pending_drop_slot = None;
            self.pending_drop_tpl = 0;
            self.last_drop_done_ms = now_ms;
        }
        false
    }

    pub fn tick_auto_drop(
        &mut self,
        st: &mut SessionState,
        prof: &FarmProfile,
        world: &SharedWorld,
        nav_busy: bool,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) {
        let drop_ids_active = prof.auto_drop_items && !prof.drop_item_ids.is_empty();
        if (!drop_ids_active && !prof.auto_drop_timed_disguise) || st.is_die || st.hp <= 0 || nav_busy {
            return;
        }

        if self.tick_pending_drop_confirm(st, now_ms, out) {
            return;
        }
        if self.pending_drop_slot.is_some() {
            return;
        }

        if st.menu.is_some() {
            return;
        }

        let delay_ms = clamp_drop_delay_ms(prof.drop_speed_ms);
        if now_ms - self.last_drop_done_ms < delay_ms {
            return;
        }

        let active_sat_id = if prof.auto_satellite {
            self.effective_sat_item_id(prof)
        } else {
            -1
        };

        for it in st.bag.iter().flatten() {
            if self.undroppable_slots.contains(&(it.index_ui, it.template_id)) {
                continue;
            }
            let item_type = world.item_type(it.template_id);
            let keep_box = should_keep_for_box(
                it,
                world,
                prof.keep_all_skh,
                &prof.keep_skh_sets,
                prof.min_keep_stars,
            );
            if should_drop_item(
                prof.auto_drop_items,
                &prof.drop_item_ids,
                it.template_id as i32,
                item_type,
                keep_box,
                active_sat_id,
            ) || crate::bot::accessory::should_drop_timed_disguise(prof, item_type, it)
            {
                self.pending_drop_slot = Some(it.index_ui);
                self.pending_drop_tpl = it.template_id;
                self.pending_drop_sent_ms = now_ms;
                out.push(tx::use_item(1, 1, it.index_ui, -1));
                return;
            }
        }
    }
}

pub fn should_plant_satellite(
    auto_sat: bool,
    has_turn: bool,
    planted: i32,
    target: i32,
    bag_cnt: i32,
    now_ms: i64,
    last_use_ms: i64,
    backoff_until_ms: i64,
) -> bool {
    if !auto_sat || !has_turn || bag_cnt <= 0 {
        return false;
    }
    let goal = target.clamp(1, 3);
    if planted >= goal || now_ms < backoff_until_ms {
        return false;
    }
    now_ms - last_use_ms >= 3500
}

pub fn is_protected_from_drop(template_id: i32, item_type: i8, keep_for_box: bool, active_sat_id: i32) -> bool {
    if keep_for_box || item_type == 6 || item_type == 23 || item_type == 24 || (14..=20).contains(&template_id) {
        return true;
    }
    if active_sat_id > 0 && template_id == active_sat_id {
        return true;
    }
    matches!(
        template_id,
        454 | 921 | 1884 | 457 | 521 | 1523 | 1524 | 211 | 212 | 193 | 194 | 77 | 861 | 1823 | 1825 | 1635
    )
}

pub fn should_drop_item(
    auto_drop_enabled: bool,
    drop_ids: &[i32],
    template_id: i32,
    _item_type: i8,
    _keep_for_box: bool,
    _active_sat_id: i32,
) -> bool {
    // User contract: "nhập ID vứt = vứt đi luôn" — never silently override explicit user drop IDs!
    if !auto_drop_enabled || drop_ids.is_empty() {
        return false;
    }
    drop_ids.contains(&template_id)
}

pub fn clamp_drop_delay_ms(configured_ms: i32) -> i64 {
    let v = if configured_ms <= 0 { 1000 } else { configured_ms };
    v.clamp(300, 60_000) as i64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::ItemSlot;

    #[test]
    fn drop_protection_and_two_step_confirm() {
        let world = SharedWorld::load(std::path::Path::new("nonexistent"));
        let mut prof = FarmProfile::default();
        prof.auto_drop_items = true;
        prof.drop_item_ids = vec![225, 457, 343];
        prof.drop_speed_ms = 1200;
        prof.auto_satellite = true;
        prof.satellite_item_id = 343;

        // Explicit user-entered drop IDs ALWAYS drop immediately ("nhập ID nào vứt thẳng ID đó")
        assert!(should_drop_item(true, &prof.drop_item_ids, 225, 14, false, 343));
        assert!(should_drop_item(true, &prof.drop_item_ids, 457, 27, false, 343));
        assert!(should_drop_item(true, &[18, 19, 20, 225], 19, 12, false, 343));
        assert!(should_drop_item(true, &[18, 19, 20, 225], 20, 12, false, 343));
        assert!(!should_drop_item(true, &[18, 19, 20, 225], 17, 12, false, 343));
        assert!(!should_drop_item(false, &[18, 19, 20, 225], 19, 12, false, 343));
        assert_eq!(clamp_drop_delay_ms(50), 300);

        let mut eng = GroupDropEngine::new();
        let mut st = SessionState::default();
        st.hp = 100;
        st.bag = vec![Some(ItemSlot {
            index_ui: 2,
            template_id: 225,
            quantity: 1,
            options: Vec::new(),
        })];

        let mut out = Vec::new();
        eng.tick_auto_drop(&mut st, &prof, &world, false, 5000, &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].cmd, -43);
        assert_eq!(out[0].data[0], 1); // type=1 request drop

        // Server sends -43 confirm -> step 2 confirms with type=2
        st.pending_item_confirm = Some((1, 1, 2, "Vứt vật phẩm?".into()));
        out.clear();
        eng.tick_auto_drop(&mut st, &prof, &world, false, 5200, &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].cmd, -43);
        assert_eq!(out[0].data[0], 2); // type=2 confirm drop
    }

    #[test]
    fn auto_drop_timed_disguise_drops_expiring_keeps_permanent_and_selected() {
        let world = SharedWorld::load(std::path::Path::new("nonexistent"));
        if let Ok(mut m) = world.meta.write() {
            for (id, name) in [(1992i16, "Cải trang Xuka"), (2099, "Cải Trang công chúa quỷ")] {
                m.items.insert(id, crate::world::shared::ItemTemplateMeta {
                    id, item_type: 5, gender: 3, name: name.into(), str_require: 0,
                });
            }
        }
        let mut prof = FarmProfile::default();
        prof.auto_drop_items = false;
        prof.auto_drop_timed_disguise = true;
        prof.auto_equip_accessories = true;
        prof.equip_accessory_ids = vec![2099];

        let mut eng = GroupDropEngine::new();
        let mut st = SessionState::default();
        st.hp = 500;
        st.bag = vec![
            // Permanent disguise -> MUST KEEP
            Some(ItemSlot { index_ui: 0, template_id: 1992, quantity: 1, options: vec![] }),
            // Timed disguise selected in equip_accessory_ids -> MUST KEEP
            Some(ItemSlot { index_ui: 1, template_id: 2099, quantity: 1, options: vec![crate::state::ItemOption { id: 93, param: 30 }] }),
            // Timed unselected disguise -> MUST DROP
            Some(ItemSlot { index_ui: 2, template_id: 1992, quantity: 1, options: vec![crate::state::ItemOption { id: 93, param: 7 }] }),
        ];
        let mut out = Vec::new();
        eng.tick_auto_drop(&mut st, &prof, &world, false, 5000, &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!((out[0].cmd, out[0].data[0], out[0].data[1], out[0].data[2]), (-43, 1, 1, 2));
    }

    #[test]
    fn satellite_plants_up_to_target_only_on_turn() {
        assert!(should_plant_satellite(true, true, 2, 3, 1, 5000, 1000, 0));
        assert!(!should_plant_satellite(true, true, 3, 3, 1, 5000, 1000, 0));
        assert!(!should_plant_satellite(true, false, 0, 3, 4, 5000, 1000, 0));
        assert!(!should_plant_satellite(true, true, 0, 3, 0, 5000, 1000, 0));
        let mut gd = GroupDropEngine::new();
        gd.apply_group_farm_sync(true, 37, 9, false, 343, 3, true, true);
        assert!(gd.should_hold_quest_for_group(14));
        assert!(!gd.should_hold_quest_for_group(2));
        gd.apply_group_farm_sync(true, 37, 9, false, 343, 3, false, false);
        assert!(!gd.should_hold_quest_for_group(14));

        // Local milestone power hold: holds once unlocked (NV#14 for M37) until power >= target, never blocks NV#12/13 or pre-clan
        let mut prof = FarmProfile::default();
        prof.farm_map_id = 37;
        prof.group_farm_enabled = true;
        prof.group_by_clan = true;
        prof.group_farm_target_power_enabled = true;
        prof.group_farm_target_power = 5_000_000;
        let gd_local = GroupDropEngine::new();
        assert!(gd_local.should_hold_quest_for_group_full(&prof, 14, 2_000_000, true));
        assert!(!gd_local.should_hold_quest_for_group_full(&prof, 14, 5_100_000, true));
        assert!(!gd_local.should_hold_quest_for_group_full(&prof, 12, 500_000, false));
        assert!(!gd_local.should_hold_quest_for_group_full(&prof, 13, 800_000, true));

        // Pass 18 regression: Clan Co-op Quest Sync sends group_farm_sync(enabled=true, map=32/36, hold_quest=false)
        // for NV#13 while GroupFarmTargetPowerEnabled=true -> client MUST honor Go's hold_quest=false (no FARM hijack)!
        let mut gd_coop = GroupDropEngine::new();
        gd_coop.apply_group_farm_sync(true, 32, 11, false, 343, 3, false, false);
        assert!(!gd_coop.should_hold_quest_for_group_full(&prof, 13, 500_000, true));
        gd_coop.apply_group_farm_sync(true, 36, 11, false, 343, 3, false, false);
        assert!(!gd_coop.should_hold_quest_for_group_full(&prof, 13, 600_000, true));
        gd_coop.apply_group_farm_sync(true, 37, 11, false, 343, 3, true, false);
        assert!(gd_coop.should_hold_quest_for_group_full(&prof, 14, 2_000_000, true));
        gd_coop.apply_group_farm_sync(true, 37, 11, false, 343, 3, false, false);
        assert!(!gd_coop.should_hold_quest_for_group_full(&prof, 14, 2_000_000, true));

        // Satellite no-decrease streak backoff (prevents 3s spam when server rejects planting)
        let world = SharedWorld::load(std::path::Path::new("nonexistent"));
        let mut sprof = FarmProfile::default();
        sprof.auto_satellite = true;
        sprof.farm_map_id = 37;
        sprof.farm_zone_id = 9;
        sprof.satellite_item_id = 343;
        sprof.satellite_target_count = 3;
        let mut st = SessionState::default();
        st.hp = 100;
        st.map_id = 37;
        st.zone_id = 9;
        st.bag = vec![Some(ItemSlot { index_ui: 0, template_id: 343, quantity: 6, options: Vec::new() })];
        let mut eng = GroupDropEngine::new();
        let (mut out, mut ev) = (Vec::new(), Vec::new());
        eng.tick_satellite(&mut st, &sprof, &world, false, false, 1_000, &mut out, &mut ev); // enters map 37 K9
        eng.tick_satellite(&mut st, &sprof, &world, false, false, 5_000, &mut out, &mut ev); // attempt 1
        assert_eq!(out.len(), 1);
        eng.tick_satellite(&mut st, &sprof, &world, false, false, 7_500, &mut out, &mut ev); // < 3.5s pending guard -> no double-plant!
        assert_eq!(out.len(), 1);
        eng.tick_satellite(&mut st, &sprof, &world, false, false, 8_600, &mut out, &mut ev); // attempt 2 (bag still 6)
        assert_eq!(out.len(), 2);
        eng.tick_satellite(&mut st, &sprof, &world, false, false, 12_200, &mut out, &mut ev); // streak=2 -> 30s backoff!
        assert_eq!(out.len(), 2);
        eng.on_server_notice("Mỗi khu chỉ được đặt tối đa 2 cái", 9_500);
        assert!(eng.sat_backoff_until_ms >= 39_500);

        // Win DT regression: NEVER hold NV#19 once power >= milestone target (15M) or on NV#19.4 NPC report
        let mut wprof = FarmProfile::default();
        wprof.milestone_mode = "windt_nv17".into();
        wprof.target_task_id = 20;
        wprof.target_power = 15_000_000;
        wprof.target_hp = 20_000;
        wprof.target_ki = 10_000;
        wprof.target_sd = 300;
        let mut gd_w = GroupDropEngine::new();
        gd_w.apply_group_farm_sync(true, 19, 101, false, 343, 3, true, true);
        assert!(gd_w.should_hold_quest_for_group_stats(&wprof, 19, 2, 11_000_000, true, 20_000, 8_000, 300));
        assert!(gd_w.should_hold_quest_for_group_stats(&wprof, 19, 2, 12_500_000, true, 20_000, 10_000, 300));
        // Ready stats + >= 13M (goal 15M - 2M NV#19 reward) releases immediately to finish NV#19 -> 15M DONE!
        assert!(!gd_w.should_hold_quest_for_group_stats(&wprof, 19, 2, 13_200_000, true, 20_000, 10_000, 300));
        assert!(!gd_w.should_hold_quest_for_group_stats(&wprof, 19, 2, 15_200_000, true, 20_000, 8_000, 300));
        assert!(!gd_w.should_hold_quest_for_group_stats(&wprof, 19, 4, 11_000_000, true, 20_000, 8_000, 300));
    }
}
