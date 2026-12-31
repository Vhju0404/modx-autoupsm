use crate::bot::survival::SurvivalEngine;
use crate::state::{OtherCharState, SessionState};
use crate::text::fold_vi;

pub fn home_elder_npc_id(gender: i8) -> i8 {
    match gender {
        1 => 2, // Ông Moori
        2 => 1, // Ông Paragus
        _ => 0, // Ông Gôhan
    }
}

pub fn task_title(st: &SessionState) -> String {
    if st.is_training_map() {
        return "Tân thủ: Chạy vào nhà".into();
    }
    let sub = st.task.current_sub_name().trim();
    if sub.is_empty() {
        return format!("NV#{}", st.task.task_id);
    }
    let goal = st.task.current_sub_count();
    if goal > 1 {
        format!("NV#{}.{}: {} ({}/{})", st.task.task_id, st.task.index, sub, st.task.count, goal)
    } else {
        format!("NV#{}.{}: {}", st.task.task_id, st.task.index, sub)
    }
}

pub fn is_current_quest_target_boss(ch: &OtherCharState, st: &SessionState) -> bool {
    if ch.char_id >= 0 {
        return false;
    }
    let raw = ch.name.trim();
    if raw.is_empty() {
        return false;
    }
    let fnm = fold_vi(raw);
    if raw.starts_with('$')
        || raw.starts_with('#')
        || ["detu", "trongtai", "antrom", "trom", "odo", "virut", "virus", "broly"]
            .iter()
            .any(|k| fnm.contains(k))
    {
        return false;
    }
    let sub = fold_vi(st.task.current_sub_name());
    let tid = st.task.task_id;
    if st.map_id == 46 {
        return ["karin", "thanmeo", "yajir"].iter().any(|k| fnm.contains(k))
            && (tid >= 10
                || ["thachdau", "tapluyen", "danhbai", "tieudiet", "ha"]
                    .iter()
                    .any(|k| sub.contains(k)));
    }
    if st.map_id == 47 {
        return fnm.contains("pay")
            && tid >= 10
            && !["bochay", "dungdo", "thapkarin", "noichuyen"]
                .iter()
                .any(|k| sub.contains(k));
    }
    if sub.is_empty() {
        return false;
    }
    let kill = ["tieudiet", "danhbai", "thachdau", "khieuchien", "ha"].iter().any(|k| sub.contains(k));
    if !kill {
        return false;
    }
    if fnm.len() >= 3 && sub.contains(&fnm) {
        return true;
    }
    // Nappa & Fide boss quest matching (Kuku / Mập Đầu Đinh / Rambo / Tiểu Đội Sát Thủ / Fide)
    (sub.contains("kuku") && fnm.contains("kuku"))
        || ((sub.contains("mapdaudinh") || sub.contains("daudinh")) && (fnm.contains("mapdaudinh") || fnm.contains("daudinh")))
        || (sub.contains("rambo") && fnm.contains("rambo"))
        || (sub.contains("fide") && fnm.contains("fide"))
        || ((sub.contains("tieudoisatthu") || sub.contains("so4") || sub.contains("so3") || sub.contains("so2") || sub.contains("so1"))
            && ["so4", "so3", "so2", "so1", "tieudoitruong"].iter().any(|k| fnm.contains(k)))
}

pub fn is_pay_pay_encounter_step(task_id: i16, index: i8, sub_fold: &str) -> bool {
    (sub_fold.contains("dungdo") && (sub_fold.contains("pay") || sub_fold.contains("77") || task_id == 9))
        || (task_id == 9 && index == 1 && (sub_fold.contains("pay") || sub_fold.contains("tau")))
}

pub fn extract_mob_keyword(sub_low: &str) -> &'static str {
    const MOBS: &[&str] = &[
        "mộc nhân", "khủng long mẹ", "khủng long", "lợn lòi mẹ", "lợn lòi", "quỷ đất mẹ", "quỷ đất",
        "thằn lằn mẹ", "thằn lằn bay", "phi long mẹ", "phi long", "quỷ bay mẹ", "quỷ bay",
        "ốc mượn hồn", "ốc sên", "heo xayda mẹ", "heo rừng mẹ", "heo rừng", "heo da xanh", "heo xayda",
        "bulon", "ukulele", "quỷ mập", "tambourine", "drum", "akkuman",
    ];
    for &m in MOBS {
        if sub_low.contains(m) {
            return m;
        }
    }
    ""
}

