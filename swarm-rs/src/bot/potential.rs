use crate::bot::profile::FarmProfile;
use crate::bot::skill3::classify_skill3_book_name;
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::{ItemSlot, SessionState};
use crate::text::fold_vi;
use crate::world::shared::SharedWorld;

/// Task-aware potential config resolver (supports Zone 1 fixed 3-stage ramp `stage3_auto`
/// plus full Zone 3 custom modes):
/// - `stage3_auto`:
///   - `NV #0..12`: HP -> 200, leave KI untouched, dump all remaining TN into SĐ.
///   - `NV #13..14`: HP -> 1,000, KI -> 400, SĐ -> 300.
///   - `NV #15+`: HP -> 10,000 (or `target_hp`), KI -> 1,000 (or `target_ki`), SĐ -> 300 (or `target_sd`).
pub fn resolve_effective_potential_config_for_task(prof: &FarmProfile, task_id: i32) -> (&str, i32, i32, i32) {
    let mode = if prof.potential_mode.is_empty() { "default_400_sd" } else { prof.potential_mode.as_str() };
    if mode == "stage3_auto" {
        if task_id <= 12 {
            return ("stage3_early", 200, 0, 0);
        }
        if task_id <= 14 {
            return ("stage3_seq", 1_000, 400, 300);
        }
        let hp = if prof.target_hp > 0 { prof.target_hp } else { 10_000 };
        let ki = if prof.target_ki > 0 { prof.target_ki } else { 1_000 };
        let sd = if prof.target_sd > 0 { prof.target_sd } else { 300 };
        return ("stage3_seq", hp, ki, sd);
    }
    if prof.is_windt_pipeline() && task_id == 21
        && (prof.stage4_up25_hp > 0 || prof.stage4_up25_ki > 0 || prof.stage4_up25_sd > 0)
    {
        let (_, base_hp, base_ki, base_sd) = resolve_effective_potential_config(prof);
        let hp = if prof.stage4_up25_hp > 0 { prof.stage4_up25_hp } else { base_hp };
        let ki = if prof.stage4_up25_ki > 0 { prof.stage4_up25_ki } else { base_ki };
        let sd = if prof.stage4_up25_sd > 0 { prof.stage4_up25_sd } else { base_sd };
        return (mode, hp, ki, sd);
    }
    if prof.is_windt_pipeline() && task_id >= 20 && !prof.stage2_use_stage1 {
        let hp = if prof.stage2_target_hp > 0 { prof.stage2_target_hp } else { 20_000 };
        let ki = if prof.stage2_target_ki > 0 { prof.stage2_target_ki } else { 2_000 };
        let sd = if prof.stage2_target_sd > 0 { prof.stage2_target_sd } else { 500 };
        return (mode, hp, ki, sd);
    }
    resolve_effective_potential_config(prof)
}

/// Mirror `UpSmPotentialAndGear.ResolveEffectivePotentialConfig` (SSOT 1-1 C#/Go):
/// Mốc 3 để trống HP/KI/SĐ (0/0/0) — kể cả khi `potential_mode == "custom"` — tự áp mặc định `10k / 1k / 300`.
pub fn resolve_effective_potential_config(prof: &FarmProfile) -> (&str, i32, i32, i32) {
    let mode = if prof.potential_mode.is_empty() { "default_400_sd" } else { prof.potential_mode.as_str() };
    let (hp, ki, sd) = (prof.target_hp, prof.target_ki, prof.target_sd);
    if prof.is_map12k_pipeline() || prof.is_windt_pipeline() {
        if hp <= 0 && ki <= 0 && sd <= 0 {
            return ("custom", 10_000, 1_000, 300);
        }
        if mode == "custom" {
            return (
                "custom",
                if hp > 0 { hp } else { 10_000 },
                if ki > 0 { ki } else { 1_000 },
                if sd > 0 { sd } else { 300 },
            );
        }
        return (mode, if hp > 0 { hp } else { 10_000 }, if ki > 0 { ki } else { 1_000 }, sd);
    }
    if mode == "custom" && hp <= 0 && ki <= 0 && sd <= 0 {
        return ("default_400_sd", 0, 0, 0);
    }
    (mode, hp, ki, sd)
}

