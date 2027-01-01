use crate::bot::combat::{compute_effective_skill_cooldown_ms, MIN_GLOBAL_ATTACK_GAP_MS};
use crate::bot::potential::{effective_str_require, find_gift_capsule, tick_auto_equip};
use crate::bot::quest::{QuestEngine, STARTER_GIFTCODE};
use crate::bot::quest_catalog::{home_elder_npc_id, is_current_quest_target_boss, is_pay_pay_encounter_step, is_promo_menu};
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::{ItemMapState, OtherCharState, SessionState};
use crate::text::fold_vi;
use crate::world::shared::SharedWorld;
use crate::world::xmap::{move_toward, Navigator};

impl QuestEngine {
    pub fn try_attack_quest_boss(
        &mut self,
        st: &mut SessionState,
        world: &SharedWorld,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) -> Option<String> {
        let sub_fold = fold_vi(st.task.current_sub_name());
        if st.map_id == 47
            && (st.task.task_id < 10
                || is_pay_pay_encounter_step(st.task.task_id, st.task.index, &sub_fold))
        {
            self.was_fighting_quest_boss = false;
            return None;
        }
        let boss = st
            .others
            .iter()
            .find(|c| {
                c.char_id < 0
                    && c.hp > 0
                    && !c.is_die
                    && is_current_quest_target_boss(c, st)
                    && matches!(c.type_pk, 3 | 5)
            })
            .cloned();
        let Some(boss) = boss else {
            self.was_fighting_quest_boss = false;
            return None;
        };
        self.was_fighting_quest_boss = true;
        st.menu = None;
        if (st.hp_percent() <= 50 || st.mp_percent() <= 30)
            && st.has_bean_in_bag()
            && now_ms - self.last_boss_bean_ms >= 3500
        {
            if let Some(bean_tpl) = st.find_bean_template_id(world) {
                self.last_boss_bean_ms = now_ms;
                out.push(tx::use_item(0, 1, -1, bean_tpl));
            }
        }
        st.cdir = if boss.x >= st.cx { 1 } else { -1 };
        if (st.cx - boss.x).abs() > 52 || (st.cy - boss.y).abs() > 52 {
            let mut dst_x = boss.x + if st.cx < boss.x { -22 } else { 22 };
            if (dst_x - st.cx).abs() <= 4 && (boss.y - st.cy).abs() <= 4 {
                dst_x = boss.x;
            }
            move_toward(st, dst_x, boss.y, 84, true, now_ms, &mut self.last_move_ms, out);
            if (st.cx - boss.x).abs() > 52 || (st.cy - boss.y).abs() > 52 {
                return Some(format!("Áp sát Boss: {}", boss.name));
            }
        }
        if now_ms - self.last_action_ms >= MIN_GLOBAL_ATTACK_GAP_MS {
            if let Some(sk_tpl) = pick_best_attack_skill(st, world, now_ms) {
                self.last_action_ms = now_ms;
                if st.selected_skill_tpl != sk_tpl {
                    st.selected_skill_tpl = sk_tpl;
                    out.push(tx::select_skill(sk_tpl));
                }
                st.skill_last_use_ms.insert(sk_tpl, now_ms);
                out.push(tx::attack_char(boss.char_id, st.cdir));
            }
        }
        Some(format!("Giao chiến Boss: {} ({} HP)", boss.name, boss.hp))
    }

    /// Locks `hold_armor_off_for_pay_pay` BEFORE `tick_auto_equip` whenever staging on Map 46/1
    /// for NV#10.1 Tàu Pảy Pảy (including multi-hop retries via Map 1).
    pub fn lock_pay_pay_armor_if_staging(
        &mut self,
        st: &SessionState,
        nav_target: Option<u16>,
        nav_busy: bool,
        boss_power_gate: i64,
    ) {
        if matches!(st.map_id, 46 | 1)
            && Self::is_pay_pay_battle_step(st)
            && (nav_target == Some(47) || (!nav_busy && (boss_power_gate <= 0 || st.power >= boss_power_gate)))
        {
            self.hold_armor_off_for_pay_pay = true;
        }
    }

