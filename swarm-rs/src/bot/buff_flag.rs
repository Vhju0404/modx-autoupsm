use std::collections::HashMap;

use crate::bot::profile::FarmProfile;
use crate::bot::survival::SurvivalEngine;
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::SessionState;
use crate::text::fold_vi;
use crate::world::graph::MapGraph;
use crate::world::xmap::{move_toward, Navigator};

pub const TDLT_TRAVEL_TIMEOUT_MS: i64 = 60_000;
pub const TDLT_SHOP_TIMEOUT_MS: i64 = 22_000;
pub const FLAG_DEATH_WINDOW_MS: i64 = 180_000;
pub const FLAG_DEATH_LIMIT: usize = 5;
pub const FLAG_PAUSE_AFTER_DEATHS_MS: i64 = 600_000;

impl SurvivalEngine {
    /// Blacklist a zone for 5m after 2 consecutive deaths in the same field `(map_id, zone_id)` within 120s
    /// (protects against Black-Flag PKers or Super-Mobs camping K0 when wild-boss scan doesn't match).
    pub fn record_zone_death_and_check_blacklist(
        &mut self,
        map_id: u16,
        zone_id: i8,
        home_map: u16,
        now_ms: i64,
    ) -> Option<String> {
        if zone_id < 0
            || map_id == home_map
            || matches!(map_id, 39..=41 | 45..=47)
            || crate::bot::combat_helper::is_safe_town_or_npc_map(map_id)
        {
            return None;
        }
        let key = (map_id, zone_id);
        if self.last_zone_death_key == key && now_ms - self.last_zone_death_ms <= 120_000 {
            self.zone_death_streak = self.zone_death_streak.saturating_add(1);
        } else {
            self.last_zone_death_key = key;
            self.zone_death_streak = 1;
        }
        self.last_zone_death_ms = now_ms;
        if self.zone_death_streak >= 2 {
            self.zone_death_streak = 0;
            self.mark_boss_zone(map_id, zone_id, now_ms + 300_000);
            return Some(format!("Bị hạ liên tiếp 2 lần tại M{} K{} -> khóa khu 5p", map_id, zone_id));
        }
        None
    }
    pub fn set_manual_flag(&mut self, flag_type: i8) {
        self.manual_flag_override = Some(flag_type.clamp(0, 8));
        self.last_flag_req_ms = 0;
        self.flag_pause_until_ms = 0;
        self.flag_death_times.clear();
    }

    pub fn is_village_shop_unlocked(task_id: i32, task_index: i32) -> bool {
        task_id > 7 || (task_id == 7 && task_index > 1)
    }

    pub fn should_backoff_tdlt_buy(
        bag_tdlt_minutes: i32,
        buy_attempts: u32,
        shop_expired: bool,
        travel_expired: bool,
    ) -> bool {
        bag_tdlt_minutes <= 0 && (buy_attempts >= 2 || shop_expired || travel_expired)
    }

    pub fn abort_timed_out_tdlt_travel(
        &mut self,
        st: &mut SessionState,
        nav: &mut Navigator,
        now_ms: i64,
    ) -> Option<String> {
        if self.tdlt_travel_started_ms <= 0
            || self.tdlt_arrived_shop_ms > 0
            || now_ms - self.tdlt_travel_started_ms <= TDLT_TRAVEL_TIMEOUT_MS
        {
            return None;
        }
        if nav.target_map == Some(self.tdlt_shop_map_id) {
            nav.cancel();
        }
        self.tdlt_buy_backoff_until_ms = now_ms + 300_000;
        let msg = if self.tdlt_shop_is_santa {
            "Đi Santa mua TĐLT quá 60s -> tạm đánh thường 5p".to_string()
        } else {
            "Đi Cửa hàng làng mua TĐLT quá 60s -> tạm đánh thường 5p".to_string()
        };
        self.finish_tdlt_buy_session(st);
        Some(msg)
    }

    pub fn village_shop(gender: i8) -> (u16, i16) {
        match gender {
            1 => (7, 8),   // Làng Mori -> Dende
            2 => (14, 9),  // Làng Kakarot -> Appule
            _ => (0, 7),   // Làng Aru -> Bunma
        }
    }