/// Mirror `UpSmPotentialAndGear.ChooseNextPotentialStat`.
pub fn choose_next_stat(
    hp_goc: i32,
    mp_goc: i32,
    dam_goc: i32,
    mode: &str,
    target_hp: i32,
    target_ki: i32,
    target_sd: i32,
) -> i8 {
    let m = if mode.is_empty() { "default_400_sd" } else { mode };
    if m == "stage3_early" {
        let hp_cap = if target_hp > 0 { target_hp } else { 200 };
        if hp_goc < hp_cap { return 0; }
        // Keep KI untouched on early quests; dump all remaining potential into SĐ
        return 2;
    }
    if m == "stage3_seq" {
        if target_hp > 0 && hp_goc < target_hp { return 0; }
        if target_ki > 0 && mp_goc < target_ki { return 1; }
        if target_sd > 0 && dam_goc < target_sd { return 2; }
        return -1;
    }
    let goal_hp = if target_hp > 0 { target_hp } else { 400 };
    let goal_ki = if target_ki > 0 { target_ki } else { 400 };
    if m == "custom" {
        // 3-tier balanced ramp (e.g. Moc 3 10k HP / 1k KI / 300 SD) so early quests don't crawl at 15 SD / 100 KI.
        let (hp1, ki1, sd1) = (target_hp.min(400), target_ki.min(400), target_sd.min(50));
        if hp1 > 0 && hp_goc < hp1 { return 0; }
        if ki1 > 0 && mp_goc < ki1 { return 1; }
        if sd1 > 0 && dam_goc < sd1 { return 2; }
        let (hp2, ki2, sd2) = (target_hp.min(1500), target_ki.min(600), target_sd.min(120));
        if hp2 > 0 && hp_goc < hp2 { return 0; }
        if ki2 > 0 && mp_goc < ki2 { return 1; }
        if sd2 > 0 && dam_goc < sd2 { return 2; }
        if target_hp > 0 && hp_goc < target_hp { return 0; }
        if target_ki > 0 && mp_goc < target_ki { return 1; }
        if target_sd > 0 && dam_goc < target_sd { return 2; }
        return -1;
    }
    if m == "sd_first" || m == "max_sd" {
        if target_sd <= 0 || dam_goc < target_sd { return 2; }
        if hp_goc < goal_hp { return 0; }
        if mp_goc < goal_ki { return 1; }
        return -1;
    }
    if m == "ki_first" {
        if mp_goc < goal_ki { return 1; }
        if hp_goc < goal_hp { return 0; }
        if target_sd <= 0 || dam_goc < target_sd { return 2; }
        return -1;
    }
    if hp_goc < goal_hp {
        return 0;
    }
    if mp_goc < goal_ki {
        return 1;
    }
    if target_sd <= 0 || dam_goc < target_sd {
        return 2;
    }
    -1
}

/// Mirror `UpSmPotentialAndGear.ComputePotentialBatch` — chỉ cộng khi đủ TN thật & đã tải `ME_LOAD_POINT`.
pub fn compute_potential_batch(
    tiem_nang: i64,
    hp_goc: i32,
    mp_goc: i32,
    dam_goc: i32,
    exp_for_one_add: i16,
    stat: i8,
    mode: &str,
    target_hp: i32,
    target_ki: i32,
    target_sd: i32,
) -> i16 {
    if tiem_nang <= 0 {
        return 0;
    }
    let is_custom = mode == "custom" || mode == "stage3_seq" || mode == "stage3_early";
    let cap: i64 = match stat {
        0 => if target_hp > 0 { target_hp as i64 } else if is_custom { 0 } else { 400 },
        1 => if target_ki > 0 { target_ki as i64 } else if is_custom { 0 } else { 400 },
        2 => target_sd.max(0) as i64,
        _ => return 0,
    };
    if stat == 0 || stat == 1 {
        let cur = if stat == 0 { hp_goc as i64 } else { mp_goc as i64 };
        if cur <= 0 || (cap > 0 && cur >= cap) {
            return 0;
        }
        let base_cost = cur + 1000;
        let cost100 = 100 * (2 * base_cost + 1980) / 2;
        let cost10 = 10 * (2 * base_cost + 180) / 2;
        if tiem_nang >= cost100 && (cap <= 0 || cur + 2000 <= cap) {
            return 100;
        }
        if tiem_nang >= cost10 && (cap <= 0 || cur + 200 <= cap) {
            return 10;
        }
        return if tiem_nang >= base_cost { 1 } else { 0 };
    }
    if stat == 2 {
        if dam_goc <= 0 || exp_for_one_add <= 0 {
            return 0;
        }
        let d = dam_goc as i64;
        if cap > 0 && d >= cap {
            return 0;
        }
        let mult = (exp_for_one_add as i64).max(100);
        let cost1 = d * mult;
        let cost10 = (10 * (2 * d + 9) / 2) * mult;
        let cost100 = (100 * (2 * d + 99) / 2) * mult;
        if tiem_nang >= cost100 && (cap <= 0 || d + 100 <= cap) {
            return 100;
        }
        if tiem_nang >= cost10 && (cap <= 0 || d + 10 <= cap) {
            return 10;
        }
        return if tiem_nang >= cost1 { 1 } else { 0 };
    }
    0
}

