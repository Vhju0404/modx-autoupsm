use std::collections::HashMap;

use crate::bot::combat::CombatEngine;
use crate::bot::fsm::BotEvent;
use crate::bot::group_drop::is_protected_from_drop;
use crate::bot::potential::{effective_str_require, get_gear_score, should_keep_for_box};
use crate::bot::profile::FarmProfile;
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::SessionState;
use crate::text::fold_vi;
use crate::world::shared::SharedWorld;
use crate::world::xmap::Navigator;

const UNSELLABLE_TTL_MS: i64 = 600_000;
const UNSTORABLE_TTL_MS: i64 = 600_000;
const BOX_FULL_BACKOFF_MS: i64 = 180_000;
const MAX_STORE_TRIES_PER_SLOT: u8 = 5;

#[derive(Default)]
pub struct StoreSellGuards {
    pub unsellable_slots: HashMap<i8, (i16, i64)>,
    pub unstorable_slots: HashMap<i8, (i16, i64)>,
    pub store_try: Option<(i8, i16, u8)>,
    pub box_full_backoff_until_ms: i64,
    pub box_full_sent_at_ms: i64,
    pub store_session_active: bool,
    pub sell_session_active: bool,
    pub sell_item_target: Option<(i8, i16)>,
    pub sell_item_started_ms: i64,
}

impl StoreSellGuards {
    pub fn on_reconnect(&mut self) {
        self.store_try = None;
        self.store_session_active = false;
        self.sell_session_active = false;
        self.sell_item_target = None;
        self.sell_item_started_ms = 0;
    }

    pub fn is_unsellable(&self, slot: i8, tpl: i16, now_ms: i64) -> bool {
        self.unsellable_slots
            .get(&slot)
            .map(|&(t, until)| t == tpl && now_ms < until)
            .unwrap_or(false)
    }

    pub fn mark_unsellable(&mut self, slot: i8, tpl: i16, now_ms: i64) {
        if self.unsellable_slots.len() >= 32 {
            self.unsellable_slots.retain(|_, &mut (_, until)| now_ms < until);
        }
        self.unsellable_slots.insert(slot, (tpl, now_ms + UNSELLABLE_TTL_MS));
    }

    pub fn is_unstorable(&self, slot: i8, tpl: i16, now_ms: i64) -> bool {
        self.unstorable_slots
            .get(&slot)
            .map(|&(t, until)| t == tpl && now_ms < until)
            .unwrap_or(false)
    }

    pub fn mark_unstorable(&mut self, slot: i8, tpl: i16, now_ms: i64) {
        if self.unstorable_slots.len() >= 32 {
            self.unstorable_slots.retain(|_, &mut (_, until)| now_ms < until);
        }
        self.unstorable_slots.insert(slot, (tpl, now_ms + UNSTORABLE_TTL_MS));
    }

    pub fn record_store_attempt(&mut self, slot: i8, tpl: i16, now_ms: i64) -> bool {
        match self.store_try {
            Some((s, t, c)) if s == slot && t == tpl => {
                let next = c.saturating_add(1);
                if next > MAX_STORE_TRIES_PER_SLOT {
                    self.mark_unstorable(slot, tpl, now_ms);
                    self.store_try = None;
                    true
                } else {
                    self.store_try = Some((slot, tpl, next));
                    false
                }
            }
            _ => {
                self.store_try = Some((slot, tpl, 1));
                false
            }
        }
    }
}