    pub fn resolve_tdlt_shop_target_pure(
        gender: i8,
        cur_map: u16,
        task_id: i32,
        hops_to_village: Option<usize>,
        hops_to_kame: Option<usize>,
    ) -> (u16, i16, bool) {
        let (vil_map, vil_npc) = Self::village_shop(gender);
        if task_id > 11 {
            if cur_map == 5 {
                return (5, 39, true);
            }
            if cur_map != vil_map {
                if let Some(hk) = hops_to_kame {
                    if hops_to_village.map(|hv| hk < hv).unwrap_or(true) {
                        return (5, 39, true);
                    }
                }
            }
        }
        (vil_map, vil_npc, false)
    }

    pub fn resolve_tdlt_shop_target(
        gender: i8,
        cur_map: u16,
        task_id: i32,
        graph: &MapGraph,
        now_ms: i64,
    ) -> (u16, i16, bool) {
        let (vil_map, vil_npc) = Self::village_shop(gender);
        if task_id <= 11 || cur_map == vil_map {
            return (vil_map, vil_npc, false);
        }
        if cur_map == 5 {
            return (5, 39, true);
        }
        let empty = HashMap::new();
        let hv = graph.find_path(cur_map, vil_map, gender, &empty, now_ms).map(|p| p.len());
        let hk = graph.find_path(cur_map, 5, gender, &empty, now_ms).map(|p| p.len());
        Self::resolve_tdlt_shop_target_pure(gender, cur_map, task_id, hv, hk)
    }

    pub fn resolve_affordable_tdlt_item(preferred_id: i32, avail_gems: i32, min_keep: i32) -> (i16, i32) {
        let spendable = avail_gems - min_keep.max(0);
        if spendable < 1 {
            return (0, 0);
        }
        let pref = if preferred_id == 1523 || preferred_id == 1524 { preferred_id } else { 521 };
        let cost = if pref == 1524 { 22 } else if pref == 1523 { 9 } else { 1 };
        if spendable >= cost {
            return (pref as i16, cost);
        }
        if pref == 1524 && spendable >= 9 {
            return (1523, 9);
        }
        (521, 1)
    }

    pub fn available_gems(st: &SessionState) -> i32 {
        st.luong.max(0).saturating_add(st.luong_khoa.max(0))
    }

    pub fn is_tdlt_active(st: &SessionState, now_ms: i64) -> bool {
        if st.can_auto_play {
            return true;
        }
        if st.tdlt_item_time_sec > 0 && st.tdlt_item_time_at_ms > 0 {
            let elapsed_s = (now_ms - st.tdlt_item_time_at_ms).max(0) / 1000;
            return (st.tdlt_item_time_sec as i64) > elapsed_s;
        }
        false
    }

    pub fn extract_tdlt_item_minutes(it: &crate::state::ItemSlot) -> i32 {
        if !matches!(it.template_id, 521 | 1523 | 1524) {
            return 0;
        }
        if let Some(opt) = it.options.iter().find(|o| o.id == 1 || o.id == 9) {
            return opt.param.max(0);
        }
        if let Some(opt) = it.options.iter().find(|o| o.param > 0 && o.id != 93) {
            return opt.param;
        }
        it.quantity.max(0)
    }

    pub fn bag_tdlt_minutes(st: &SessionState) -> i32 {
        let mut total = 0i32;
        for it in st.bag.iter().flatten() {
            total = total.saturating_add(Self::extract_tdlt_item_minutes(it));
        }
        total
    }

    pub fn total_tdlt_minutes(st: &SessionState, now_ms: i64) -> i32 {
        let mut total = Self::bag_tdlt_minutes(st);
        if st.tdlt_item_time_sec > 0 && st.tdlt_item_time_at_ms > 0 {
            let elapsed_s = ((now_ms - st.tdlt_item_time_at_ms).max(0) / 1000) as i32;
            let rem = (st.tdlt_item_time_sec - elapsed_s).max(0);
            if rem > 0 {
                total = total.saturating_add((rem + 59) / 60);
            }
        }
        total
    }

    pub fn finish_tdlt_buy_session(&mut self, st: &mut SessionState) {
        self.tdlt_travel_started_ms = 0;
        self.tdlt_arrived_shop_ms = 0;
        self.tdlt_last_buy_ms = 0;
        self.tdlt_last_npc_ms = 0;
        self.tdlt_shop_map_id = 0;
        self.tdlt_shop_npc_id = -1;
        self.tdlt_shop_is_santa = false;
        self.tdlt_buy_attempts = 0;
        self.tdlt_gems_before_buy = -1;
        st.shop_open = false;
    }