#[derive(Default)]
pub struct PotentialPending {
    pub stat: i8,
    pub prev_val: i32,
    pub prev_tn: i64,
    pub sent_at_ms: i64,
}

impl PotentialPending {
    pub fn clear(&mut self) {
        self.stat = -1;
        self.prev_val = 0;
        self.prev_tn = 0;
        self.sent_at_ms = 0;
    }

    pub fn stat_val(st: &SessionState, stat: i8) -> i32 {
        match stat {
            0 => st.hp_goc,
            1 => st.mp_goc,
            2 => st.dam_goc,
            _ => 0,
        }
    }

    /// Trả `true` nếu đang chờ server ACK `ME_LOAD_POINT` (cmd -42) -> cấm bắn trùng gói `up_potential`.
    pub fn check_in_flight(&mut self, st: &SessionState, now_ms: i64, backoff_until: &mut i64) -> bool {
        if self.sent_at_ms <= 0 || self.stat < 0 {
            return false;
        }
        let cur = Self::stat_val(st, self.stat);
        if cur > self.prev_val || st.potential < self.prev_tn {
            self.clear();
            return false;
        }
        if now_ms - self.sent_at_ms < 4_500 {
            return true;
        }
        self.clear();
        *backoff_until = (*backoff_until).max(now_ms + 3_000);
        true
    }

    pub fn arm(&mut self, st: &SessionState, stat: i8, now_ms: i64) {
        self.stat = stat;
        self.prev_val = Self::stat_val(st, stat);
        self.prev_tn = st.potential;
        self.sent_at_ms = now_ms;
    }
}

pub fn effective_str_require(options: &[crate::state::ItemOption], tpl_str_require: i64) -> i64 {
    let mut req = tpl_str_require.max(0);
    for o in options {
        if o.id == 21 && o.param > 0 {
            let bil = (o.param as i64).saturating_mul(1_000_000_000);
            if bil > req {
                req = bil;
            }
        }
    }
    req
}

pub fn get_gear_score(slot: &ItemSlot, world: &SharedWorld) -> i32 {
    let tpl_req = world
        .meta
        .read()
        .ok()
        .and_then(|m| m.items.get(&slot.template_id).map(|t| t.str_require as i64))
        .unwrap_or(0);
    let eff_req = effective_str_require(&slot.options, tpl_req);
    let mut score: i64 = (eff_req / 1000).min(50_000);
    for o in &slot.options {
        let p = o.param as i64;
        match o.id {
            0 => score += p * 5,
            49 | 50 => score += p * 25,
            6 => score += p,
            22 => score += p * 1000, // Panel.cs:6501 — HP+#K (*1000)
            77 => score += p * 50,
            7 => score += p / 2,
            23 => score += p * 500, // Panel.cs:6515 — KI+#K (*1000 * 0.5)
            103 => score += p * 25,
            14 => score += p * 400, // Chí mạng+#% (chỉ số chính Rada)
            47 => score += p * 3,
            101 => score += p * 15,
            127..=144 | 210..=215 => score += 10_000,
            _ => {}
        }
    }
    score.clamp((i32::MIN / 2) as i64, (i32::MAX / 2) as i64) as i32
}