impl CombatEngine {
    pub fn handle_store_and_sell(
        &mut self,
        st: &mut SessionState,
        prof: &FarmProfile,
        world: &SharedWorld,
        nav: &mut Navigator,
        now_ms: i64,
        out: &mut Vec<Packet>,
        events: &mut Vec<BotEvent>,
    ) -> Option<(&'static str, String)> {
        let keep_item = st
            .bag
            .iter()
            .flatten()
            .find(|it| {
                !self.ss_guards.is_unstorable(it.index_ui, it.template_id, now_ms)
                    && should_keep_for_box(it, world, prof.keep_all_skh, &prof.keep_skh_sets, prof.min_keep_stars)
            })
            .map(|it| (it.index_ui, it.template_id));
        let auto_store_ready = prof.auto_store_house
            && (self.ss_guards.store_session_active || st.free_bag_slots() <= 2)
            && now_ms >= self.ss_guards.box_full_backoff_until_ms;
        if (self.pending_force_store || auto_store_ready) && keep_item.is_some() {
            self.ss_guards.store_session_active = true;
            let home_map = st.gender as u16 + 21;
            if st.map_id != home_map {
                nav.goto(home_map, st.map_id);
                return Some(("STORE", "Về nhà cất đồ SKH/Sao vào rương".into()));
            }
            let box_full = !st.box_items.is_empty() && st.box_items.iter().all(|s| s.is_some());
            if box_full {
                self.pending_force_store = false;
                self.ss_guards.store_session_active = false;
                self.ss_guards.store_try = None;
                if self.ss_guards.box_full_sent_at_ms == 0 || now_ms - self.ss_guards.box_full_sent_at_ms >= 30_000 {
                    self.ss_guards.box_full_sent_at_ms = now_ms;
                    events.push(BotEvent::Custom(
                        "box_full".into(),
                        "Rương nhà đã đầy, không thể cất thêm đồ".into(),
                    ));
                }
                if prof.on_box_full == "stop_at_home" || prof.on_box_full == "mark_done_rotate" {
                    return Some(("DONE", "Rương nhà đã đầy — đứng nghỉ tại nhà".into()));
                }
                self.ss_guards.box_full_backoff_until_ms = now_ms + BOX_FULL_BACKOFF_MS;
                return None;
            }
            if now_ms - self.last_store_ms >= 650 {
                let (k_idx, k_tpl) = keep_item.unwrap();
                if self.ss_guards.record_store_attempt(k_idx, k_tpl, now_ms) {
                    self.ss_guards.store_session_active = false;
                    return None;
                }
                self.last_store_ms = now_ms;
                out.push(tx::get_item(1, k_idx));
            }
            return Some(("STORE", "Đang cất đồ SKH/Sao vào rương nhà".into()));
        }
        self.pending_force_store = false;
        self.ss_guards.store_session_active = false;
        self.ss_guards.store_try = None;

        let want_sell = self.pending_force_sell
            || (prof.auto_sell_trash
                && (self.ss_guards.sell_session_active || st.free_bag_slots() == 0)
                && now_ms >= self.sell_backoff_until_ms);
        if want_sell && st.task.task_id >= 8 {
            let trash_item = st
                .bag
                .iter()
                .flatten()
                .find(|it| {
                    if self.ss_guards.is_unsellable(it.index_ui, it.template_id, now_ms) {
                        return false;
                    }
                    if should_keep_for_box(it, world, prof.keep_all_skh, &prof.keep_skh_sets, prof.min_keep_stars) {
                        return false;
                    }
                    let Some((item_type, gender, str_req)) = world
                        .meta
                        .read()
                        .ok()
                        .and_then(|m| m.items.get(&it.template_id).map(|t| (t.item_type, t.gender, t.str_require)))
                    else {
                        return false;
                    };
                    if is_protected_from_drop(it.template_id as i32, item_type, false, prof.satellite_item_id) {
                        return false;
                    }
                    if (0..=4).contains(&item_type) {
                        let can_wear = (item_type == 4 || gender == 3 || gender == st.gender)
                            && effective_str_require(&it.options, str_req as i64) <= st.power;
                        let eq = st.body.get(item_type as usize).and_then(|o| o.as_ref());
                        let is_upgrade = match eq {
                            None => true,
                            Some(c) => get_gear_score(it, world) > get_gear_score(c, world) + 2,
                        };
                        return !(can_wear && is_upgrade);
                    }
                    prof.sell_item_ids.contains(&(it.template_id as i32))
                })
                .map(|it| (it.index_ui, it.template_id));
            let Some((ti, ti_tpl)) = trash_item else {
                self.finish_sell_session(st);
                return None;
            };
            self.ss_guards.sell_session_active = true;
            let shop_map = match st.gender {
                1 => 7,
                2 => 14,
                _ => 0,
            };
            let shop_npc: i16 = match st.gender {
                1 => 8,
                2 => 9,
                _ => 7,
            };
            if st.map_id != shop_map {
                self.sell_started_ms = 0;
                self.sell_quoted_idx = None;
                self.sell_quoted_at_ms = 0;
                st.shop_open = false;
                st.pending_sale_confirm = None;
                if self.sell_travel_started_ms == 0 {
                    self.sell_travel_started_ms = now_ms;
                }
                if now_ms - self.sell_travel_started_ms > 55_000 {
                    if nav.target_map == Some(shop_map) { nav.cancel(); }
                    self.sell_backoff_until_ms = now_ms + 120_000;
                    self.finish_sell_session(st);
                    return None;
                }
                nav.goto(shop_map, st.map_id);
                return Some(("SELL", "Về làng bán đồ rác".into()));
            }
            self.sell_travel_started_ms = 0;
            if self.sell_started_ms == 0 {
                self.sell_started_ms = now_ms;
            }
            if now_ms - self.sell_started_ms >= 120_000 {
                self.sell_backoff_until_ms = now_ms + 30_000;
                self.finish_sell_session(st);
                return None;
            }
            if self.ss_guards.sell_item_target != Some((ti, ti_tpl)) || self.ss_guards.sell_item_started_ms == 0 {
                self.ss_guards.sell_item_target = Some((ti, ti_tpl));
                self.ss_guards.sell_item_started_ms = now_ms;
            }
            if now_ms - self.ss_guards.sell_item_started_ms >= 25_000 {
                self.ss_guards.mark_unsellable(ti, ti_tpl, now_ms);
                self.sell_backoff_until_ms = now_ms + 30_000;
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
            if !(st.shop_open && st.shop_type == 0) {
                if let Some(menu) = st.menu.clone() {
                    if now_ms - self.last_shop_npc_ms >= 500 {
                        self.last_shop_npc_ms = now_ms;
                        let idx = menu
                            .options
                            .iter()
                            .position(|o| crate::bot::i18n::is_shop_menu_option(&fold_vi(o)))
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
                    let arrived = crate::world::move_helper::move_toward_npc(st, npc.x, npc.y, now_ms, &mut self.last_move_ms, out);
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
        if self.pending_force_sell || self.sell_started_ms > 0 || self.sell_travel_started_ms > 0 || self.ss_guards.sell_session_active {
            self.finish_sell_session(st);
        }
        None
    }

    pub fn abort_timed_out_sell_travel(&mut self, st: &mut SessionState, nav: &mut Navigator, now_ms: i64) {
        if self.sell_travel_started_ms > 0 && now_ms - self.sell_travel_started_ms > 55_000 {
            nav.cancel();
            self.sell_backoff_until_ms = now_ms + 120_000;
            self.finish_sell_session(st);
        }
    }

    pub(crate) fn finish_sell_session(&mut self, st: &mut SessionState) {
        self.pending_force_sell = false;
        self.ss_guards.sell_session_active = false;
        self.ss_guards.sell_item_target = None;
        self.ss_guards.sell_item_started_ms = 0;
        self.sell_started_ms = 0;
        self.sell_travel_started_ms = 0;
        self.sell_quoted_idx = None;
        self.sell_quoted_at_ms = 0;
        st.shop_open = false;
        st.pending_sale_confirm = None;
    }
}
