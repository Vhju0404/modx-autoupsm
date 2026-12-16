use crate::bot::combat::{compute_effective_skill_cooldown_ms, MIN_GLOBAL_ATTACK_GAP_MS};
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
            let (safe_x, safe_y) = if st.tile_types_ready {
                st.map_grid
                    .as_ref()
                    .map(|g| crate::world::pathfind::sanitize_open_point(g, &st.tile_types, dst_x, boss.y))
                    .unwrap_or((dst_x, boss.y))
            } else {
                (dst_x, boss.y)
            };
            let boss_hop = if st.can_auto_play { 84 } else { 48 };
            move_toward(st, safe_x, safe_y, boss_hop, true, now_ms, &mut self.last_move_ms, out);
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
        if now_ms - self.pay_pay_armor_start_ms >= 1400 {
            return None;
        }
        if now_ms - self.pay_pay_last_act_ms >= 400 {
            self.pay_pay_last_act_ms = now_ms;
            out.push(tx::get_item(5, 0));
        }
        Some("Tháo Áo trên Tháp Karin...".into())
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
        let meta = match world.meta.read() {
            Ok(m) => m,
            Err(_) => return None,
        };
        let found = st.bag.iter().flatten().find(|it| {
            let Some(tpl) = meta.items.get(&it.template_id) else { return false; };
            if tpl.item_type != 0 { return false; }
            if tpl.gender != 3 && tpl.gender != st.gender { return false; }
            if crate::bot::potential::effective_str_require(&it.options, tpl.str_require as i64) > st.power {
                return false;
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
        let want_meat = [
            "duiga", "duiheo", "drumstick", "chickenthigh", "chicken", "thigh",
            "pahaayam", "paha", "daging",
        ]
        .iter()
        .any(|k| sub_fold.contains(k));
        let want_baby = task_npc_id < 0
            && (["duabe", "saobang", "baby", "child", "shootingstar", "meteor", "bayi", "bocah", "anak", "bintangjatuh"]
                .iter()
                .any(|k| sub_fold.contains(k))
                || st.task.task_id == 3);
        let want_book = ["truyen", "doremon", "comic", "komik"].iter().any(|k| sub_fold.contains(k));
        let want_ball = ["ngocrong", "7sao", "dragonball", "7star", "bolanaga", "7bintang"].iter().any(|k| sub_fold.contains(k));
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
            if want_baby && (id == 78 || ["duabe", "child", "baby", "bocah", "bayi"].iter().any(|k| iname.contains(k))) { return Some(im.clone()); }
            if want_book && (id == 85 || ["truyen", "doremon", "comic", "komik"].iter().any(|k| iname.contains(k))) { return Some(im.clone()); }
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
        let target_g: i8 = if ["traidat", "earth", "bumi"].iter().any(|k| sub_fold.contains(k)) {
            0
        } else if ["namec", "namek"].iter().any(|k| sub_fold.contains(k)) {
            1
        } else if ["xayda", "saiya", "saiyan"].iter().any(|k| sub_fold.contains(k)) {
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
        if st.free_bag_slots() >= 1 {
            if let Some((idx, tid)) = crate::bot::potential::find_gift_capsule_excluding(st, world, &self.capsule_blocked_tids) {
                if self.capsule_open_start_ms == 0 {
                    self.capsule_open_start_ms = now_ms;
                }
                if self.capsule_open_tries >= 5 || now_ms - self.capsule_open_start_ms >= 10_000 {
                    if !self.capsule_blocked_tids.contains(&tid) {
                        self.capsule_blocked_tids.push(tid);
                    }
                    self.capsule_open_start_ms = 0;
                    self.capsule_open_tries = 0;
                } else {
                    if self.capsule_last_use_ms == 0 || now_ms - self.capsule_last_use_ms >= 1500 {
                        self.capsule_last_use_ms = now_ms;
                        self.capsule_open_tries = self.capsule_open_tries.saturating_add(1);
                        out.push(tx::use_item(0, 1, idx, -1));
                    }
                    return Some("Đang mở Cap thời trang lấy Cải trang...".into());
                }
            } else {
                self.capsule_open_start_ms = 0;
                self.capsule_open_tries = 0;
            }
        }
        if self.giftcode_submitted_ms > 0 && now_ms - self.giftcode_submitted_ms < 3500 {
            crate::bot::potential::tick_auto_equip_with_guards(
                st, world, true, self.hold_armor_off_for_pay_pay, false, false,
                &self.capsule_blocked_tids, None, now_ms, &mut self.last_equip_ms, out,
            );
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
                let dec = menu.options.iter().position(|o| crate::bot::i18n::is_decline_option(&fold_vi(o))).unwrap_or(0) as i8;
                st.menu = None;
                out.push(if menu.use_cmd22 {
                    tx::menu(menu.npc_id as i8, dec, 0)
                } else {
                    tx::confirm_menu(menu.npc_id, dec)
                });
                self.last_npc_open_ms = now_ms + 800;
                return Some("Đóng menu quảng cáo".into());
            }
            if let Some(gi) = find_menu_idx(
                &menu.options,
                &[
                    "nhanqua", "nhapmatanthu", "matanthu", "gift", "code", "maqua", "quatang",
                    "nhapma", "tanthu", "hadiah", "kode", "newbie", "pemula", "reward",
                ],
            ) {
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
                if let Some(si) = find_menu_idx(
                    &menu.options,
                    &["noichuyen", "chucnang", "sukien", "khac", "chat", "talk", "mengobrol", "event", "function", "other", "lainnya"],
                ) {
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
        c.char_id < 0
            && c.hp > 0
            && !c.is_die
            && ["pay", "tau", "77", "taopaipai", "mercenarytao"]
                .iter()
                .any(|k| fold_vi(&c.name).contains(k))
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