/// Strictly newbie-only starter capsule (`ID 963`) during Stage 1 (`power < 1.5M && task <= 16`).
/// NEVER auto-opens event/giftcode boxes (`1755`, `1947`, `1948`, `2011`, etc.) or matches by name!
pub fn find_gift_capsule(st: &SessionState, _world: &SharedWorld) -> Option<i8> {
    if st.power >= 1_500_000 || st.task.task_id > 16 {
        return None;
    }
    st.bag
        .iter()
        .flatten()
        .find(|it| it.template_id == 963)
        .map(|it| it.index_ui)
}

/// Phân loại sách kỹ năng trong hành trang: 1=Đấm, 2=Chưởng, 3=Skill3, 0=Khác.
pub fn classify_bag_skill_book_kind(name: &str) -> u8 {
    if classify_skill3_book_name(name).is_some() {
        return 3;
    }
    let f = fold_vi(name);
    if f.is_empty() {
        return 0;
    }
    if f.contains("damdragon")
        || f.contains("damdemon")
        || f.contains("damgalick")
        || f.contains("sachdam")
        || f.contains("chieudam")
    {
        return 1;
    }
    if f.contains("kamejoko")
        || f.contains("masenko")
        || f.contains("antomic")
        || f.contains("sachchuong")
    {
        return 2;
    }
    0
}

pub fn resolve_bag_book_skill_id(name: &str, gender: i8) -> Option<i8> {
    let f = fold_vi(name);
    if f.contains("damdragon") { return Some(0); }
    if f.contains("kamejoko") { return Some(1); }
    if f.contains("damdemon") { return Some(2); }
    if f.contains("masenko") { return Some(3); }
    if f.contains("damgalick") { return Some(4); }
    if f.contains("antomic") { return Some(5); }
    if f.contains("sachdam") || f.contains("chieudam") {
        return Some(match gender { 1 => 2, 2 => 4, _ => 0 });
    }
    if f.contains("sachchuong") {
        return Some(match gender { 1 => 3, 2 => 5, _ => 1 });
    }
    None
}

pub fn should_auto_use_bag_skill_book(auto_use_punch_book: bool, auto_use_blast_book: bool, name: &str) -> bool {
    match classify_bag_skill_book_kind(name) {
        1 => auto_use_punch_book,
        2 => auto_use_blast_book,
        _ => false,
    }
}

pub fn should_use_bag_skill_book_for_level(
    auto_use_punch_book: bool,
    auto_use_blast_book: bool,
    name: &str,
    learned_lv: i32,
) -> bool {
    if !should_auto_use_bag_skill_book(auto_use_punch_book, auto_use_blast_book, name) {
        return false;
    }
    crate::bot::skill3::extract_book_level(name) == learned_lv.max(0) + 1
}

fn learned_skill_level(st: &SessionState, meta: &crate::world::shared::StaticMeta, tpl_id: i8) -> i32 {
    let mut best = 0;
    for sid in &st.skill_ids {
        if let Some(sk) = meta.skills.get(sid) {
            if sk.template_id == tpl_id && (sk.point as i32) > best {
                best = sk.point as i32;
            }
        }
    }
    best
}