    /// Intercepts multi-hop `nav.goto(47, ...)` on staging Map 46/1 so armor is unequipped BEFORE
    /// entering Map 47 (fixes infinite retry failure loop when approaching Map 47 via Map 1).
    pub fn try_unequip_armor_before_nav_to_47(
        &mut self,
        st: &SessionState,
        world: &SharedWorld,
        dst_map: u16,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) -> Option<String> {
        if dst_map == 47 && matches!(st.map_id, 46 | 1) && Self::is_pay_pay_battle_step(st) {
            self.try_unequip_armor_at_karin(st, world, now_ms, out)
        } else {
            None
        }
    }

    /// Returns `true` when the active main quest step is the actual Tàu Pảy Pảy boss fight
    /// (Map 47, NV#10.1), excluding the earlier encounter/flee step and NPC report/talk steps.
    pub fn is_pay_pay_battle_step(st: &SessionState) -> bool {
        let sub_fold = fold_vi(st.task.current_sub_name());
        if is_pay_pay_encounter_step(st.task.task_id, st.task.index, &sub_fold) {
            return false;
        }
        if st.task.current_npc_id() >= 0
            || ["baocao", "noichuyen", "thanmeo"].iter().any(|k| sub_fold.contains(k))
        {
            return false;
        }
        sub_fold.contains("pay") || (st.task.task_id == 10 && st.task.index == 1)
    }

    pub fn try_unequip_armor_at_karin(
        &mut self,
        st: &SessionState,
        world: &SharedWorld,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) -> Option<String> {
        let has_armor = st
            .body
            .first()
            .and_then(|o| o.as_ref())
            .filter(|it| world.item_type(it.template_id) == 0);
        let Some(armor) = has_armor else {
            self.hold_armor_off_for_pay_pay = true;
            self.need_reequip_armor_at_karin = true;
            return None;
        };
        self.hold_armor_off_for_pay_pay = true;
        self.need_reequip_armor_at_karin = true;
        self.pay_pay_removed_armor_id = armor.template_id;
        if st.free_bag_slots() < 1 {
            return None;
        }
        if self.pay_pay_armor_start_ms == 0 {
            self.pay_pay_armor_start_ms = now_ms;
        }
        if now_ms - self.pay_pay_armor_start_ms >= 3500 {
            return None;
        }
        if now_ms - self.pay_pay_last_act_ms >= 500 {
            self.pay_pay_last_act_ms = now_ms;
            out.push(tx::get_item(5, 0));
        }
        Some("Tháo Áo trước khi đánh Tàu Pảy Pảy...".into())
    }

    pub fn handle_pay_pay_armor_reequip(
        &mut self,
        st: &SessionState,
        world: &SharedWorld,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) -> Option<String> {
        let at_karin_prep = matches!(st.map_id, 46 | 1);
        if !at_karin_prep {
            self.pay_pay_armor_start_ms = 0;
        }
        if !at_karin_prep && st.map_id != 47 {
            self.hold_armor_off_for_pay_pay = false;
        }
        if !self.need_reequip_armor_at_karin || at_karin_prep || st.is_loading_map {
            return None;
        }
        if st.body.first().and_then(|o| o.as_ref()).is_some() {
            self.need_reequip_armor_at_karin = false;
            self.hold_armor_off_for_pay_pay = false;
            self.pay_pay_removed_armor_id = -1;
            return None;
        }
        let ready = st.map_id != 47 || find_tau_pay_pay(st).is_some() || now_ms - st.map_entered_ms >= 6500;
        if !ready {
            return None;
        }
        let meta = world.meta.read().ok();
        let found = st.bag.iter().flatten().find(|it| {
            if world.item_type(it.template_id) != 0 {
                return false;
            }
            if let Some(m) = meta.as_ref().and_then(|m| m.items.get(&it.template_id)) {
                if m.gender != 3 && m.gender != st.gender {
                    return false;
                }
                if effective_str_require(&it.options, m.str_require as i64) > st.power {
                    return false;
                }
            }
            self.pay_pay_removed_armor_id < 0 || it.template_id == self.pay_pay_removed_armor_id
        });
        let Some(armor) = found else {
            self.need_reequip_armor_at_karin = false;
            self.hold_armor_off_for_pay_pay = false;
            return None;
        };
        if now_ms - self.pay_pay_last_act_ms >= 850 {
            self.pay_pay_last_act_ms = now_ms;
            out.push(tx::get_item(4, armor.index_ui));
        }
        // Non-blocking: equip in parallel without delaying boss combat on Map 47!
        None
    }

