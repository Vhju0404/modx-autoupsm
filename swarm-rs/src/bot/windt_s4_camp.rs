//! Inside-camp rooms (`M53 -> M58 -> M59`), survival/heal, buffs, and instant post-kill exit for `WinDtStage4Engine`.

use crate::bot::combat::CombatEngine;
use crate::bot::fsm::BotEvent;
use crate::bot::profile::FarmProfile;
use crate::bot::windt_s4::WinDtStage4Engine;
use crate::bot::windt_s4_combat::{
    camp_room_name, find_capsule_slot, find_grape_bag_slot, find_skill_id, find_trung_uy_boss,
    move_camp_to, nearest_camp_mob, pick_bulon_target, pick_safe_heal_spot, skill_ready,
    BULON_TPL, SK_HEAL, SK_MONKEY, SK_SHIELD, SK_TTNL,
};
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::SessionState;
use crate::text::fold_vi;
use crate::world::graph::MapGraph;
use crate::world::shared::SharedWorld;
use crate::world::xmap::Navigator;

impl WinDtStage4Engine {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn tick_inside_camp(
        &mut self,
        st: &mut SessionState,
        prof: &FarmProfile,
        combat: &mut CombatEngine,
        world: &SharedWorld,
        graph: &MapGraph,
        nav: &mut Navigator,
        now_ms: i64,
        out: &mut Vec<Packet>,
        events: &mut Vec<BotEvent>,
    ) -> (&'static str, String) {
        // 1. Recall pet home every 6s so it doesn't die or pull agro weirdly
        if now_ms - self.last_pet_ms >= 6_000 {
            out.push(tx::pet_status(3));
            self.last_pet_ms = now_ms;
        }

        // 2. Stamina & Bean / Namek Heal / Safe-Edge TTNL survival inside camp
        if let Some(smsg) = self.tick_camp_survival(st, prof, world, now_ms, out) {
            return ("DT_S4", smsg);
        }

        // 3. If accidentally wandered past M59 (e.g. M60..M62/54..57) while still NV #21.1 -> go back to M59!
        if !matches!(st.map_id, 53 | 58 | 59) {
            nav.goto(59, st.map_id);
            out.extend(nav.tick(st, graph, world, now_ms));
            return ("DT_S4", format!("Chặng 4: quay lại M59 (Trung Úy Trắng) từ M{}...", st.map_id));
        }

        // 4. M59 (Tường thành 3 — Trung Úy Trắng + 2 Bulons):
        //    STRICT USER ORDER: SKIP normal mobs -> kill BOTH Bulons (tpl=22) -> gang up on Trung Úy Trắng!
        if st.map_id == 59 {
            nav.cancel();
            let boss = find_trung_uy_boss(st);
            if boss.is_some() {
                self.seen_boss_in_m59 = true;
            }
            if let Some(bmsg) = self.try_cast_camp_buffs(st, world, boss.is_some(), now_ms, out) {
                return ("DT_S4", bmsg);
            }
            // Priority A: 2 Bulons FIRST (even-weaken <= 35% then finish together!)
            if let Some((bulon, weakening)) = pick_bulon_target(st, boss.is_some(), &self.combat.ghost_mobs, world, now_ms) {
                self.combat.attack_mob(st, prof, &bulon, combat, world, now_ms, out);
                return (
                    "DT_S4",
                    format!(
                        "M59: {} 2 Bulon (HP {}) — bỏ quái thường!",
                        if weakening { "Cấu máu cặp" } else { "Dứt điểm" },
                        bulon.hp
                    ),
                );
            }
            // Priority B: Both Bulons dead -> ALL clan members gang up on Trung Úy Trắng!
            if let Some(boss_c) = boss {
                let immune_hint = self.combat.attack_boss(st, prof, &boss_c, combat, world, now_ms, out);
                if immune_hint {
                    let bulon_ids: Vec<u8> = st.mobs.iter().filter(|m| m.template_id == BULON_TPL).map(|m| m.mob_id).collect();
                    for bid in bulon_ids {
                        self.combat.ghost_mobs.remove(&bid);
                    }
                    if now_ms - self.last_resync_ms >= 2_500 {
                        out.push(tx::finish_load_map());
                        self.last_resync_ms = now_ms;
                    }
                }
                return ("DT_S4", format!("M59: Hội đồng {} (HP {})!", boss_c.name, boss_c.hp));
            }
            let in_m59_ms = now_ms - self.map_entered_ms;
            if in_m59_ms < 3_500 && !self.seen_boss_in_m59 {
                return ("DT_S4", "M59: chờ đồng bộ Trung Úy Trắng & 2 Bulon...".into());
            }
            if (self.seen_boss_in_m59 || self.sync.m59_boss_done) && in_m59_ms >= 3_500 {
                if Self::is_nv21_kill_completed(st) {
                    return self.tick_exit_camp(st, world, "Xong Trung Úy Trắng -> bỏ DT báo cáo NV #21.2", now_ms, out, events);
                }
                if in_m59_ms >= 6_500 {
                    self.m59_boss_missed_exit = true;
                    self.missed_camp_until_ms = self.missed_camp_until_ms.max(now_ms + 300_000);
                    return self.tick_exit_camp(st, world, "T.Úy Trắng đã chết trước khi tới -> rời DT chờ lượt sau", now_ms, out, events);
                }
                return ("DT_S4", "M59: Trung Úy Trắng đã hạ — chờ server cập nhật NV #21.2...".into());
            }
            if in_m59_ms >= 18_000 {
                self.m59_boss_missed_exit = true;
                self.missed_camp_until_ms = self.missed_camp_until_ms.max(now_ms + 300_000);
                return self.tick_exit_camp(st, world, "M59 trống (T.Úy Trắng đã bị hạ) -> rời DT chờ lượt sau", now_ms, out, events);
            }
            if now_ms - self.last_resync_ms >= 3_000 {
                out.push(tx::finish_load_map());
                self.last_resync_ms = now_ms;
            }
            return ("DT_S4", "M59: đồng bộ lại phòng Trung Úy Trắng (-39)...".into());
        }

        // 5. M53 (Tường thành 1) & M58 (Tường thành 2): clear ALL mobs, then advance right!
        if let Some(mob) = nearest_camp_mob(st, &self.combat.ghost_mobs, world, now_ms) {
            nav.cancel();
            self.combat.attack_mob(st, prof, &mob, combat, world, now_ms, out);
            return ("DT_S4", format!("Dọn sạch quái {} (HP {})", camp_room_name(st.map_id), mob.hp));
        }

        if now_ms < self.no_pass_until_ms {
            return ("DT_S4", format!("Chờ cửa {} mở...", camp_room_name(st.map_id)));
        }
        if self.portal_missing_enemy > 0 && now_ms - self.last_resync_ms >= 2_200 {
            self.portal_missing_enemy = 0;
            self.combat.ghost_mobs.clear();
            self.last_resync_ms = now_ms;
            out.push(tx::finish_load_map());
            return ("DT_S4", format!("{}: đồng bộ lại quái còn sót (-39)...", camp_room_name(st.map_id)));
        }

        let next_map = if st.map_id == 53 { 58 } else { 59 };
        nav.goto(next_map, st.map_id);
        out.extend(nav.tick(st, graph, world, now_ms));
        (
            "DT_S4",
            format!("Hết quái {} -> tiến sang {}!", camp_room_name(st.map_id), camp_room_name(next_map)),
        )
    }