/// Equip user-selected accessories first, then better armor/pants/gloves/boots/radar/disguise +
/// newbie capsule [963] (Stage 1 only) + optionally read punch/blast skill books.
#[allow(clippy::too_many_arguments)]
pub fn tick_auto_equip(
    st: &SessionState,
    world: &SharedWorld,
    prof: &FarmProfile,
    hold_armor_off_at_karin: bool,
    now_ms: i64,
    last_equip_ms: &mut i64,
    acc_equip: &mut crate::bot::accessory::AccessoryEquipState,
    out: &mut Vec<Packet>,
) {
    let want_gear = prof.auto_equip_gear;
    let want_acc = prof.auto_equip_accessories && !prof.equip_accessory_ids.is_empty();
    let auto_use_punch_book = prof.auto_use_punch_book;
    let auto_use_blast_book = prof.auto_use_blast_book;
    if !want_gear && !want_acc && !auto_use_punch_book && !auto_use_blast_book {
        return;
    }
    if now_ms - *last_equip_ms < 1400 {
        return;
    }
    *last_equip_ms = now_ms;

    // 0. Priority: User-selected accessories (Cải trang, Đeo lưng, Ván bay, Pet, Danh hiệu, Bóng mờ...)
    if want_acc && acc_equip.tick_auto_equip(st, world, prof, now_ms, out) {
        return;
    }

    let meta = match world.meta.read() {
        Ok(m) => m,
        Err(_) => return,
    };

    if want_gear {
        // 1. Open ONLY starter newbie capsule [963] on Stage 1 (NEVER on free_farm / >=1.5M SM)
        if prof.milestone_mode != "free_farm" && st.free_bag_slots() >= 1 {
            if let Some(idx) = find_gift_capsule(st, world) {
                out.push(tx::use_item(0, 1, idx, -1));
                return;
            }
        }

        // 2. Equip hoverboard / mount (Slot 10, skip if user pinned a specific mount in equip_accessory_ids)
        let mount_claimed = crate::bot::accessory::is_slot_claimed_by_accessory_pref(st, world, prof, 23);
        let has_mount_equipped = st.body.get(9).and_then(|o| o.as_ref()).is_some()
            || st.body.iter().flatten().any(|b| {
                meta.items
                    .get(&b.template_id)
                    .map(|t| t.item_type == 23 || t.item_type == 24)
                    .unwrap_or(false)
            });
        if !mount_claimed && !has_mount_equipped {
            for it in st.bag.iter().flatten() {
                let Some(tpl) = meta.items.get(&it.template_id) else { continue };
                if tpl.item_type != 23 && tpl.item_type != 24 {
                    continue;
                }
                if tpl.gender != 3 && tpl.gender != st.gender {
                    continue;
                }
                if effective_str_require(&it.options, tpl.str_require as i64) > st.power {
                    continue;
                }
                if tpl.item_type == 23 {
                    out.push(tx::get_item(4, it.index_ui));
                } else {
                    out.push(tx::use_item(0, 1, it.index_ui, -1));
                }
                return;
            }
        }

        // 3. Equip disguise (slot 5) or standard gear (slots 0..=4)
        let disguise_claimed = crate::bot::accessory::is_slot_claimed_by_accessory_pref(st, world, prof, 5);
        for it in st.bag.iter().flatten() {
            let Some(tpl) = meta.items.get(&it.template_id) else { continue };
            let tp = tpl.item_type;
            if !(0..=5).contains(&tp) {
                continue;
            }
            if tp == 5 && (disguise_claimed || crate::bot::accessory::should_drop_timed_disguise(prof, tp, it)) {
                continue;
            }
            if tp == 0 && hold_armor_off_at_karin && (st.map_id == 46 || st.map_id == 47) {
                continue;
            }
            if tp != 4 && tpl.gender != 3 && tpl.gender != st.gender {
                continue;
            }
            if effective_str_require(&it.options, tpl.str_require as i64) > st.power {
                continue;
            }
            let slot_idx = tp as usize;
            let cur = st.body.get(slot_idx).and_then(|o| o.as_ref());
            let better = match cur {
                None => true,
                Some(c) => get_gear_score(it, world) > get_gear_score(c, world) + 2,
            };
            if better {
                out.push(tx::get_item(4, it.index_ui));
                return;
            }
        }
    }

    // 3. Learn free punch/blast skill books in bag ONLY when explicitly enabled AND book level > learned level
    if auto_use_punch_book || auto_use_blast_book {
        for it in st.bag.iter().flatten() {
            let Some(tpl) = meta.items.get(&it.template_id) else { continue };
            if tpl.item_type == 7
                && (tpl.gender == 3 || tpl.gender == st.gender)
                && (tpl.str_require as i64) <= st.power
            {
                let cur_lv = resolve_bag_book_skill_id(&tpl.name, st.gender)
                    .map(|sid| learned_skill_level(st, &meta, sid))
                    .unwrap_or(0);
                if should_use_bag_skill_book_for_level(auto_use_punch_book, auto_use_blast_book, &tpl.name, cur_lv) {
                    out.push(tx::use_item(0, 1, it.index_ui, -1));
                    return;
                }
            }
        }
    }
}