    pub fn try_auto_use_tdlt(
        &mut self,
        st: &SessionState,
        prof: &FarmProfile,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) -> Option<String> {
        if st.is_die || st.is_loading_map || (!prof.is_tdlt_mode() && !prof.auto_buy_tdlt) {
            return None;
        }
        let home = st.gender as u16 + 21;
        if st.map_id == home || st.is_training_map() || crate::bot::combat_helper::is_safe_town_or_npc_map(st.map_id) || self.tdlt_travel_started_ms > 0 || st.task.task_id < 1 {
            return None;
        }
        if Self::is_tdlt_active(st, now_ms) || now_ms - self.last_tdlt_use_ms < 4000 {
            return None;
        }
        let pref = prof.tdlt_item_id as i16;
        let chosen = st.bag.iter().enumerate()
            .filter_map(|(i, slot)| slot.as_ref().map(|it| (i, it)))
            .filter(|(_, it)| Self::extract_tdlt_item_minutes(it) > 0)
            .min_by_key(|(_, it)| if it.template_id == pref { 0 } else { 1 });
        if let Some((idx, it)) = chosen {
            self.last_tdlt_use_ms = now_ms;
            let ui_idx = if it.index_ui >= 0 { it.index_ui } else { idx as i8 };
            out.push(tx::use_item(0, 1, ui_idx, -1));
            return Some(format!("Tự bật TĐLT (item #{})", it.template_id));
        }
        None
    }