pub fn get_mob_template_ids(kw: &str) -> &'static [i16] {
    match kw {
        "mộc nhân" => &[0],
        "khủng long" => &[1],
        "lợn lòi" => &[2],
        "quỷ đất" => &[3],
        "khủng long mẹ" => &[4],
        "lợn lòi mẹ" => &[5],
        "quỷ đất mẹ" => &[6],
        "thằn lằn bay" => &[7],
        "phi long" => &[8],
        "quỷ bay" => &[9],
        "thằn lằn mẹ" => &[10],
        "phi long mẹ" => &[11],
        "quỷ bay mẹ" => &[12],
        "ốc mượn hồn" => &[13],
        "ốc sên" => &[14],
        "heo xayda mẹ" => &[15],
        "heo rừng" => &[16],
        "heo da xanh" => &[17],
        "heo xayda" => &[18],
        "heo rừng mẹ" => &[19],
        "bulon" => &[22],
        "ukulele" => &[23],
        "quỷ mập" => &[24],
        "tambourine" => &[25],
        "drum" => &[26],
        "akkuman" => &[27],
        _ => &[],
    }
}

pub fn get_hint_map_for_mob(kw: &str, g: i8) -> Option<u16> {
    let m = match kw {
        "mộc nhân" => match g { 1 => 7, 2 => 14, _ => 0 },
        "khủng long" => 1, "lợn lòi" => 8, "quỷ đất" => 15,
        "khủng long mẹ" => 2, "lợn lòi mẹ" => 9, "quỷ đất mẹ" => 16,
        "thằn lằn bay" => 3, "phi long" => 11, "quỷ bay" => 17,
        "heo rừng" => 27, "heo rừng mẹ" => 28, "heo da xanh" => 31, "heo xayda" => 35,
        "ốc mượn hồn" => 29, "ốc sên" => 33, "heo xayda mẹ" => 37,
        "bulon" => 30, "ukulele" => 34, "quỷ mập" => 38,
        "tambourine" => 6, "drum" => 10, "akkuman" => 19,
        "thằn lằn mẹ" => 4, "phi long mẹ" => 12, "quỷ bay mẹ" => 18,
        _ => return None,
    };
    Some(m)
}

pub fn extract_power_requirement(sub_low: &str) -> i64 {
    let f = fold_vi(sub_low);
    if !f.contains("sucmanh") {
        return 0;
    }
    let mut digits = String::new();
    let mut started = false;
    let mut end_byte = sub_low.len();
    for (idx, ch) in sub_low.char_indices() {
        if ch.is_ascii_digit() {
            started = true;
            digits.push(ch);
        } else if started && (ch == '.' || ch == ',') {
            continue;
        } else if started {
            end_byte = idx;
            break;
        }
    }
    let Ok(mut val) = digits.parse::<i64>() else { return 0 };
    let after_fold = fold_vi(&sub_low[end_byte..]);
    let is_billion = after_fold.starts_with("ty") || after_fold.starts_with("ti") || f.contains("tysucmanh");
    let is_million = after_fold.starts_with("trieu")
        || after_fold.starts_with("tr")
        || f.contains("trieu")
        || f.contains("trsucmanh");
    let is_thousand = after_fold.starts_with("nghin")
        || after_fold.starts_with("ngan")
        || after_fold.starts_with('k')
        || f.contains("nghin")
        || f.contains("ngan");
    if val < 1000 && !(is_billion || is_million || is_thousand) {
        return 0;
    }
    if is_billion && val < 1000 {
        val *= 1_000_000_000;
    } else if is_million && val < 1000 {
        val *= 1_000_000;
    } else if is_thousand && val < 1000 {
        val *= 1_000;
    }
    val
}