pub fn item_stars(slot: &ItemSlot) -> i32 {
    slot.options
        .iter()
        .find(|o| o.id == 107)
        .map(|o| o.param)
        .unwrap_or(0)
}

pub fn item_skh_set_name(slot: &ItemSlot) -> Option<&'static str> {
    for o in &slot.options {
        let name = match o.id {
            127 | 139 => "Thiên Xin Hăng",
            128 | 140 => "Kirin",
            129 | 141 => "Songoku",
            130 | 142 => "Picolo",
            131 | 143 => "Ốc Tiêu",
            132 | 144 => "Pikkoro Daimao",
            133 | 136 => "Kakarot",
            134 | 137 => "Cadic",
            135 | 138 => "Nappa",
            210..=215 => "SKH Mới",
            _ => continue,
        };
        return Some(name);
    }
    None
}

pub fn should_keep_for_box(
    slot: &ItemSlot,
    world: &SharedWorld,
    keep_all_skh: bool,
    keep_skh_sets: &[String],
    min_keep_stars: i32,
) -> bool {
    let tp = world.item_type(slot.template_id);
    if !(0..=4).contains(&tp) {
        return false;
    }
    if let Some(set_name) = item_skh_set_name(slot) {
        if keep_all_skh || keep_skh_sets.is_empty() {
            return true;
        }
        let sf = fold_vi(set_name);
        return keep_skh_sets.iter().any(|k| sf.contains(&fold_vi(k)));
    }
    min_keep_stars > 0 && item_stars(slot) >= min_keep_stars
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strict_potential_check_requires_loaded_exp_and_exact_tn() {
        // Custom mode target_sd=300: ignores HP/KI targets=0
        assert_eq!(choose_next_stat(400, 400, 187, "custom", 0, 0, 300), 2);
        assert_eq!(choose_next_stat(400, 400, 300, "custom", 0, 0, 300), -1);

        // Unloaded exp_for_one_add==0 MUST refuse (returns 0)
        assert_eq!(compute_potential_batch(500_000, 400, 400, 187, 0, 2, "custom", 0, 0, 300), 0);
        // Short by 1 TN (18699 < 18700) MUST refuse
        assert_eq!(compute_potential_batch(18_699, 400, 400, 187, 100, 2, "custom", 0, 0, 300), 0);
        // Exact cost (18700 >= 18700) allows +1
        assert_eq!(compute_potential_batch(18_700, 400, 400, 187, 100, 2, "custom", 0, 0, 300), 1);
        // Unloaded hp_goc==0 MUST refuse
        assert_eq!(compute_potential_batch(50_000, 0, 400, 187, 100, 0, "default_400_sd", 0, 0, 0), 0);
    }

    #[test]
    fn in_flight_ack_blocks_double_send_until_server_updates_stat_or_tn() {
        let mut st = SessionState::default();
        st.dam_goc = 187;
        st.potential = 18_750;
        let mut pending = PotentialPending { stat: -1, prev_val: 0, prev_tn: 0, sent_at_ms: 0 };
        let mut backoff = 0i64;

        pending.arm(&st, 2, 1000);
        // Server hasn't replied yet at +1500ms -> MUST block double send!
        assert!(pending.check_in_flight(&st, 2500, &mut backoff));
        // Server updates dam_goc -> immediately unlocks!
        st.dam_goc = 188;
        assert!(!pending.check_in_flight(&st, 2600, &mut backoff));
    }

    #[test]
    fn gear_score_respects_k_multipliers_crit_and_billion_str_req() {
        let world = SharedWorld::load(std::path::Path::new("."));
        let make = |id: i16, opts: Vec<(i16, i32)>| ItemSlot {
            index_ui: 0,
            template_id: id,
            quantity: 1,
            options: opts.into_iter().map(|(id, param)| crate::state::ItemOption { id, param }).collect(),
        };
        let hp500 = make(6, vec![(6, 500)]);
        let hp2k = make(27, vec![(22, 2)]);
        let ki500 = make(21, vec![(7, 500)]);
        let ki2k = make(31, vec![(23, 2)]);
        let rada = make(12, vec![(14, 3)]);
        let bil = make(555, vec![(21, 15)]);
        assert!(get_gear_score(&hp2k, &world) > get_gear_score(&hp500, &world));
        assert!(get_gear_score(&ki2k, &world) > get_gear_score(&ki500, &world));
        assert!(get_gear_score(&rada, &world) >= 1200);
        assert_eq!(effective_str_require(&bil.options, 0), 15_000_000_000);
    }

    #[test]
    fn moc3_empty_custom_potential_defaults_to_10k_1k_300() {
        let mut p = FarmProfile::default();
        p.milestone_mode = "moc_3_map12k".into();
        p.potential_mode = "custom".into();
        p.target_hp = 0;
        p.target_ki = 0;
        p.target_sd = 0;
        let (m, hp, ki, sd) = resolve_effective_potential_config(&p);
        assert_eq!((m, hp, ki, sd), ("custom", 10_000, 1_000, 300));
        assert_eq!(choose_next_stat(200, 100, 15, m, hp, ki, sd), 0);
        assert_eq!(choose_next_stat(400, 100, 15, m, hp, ki, sd), 1);
        assert_eq!(choose_next_stat(400, 400, 15, m, hp, ki, sd), 2);
        assert_eq!(choose_next_stat(400, 400, 50, m, hp, ki, sd), 0);
        assert_eq!(choose_next_stat(1_500, 400, 50, m, hp, ki, sd), 1);
        assert_eq!(choose_next_stat(1_500, 600, 50, m, hp, ki, sd), 2);
        assert_eq!(choose_next_stat(1_500, 600, 120, m, hp, ki, sd), 0);
        assert_eq!(choose_next_stat(10_000, 100, 15, m, hp, ki, sd), 1);
        assert_eq!(choose_next_stat(10_000, 1_000, 15, m, hp, ki, sd), 2);
        assert_eq!(choose_next_stat(10_000, 1_000, 300, m, hp, ki, sd), -1);

        p.target_hp = 15_000;
        assert_eq!(resolve_effective_potential_config(&p), ("custom", 15_000, 1_000, 300));

        p.milestone_mode = "moc_1_karin".into();
        p.target_hp = 0;
        assert_eq!(resolve_effective_potential_config(&p), ("default_400_sd", 0, 0, 0));
    }

    #[test]
    fn gift_capsule_never_opens_event_boxes_or_post_stage1() {
        let world = SharedWorld::load(std::path::Path::new("nonexistent"));
        if let Ok(mut m) = world.meta.write() {
            for (id, name) in [
                (963i16, "Capsule thời trang"),
                (1755, "Hộp quà Cađíc"),
                (1948, "Capsule cải trang HSD"),
                (2011, "Hộp quà đầu tháng"),
            ] {
                m.items.insert(id, crate::world::shared::ItemTemplateMeta {
                    id, item_type: 27, gender: 3, name: name.into(), str_require: 0,
                });
            }
        }
        let mut st = SessionState::default();
        st.power = 50_000;
        st.task.task_id = 5;
        st.bag = vec![
            Some(ItemSlot { index_ui: 0, template_id: 1755, quantity: 2, options: vec![] }),
            Some(ItemSlot { index_ui: 1, template_id: 1948, quantity: 16, options: vec![] }),
            Some(ItemSlot { index_ui: 2, template_id: 2011, quantity: 1, options: vec![] }),
        ];
        // Event/gift boxes MUST NEVER be auto-opened!
        assert_eq!(find_gift_capsule(&st, &world), None);
        // Only starter [963] on newbie Stage 1 (<1.5M SM, task <= 16)
        st.bag.push(Some(ItemSlot { index_ui: 3, template_id: 963, quantity: 1, options: vec![] }));
        assert_eq!(find_gift_capsule(&st, &world), Some(3));
        // Once past Stage 1 (e.g. 26M SM / NV#21), even [963] is untouched
        st.power = 26_000_000;
        st.task.task_id = 21;
        assert_eq!(find_gift_capsule(&st, &world), None);
    }
}