    fn tick_camp_survival(
        &mut self,
        st: &mut SessionState,
        prof: &FarmProfile,
        world: &SharedWorld,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) -> Option<String> {
        let low_stam = st.max_stamina > 0 && (st.stamina <= 25 || (st.stamina as i64) * 100 / (st.max_stamina as i64) < 12);
        let hp_pct = st.hp_percent();
        let mp_pct = st.mp_percent();
        if (low_stam || hp_pct <= prof.auto_bean_hp.clamp(20, 65) || mp_pct <= prof.auto_bean_mp.clamp(15, 50))
            && now_ms - self.last_bean_ms >= 2_400
        {
            if low_stam {
                if let Some(slot) = find_grape_bag_slot(st, world) {
                    out.push(tx::use_item(0, 1, slot, -1));
                    self.last_bean_ms = now_ms;
                } else if let Some(bean) = st.find_bean_template_id(world) {
                    out.push(tx::use_item(0, 1, -1, bean));
                    self.last_bean_ms = now_ms;
                }
            } else if let Some(bean) = st.find_bean_template_id(world) {
                out.push(tx::use_item(0, 1, -1, bean));
                self.last_bean_ms = now_ms;
            }
        }
        if st.gender == 1 && skill_ready(st, world, SK_HEAL, now_ms) && now_ms - self.last_heal_cast_ms >= 1_100 {
            let need_self = hp_pct <= 60;
            let hurt_mate = if !need_self && prof.nm_heal_team {
                st.others.iter().find(|c| {
                    c.char_id > 0 && c.clan_id == st.clan_id && !c.is_die && c.max_hp > 0
                        && ((c.hp * 100) / c.max_hp) <= prof.nm_heal_team_pct.clamp(25, 85) as i64
                        && (c.x - st.cx).abs() <= 260
                })
            } else {
                None
            };
            if need_self || hurt_mate.is_some() {
                if let Some(sk_id) = find_skill_id(st, world, SK_HEAL) {
                    let target_cid = hurt_mate.map(|m| m.char_id).unwrap_or(st.char_id);
                    out.push(tx::select_skill(SK_HEAL as i16));
                    st.selected_skill_tpl = SK_HEAL as i16;
                    out.push(tx::self_heal_char(target_cid));
                    st.skill_last_use_ms.insert(sk_id, now_ms);
                    self.last_heal_cast_ms = now_ms;
                    return Some(if need_self {
                        format!("Namek tự Trị thương trong DT ({}% HP)", hp_pct)
                    } else {
                        "Namek buff Trị thương đồng đội Bang trong DT!".into()
                    });
                }
            }
        }
        if self.healing_edge {
            if (hp_pct >= 80 && mp_pct >= 50) || now_ms - self.heal_started_ms >= 12_000 {
                self.stop_ttnl(st, out);
                self.healing_edge = false;
                return None;
            }
            if (st.cx - self.heal_x).abs() > 48 {
                self.stop_ttnl(st, out);
                move_camp_to(st, self.heal_x, self.heal_y, false, false, now_ms, &mut self.combat.last_move_ms, out);
                return Some(format!("Máu yếu ({}%) -> lùi góc nạp TTNL...", hp_pct));
            }
            self.tick_ttnl(st, world, now_ms, out);
            return Some(format!("Nạp TTNL ở góc an toàn ({}% HP · {}% KI)...", hp_pct, mp_pct));
        }
        if st.gender == 2 && hp_pct <= 22 && !st.has_energy_shield(now_ms) && skill_ready(st, world, SK_TTNL, now_ms) {
            let boss = find_trung_uy_boss(st);
            let (sx, sy) = pick_safe_heal_spot(st, boss.as_ref(), &self.combat.ghost_mobs, world, now_ms);
            self.healing_edge = true;
            self.heal_x = sx;
            self.heal_y = sy;
            self.heal_started_ms = now_ms;
            move_camp_to(st, sx, sy, false, false, now_ms, &mut self.combat.last_move_ms, out);
            return Some(format!("Máu yếu ({}%) -> lùi góc hồi phục...", hp_pct));
        }
        None
    }