    pub fn handle_auto_buy_tdlt(
        &mut self,
        st: &mut SessionState,
        prof: &FarmProfile,
        graph: &MapGraph,
        nav: &mut Navigator,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) -> Option<(String, Option<String>)> {
        if st.is_die || st.hp <= 0 {
            return None;
        }
        if !prof.is_tdlt_mode() || !prof.auto_buy_tdlt {
            if self.tdlt_travel_started_ms > 0 {
                if nav.target_map == Some(self.tdlt_shop_map_id) {
                    nav.cancel();
                }
                self.finish_tdlt_buy_session(st);
            }
            return None;
        }
        let tid = st.task.task_id as i32;
        let t_idx = st.task.index as i32;
        let total_min = Self::total_tdlt_minutes(st, now_ms);
        let want_min = prof.tdlt_min_minutes.max(10);
        let avail_gems = Self::available_gems(st);
        if let Some(failed_g) = self.tdlt_last_failed_gems {
            if avail_gems > failed_g {
                self.tdlt_last_failed_gems = None;
            }
        }
        let (buy_id, _) = Self::resolve_affordable_tdlt_item(prof.tdlt_item_id, avail_gems, prof.min_gem_keep);

        let active_session = self.tdlt_travel_started_ms > 0;
        if active_session && buy_id <= 0 {
            if nav.target_map == Some(self.tdlt_shop_map_id) {
                nav.cancel();
            }
            self.finish_tdlt_buy_session(st);
            return None;
        }
        let locked_no_gems = self.tdlt_last_failed_gems.map(|g| avail_gems <= g).unwrap_or(false);
        let has_tdlt_slot = st.free_bag_slots() > 0
            || st.bag.iter().flatten().any(|it| matches!(it.template_id, 521 | 1523 | 1524));
        let need_start = !active_session
            && !locked_no_gems
            && Self::is_village_shop_unlocked(tid, t_idx)
            && !Self::is_tdlt_active(st, now_ms)
            && total_min <= 0
            && now_ms >= self.tdlt_buy_backoff_until_ms
            && buy_id > 0
            && has_tdlt_slot;

        if !active_session && !need_start {
            return None;
        }

        if !active_session {
            let (smap, snpc, is_santa) = Self::resolve_tdlt_shop_target(st.gender, st.map_id, tid, graph, now_ms);
            self.tdlt_travel_started_ms = now_ms;
            self.tdlt_arrived_shop_ms = 0;
            self.tdlt_shop_map_id = smap;
            self.tdlt_shop_npc_id = snpc;
            self.tdlt_shop_is_santa = is_santa;
            self.tdlt_gems_before_buy = avail_gems;
            self.tdlt_buy_attempts = 0;
            st.shop_open = false;
        }

        let travel_expired = self.tdlt_arrived_shop_ms == 0 && now_ms - self.tdlt_travel_started_ms > TDLT_TRAVEL_TIMEOUT_MS;
        let shop_expired = self.tdlt_arrived_shop_ms > 0 && now_ms - self.tdlt_arrived_shop_ms > TDLT_SHOP_TIMEOUT_MS;
        if total_min >= want_min || buy_id <= 0 || self.tdlt_buy_attempts >= 8 || travel_expired || shop_expired {
            let mut log_ev = None;
            if Self::should_backoff_tdlt_buy(
                Self::bag_tdlt_minutes(st),
                self.tdlt_buy_attempts,
                shop_expired,
                travel_expired,
            ) {
                self.tdlt_buy_backoff_until_ms = now_ms + 300_000;
                log_ev = Some(if travel_expired {
                    if self.tdlt_shop_is_santa {
                        "Đi Santa mua TĐLT quá 60s -> tạm đánh thường 5p".into()
                    } else {
                        "Đi Cửa hàng làng mua TĐLT quá 60s -> tạm đánh thường 5p".into()
                    }
                } else if self.tdlt_shop_is_santa {
                    "Santa không mua được TĐLT -> tạm đánh thường 5p".into()
                } else {
                    "Cửa hàng làng không mua được TĐLT -> tạm đánh thường 5p".into()
                });
            }
            if travel_expired && nav.target_map == Some(self.tdlt_shop_map_id) {
                nav.cancel();
            }
            self.finish_tdlt_buy_session(st);
            return log_ev.map(|ev| ("Tạm dừng mua TĐLT".into(), Some(ev)));
        }

        let shop_label = if self.tdlt_shop_is_santa { "Santa (Đảo Kamê)" } else { "Cửa hàng làng" };
        if st.map_id != self.tdlt_shop_map_id {
            self.tdlt_arrived_shop_ms = 0;
            st.shop_open = false;
            nav.goto(self.tdlt_shop_map_id, st.map_id);
            return Some((format!("Đi {} mua TĐLT...", shop_label), None));
        }

        if self.tdlt_arrived_shop_ms == 0 {
            self.tdlt_arrived_shop_ms = now_ms;
        }

        if st.shop_open && st.shop_type == 0 {
            if self.tdlt_buy_attempts >= 2 && avail_gems == self.tdlt_gems_before_buy && Self::bag_tdlt_minutes(st) <= 0 {
                self.tdlt_last_failed_gems = Some(avail_gems);
                self.tdlt_buy_backoff_until_ms = now_ms + 300_000;
                let msg = format!("{} từ chối mua TĐLT (thiếu ngọc/gián đoạn) -> khóa tới khi có thêm ngọc", shop_label);
                self.finish_tdlt_buy_session(st);
                return Some(("Tạm dừng mua TĐLT".into(), Some(msg)));
            }
            let spendable = avail_gems - prof.min_gem_keep.max(0);
            let actual_buy_id = Self::pick_affordable_shop_tdlt(
                buy_id,
                Self::bag_tdlt_minutes(st) > 0 || Self::is_tdlt_active(st, now_ms),
                &st.shop_items,
                spendable,
            );
            if actual_buy_id <= 0 {
                self.tdlt_last_failed_gems = Some(avail_gems);
                self.tdlt_buy_backoff_until_ms = now_ms + 300_000;
                let msg = format!("{}: không đủ ngọc dư cho thẻ TĐLT đang bán -> giữ ngọc, tạm đánh thường", shop_label);
                self.finish_tdlt_buy_session(st);
                return Some(("Tạm dừng mua TĐLT".into(), Some(msg)));
            }
            if now_ms - self.tdlt_last_buy_ms >= 950 {
                self.tdlt_last_buy_ms = now_ms;
                self.tdlt_buy_attempts += 1;
                let btype = Self::resolve_shop_buy_type(st, actual_buy_id, 1);
                out.push(tx::buy_item(btype, actual_buy_id, 0));
            }
            return Some((format!("Đang mua TĐLT #{} tại {} ({}/{}p)...", actual_buy_id, shop_label, total_min, want_min), None));
        }

        if let Some(menu) = st.menu.clone() {
            if now_ms - self.tdlt_last_npc_ms >= 500 {
                self.tdlt_last_npc_ms = now_ms;
                let idx = menu.options.iter().position(|o| {
                    let f = fold_vi(o);
                    ["cuahang", "shop", "mua"].iter().any(|k| f.contains(k))
                        && !["tuchoi", "dong", "huy"].iter().any(|b| f.contains(b))
                }).unwrap_or(0) as i8;
                st.menu = None;
                out.push(if menu.use_cmd22 {
                    tx::menu(menu.npc_id as i8, idx, 0)
                } else {
                    tx::confirm_menu(menu.npc_id, idx)
                });
            }
            return Some((format!("Mở {} mua TĐLT...", shop_label), None));
        }

        let target_npc = self.tdlt_shop_npc_id;
        if let Some(npc) = st.npcs.iter().find(|n| n.template_id as i16 == target_npc).cloned() {
            let arrived = move_toward(st, npc.x, npc.y, 180, true, now_ms, &mut self.last_move_ms, out);
            if (arrived || (st.cx - npc.x).abs() + (st.cy - npc.y).abs() <= 48)
                && now_ms - self.tdlt_last_npc_ms >= 1000
            {
                self.tdlt_last_npc_ms = now_ms;
                st.last_opened_npc_id = target_npc;
                out.push(tx::open_menu(target_npc));
            }
        }
        Some((format!("Gặp {} mua TĐLT...", shop_label), None))
    }

