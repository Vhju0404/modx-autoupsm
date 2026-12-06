use std::collections::VecDeque;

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
        if st.task.task_id < 2 || st.is_training_map() || matches!(st.map_id, 46 | 47) || st.map_id == (st.gender as u16 + 21) {
            return None;
        }
        let blacklisted = surv.is_zone_blacklisted(st.map_id, st.zone_id, now_ms);
        let no_exp = self.last_exp_sec(now_ms);
        let want = self.pending_zone.is_some()
            || blacklisted
            || (zone_mode == "fixed" && fixed_zone >= 0 && st.zone_id != fixed_zone)
            || (prof.max_players_in_zone > 0 && st.count_other_players() as i32 > prof.max_players_in_zone)
            || (prof.no_exp_switch_sec > 10 && no_exp >= prof.no_exp_switch_sec);
        if !want {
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
        let forced_switch = self.pending_zone.is_some()
            || blacklisted
            || (prof.no_exp_switch_sec > 10 && no_exp >= prof.no_exp_switch_sec);
        let crowd_only = !forced_switch;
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
                self.last_zone_switch_ms = now_ms + 12_000;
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
        let mut best: Option<(i8, i8)> = None;
        let mut fallback: Option<(i8, i8)> = None;
        for z in &st.zones {
            if z.zone_id == st.zone_id || surv.is_zone_blacklisted(st.map_id, z.zone_id, now_ms) {
                continue;
            }
            let cap = if z.max_players > 0 { z.max_players } else { 15 };
            if z.num_players >= cap {
                continue;
            }
            if fallback.map(|(_, c)| z.num_players < c).unwrap_or(true) {
                fallback = Some((z.zone_id, z.num_players));
            }
            if prof.max_players_in_zone > 0 && z.num_players as i32 > prof.max_players_in_zone {
                continue;
            }
            if best.map(|(_, c)| z.num_players < c).unwrap_or(true) {
                best = Some((z.zone_id, z.num_players));
            }
        }
        self.pending_zone = None;
        let picked = best.or_else(|| if crowd_only { None } else { fallback });
        if let Some((bz, _)) = picked {
            self.last_zone_switch_ms = now_ms;
            self.last_exp_ms = now_ms;
            out.push(tx::request_change_zone(bz));
            return Some(format!("Đổi sang khu vắng K{}", bz));
        }
        self.last_zone_switch_ms = now_ms + 12_000;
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
        self.watchdog.sync_location(st.map_id, st.zone_id);

        // Pick nearby loot if bag has room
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
                return "Nhặt vật phẩm rơi".into();
            }
        }

        let Some(target) = self.pick_target_mob(st, quest, world, now_ms) else {
            self.target_mob_name.clear();
            return "Chờ quái hồi sinh...".into();
        };

        self.target_mob_name = world.mob_name(target.template_id);
        let (skill_tpl, range_x, range_y, has_mp) = self.select_skill(st, prof, world, now_ms);
        if !has_mp {
            return "Hết KI chờ hồi lực...".into();
        }
        if skill_tpl >= 0 && st.selected_skill_tpl != skill_tpl {
            st.selected_skill_tpl = skill_tpl;
            out.push(tx::select_skill(skill_tpl));
        }

        let dx = (st.cx - target.x).abs();
        let dy = (st.cy - target.y).abs();
        if dx > range_x || dy > range_y {
            let mut dst_x = target.x + if st.cx < target.x { -24 } else { 24 };
            let floor_y = st.map_grid.as_ref().map(|g| g.find_floor_y(&st.tile_types, dst_x, target.y)).unwrap_or(target.y);
            let dst_y = if (floor_y - target.y).abs() <= (range_y - 12).max(24) { floor_y } else { target.y };
            if (dst_x - st.cx).abs() <= 4 && (dst_y - st.cy).abs() <= 4 {
                dst_x = target.x;
            }
            move_toward(st, dst_x, dst_y, 180, true, now_ms, &mut self.last_move_ms, out);
            if (st.cx - target.x).abs() > range_x || (st.cy - target.y).abs() > range_y {
                return format!("Áp sát {}", self.target_mob_name);
            }
        }

        if now_ms - self.last_attack_ms >= 350 {
            self.last_attack_ms = now_ms;
            st.cdir = if target.x >= st.cx { 1 } else { -1 };
            if skill_tpl >= 0 {
                st.skill_last_use_ms.insert(skill_tpl, now_ms);
            }
            out.push(tx::attack_mob(target.mob_id, st.cdir));
            st.total_hits += 1;
            self.hit_timestamps.push_back(now_ms);
            match self.watchdog.record_attack(target.mob_id, target.hp, st.power, now_ms) {
                HitWatchdogAction::ResyncMove => {
                    st.cx = target.x;
                    st.cy = target.y;
                    st.cx_send = target.x;
                    st.cy_send = target.y;
                    out.push(tx::char_move(false, target.x, Some(target.y)));
                }
                HitWatchdogAction::SkipMob => {
                    let filter = !quest.preferred_mob_ids.is_empty() || !quest.preferred_mob_keyword.is_empty();
                    let other_avail = st.mobs.iter().any(|m| {
                        m.mob_id != target.mob_id
                            && !m.is_die
                            && m.hp > 0
                            && m.status != 0
                            && m.status != 1
                            && (!filter || quest.matches_preferred_mob(m, world))
                            && !self.watchdog.is_blacklisted(m.mob_id, now_ms)
                    });
                    if !other_avail && self.pending_zone.is_none() {
                        self.pending_zone = Some(-1);
                    }
                }
                HitWatchdogAction::SwitchZone => {
                    if self.pending_zone.is_none() {
                        self.pending_zone = Some(-1);
                    }
                }
                HitWatchdogAction::None => {}
            }
        }
        format!("Đánh {} ({} HP)", self.target_mob_name, target.hp)
    }

    fn pick_target_mob(&mut self, st: &SessionState, quest: &QuestEngine, world: &SharedWorld, now_ms: i64) -> Option<MobState> {
        let filter = !quest.preferred_mob_ids.is_empty() || !quest.preferred_mob_keyword.is_empty();
        let mut best: Option<(i32, MobState)> = None;
        let mut fallback: Option<(i32, MobState)> = None;
        for m in &st.mobs {
            if m.is_die || m.hp <= 0 || m.status == 0 || m.status == 1 {
                continue;
            }
            if filter && !quest.matches_preferred_mob(m, world) {
                continue;
            }
            let d = (st.cx - m.x).abs() as i32 + (st.cy - m.y).abs() as i32;
            if self.watchdog.is_blacklisted(m.mob_id, now_ms) {
                if fallback.as_ref().map(|(bd, _)| d < *bd).unwrap_or(true) {
                    fallback = Some((d, m.clone()));
                }
                continue;
            }
            if best.as_ref().map(|(bd, _)| d < *bd).unwrap_or(true) {
                best = Some((d, m.clone()));
            }
        }
        if let Some((_, m)) = best {
            return Some(m);
        }
        if let Some((_, m)) = fallback {
            return Some(m);
        }
        if filter && !quest.strict_preferred_mob {
            return st.mobs.iter().filter(|m| !m.is_die && m.hp > 0 && m.status != 0 && m.status != 1).cloned().next();
        }
        None
    }

    fn select_skill(&mut self, st: &SessionState, prof: &FarmProfile, world: &SharedWorld, now_ms: i64) -> (i16, i16, i16, bool) {
        let Ok(meta) = world.meta.read() else { return (-1, 60, 60, true) };
        let mut best: Option<(i16, i16, i16, i16, String)> = None;
        let mut saw_attack_skill = false;
        let mut any_has_mp = false;
        for (i, &sk_id) in st.skill_ids.iter().enumerate() {
            let Some(sk) = meta.skills.get(&sk_id) else { continue };
            if matches!(sk.skill_type, 2 | 3 | 4) {
                continue;
            }
            if prof.attack_skill_mode == "punch_only" && i > 0 {
                continue;
            }
            if prof.attack_skill_mode == "slots" && !prof.attack_skill_slots.contains(&((i + 1) as i32)) {
                continue;
            }
            saw_attack_skill = true;
            let need_mp = if sk.mana_use_type == 1 { (st.mp_max * sk.mana_use as i64) / 100 } else { sk.mana_use as i64 };
            if st.mp < need_mp {
                continue;
            }
            any_has_mp = true;
            let last = st.skill_last_use_ms.get(&(sk.template_id as i16)).copied().unwrap_or(0);
            if now_ms - last < (sk.cooldown_ms as i64).max(300) {
                continue;
            }
            if best.as_ref().map(|b| sk.damage > b.3).unwrap_or(true) {
                best = Some((sk.template_id as i16, sk.dx.max(52), sk.dy.max(52), sk.damage, sk.name.clone()));
            }
        }
        if saw_attack_skill && !any_has_mp {
            return (-1, 60, 60, false);
        }
        if let Some((tpl, dx, dy, _, name)) = best {
            self.active_skill_name = name;
            return (tpl, dx, dy, true);
        }
        (st.selected_skill_tpl, 60, 60, true)
    }
}