    pub fn find_quest_ground_item(
        &self,
        st: &SessionState,
        world: &SharedWorld,
        shared_loot: &crate::bot::loot_pick::LootPickState,
        sub_fold: &str,
        task_npc_id: i8,
        now_ms: i64,
    ) -> Option<ItemMapState> {
        let want_meat = sub_fold.contains("duiga") || sub_fold.contains("duiheo");
        let want_baby = task_npc_id < 0 && (sub_fold.contains("duabe") || sub_fold.contains("saobang") || st.task.task_id == 3);
        let want_book = sub_fold.contains("truyen") || sub_fold.contains("doremon");
        let want_ball = sub_fold.contains("ngocrong") || sub_fold.contains("7sao");
        for im in &st.items {
            let key = crate::bot::loot_pick::make_loot_key(im);
            if shared_loot.is_skipped(&key, now_ms) {
                continue;
            }
            if im.player_id != -1 && im.player_id != 0 && im.player_id != st.char_id && im.player_id != -st.char_id {
                continue;
            }
            let id = im.template_id;
            let iname = fold_vi(&world.item_name(id));
            if world.item_type(id) == 21 { return Some(im.clone()); }
            if (id == 73 || id == 75) && want_meat { return Some(im.clone()); }
            if want_baby && (id == 78 || iname.contains("duabe")) { return Some(im.clone()); }
            if want_book && (id == 85 || iname.contains("truyen") || iname.contains("doremon")) { return Some(im.clone()); }
            if (14..=20).contains(&id) && (want_ball || (id == 20 && st.free_bag_slots() > 0)) { return Some(im.clone()); }
        }
        None
    }

    pub fn run_make_friend(
        &mut self,
        st: &SessionState,
        sub_fold: &str,
        nav: &mut Navigator,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) -> (String, bool) {
        let target_g: i8 = if sub_fold.contains("traidat") {
            0
        } else if sub_fold.contains("namec") {
            1
        } else if sub_fold.contains("xayda") {
            2
        } else {
            -1
        };
        let hub = if target_g >= 0 { target_g as u16 * 7 } else { st.gender as u16 * 7 };
        if st.map_id != hub {
            nav.goto(hub, st.map_id);
            return ("Đi tìm người kết bạn".into(), false);
        }
        for ch in &st.others {
            if ch.char_id <= 0 || ch.char_id == st.char_id || ch.hp <= 0 || ch.is_die {
                continue;
            }
            if target_g >= 0 && ch.gender != target_g {
                continue;
            }
            if self.friend_tried_until.get(&ch.char_id).map(|&u| now_ms < u).unwrap_or(false) {
                continue;
            }
            if now_ms - self.last_action_ms >= 2000 {
                self.last_action_ms = now_ms;
                self.friend_tried_until.insert(ch.char_id, now_ms + 15_000);
                out.push(tx::friend(1, ch.char_id));
            }
            return (format!("Kết bạn với {}", ch.name), false);
        }
        let sw = now_ms - self.last_friend_switch_ms >= 11_000;
        if sw {
            self.last_friend_switch_ms = now_ms;
        }
        ("Tìm người chơi để kết bạn...".into(), sw)
    }

