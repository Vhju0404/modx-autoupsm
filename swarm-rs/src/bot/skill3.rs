use std::collections::HashMap;

use crate::bot::fsm::BotEvent;
use crate::bot::profile::FarmProfile;
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::SessionState;
use crate::text::fold_vi;
use crate::world::shared::{SharedWorld, SkillMeta};

pub const SKILL_TDHS: i8 = 6;
pub const SKILL_TRI_THUONG: i8 = 7;
pub const SKILL_TTNL: i8 = 8;

pub const TTNL_TICK_INTERVAL_MS: i64 = 1_000;
pub const TTNL_MAX_DURATION_MS: i64 = 11_500;
pub const NAMEK_ARM_DELAY_MS: i64 = 500;
pub const NAMEK_POST_HEAL_HOLD_MS: i64 = 200;
pub const NAMEK_VERIFY_DELAY_MS: i64 = 1_800;

/// Allowed Skill 3 template ID by planet: NM=7 (Trị thương), XD=8 (TTNL), TD=None (skipped completely).
pub fn allowed_skill3_id(gender: i8) -> Option<i8> {
    match gender {
        1 => Some(SKILL_TRI_THUONG),
        2 => Some(SKILL_TTNL),
        _ => None,
    }
}

/// Classify a Skill 3 book item name (6=TDHS, 7=Trị thương, 8=TTNL, None=non-Skill3 book) — VN + EN + ID.
pub fn classify_skill3_book_name(name: &str) -> Option<i8> {
    let f = fold_vi(name);
    if f.is_empty() { return None; }
    if f.contains("thaiduonghasan") || f.contains("solarflare") { Some(SKILL_TDHS) }
    else if f.contains("trithuong") || f.contains("rescure") || f.contains("rescue") { Some(SKILL_TRI_THUONG) }
    else if f.contains("taitaonangluong") || f.contains("bookofenergy") || f.contains("bukuenergy") || f.contains("regenerate") { Some(SKILL_TTNL) }
    else { None }
}

pub fn is_skill3_confirm_text(text: &str, auto_skill3: bool, char_gender: i8) -> bool {
    let f = fold_vi(text);
    let has_verb = ["cochacmuondung", "muonhoc", "sudung", "areyousure", "wanttouse", "wanttolearn", "use", "learn", "yakin", "menggunakan", "pakai", "belajar"]
        .iter().any(|k| f.contains(k));
    if !has_verb || f.contains("thaiduonghasan") || f.contains("solarflare") || !auto_skill3 { return false; }
    (char_gender == 1 && (f.contains("trithuong") || f.contains("rescure") || f.contains("rescue")))
        || (char_gender == 2 && (f.contains("taitaonangluong") || f.contains("bookofenergy") || f.contains("bukuenergy") || f.contains("regenerate")))
}

pub fn skill3_book_retry_cooldown_ms(attempt_num: u32) -> i64 {
    match attempt_num { 0 | 1 => 25_000, 2 => 120_000, _ => 300_000 }
}

pub fn is_regular_skill_book_confirm_text(text: &str) -> bool {
    let f = fold_vi(text);
    if classify_skill3_book_name(text).is_some() { return false; }
    ["cochacmuondung", "areyousure", "wanttouse", "yakin", "inginmenggunakan"].iter().any(|k| f.contains(k))
        && ["sach", "bikip", "book", "buku"].iter().any(|k| f.contains(k))
}

pub fn extract_book_level(name: &str) -> i32 {
    let f = fold_vi(name);
    if let Some(pos) = f.rfind("lv") {
        let rest = &f[pos + 2..];
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        if let Ok(n) = digits.parse::<i32>() {
            if n > 0 {
                return n;
            }
        }
    }
    1
}

/// Pick hotbar slot 0..10 for Skill 3: prefer slot 2 (Ô 3), else first empty slot; None if already attached or full.
pub fn pick_hotbar_slot_for_skill3(slots: &[i8; 10], skill3_id: i8) -> Option<usize> {
    if skill3_id < 0 || slots.contains(&skill3_id) {
        return None;
    }
    if slots[2] < 0 {
        return Some(2);
    }
    slots.iter().position(|&v| v < 0)
}