    fn try_cast_camp_buffs(
        &mut self,
        st: &mut SessionState,
        world: &SharedWorld,
        has_boss: bool,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) -> Option<String> {
        if !has_boss || now_ms - self.last_buff_cast_ms < 2_500 {
            return None;
        }
        if !st.has_energy_shield(now_ms) && skill_ready(st, world, SK_SHIELD, now_ms) {
            if let Some(sk_id) = find_skill_id(st, world, SK_SHIELD) {
                out.push(tx::select_skill(SK_SHIELD as i16));
                st.selected_skill_tpl = SK_SHIELD as i16;
                out.push(tx::skill_not_focus(9));
                st.skill_last_use_ms.insert(sk_id, now_ms);
                self.last_buff_cast_ms = now_ms;
                return Some("M59: bật Khiên Năng Lượng!".into());
            }
        }
        if st.gender == 2 && skill_ready(st, world, SK_MONKEY, now_ms) {
            if let Some(sk_id) = find_skill_id(st, world, SK_MONKEY) {
                out.push(tx::select_skill(SK_MONKEY as i16));
                st.selected_skill_tpl = SK_MONKEY as i16;
                out.push(tx::skill_not_focus(6));
                st.skill_last_use_ms.insert(sk_id, now_ms);
                self.last_buff_cast_ms = now_ms;
                return Some("M59: Biến Khỉ hội đồng Trung Úy Trắng!".into());
            }
        }
        None
    }