    pub fn run_auto_join_clan(
        &mut self,
        st: &SessionState,
        query: &str,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) -> String {
        if now_ms - self.last_clan_join_ms < 4500 {
            return format!("Tìm Bang: {}", query);
        }
        self.last_clan_join_ms = now_ms;
        self.clan_join_attempts += 1;
        let qf = fold_vi(query);
        for (cid, name, cur, max) in &st.clan_candidates {
            if cur >= max {
                continue;
            }
            if qf.is_empty() || fold_vi(name).contains(&qf) {
                out.push(tx::clan_message(2, None, *cid));
                return format!("Xin vào Bang {}", name);
            }
        }
        out.push(tx::search_clan(query));
        format!("Tìm Bang: {}", query)
    }

    pub fn run_giftcode_step(
        &mut self,
        st: &mut SessionState,
        world: &SharedWorld,
        nav: &mut Navigator,
        now_ms: i64,
        force_manual: bool,
        out: &mut Vec<Packet>,
    ) -> Option<String> {
        let starter_prof = crate::bot::profile::FarmProfile {
            auto_equip_gear: true,
            ..Default::default()
        };
        let mut dummy_acc = crate::bot::accessory::AccessoryEquipState::default();
        if find_gift_capsule(st, world).is_some() && st.free_bag_slots() >= 1 {
            tick_auto_equip(st, world, &starter_prof, self.hold_armor_off_for_pay_pay, now_ms, &mut self.last_equip_ms, &mut dummy_acc, out);
            return Some("Đang mở Cap thời trang lấy Cải trang...".into());
        }
        if self.giftcode_submitted_ms > 0 && now_ms - self.giftcode_submitted_ms < 3500 {
            tick_auto_equip(st, world, &starter_prof, self.hold_armor_off_for_pay_pay, now_ms, &mut self.last_equip_ms, &mut dummy_acc, out);
            return Some("Chờ nhận và mặc quà mã tân thủ...".into());
        }
        if self.giftcode_done {
            return None;
        }
        if !force_manual {
            let has_disguise = st.body.get(5).and_then(|o| o.as_ref()).is_some();
            if st.task.task_id < 1 || st.task.task_id > 8 || st.power > 150_000 || has_disguise {
                self.giftcode_done = true;
                return None;
            }
        }
        let home_map = st.gender as u16 + 21;
        if st.map_id != home_map {
            nav.goto(home_map, st.map_id);
            return Some(format!("Về nhà nhập code {}", STARTER_GIFTCODE));
        }
        if self.giftcode_start_ms == 0 {
            self.giftcode_start_ms = now_ms;
        }
        if now_ms - self.giftcode_start_ms > 35_000 || self.giftcode_tries >= 6 {
            self.giftcode_done = true;
            return None;
        }
        if let Some(menu) = st.menu.clone() {
            if now_ms - self.last_menu_click_ms < 650 {
                return Some("Chọn menu nhập mã tân thủ...".into());
            }
            self.last_menu_click_ms = now_ms;
            if is_promo_menu(&menu.options) {
                let dec = find_menu_idx(&menu.options, &["tuchoi", "khong", "dong", "boqua"]).unwrap_or(0);
                st.menu = None;
                out.push(if menu.use_cmd22 {
                    tx::menu(menu.npc_id as i8, dec, 0)
                } else {
                    tx::confirm_menu(menu.npc_id, dec)
                });
                self.last_npc_open_ms = now_ms + 800;
                return Some("Đóng menu quảng cáo".into());
            }
            if let Some(gi) = find_menu_idx(&menu.options, &["nhanqua", "nhapmatanthu", "matanthu", "gift", "code", "maqua", "quatang", "nhapma", "tanthu"]) {
                st.menu = None;
                self.pending_giftcode = Some(STARTER_GIFTCODE.into());
                self.last_npc_open_ms = now_ms + 3000;
                out.push(if menu.use_cmd22 {
                    tx::menu(menu.npc_id as i8, gi, 0)
                } else {
                    tx::confirm_menu(menu.npc_id, gi)
                });
                return Some(format!("Mở ô nhập mã {}", STARTER_GIFTCODE));
            }
            if self.giftcode_tries < 3 {
                if let Some(si) = find_menu_idx(&menu.options, &["noichuyen", "chucnang", "sukien", "khac"]) {
                    st.menu = None;
                    self.giftcode_tries += 1;
                    out.push(if menu.use_cmd22 {
                        tx::menu(menu.npc_id as i8, si, 0)
                    } else {
                        tx::confirm_menu(menu.npc_id, si)
                    });
                    return Some("Tìm mục nhập mã tân thủ...".into());
                }
            }
            st.menu = None;
            self.giftcode_tries += 2;
            if self.giftcode_tries >= 5 {
                self.giftcode_done = true;
            }
            return Some("Thử mở lại NPC Ông".into());
        }
        let elder = home_elder_npc_id(st.gender);
        Some(self.interact_npc(st, elder, now_ms, out))
    }
}