pub fn normalize_threshold_pct(raw_pct: i32) -> i32 {
    let v = if raw_pct > 0 { raw_pct } else { 30 };
    v.clamp(10, 95)
}

#[allow(dead_code)]
pub fn should_start_xayda_ttnl(
    auto_skill3: bool,
    gender: i8,
    hp: i64,
    hp_max: i64,
    mp: i64,
    mp_max: i64,
    threshold_pct: i32,
) -> bool {
    if !auto_skill3 || gender != 2 || hp <= 0 || hp_max <= 0 || mp_max <= 0 {
        return false;
    }
    let pct = normalize_threshold_pct(threshold_pct) as i64;
    hp * 100 < hp_max * pct || mp * 100 < mp_max * pct
}

pub fn should_stop_xayda_ttnl(hp: i64, hp_max: i64, mp: i64, mp_max: i64, elapsed_ms: i64) -> bool {
    if elapsed_ms >= TTNL_MAX_DURATION_MS {
        return true;
    }
    hp_max > 0 && mp_max > 0 && hp * 100 >= hp_max * 95 && mp * 100 >= mp_max * 95
}

pub fn should_cast_namek_self_heal(
    auto_skill3: bool,
    gender: i8,
    hp: i64,
    hp_max: i64,
    mp: i64,
    mp_max: i64,
    threshold_pct: i32,
) -> bool {
    if !auto_skill3 || gender != 1 || hp <= 0 || hp_max <= 0 || mp_max <= 0 {
        return false;
    }
    let eff = normalize_threshold_pct(threshold_pct).max(65) as i64;
    hp * 100 <= hp_max * eff || mp * 100 <= mp_max * eff
}

#[derive(Clone, Debug)]
pub struct HealCandidate {
    pub char_id: i32,
    pub name: String,
    pub clan_id: i32,
    pub c_flag: i8,
    pub type_pk: i8,
    pub x: i16,
    pub y: i16,
    pub hp: i64,
    pub hp_max: i64,
    pub is_die: bool,
}

/// Kiểm tra cờ PK & tư cách đồng đội hợp lệ cho Namek Trị thương (khớp canHsPlayer + test sống sv7).
pub fn is_friendly_heal_candidate(
    me_char_id: i32,
    me_clan_id: i32,
    me_flag: i8,
    group_farm_enabled: bool,
    c: &HealCandidate,
) -> bool {
    if c.char_id <= 0 || c.char_id == me_char_id || c.name.trim().is_empty() {
        return false;
    }
    if c.name.starts_with('$') || c.name.starts_with('#') || c.type_pk == 5 || c.type_pk == 3 {
        return false;
    }
    if me_flag == 0 {
        if c.c_flag != 0 {
            return false;
        }
    } else if c.c_flag != 0 && c.c_flag != me_flag {
        return false;
    }
    let same_clan = me_clan_id > 0 && c.clan_id == me_clan_id;
    if me_clan_id > 0 {
        return same_clan;
    }
    group_farm_enabled && me_flag != 8 && c.c_flag != 8 && me_flag == c.c_flag
}