    fn tick_ttnl(&mut self, st: &mut SessionState, world: &SharedWorld, now_ms: i64, out: &mut Vec<Packet>) {
        if self.ttnl_charging {
            if (!st.is_charge && now_ms - self.ttnl_start_ms >= 400) || now_ms - self.ttnl_start_ms >= 9_000 {
                self.stop_ttnl(st, out);
                return;
            }
            if now_ms - self.ttnl_last_tick_ms >= 1_000 {
                out.push(tx::skill_not_focus(2));
                self.ttnl_last_tick_ms = now_ms;
            }
            return;
        }
        if let Some(sk_id) = find_skill_id(st, world, SK_TTNL) {
            out.push(tx::select_skill(SK_TTNL as i16));
            st.selected_skill_tpl = SK_TTNL as i16;
            out.push(tx::skill_not_focus(1));
            st.skill_last_use_ms.insert(sk_id, now_ms);
            st.is_charge = true;
            self.ttnl_charging = true;
            self.ttnl_start_ms = now_ms;
            self.ttnl_last_tick_ms = now_ms;
        }
    }

    fn stop_ttnl(&mut self, st: &mut SessionState, out: &mut Vec<Packet>) {
        if self.ttnl_charging || st.is_charge {
            if !st.is_die && st.hp > 0 {
                out.push(tx::skill_not_focus(3));
            }
            self.ttnl_charging = false;
            st.is_charge = false;
        }
    }

    pub(crate) fn tick_exit_camp(
        &mut self,
        st: &mut SessionState,
        world: &SharedWorld,
        reason: &str,
        now_ms: i64,
        out: &mut Vec<Packet>,
        events: &mut Vec<BotEvent>,
    ) -> (&'static str, String) {
        self.stop_ttnl(st, out);
        if self.exit_started_ms == 0 {
            self.exit_started_ms = now_ms;
        }
        if st.capsule.open && !st.capsule.maps.is_empty() {
            let planet_hint = match st.gender {
                1 => "guru",
                2 => "vegeta",
                _ => "kame",
            };
            let idx = st
                .capsule
                .maps
                .iter()
                .position(|(n, _)| fold_vi(n).replace(' ', "").contains(planet_hint))
                .or_else(|| {
                    st.capsule.maps.iter().position(|(n, _)| {
                        let f = fold_vi(n).replace(' ', "");
                        f.contains("venha") || f.contains("bamboo") || f.contains("lang")
                    })
                })
                .unwrap_or(0);
            out.push(tx::capsule_select(idx as i8));
            st.capsule.open = false;
            self.capsule_used_ms = now_ms;
            return ("DT_S4", format!("{} (bay Capsule ra ngoài)...", reason));
        }
        if now_ms - self.exit_started_ms < 14_000 {
            if let Some((_, cap_tpl)) = find_capsule_slot(st, world) {
                if now_ms - self.capsule_used_ms >= 4_500 {
                    out.push(tx::use_item(0, 1, -1, cap_tpl));
                    self.capsule_used_ms = now_ms;
                }
                return ("DT_S4", format!("{} (mở Capsule)...", reason));
            }
        }
        events.push(BotEvent::FastRelog(reason.to_string()));
        ("DT_S4", format!("{} (relog nhanh thoát DT)...", reason))
    }
}
