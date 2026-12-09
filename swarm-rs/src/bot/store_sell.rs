use crate::bot::combat::CombatEngine;
use crate::bot::group_drop::is_protected_from_drop;
use crate::bot::potential::{effective_str_require, get_gear_score, should_keep_for_box};
use crate::bot::profile::FarmProfile;
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::SessionState;
use crate::text::fold_vi;
use crate::world::shared::SharedWorld;
use crate::world::xmap::{move_toward, Navigator};

impl CombatEngine {
    pub fn handle_store_and_sell(
        &mut self,
        st: &mut SessionState,
        prof: &FarmProfile,
        world: &SharedWorld,
        nav: &mut Navigator,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) -> Option<(&'static str, String)> {
        let keep_idx = st
            .bag
            .iter()
            .flatten()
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

        if (self.pending_force_sell || (prof.auto_sell_trash && st.free_bag_slots() == 0 && now_ms >= self.sell_backoff_until_ms)) && st.task.task_id >= 8 {
            let trash_idx = {
                let meta_guard = world.meta.read().ok();
                st.bag
                    .iter()
                    .flatten()
                    .find(|it| {
                        if should_keep_for_box(it, world, prof.keep_all_skh, &prof.keep_skh_sets, prof.min_keep_stars) {
                            return false;
                        }
                        let Some(tpl) = meta_guard.as_ref().and_then(|m| m.items.get(&it.template_id)) else {
                            return false;
                        };
                        if is_protected_from_drop(it.template_id as i32, tpl.item_type, false, prof.satellite_item_id) {
                            return false;
                        }
                        if (0..=4).contains(&tpl.item_type) {
                            let can_wear = (tpl.item_type == 4 || tpl.gender == 3 || tpl.gender == st.gender)
                                && effective_str_require(&it.options, tpl.str_require as i64) <= st.power;
                            let eq = st.body.get(tpl.item_type as usize).and_then(|o| o.as_ref());
                            let is_upgrade = match eq {
                                None => true,
                                Some(c) => get_gear_score(it, world) > get_gear_score(c, world) + 2,
                            };
                            return !(can_wear && is_upgrade);
                        }
                        prof.sell_item_ids.contains(&(it.template_id as i32))
                    })
                    .map(|it| it.index_ui)
            };
            let Some(ti) = trash_idx else {
                self.finish_sell_session(st);
                return None;
            };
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
            if !(st.shop_open && st.shop_type == 0) {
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

    pub fn abort_timed_out_sell_travel(&mut self, st: &mut SessionState, nav: &mut Navigator, now_ms: i64) {
        if self.sell_travel_started_ms > 0 && now_ms - self.sell_travel_started_ms > 55_000 {
            nav.cancel();
            self.sell_backoff_until_ms = now_ms + 120_000;
            self.finish_sell_session(st);
        }
    }

    pub(crate) fn finish_sell_session(&mut self, st: &mut SessionState) {
        self.pending_force_sell = false;
        self.sell_started_ms = 0;
        self.sell_travel_started_ms = 0;
        self.sell_quoted_idx = None;
        self.sell_quoted_at_ms = 0;
        st.shop_open = false;
        st.pending_sale_confirm = None;
    }
}