pub fn resolve_effective_map_id(
    st: &SessionState,
    task_map_id: i16,
    task_npc_id: i8,
    sub_low: &str,
    sub_fold: &str,
    now_ms: i64,
    step_entered_ms: i64,
    surv: &mut SurvivalEngine,
) -> Option<u16> {
    if sub_fold.contains("heorung")
        && !sub_fold.contains("heorungme")
        && task_map_id == 28
        && !surv.is_map_locked(27, st.task.task_id as i32)
    {
        return Some(27);
    }
    if task_map_id >= 0 {
        if st.task.task_id >= 11
            && (21..=23).contains(&task_map_id)
            && !sub_fold.contains("ong")
            && ["baocao", "quylao", "guru", "vegeta"].iter().any(|k| sub_fold.contains(k))
        {
            return Some(match st.gender { 1 => 13, 2 => 20, _ => 5 });
        }
        if task_map_id == 47
            && task_npc_id < 0
            && (sub_fold.contains("thapkarin") || sub_fold.contains("timthap"))
        {
            let climb = st.map_id == 46
                || (st.map_id == 47 && step_entered_ms > 0 && now_ms - step_entered_ms >= 2200);
            return Some(if climb { 46 } else { 47 });
        }
        return Some(task_map_id as u16);
    }
    let kw = extract_mob_keyword(sub_low);
    if !kw.is_empty() {
        if let Some(hm) = get_hint_map_for_mob(kw, st.gender) {
            return Some(hm);
        }
    }
    if sub_fold.contains("truyen") || sub_fold.contains("doremon") {
        return Some(match st.gender { 1 => 13, 2 => 20, _ => 5 });
    }
    if sub_fold.contains("thanmeo") || sub_fold.contains("thapkarin") { return Some(46); }
    if sub_fold.contains("rungkarin") || sub_fold.contains("bomong") || sub_fold.contains("pay") { return Some(47); }
    if sub_fold.contains("thandien") { return Some(45); }
    if sub_fold.contains("venha") || sub_fold.contains("gohan") || sub_fold.contains("paragus") {
        return Some(st.gender as u16 + 21);
    }
    if sub_fold.contains("quylao") || sub_fold.contains("daokame") { return Some(5); }
    if sub_fold.contains("daoguru") { return Some(13); }
    if sub_fold.contains("vuavegeta") { return Some(20); }
    if (st.task.task_id == 20 && st.task.index >= 2) || (st.task.task_id == 21 && st.task.index == 2) {
        return Some(match st.gender { 1 => 13, 2 => 20, _ => 5 });
    }
    if sub_fold.contains("kuku") || sub_fold.contains("thunglungnappa") { return Some(68); }
    if sub_fold.contains("mapdaudinh") || sub_fold.contains("vucnappa") { return Some(69); }
    if sub_fold.contains("rambo") || sub_fold.contains("nuinappa") { return Some(70); }
    if sub_fold.contains("nappa") { return Some(68); }
    None
}

pub fn should_use_combat(task_id: i16, index: i8, sub_count: i16, dst_map: u16, sub_fold: &str) -> bool {
    if dst_map == 46 || dst_map == 47 {
        return false;
    }
    if sub_count > 1 {
        return true;
    }
    if ["ngocrong", "7sao", "tieudiet", "danhbai", "danhbon", "laytruyen", "danhquai", "giet"]
        .iter()
        .any(|k| sub_fold.contains(k))
    {
        return true;
    }
    task_id == 8 && index == 1
}

pub fn is_promo_menu(opts: &[String]) -> bool {
    const PROMO: &[&str] = &["goicuoc", "dangkygoi", "xemthongtingoi", "khuyenmai", "quangcao", "viettel", "mobifone", "vinaphone"];
    opts.iter().any(|o| {
        let f = fold_vi(o);
        PROMO.iter().any(|p| f.contains(p))
    })
}

pub fn is_giftcode_input_title(title: &str, first_field: &str) -> bool {
    let f = fold_vi(&format!("{} {}", title, first_field));
    ["matanthu", "tanthunro", "giftcode", "maqua", "nhapma"].iter().any(|k| f.contains(k))
}