/// Chọn mục tiêu Namek Trị thương: 1) Hồi sinh đồng đội chết, 2) Đồng đội yếu máu (Lv2+ ưu tiên cụm đông), 3) Tự buff.
#[allow(clippy::too_many_arguments)]
pub fn pick_namek_heal_target(
    me_char_id: i32,
    me_clan_id: i32,
    me_flag: i8,
    me_x: i16,
    me_y: i16,
    me_hp: i64,
    me_hp_max: i64,
    me_mp: i64,
    me_mp_max: i64,
    skill_level: i32,
    skill_dx: i16,
    auto_skill3: bool,
    nm_heal_team: bool,
    group_farm_enabled: bool,
    self_pct: i32,
    team_pct: i32,
    candidates: &[HealCandidate],
    backoff_until_ms: &HashMap<i32, i64>,
    now_ms: i64,
) -> Option<i32> {
    if !auto_skill3 || me_hp <= 0 || me_hp_max <= 0 || me_mp_max <= 0 {
        return None;
    }
    let eff_team_pct = (if team_pct > 0 { team_pct } else { 55 }).clamp(15, 95) as i64;
    let aoe_radius = (skill_dx as i32).max(120);
    let has_aoe = skill_level >= 2;

    if nm_heal_team && !candidates.is_empty() {
        let needy: Vec<&HealCandidate> = candidates
            .iter()
            .filter(|c| {
                if !is_friendly_heal_candidate(me_char_id, me_clan_id, me_flag, group_farm_enabled, c) {
                    return false;
                }
                if backoff_until_ms.get(&c.char_id).copied().unwrap_or(0) > now_ms {
                    return false;
                }
                let dead = c.is_die || c.hp <= 0;
                let low_hp = c.hp_max > 0 && c.hp * 100 <= c.hp_max * eff_team_pct;
                dead || low_hp
            })
            .collect();

        let mut best_id: Option<i32> = None;
        let mut best_score = i32::MIN;
        for (i, c) in needy.iter().enumerate() {
            let dead = c.is_die || c.hp <= 0;
            let hp_pct = if c.hp_max > 0 {
                ((c.hp * 100) / c.hp_max).clamp(0, 100) as i32
            } else {
                0
            };
            let mut score = if dead { 1000 } else { 500 + (100 - hp_pct) };
            if has_aoe {
                let cluster = needy
                    .iter()
                    .enumerate()
                    .filter(|(j, o)| {
                        *j != i
                            && (c.x as i32 - o.x as i32).abs() <= aoe_radius
                            && (c.y as i32 - o.y as i32).abs() <= aoe_radius
                    })
                    .count() as i32;
                score += cluster * 45;
            }
            let dist_pen = ((me_x as i32 - c.x as i32).abs() + (me_y as i32 - c.y as i32).abs()) / 40;
            score -= dist_pen;
            if score > best_score {
                best_score = score;
                best_id = Some(c.char_id);
            }
        }
        if best_id.is_some() {
            return best_id;
        }
    }

    if should_cast_namek_self_heal(auto_skill3, 1, me_hp, me_hp_max, me_mp, me_mp_max, self_pct) {
        Some(me_char_id)
    } else {
        None
    }
}

#[derive(Default)]
pub struct Skill3Engine {
    pub last_book_scan_ms: i64,
    pub last_attach_ms: i64,
    pub logged_attached_skill: Option<i8>,
    pub book_cooldown_until: HashMap<i16, i64>,
    pub book_attempts: HashMap<i16, u32>,
    pub last_learned_skill3_lv: i32,

    pub charging_ttnl: bool,
    pub charge_started_ms: i64,
    pub charge_start_hp: i64,
    pub charge_start_mp: i64,
    pub last_charge_tick_ms: i64,
    pub last_ttnl_stop_ms: i64,
    pub charge_map_id: u16,
    pub ttnl_kite_started_ms: i64,
    pub ttnl_last_move_ms: i64,

    pub pending_heal_fire_ms: i64,
    pub pending_heal_cd_ms: i64,
    pub pending_heal_map_id: u16,
    pub pending_heal_target_cid: i32,
    pub pending_heal_target_name: String,
    pub last_self_heal_ms: i64,
    pub post_heal_hold_until_ms: i64,
    pub heal_verify_at_ms: i64,
    pub heal_verify_target_cid: i32,
    pub heal_pre_hp: i64,
    pub heal_pre_mp: i64,
    pub heal_retry_used: bool,
    pub ally_heal_backoff_until_ms: HashMap<i32, i64>,
}

impl Skill3Engine {
    pub fn on_reconnect(&mut self) {
        self.charging_ttnl = false;
        self.charge_started_ms = 0;
        self.charge_start_hp = 0;
        self.charge_start_mp = 0;
        self.last_charge_tick_ms = 0;
        self.pending_heal_fire_ms = 0;
        self.pending_heal_target_cid = 0;
        self.pending_heal_target_name.clear();
        self.post_heal_hold_until_ms = 0;
        self.heal_verify_at_ms = 0;
        self.heal_verify_target_cid = 0;
        self.ally_heal_backoff_until_ms.clear();
        self.book_attempts.clear();
        self.book_cooldown_until.clear();
        self.logged_attached_skill = None;
    }

