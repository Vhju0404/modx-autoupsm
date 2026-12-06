use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::{ItemSlot, SessionState};
use crate::text::fold_vi;
use crate::world::shared::SharedWorld;

/// Mirror `UpSmPotentialAndGear.ChooseNextPotentialStat`.
pub fn choose_next_stat(hp_goc: i32, mp_goc: i32, dam_goc: i32, target_hp: i32, target_ki: i32, target_sd: i32) -> i8 {
    let goal_hp = if target_hp > 0 { target_hp } else { 400 };
    let goal_ki = if target_ki > 0 { target_ki } else { 400 };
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

/// Mirror `UpSmPotentialAndGear.ComputePotentialBatch`.
pub fn compute_potential_batch(
    tiem_nang: i64,
    hp_goc: i32,
    mp_goc: i32,
    dam_goc: i32,
    stat: i8,
    target_hp: i32,
    target_ki: i32,
    target_sd: i32,
) -> i16 {
    if tiem_nang <= 0 {
        return 0;
    }
    let cap: i64 = match stat {
        0 => if target_hp > 0 { target_hp as i64 } else { 400 },
        1 => if target_ki > 0 { target_ki as i64 } else { 400 },
        2 => target_sd.max(0) as i64,
        _ => return 0,
    };
    if stat == 0 || stat == 1 {
        let cur = if stat == 0 { hp_goc as i64 } else { mp_goc as i64 };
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
        let d = dam_goc as i64;
        let mult = 100i64;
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

pub fn get_gear_score(slot: &ItemSlot, world: &SharedWorld) -> i32 {
    let str_req = world
        .meta
        .read()
        .ok()
        .and_then(|m| m.items.get(&slot.template_id).map(|t| t.str_require))
        .unwrap_or(0);
    let mut score = ((str_req / 1000) as i32).min(50_000);
    for o in &slot.options {
        match o.id {
            0 | 49 | 50 => score += o.param * 5,
            6 | 22 | 77 => score += o.param,
            7 | 23 | 103 => score += o.param / 2,
            47 => score += o.param * 3,
            101 => score += o.param * 15,
            127..=144 | 210..=215 => score += 10_000,
            _ => {}
        }
    }
    score
}

pub fn find_gift_capsule(st: &SessionState, world: &SharedWorld) -> Option<i8> {
    for it in st.bag.iter().flatten() {
        let tid = it.template_id;
        if matches!(tid, 193 | 194 | 521 | 1523 | 1524 | 1825 | 1635) {
            continue;
        }
        let tp = world.item_type(tid);
        if (0..=6).contains(&tp) || tp == 12 {
            continue;
        }
        if tid == 963 {
            return Some(it.index_ui);
        }
        let fnm = fold_vi(&world.item_name(tid));
        if fnm.contains("kibi") || fnm.contains("kybi") || fnm.contains("dacbiet") {
            continue;
        }
        if fnm.contains("capthoitrang")
            || fnm.contains("cap7")
            || fnm.contains("capsule")
            || fnm.contains("hopqua")
            || fnm.contains("tuiqua")
            || fnm.contains("quatanthu")
            || fnm.contains("ruongqua")
        {
            return Some(it.index_ui);
        }
    }
    None
}

/// Equip better armor/pants/gloves/boots/radar/disguise + open gift capsule + read skill books.
pub fn tick_auto_equip(
    st: &SessionState,
    world: &SharedWorld,
    hold_armor_off_at_karin: bool,
    now_ms: i64,
    last_equip_ms: &mut i64,
    out: &mut Vec<Packet>,
) {
    if now_ms - *last_equip_ms < 1400 {
        return;
    }
    *last_equip_ms = now_ms;

    // 1. Open gift capsule [963]
    if st.free_bag_slots() >= 1 {
        if let Some(idx) = find_gift_capsule(st, world) {
            out.push(tx::use_item(0, 1, idx, -1));
            return;
        }
    }

    // 2. Equip disguise (slot 5) or standard gear (slots 0..=4)
    let meta = match world.meta.read() {
        Ok(m) => m,
        Err(_) => return,
    };
    for it in st.bag.iter().flatten() {
        let Some(tpl) = meta.items.get(&it.template_id) else { continue };
        let tp = tpl.item_type;
        if !(0..=5).contains(&tp) {
            continue;
        }
        if tp == 0 && hold_armor_off_at_karin && (st.map_id == 46 || st.map_id == 47) {
            continue;
        }
        if tp != 4 && tpl.gender != 3 && tpl.gender != st.gender {
            continue;
        }
        if (tpl.str_require as i64) > st.power {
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

    // 3. Learn skill books (type 7)
    for it in st.bag.iter().flatten() {
        let Some(tpl) = meta.items.get(&it.template_id) else { continue };
        if tpl.item_type == 7
            && (tpl.gender == 3 || tpl.gender == st.gender)
            && (tpl.str_require as i64) <= st.power
        {
            out.push(tx::use_item(0, 1, it.index_ui, -1));
            return;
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