fn find_menu_idx(opts: &[String], keys: &[&str]) -> Option<i8> {
    for (i, o) in opts.iter().enumerate() {
        let f = fold_vi(o);
        if keys.iter().any(|k| f.contains(k)) {
            return Some(i as i8);
        }
    }
    None
}

pub fn find_tau_pay_pay(st: &SessionState) -> Option<&OtherCharState> {
    st.others.iter().find(|c| {
        c.char_id < 0 && c.hp > 0 && !c.is_die && ["pay", "tau", "77"].iter().any(|k| fold_vi(&c.name).contains(k))
    })
}

pub fn pick_best_attack_skill(st: &SessionState, world: &SharedWorld, now_ms: i64) -> Option<i16> {
    let meta = world.meta.read().ok()?;
    let mut best: Option<(i16, i16)> = None;
    for &sk_id in &st.skill_ids {
        let Some(sk) = meta.skills.get(&sk_id) else { continue };
        if matches!(sk.skill_type, 2 | 3 | 4) {
            continue;
        }
        let last = st.skill_last_use_ms.get(&(sk.template_id as i16)).copied().unwrap_or(0);
        let eff_cd = compute_effective_skill_cooldown_ms(sk.cooldown_ms, sk.skill_type, sk.template_id);
        if now_ms - last < eff_cd {
            continue;
        }
        let need_mp = if sk.mana_use_type == 1 {
            (st.mp_max * sk.mana_use as i64) / 100
        } else {
            sk.mana_use as i64
        };
        if st.mp < need_mp {
            continue;
        }
        if best.map(|(_, d)| sk.damage > d).unwrap_or(true) {
            best = Some((sk.template_id as i16, sk.damage));
        }
    }
    best.map(|(t, _)| t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bot::fsm::BotFsm;
    use crate::bot::profile::FarmProfile;
    use crate::state::{ItemSlot, ScreenPhase};
    use crate::world::graph::MapGraph;
    use crate::world::shared::ItemTemplateMeta;

    fn make_world_with_armor() -> std::sync::Arc<SharedWorld> {
        let w = SharedWorld::load(std::path::Path::new("__nonexistent_test_dir__"));
        {
            let mut m = w.meta.write().unwrap();
            m.items.insert(0, ItemTemplateMeta { id: 0, item_type: 0, gender: 0, name: "Áo vải 3 lỗ".into(), str_require: 0 });
            m.items.insert(13, ItemTemplateMeta { id: 13, item_type: 6, gender: 3, name: "Đậu thần cấp 1".into(), str_require: 0 });
        }
        w
    }

    #[test]
    fn pay_pay_retry_unequips_armor_at_map1_during_nav_and_reequips_only_armor_on_map47() {
        let world = make_world_with_armor();
        let graph = MapGraph::nro_default();
        let mut prof = FarmProfile::default();
        prof.milestone_mode = "moc_3_map12k".into();
        let mut fsm = BotFsm::new(prof);
        let mut st = SessionState::default();
        st.phase = ScreenPhase::InWorld;
        st.char_name = "zmnjyka8".into();
        st.gender = 0;
        st.power = 380_000;
        st.hp = 1500;
        st.hp_max = 1500;
        st.mp = 500;
        st.mp_max = 500;
        st.map_id = 1; // Staging map en route 4 -> 3 -> 2 -> 1 -> 47
        st.task.task_id = 10;
        st.task.index = 1;
        st.task.sub_names = vec!["Đánh thắng Thần Mèo Karin".into(), "Tiêu diệt Tàu Pảy Pảy".into()];
        st.task.sub_npc_ids = vec![-1, -1];
        st.task.sub_map_ids = vec![46, 47];
        st.body = vec![Some(ItemSlot { template_id: 0, index_ui: 0, quantity: 1, options: vec![] })];
        st.bag = vec![
            Some(ItemSlot { template_id: 13, index_ui: 0, quantity: 5, options: vec![] }),
            None,
        ];
        // Prime last_task_sig on task 10:1 (bot was already on NV#10.1 when nav.goto(47, 4) began!)
        fsm.tick(&mut st, &graph, &world, 9_000);
        // Simulate active multi-hop nav targeting Map 47 (the exact retry path from Map 4!)
        fsm.quest.hold_armor_off_for_pay_pay = false;
        fsm.quest.need_reequip_armor_at_karin = false;
        fsm.quest.pay_pay_armor_start_ms = 0;
        fsm.quest.pay_pay_last_act_ms = 0;
        fsm.nav.goto(47, 1);

        let (pkts, _evs) = fsm.tick(&mut st, &graph, &world, 10_000);
        assert!(
            fsm.quest.hold_armor_off_for_pay_pay,
            "must hold armor off while staging at Map 1 (state={} status={})",
            fsm.fsm_state,
            fsm.status_text
        );
        assert!(fsm.quest.need_reequip_armor_at_karin, "must arm re-equip for Map 47");
        // Must send get_item(5, 0) unequip packet and NOT auto-equip or rush Map 47 yet
        assert!(
            pkts.iter().any(|p| p.cmd == -40 && p.data == vec![5, 0]),
            "must unequip armor on Map 1 during nav.goto(47), got {:?}",
            pkts.iter().map(|p| (p.cmd, &p.data)).collect::<Vec<_>>()
        );

        // Server ACKs unequip: body[0] = None, armor moves to bag[1]
        st.body[0] = None;
        st.bag[1] = Some(ItemSlot { template_id: 0, index_ui: 1, quantity: 1, options: vec![] });
        // Enter Map 47 before Tàu Pảy Pảy spawns: must NOT re-equip prematurely
        st.map_id = 47;
        st.map_entered_ms = 12_000;
        fsm.nav.cancel();
        let mut out = Vec::new();
        fsm.quest.handle_pay_pay_armor_reequip(&st, &world, 13_000, &mut out);
        assert!(out.is_empty(), "must wait for Tàu Pảy Pảy before re-equipping armor");

        // Tàu Pảy Pảy spawns -> must re-equip ONLY armor (bag index 1), never bean (index 0)
        st.others.push(OtherCharState {
            char_id: -77,
            clan_id: -1,
            name: "Tàu Pảy Pảy".into(),
            gender: 0,
            type_pk: 3,
            c_flag: 0,
            hp: 15_000,
            max_hp: 15_000,
            x: 300,
            y: 336,
            is_die: false,
        });
        fsm.quest.handle_pay_pay_armor_reequip(&st, &world, 14_000, &mut out);
        assert!(
            out.iter().any(|p| p.cmd == -40 && p.data == vec![4, 1]),
            "must re-equip armor from bag slot 1 on Tàu Pảy Pảy spawn, got {:?}",
            out.iter().map(|p| (p.cmd, &p.data)).collect::<Vec<_>>()
        );
    }
}