    pub fn abort_charge(&mut self, st: &mut SessionState, now_ms: i64, out: &mut Vec<Packet>) {
        if self.charging_ttnl || st.is_charge {
            if !st.is_die && st.hp > 0 && st.in_world() {
                out.push(tx::skill_not_focus(3));
            }
            self.charging_ttnl = false;
            st.is_charge = false;
            self.last_ttnl_stop_ms = now_ms;
        }
        self.pending_heal_fire_ms = 0;
        self.pending_heal_target_cid = 0;
        self.pending_heal_target_name.clear();
        self.post_heal_hold_until_ms = 0;
    }

    pub fn find_learned_skill(st: &SessionState, world: &SharedWorld, tpl_id: i8) -> Option<SkillMeta> {
        let meta = world.meta.read().ok()?;
        for sid in &st.skill_ids {
            if let Some(sk) = meta.skills.get(sid) {
                if sk.template_id == tpl_id {
                    return Some(sk.clone());
                }
            }
        }
        None
    }

    fn has_enough_mp(st: &SessionState, sk: &SkillMeta) -> bool {
        let need = match sk.mana_use_type {
            2 => 1,
            1 => (st.mp_max * sk.mana_use as i64) / 100,
            _ => sk.mana_use as i64,
        };
        st.mp >= need
    }

    fn is_support_skill_ready(st: &SessionState, sk: &SkillMeta, now_ms: i64) -> bool {
        if !Self::has_enough_mp(st, sk) {
            return false;
        }
        let last = st.skill_last_use_ms.get(&(sk.template_id as i16)).copied().unwrap_or(0);
        let eff_cd = (sk.cooldown_ms as i64 + 400).max(1_500);
        last == 0 || now_ms - last >= eff_cd
    }

    pub fn should_defer_bean(&self, st: &SessionState, prof: &FarmProfile, world: &SharedWorld, now_ms: i64) -> bool {
        if !prof.auto_skill3 || st.is_die || st.hp <= 0 || st.is_offline_map() {
            return false;
        }
        let Some(sk_id) = allowed_skill3_id(st.gender) else { return false };
        if st.hp_max > 0 && st.hp * 100 <= st.hp_max * 15 {
            return false;
        }
        if self.charging_ttnl || self.pending_heal_fire_ms > 0 {
            return true;
        }
        let Some(sk) = Self::find_learned_skill(st, world, sk_id) else { return false };
        if sk_id == SKILL_TTNL
            && (now_ms < self.last_ttnl_stop_ms
                || (st.mp_max > 0 && st.mp * 100 <= st.mp_max * 8 && now_ms - self.last_ttnl_stop_ms < 5_000))
        {
            return false;
        }
        if sk_id == SKILL_TRI_THUONG && self.last_self_heal_ms > 0 {
            let eff_cd = (sk.cooldown_ms as i64 + 500).max(1_500);
            if now_ms - self.last_self_heal_ms < eff_cd {
                return false;
            }
        }
        Self::is_support_skill_ready(st, &sk, now_ms)
    }