    pub fn resolve_shop_buy_type(st: &SessionState, item_id: i16, fallback: i8) -> i8 {
        if let Some(it) = st.shop_items.iter().find(|x| x.template_id == item_id) {
            if it.is_buy_spec || it.buy_spec > 0 {
                return 3;
            }
            if fallback == 0 {
                if it.buy_coin > 0 { return 0; }
                if it.buy_gold > 0 { return 1; }
            } else {
                if it.buy_gold > 0 { return 1; }
                if it.buy_coin > 0 { return 0; }
            }
        }
        fallback
    }

    pub fn pick_affordable_shop_tdlt(
        preferred_buy_id: i16,
        has_bag_or_active_tdlt: bool,
        shop_items: &[crate::state::ShopItem],
        spendable_gems: i32,
    ) -> i16 {
        if spendable_gems < 1 {
            return 0;
        }
        let cost_of = |tpl: i16, fallback: i32| -> Option<i32> {
            if shop_items.is_empty() {
                return Some(fallback);
            }
            shop_items.iter().find(|i| i.template_id == tpl).map(|i| if i.buy_gold > 0 { i.buy_gold } else { fallback })
        };
        let c521 = cost_of(521, 1);
        let c1523 = cost_of(1523, 9);
        let c1524 = cost_of(1524, 22);
        if !has_bag_or_active_tdlt {
            if let Some(c) = c521 {
                if spendable_gems >= c { return 521; }
            }
        }
        for (id, copt) in [(preferred_buy_id, match preferred_buy_id { 1524 => c1524, 1523 => c1523, _ => c521 }), (521, c521), (1523, c1523), (1524, c1524)] {
            if let Some(c) = copt {
                if spendable_gems >= c { return id; }
            }
        }
        0
    }

    pub fn track_flag_death(
        &mut self,
        st: &SessionState,
        now_ms: i64,
        was_fighting_boss: bool,
    ) -> Option<String> {
        let dead_now = st.is_die || st.hp <= 0;
        let mut msg = None;
        let already_paused = self.flag_pause_until_ms > 0 && now_ms < self.flag_pause_until_ms;
        if dead_now && !self.was_dead_flag_track && !was_fighting_boss && !already_paused && st.c_flag > 0 {
            self.flag_death_times.push_back(now_ms);
            while let Some(&front) = self.flag_death_times.front() {
                if now_ms - front > FLAG_DEATH_WINDOW_MS {
                    self.flag_death_times.pop_front();
                } else {
                    break;
                }
            }
            if self.flag_death_times.len() >= FLAG_DEATH_LIMIT {
                self.flag_death_times.clear();
                self.flag_pause_until_ms = now_ms + FLAG_PAUSE_AFTER_DEATHS_MS;
                self.manual_flag_override = None;
                self.last_flag_req_ms = 0;
                msg = Some("Bị hạ 5 lần/1p khi đang bật cờ -> tự tắt cờ 10 phút".into());
            }
        }
        self.was_dead_flag_track = dead_now;
        msg
    }