fn is_avoid_quest_menu_option(f: &str) -> bool {
    if f.is_empty() {
        return true;
    }
    if matches!(f, "dong" | "khong" | "donglai" | "dongmenu" | "dongcua")
        || f.starts_with("khongdong")
        || f.contains("khongcamon")
    {
        return true;
    }
    const AVOID: &[&str] = &[
        "tuchoi", "huy", "cuahang", "shop", "nap", "matkhau", "xoa",
        "hangngay", "thanhtich", "bxh", "sukien", "vip", "ngoc", "nangcap", "kethatnhanh", "giaitan",
        "nhiemvukol", "kol", "nhiemvubang", "conghien", "tanghoptra", "doidiem", "kiemtralai",
        "goicuoc", "dangkygoi", "xemthongtin", "khuyenmai", "quangcao", "viettel", "mobifone", "vinaphone",
    ];
    AVOID.iter().any(|a| f.contains(a))
}

pub fn choose_quest_menu_index(opts: &[String]) -> i8 {
    const PRIO: &[&str] = &[
        "thachdau", "tapluyen", "truyentranh", "duatruyen", "giaotruyen",
        "nhannhiemvu", "nhiemvu", "baocao", "hoanthanh",
        "thuhoach", "baisu", "gianhap", "dongy", "ok", "noichuyen", "tieptuc", "hoc",
    ];
    const PROMO: &[&str] = &["goicuoc", "dangkygoi", "xemthongtingoi", "khuyenmai", "quangcao", "viettel", "mobifone", "vinaphone"];
    const DECLINE: &[&str] = &["tuchoi", "khong", "boqua", "huy"];
    for p in PRIO {
        for (i, o) in opts.iter().enumerate() {
            let f = fold_vi(o);
            if is_avoid_quest_menu_option(&f) {
                continue;
            }
            if f.contains(p) {
                return i as i8;
            }
        }
    }
    let mut has_promo = false;
    let mut decline_idx: Option<i8> = None;
    for (i, o) in opts.iter().enumerate() {
        let f = fold_vi(o);
        if PROMO.iter().any(|p| f.contains(p)) {
            has_promo = true;
        }
        if decline_idx.is_none() && (f == "dong" || DECLINE.iter().any(|d| f.contains(d))) {
            decline_idx = Some(i as i8);
        }
    }
    if has_promo {
        if let Some(d) = decline_idx {
            return d;
        }
    }
    for (i, o) in opts.iter().enumerate() {
        let f = fold_vi(o);
        if !is_avoid_quest_menu_option(&f) {
            return i as i8;
        }
    }
    decline_idx.unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choose_quest_menu_never_blocks_dongy_with_dong() {
        let opts = vec!["Từ chối".to_string(), "Đồng ý".to_string()];
        assert_eq!(choose_quest_menu_index(&opts), 1);
        let kame_truyen = vec!["Cửa hàng".to_string(), "Giao truyện tranh".to_string(), "Đóng".to_string()];
        assert_eq!(choose_quest_menu_index(&kame_truyen), 1);
        // Live sv7 Quy Lão Kame menu: must pick "Nói chuyện" (0), NEVER "Nhiệm vụ KOL" (2)!
        let kame_live = vec![
            "Nói\nchuyện".to_string(),
            "Đổi điểm\nsự kiện\n[0]".to_string(),
            "Nhiệm vụ\nKOL".to_string(),
            "Tặng\nhộp trà".to_string(),
            "Cống hiến WEB".to_string(),
            "Kiểm tra lại\nbang hội".to_string(),
        ];
        assert_eq!(choose_quest_menu_index(&kame_live), 0);
    }

    #[test]
    fn extract_power_requirement_parses_abbreviated_tr_and_full_trieu() {
        assert_eq!(extract_power_requirement("đạt 30 tr sức mạnh"), 30_000_000);
        assert_eq!(extract_power_requirement("đạt 25 triệu sức mạnh"), 25_000_000);
        assert_eq!(extract_power_requirement("đạt 15.000.000 sức mạnh"), 15_000_000);
        assert_eq!(extract_power_requirement("đạt 500 nghìn sức mạnh"), 500_000);
        assert_eq!(extract_power_requirement("báo cáo với vua vegeta"), 0);
    }
}