    pub fn tick_learn_and_attach(
        &mut self,
        st: &mut SessionState,
        prof: &FarmProfile,
        world: &SharedWorld,
        now_ms: i64,
        out: &mut Vec<Packet>,
        events: &mut Vec<BotEvent>,
    ) {
        // 1. Confirm pending cmd -43 item request dialog for Skill 3 (or allowed punch/blast skill book)
        if let Some((act, where_loc, index, info)) = st.pending_item_confirm.clone() {
            let confirm_sk3 = is_skill3_confirm_text(&info, prof.auto_skill3, st.gender);
            let confirm_reg = (prof.auto_use_punch_book || prof.auto_use_blast_book)
                && is_regular_skill_book_confirm_text(&info)
                && crate::bot::potential::should_auto_use_bag_skill_book(
                    prof.auto_use_punch_book,
                    prof.auto_use_blast_book,
                    &info,
                );
            if confirm_sk3 || confirm_reg {
                st.pending_item_confirm = None;
                let use_type = if act != 0 { 2 } else { 3 };
                out.push(tx::use_item(use_type, where_loc, index, -1));
                return;
            } else if classify_skill3_book_name(&info).is_some() || is_regular_skill_book_confirm_text(&info) {
                st.pending_item_confirm = None;
            }
        }

        let Some(sk_id) = allowed_skill3_id(st.gender) else { return };
        if !prof.auto_skill3 {
            return;
        }

        // 2. Scan bag for Skill 3 book (NM: Trị thương, XD: Tái tạo năng lượng)
        if now_ms - self.last_book_scan_ms >= 1_500 {
            self.last_book_scan_ms = now_ms;
            let learned_lv = Self::find_learned_skill(st, world, sk_id)
                .map(|s| (s.point as i32).max(1))
                .unwrap_or(0);
            if learned_lv > self.last_learned_skill3_lv {
                self.last_learned_skill3_lv = learned_lv;
                self.book_attempts.clear();
                self.book_cooldown_until.clear();
            }
            if let Ok(meta) = world.meta.read() {
                for it in st.bag.iter().flatten() {
                    let Some(tpl) = meta.items.get(&it.template_id) else { continue };
                    let book_sk = classify_skill3_book_name(&tpl.name)
                        .or_else(|| crate::bot::i18n::skill_id_from_book_template_id(tpl.id).filter(|&id| matches!(id, 6..=8)));
                    if tpl.item_type != 7 || book_sk != Some(sk_id) { continue; }
                    if tpl.gender != 3 && tpl.gender != st.gender {
                        continue;
                    }
                    if (tpl.str_require as i64) > st.power {
                        continue;
                    }
                    if extract_book_level(&tpl.name) != learned_lv + 1 {
                        continue;
                    }
                    if self.book_cooldown_until.get(&tpl.id).copied().unwrap_or(0) > now_ms {
                        continue;
                    }
                    let tries = self.book_attempts.entry(tpl.id).or_insert(0);
                    *tries = tries.saturating_add(1);
                    let attempt_num = *tries;
                    self.book_cooldown_until
                        .insert(tpl.id, now_ms + skill3_book_retry_cooldown_ms(attempt_num));
                    if attempt_num == 1 {
                        events.push(BotEvent::QuestInfo(format!("Tự học Skill 3: {}", tpl.name)));
                    }
                    out.push(tx::use_item(0, 1, it.index_ui, -1));
                    return;
                }
            }
        }

        // 3. Auto-attach learned Skill 3 to server hotbar (cmd -113)
        let Some(sk) = Self::find_learned_skill(st, world, sk_id) else { return };
        if !st.key_skill_loaded && st.map_entered_ms > 0 && now_ms - st.map_entered_ms < 3_000 {
            return;
        }
        if now_ms - self.last_attach_ms < 3_500 {
            return;
        }
        if let Some(slot) = pick_hotbar_slot_for_skill3(&st.key_skill, sk_id) {
            st.key_skill[slot] = sk_id;
            self.last_attach_ms = now_ms;
            out.push(tx::change_on_key_scr(&st.key_skill));
            if self.logged_attached_skill != Some(sk_id) {
                self.logged_attached_skill = Some(sk_id);
                events.push(BotEvent::QuestInfo(format!(
                    "Tự gắn Skill 3 ({}) vào Ô {}",
                    sk.name,
                    slot + 1
                )));
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn tick_support(
        &mut self,
        st: &mut SessionState,
        prof: &FarmProfile,
        world: &SharedWorld,
        nav_busy: bool,
        has_bat_tu: bool,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) -> Option<String> {
        self.maybe_verify_last_heal(st, now_ms);

        // Namek Phase 2: fire 4-byte cmd -60 (bản thân hoặc đồng đội) after 500ms arm delay
        if self.pending_heal_fire_ms > 0 {
            if !prof.auto_skill3 || st.is_die || st.hp <= 0 || st.is_offline_map() || st.map_id != self.pending_heal_map_id {
                self.pending_heal_fire_ms = 0;
                self.pending_heal_target_cid = 0;
                self.pending_heal_target_name.clear();
                return None;
            }
            let target_cid = if self.pending_heal_target_cid > 0 { self.pending_heal_target_cid } else { st.char_id };
            let lbl = if target_cid == st.char_id || self.pending_heal_target_name.is_empty() {
                format!("Namek tự buff Trị thương (HP {}% · KI {}%)", st.hp_percent(), st.mp_percent())
            } else {
                format!("Namek buff Trị thương cho {}!", self.pending_heal_target_name)
            };
            if now_ms < self.pending_heal_fire_ms {
                return Some(lbl);
            }
            self.pending_heal_fire_ms = 0;
            self.pending_heal_target_cid = 0;
            self.pending_heal_target_name.clear();
            self.send_namek_heal(st, target_cid, now_ms, out);
            return Some(lbl);
        }

        if now_ms < self.post_heal_hold_until_ms {
            return Some(format!(
                "Namek tự buff Trị thương (HP {}% · KI {}%)",
                st.hp_percent(),
                st.mp_percent()
            ));
        }

        // Xayda active TTNL charging loop (1 -> 2 every 1000ms -> 3; stops immediately on server cancel -45/3 or 2.6s stall)
        if self.charging_ttnl {
            let elapsed = now_ms - self.charge_started_ms;
            if !prof.auto_skill3 || st.is_die || st.hp <= 0 || st.is_offline_map() || st.map_id != self.charge_map_id {
                if !st.is_die && st.hp > 0 {
                    out.push(tx::skill_not_focus(3));
                }
                self.charging_ttnl = false;
                st.is_charge = false;
                self.last_ttnl_stop_ms = now_ms;
                return None;
            }
            let server_stopped = !st.is_charge && elapsed >= 350;
            let stalled = elapsed >= 2_600 && st.hp <= self.charge_start_hp && st.mp <= self.charge_start_mp;
            if server_stopped || stalled || should_stop_xayda_ttnl(st.hp, st.hp_max, st.mp, st.mp_max, elapsed) {
                if st.is_charge || !server_stopped {
                    out.push(tx::skill_not_focus(3));
                }
                self.charging_ttnl = false;
                st.is_charge = false;
                self.last_ttnl_stop_ms = if stalled { now_ms + 4_000 } else { now_ms };
                if stalled || server_stopped {
                    return None;
                }
                return Some(format!(
                    "Hoàn tất Tái tạo NL (HP {}% · KI {}%)",
                    st.hp_percent(),
                    st.mp_percent()
                ));
            }
            if now_ms - self.last_charge_tick_ms >= TTNL_TICK_INTERVAL_MS {
                self.last_charge_tick_ms = now_ms;
                out.push(tx::skill_not_focus(2));
            }
            return Some(format!(
                "Gồng Tái tạo NL (HP {}% · KI {}%)",
                st.hp_percent(),
                st.mp_percent()
            ));
        }

        if !prof.auto_skill3 || st.is_die || st.hp <= 0 || st.is_offline_map() || st.menu.is_some() || st.shop_open {
            return None;
        }
        let threshold_pct = normalize_threshold_pct(prof.skill3_hp_ki_pct);

        // Xayda (gender == 2): start TTNL when HP or KI < threshold_pct (also allowed in safe home villages 0/7/14)
        if st.gender == 2 {
            let in_safe_village = matches!(st.map_id, 0 | 7 | 14);
            if (nav_busy && !in_safe_village) || now_ms < self.last_ttnl_stop_ms || now_ms - self.last_ttnl_stop_ms < 1_200 {
                return None;
            }
            let eff_hp_pct = if has_bat_tu { 5 } else { crate::bot::combat_helper::effective_low_hp_threshold_pct(threshold_pct, st.hp_max) };
            let low_hp = st.hp <= 1 || (st.hp_max > 0 && st.hp * 100 <= st.hp_max * eff_hp_pct as i64);
            let low_mp = st.mp_max > 0 && st.mp * 100 < st.mp_max * threshold_pct as i64;
            let low_stam = st.max_stamina > 0 && st.stamina <= 20;
            if !low_hp && !low_mp && !low_stam {
                return None;
            }
            let sk = Self::find_learned_skill(st, world, SKILL_TTNL)?;
            if !Self::is_support_skill_ready(st, &sk, now_ms) {
                self.ttnl_kite_started_ms = 0;
                return None;
            }
            if !in_safe_village {
                let map_w = st.map_grid.as_ref().map(|g| g.pxw()).unwrap_or(1200);
                let mob_xs: Vec<i16> = st.mobs.iter()
                    .filter(|m| crate::bot::combat_helper::is_mob_alive_for_combat(m))
                    .map(|m| if m.x_first > 0 { m.x_first } else { m.x })
                    .collect();
                if let Some(safe_x) = crate::bot::combat_helper::pick_safe_ttnl_spot(st.cx, map_w, &mob_xs) {
                    if self.ttnl_kite_started_ms == 0 { self.ttnl_kite_started_ms = now_ms; }
                    if now_ms - self.ttnl_kite_started_ms < 2_400 {
                        let fy = st.map_grid.as_ref().map(|g| g.find_floor_y(&st.tile_types, safe_x, st.cy)).unwrap_or(st.cy);
                        crate::world::xmap::move_toward(st, safe_x, fy, 120, true, now_ms, &mut self.ttnl_last_move_ms, out);
                        return Some("Lùi né quái gồng Tái tạo NL...".into());
                    }
                }
            }
            self.ttnl_kite_started_ms = 0;
            if st.selected_skill_tpl != SKILL_TTNL as i16 {
                st.selected_skill_tpl = SKILL_TTNL as i16;
                out.push(tx::select_skill(SKILL_TTNL as i16));
            }
            out.push(tx::skill_not_focus(1));
            st.skill_last_use_ms.insert(SKILL_TTNL as i16, now_ms);
            st.is_charge = true;
            self.charging_ttnl = true;
            self.charge_started_ms = now_ms;
            self.charge_start_hp = st.hp;
            self.charge_start_mp = st.mp;
            self.last_charge_tick_ms = now_ms;
            self.charge_map_id = st.map_id;
            return Some(format!(
                "Gồng Tái tạo NL (HP {}% · KI {}%)",
                st.hp_percent(),
                st.mp_percent()
            ));
        }

        // Namek (gender == 1): Trị thương — tự buff bản thân & hồi sinh/buff đồng đội cùng khu
        if st.gender == 1 {
            let emergency = st.hp_max > 0 && st.hp * 100 <= st.hp_max * 45;
            if nav_busy && !emergency {
                return None;
            }
            let sk = Self::find_learned_skill(st, world, SKILL_TRI_THUONG)?;
            if !Self::is_support_skill_ready(st, &sk, now_ms) {
                return None;
            }
            let eff_cd = (sk.cooldown_ms as i64 + 500).max(1_500);
            if self.last_self_heal_ms > 0 && now_ms - self.last_self_heal_ms < eff_cd {
                return None;
            }
            let cands: Vec<HealCandidate> = st
                .others
                .iter()
                .map(|o| HealCandidate {
                    char_id: o.char_id,
                    name: o.name.clone(),
                    clan_id: o.clan_id,
                    c_flag: st.other_flags.get(&o.char_id).copied().unwrap_or(o.c_flag),
                    type_pk: o.type_pk,
                    x: o.x,
                    y: o.y,
                    hp: o.hp,
                    hp_max: o.max_hp,
                    is_die: o.is_die || o.hp <= 0,
                })
                .collect();
            let target_cid = pick_namek_heal_target(
                st.char_id, st.clan_id, st.c_flag, st.cx, st.cy,
                st.hp, st.hp_max, st.mp, st.mp_max,
                (sk.point as i32).max(1), if sk.dx > 0 { sk.dx } else { 100 },
                true, prof.nm_heal_team && !nav_busy && !crate::bot::combat_helper::is_safe_town_or_npc_map(st.map_id), prof.group_farm_enabled,
                threshold_pct, prof.nm_heal_team_pct, &cands, &self.ally_heal_backoff_until_ms, now_ms,
            )?;

            let ally_opt = if target_cid != st.char_id {
                st.others.iter().find(|o| o.char_id == target_cid).cloned()
            } else {
                None
            };
            if target_cid != st.char_id && ally_opt.is_none() {
                return None;
            }
            if let Some(ref ally) = ally_opt {
                let rx = (if sk.dx > 0 { sk.dx } else { 100 } - 15).max(60);
                let ry = (if sk.dy > 0 { sk.dy } else { 100 } - 15).max(55);
                if (st.cx - ally.x).abs() > rx || (st.cy - ally.y).abs() > ry {
                    let fy = st.map_grid.as_ref().map(|g| g.find_floor_y(&st.tile_types, ally.x, ally.y)).unwrap_or(ally.y);
                    let _ = crate::world::xmap::move_toward(st, ally.x, fy, 180, false, now_ms, &mut self.ttnl_last_move_ms, out);
                    return Some(format!("Namek lại gần buff Trị thương cho {}...", ally.name));
                }
            }
            let tname = ally_opt.as_ref().map(|a| a.name.clone()).unwrap_or_default();
            let lbl = if tname.is_empty() {
                format!("Namek tự buff Trị thương (HP {}% · KI {}%)", st.hp_percent(), st.mp_percent())
            } else {
                format!("Namek buff Trị thương cho {}!", tname)
            };
            if st.selected_skill_tpl != SKILL_TRI_THUONG as i16 {
                st.selected_skill_tpl = SKILL_TRI_THUONG as i16;
                out.push(tx::select_skill(SKILL_TRI_THUONG as i16));
                self.pending_heal_fire_ms = now_ms + NAMEK_ARM_DELAY_MS;
                self.pending_heal_cd_ms = eff_cd;
                self.pending_heal_map_id = st.map_id;
                self.pending_heal_target_cid = target_cid;
                self.pending_heal_target_name = tname;
                return Some(lbl);
            }
            self.send_namek_heal(st, target_cid, now_ms, out);
            return Some(lbl);
        }
        None
    }

    fn send_namek_heal(&mut self, st: &mut SessionState, target_cid: i32, now_ms: i64, out: &mut Vec<Packet>) {
        out.push(tx::self_heal_char(target_cid));
        let target_hp = if target_cid == st.char_id {
            st.hp
        } else {
            st.others.iter().find(|o| o.char_id == target_cid).map(|o| o.hp).unwrap_or(st.hp)
        };
        self.heal_pre_hp = target_hp;
        self.heal_pre_mp = st.mp;
        self.heal_verify_target_cid = target_cid;
        self.heal_verify_at_ms = now_ms + NAMEK_VERIFY_DELAY_MS;
        st.skill_last_use_ms.insert(SKILL_TRI_THUONG as i16, now_ms);
        self.last_self_heal_ms = now_ms;
        self.post_heal_hold_until_ms = now_ms + NAMEK_POST_HEAL_HOLD_MS;
    }

    fn maybe_verify_last_heal(&mut self, st: &mut SessionState, now_ms: i64) {
        if self.heal_verify_at_ms == 0 {
            return;
        }
        let is_self = self.heal_verify_target_cid <= 0 || self.heal_verify_target_cid == st.char_id;
        if is_self {
            let hp_gain = st.hp > self.heal_pre_hp + (st.hp_max / 20).max(1);
            let mp_gain = st.mp > self.heal_pre_mp + (st.mp_max / 20).max(1);
            if hp_gain || mp_gain {
                self.heal_verify_at_ms = 0;
                self.heal_verify_target_cid = 0;
                self.heal_retry_used = false;
                return;
            }
        } else {
            let mp_spent = st.mp < self.heal_pre_mp - (st.mp_max / 20).max(1);
            let ally = st.others.iter().find(|o| o.char_id == self.heal_verify_target_cid);
            let ally_ok = ally.map(|a| !a.is_die && a.hp > self.heal_pre_hp).unwrap_or(true);
            if mp_spent || ally_ok {
                self.heal_verify_at_ms = 0;
                self.heal_verify_target_cid = 0;
                self.heal_retry_used = false;
                return;
            }
        }
        if now_ms < self.heal_verify_at_ms {
            return;
        }
        let failed_tid = self.heal_verify_target_cid;
        self.heal_verify_at_ms = 0;
        self.heal_verify_target_cid = 0;
        if !is_self && failed_tid > 0 {
            if self.ally_heal_backoff_until_ms.len() > 32 {
                self.ally_heal_backoff_until_ms.clear();
            }
            self.ally_heal_backoff_until_ms.insert(failed_tid, now_ms + 10_000);
            self.last_self_heal_ms = 0;
            st.skill_last_use_ms.remove(&(SKILL_TRI_THUONG as i16));
        } else if !self.heal_retry_used {
            self.heal_retry_used = true;
            self.last_self_heal_ms = 0;
            st.skill_last_use_ms.remove(&(SKILL_TRI_THUONG as i16));
        }
    }
}