    pub fn try_auto_enable_flag(
        &mut self,
        st: &SessionState,
        prof: &FarmProfile,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) -> Option<String> {
        if st.is_die || st.is_loading_map {
            return None;
        }
        let paused_by_deaths = self.manual_flag_override.is_none()
            && self.flag_pause_until_ms > 0
            && now_ms < self.flag_pause_until_ms;
        let desired = if paused_by_deaths {
            0
        } else if let Some(m) = self.manual_flag_override {
            if m == 0 && st.c_flag == 0 {
                self.manual_flag_override = None;
                return None;
            }
            m
        } else {
            prof.auto_flag_type.clamp(0, 8) as i8
        };
        if desired <= 0 && self.manual_flag_override.is_none() && !paused_by_deaths {
            return None;
        }
        if st.c_flag == desired {
            return None;
        }
        let home = st.gender as u16 + 21;
        if desired > 0 && (st.task.task_id < 2 || st.map_id == home || st.is_training_map()) {
            return None;
        }
        let retry_gap = if paused_by_deaths { 12_000 } else { 8_000 };
        if self.last_flag_req_ms > 0 && now_ms - self.last_flag_req_ms < retry_gap {
            return None;
        }
        let first_pause_req = paused_by_deaths && self.last_flag_req_ms == 0;
        self.last_flag_req_ms = now_ms;
        out.push(tx::get_flag(1, desired));
        if desired == 8 {
            Some("Tự bật Cờ Đen (+10% TNSM)".into())
        } else if desired > 0 {
            Some(format!("Tự bật Cờ #{} (+5% TNSM)", desired))
        } else if paused_by_deaths {
            if first_pause_req { Some("Tạm tắt cờ PK 10 phút (chống bị săn)".into()) } else { None }
        } else {
            Some("Tắt cờ PK".into())
        }
    }
}

#[cfg(test)]
mod tdlt_guard_tests {
    use super::*;
    use crate::state::ShopItem;

    #[test]
    fn tdlt_shop_picker_never_breaches_min_gem_keep() {
        let items = vec![
            ShopItem { template_id: 1523, buy_coin: 0, buy_gold: 9, ..Default::default() },
            ShopItem { template_id: 1524, buy_coin: 0, buy_gold: 22, ..Default::default() },
        ];
        // Chỉ còn 2 ngọc dư, shop không bán 521 -> tuyệt đối không nhảy mua 1523 (9 ngọc)!
        assert_eq!(SurvivalEngine::pick_affordable_shop_tdlt(521, false, &items, 2), 0);
        assert_eq!(SurvivalEngine::pick_affordable_shop_tdlt(1523, true, &items, 10), 1523);
    }

    #[test]
    fn two_consecutive_field_deaths_emit_zone_evac_and_avoid_zones_forces_switch() {
        let mut surv = SurvivalEngine::default();
        let mut st = SessionState::default();
        st.map_id = 19;
        st.zone_id = 24;
        st.gender = 2;
        st.is_die = true;
        st.hp = 0;

        // Death #1: no evac yet
        let (m1, evac1) = surv.track_death_and_penalty(&st, 10_000, false);
        assert!(m1.is_none() && !evac1);
        // Revive
        st.is_die = false;
        st.hp = 1000;
        let _ = surv.track_death_and_penalty(&st, 15_000, false);
        // Death #2 within 120s at same M19 K24 -> MUST blacklist AND signal evacuate_zone=true!
        st.is_die = true;
        st.hp = 0;
        let (m2, evac2) = surv.track_death_and_penalty(&st, 40_000, false);
        assert!(m2.is_some() && evac2, "2 consecutive deaths at M19 K24 must trigger QLTK boss_zone evac");
        assert!(surv.is_zone_blacklisted(19, 24, 41_000));

        // Verify `avoid_zones = [101]` forces switch out of K101 to an open zone (e.g. K102)
        let mut combat = crate::bot::combat::CombatEngine::default();
        let prof = FarmProfile::default();
        st.is_die = false;
        st.hp = 1000;
        st.task.task_id = 21;
        st.zone_id = 101;
        st.zones_updated_ms = 50_000;
        st.zones = vec![
            crate::state::ZoneEntry { zone_id: 101, num_players: 8, max_players: 15 },
            crate::state::ZoneEntry { zone_id: 102, num_players: 0, max_players: 15 },
        ];
        let mut out = Vec::new();
        let zmsg = combat.process_zone_switch(
            &st, &prof, &mut surv, "empty", -1, true, false, &[101], 52_000, &mut out,
        );
        assert!(zmsg.is_some() && !out.is_empty(), "avoid_zones=[101] must force immediate switch out of K101");
    }
}
