use crate::bot::daily_db::min_task_for_map;
use crate::bot::quest_catalog::get_hint_map_for_mob;
use crate::text::{fold_vi, fold_vi_spaces};

pub fn contains_any(hay: &str, keys: &[&str]) -> bool {
    keys.iter().any(|k| hay.contains(k))
}

/// Whole-word / whole-phrase match on `fold_vi_spaces` output (prevents `"drum"` matching `"drumsticks"`).
pub fn contains_word_phrase(spaced: &str, phrase: &str) -> bool {
    if spaced.is_empty() || phrase.is_empty() {
        return false;
    }
    let hay = spaced.as_bytes();
    let pat = phrase.as_bytes();
    if pat.len() > hay.len() {
        return false;
    }
    let mut i = 0usize;
    while i + pat.len() <= hay.len() {
        if &hay[i..i + pat.len()] == pat {
            let left_ok = i == 0 || hay[i - 1] == b' ';
            let right_ok = i + pat.len() == hay.len() || hay[i + pat.len()] == b' ';
            if left_ok && right_ok {
                return true;
            }
        }
        i += 1;
    }
    false
}

/// Canonical VN mob key + VN/EN/ID aliases (sorted longest-first per family so `"m wild boar"` beats `"wild boar"` beats `"boar"`).
/// Official names verified from live `sv7` (VN), `u1` (EN), `naga` (ID) `UPDATE_MAP` dumps.
const QUEST_MOB_ALIASES: &[(&str, &str)] = &[
    // Mother mobs first (longer phrases before base mobs)
    ("induk dinosaurus", "khủng long mẹ"),
    ("khung long me", "khủng long mẹ"),
    ("m dinosaur", "khủng long mẹ"),
    ("induk babi liar", "lợn lòi mẹ"),
    ("m wild boar", "lợn lòi mẹ"),
    ("lon loi me", "lợn lòi mẹ"),
    ("induk dirt devil", "quỷ đất mẹ"),
    ("m ground evil", "quỷ đất mẹ"),
    ("quy dat me", "quỷ đất mẹ"),
    ("induk pterosaurs", "thằn lằn mẹ"),
    ("m pterosaurs", "thằn lằn mẹ"),
    ("than lan me", "thằn lằn mẹ"),
    ("induk naga terbang", "phi long mẹ"),
    ("m flying dragon", "phi long mẹ"),
    ("phi long me", "phi long mẹ"),
    ("induk iblis terbang", "quỷ bay mẹ"),
    ("m flying devil", "quỷ bay mẹ"),
    ("quy bay me", "quỷ bay mẹ"),
    ("induk babi saiya", "heo xayda mẹ"),
    ("m saiya boar", "heo xayda mẹ"),
    ("heo xayda me", "heo xayda mẹ"),
    ("heo rung me", "heo rừng mẹ"),
    ("induk babi", "heo rừng mẹ"),
    ("m boar", "heo rừng mẹ"),
    // Multi-word base mobs
    ("wooden dummies", "mộc nhân"),
    ("wooden dummy", "mộc nhân"),
    ("boneka kayu", "mộc nhân"),
    ("moc nhan", "mộc nhân"),
    ("green skin boar", "heo da xanh"),
    ("heo da xanh", "heo da xanh"),
    ("babi hijau", "heo da xanh"),
    ("hermit crabs", "ốc mượn hồn"),
    ("hermit crab", "ốc mượn hồn"),
    ("oc muon hon", "ốc mượn hồn"),
    ("flying dragon", "phi long"),
    ("naga terbang", "phi long"),
    ("flying devil", "quỷ bay"),
    ("iblis terbang", "quỷ bay"),
    ("than lan bay", "thằn lằn bay"),
    ("iblis gendut", "quỷ mập"),
    ("ground evil", "quỷ đất"),
    ("dirt devil", "quỷ đất"),
    ("khung long", "khủng long"),
    ("saiya boar", "heo xayda"),
    ("babi saiya", "heo xayda"),
    ("heo xayda", "heo xayda"),
    ("wild boars", "lợn lòi"),
    ("wild boar", "lợn lòi"),
    ("babi liar", "lợn lòi"),
    ("fat devil", "quỷ mập"),
    ("heo rung", "heo rừng"),
    ("phi long", "phi long"),
    ("lon loi", "lợn lòi"),
    ("quy dat", "quỷ đất"),
    ("quy bay", "quỷ bay"),
    ("quy map", "quỷ mập"),
    ("oc sen", "ốc sên"),
    // Single-word mobs (matched strictly at word boundaries so "drum" NEVER matches "drumsticks"!)
    ("dinosaurs", "khủng long"),
    ("dinosaurus", "khủng long"),
    ("dinosaur", "khủng long"),
    ("pterosaurs", "thằn lằn bay"),
    ("pterosaur", "thằn lằn bay"),
    ("tambourine", "tambourine"),
    ("akkuman", "akkuman"),
    ("ukulele", "ukulele"),
    ("snails", "ốc sên"),
    ("snail", "ốc sên"),
    ("siput", "ốc sên"),
    ("bulon", "bulon"),
    ("boars", "heo rừng"),
    ("boar", "heo rừng"),
    ("babi", "heo rừng"),
    ("drum", "drum"),
];

/// Extract canonical VN mob keyword from VN/EN/ID quest text with strict word boundaries
/// and optional `task_id` map-unlock guard (prevents locked late-game mob false positives).
pub fn extract_mob_keyword_i18n(sub_raw: &str, task_id: i16) -> &'static str {
    let spaced = fold_vi_spaces(sub_raw);
    if spaced.is_empty() {
        return "";
    }
    for &(alias, canonical) in QUEST_MOB_ALIASES {
        if contains_word_phrase(&spaced, alias) {
            if task_id > 0 {
                if let Some(hm) = get_hint_map_for_mob(canonical, 0) {
                    if min_task_for_map(hm) > task_id as i32 {
                        continue;
                    }
                }
            }
            return canonical;
        }
    }
    ""
}

/// Extract power requirement from VN/EN/ID quest text (`1.000.000`, `1,500,000`, `1.5 triệu`, `1.5 million`, `1.5 juta`, `16k`).
pub fn extract_power_requirement_i18n(sub_raw: &str) -> i64 {
    let f = fold_vi(sub_raw);
    if !contains_any(&f, &["sucmanh", "power", "kekuatan"]) {
        return 0;
    }
    let spaced = fold_vi_spaces(sub_raw);
    let has_bil = contains_word_phrase(&spaced, "ty")
        || contains_word_phrase(&spaced, "ti")
        || contains_any(&f, &["billion", "miliar", "milyar"]);
    let has_mil = contains_any(&f, &["trieu", "million", "juta"])
        || contains_word_phrase(&spaced, "mil")
        || contains_word_phrase(&spaced, "tr");
    let has_k = contains_any(&f, &["nghin", "ngan", "thousand", "ribu"]);

    let mut token = String::new();
    let mut suffix = '\0';
    let mut started = false;
    for ch in sub_raw.chars() {
        if ch.is_ascii_digit() {
            started = true;
            token.push(ch);
        } else if started && (ch == '.' || ch == ',') {
            token.push(ch);
        } else if started {
            let lc = ch.to_ascii_lowercase();
            if matches!(lc, 'k' | 'm' | 'b') {
                suffix = lc;
            }
            break;
        }
    }
    while token.ends_with('.') || token.ends_with(',') {
        token.pop();
    }
    if token.is_empty() {
        return 0;
    }
    let mult: i64 = if suffix == 'b' || has_bil {
        1_000_000_000
    } else if suffix == 'm' || has_mil {
        1_000_000
    } else if suffix == 'k' || has_k {
        1_000
    } else {
        1
    };

    // Detect decimal separator vs thousands separator (e.g. "1.5 million" vs "1.000.000")
    let sep_count = token.chars().filter(|&c| c == '.' || c == ',').count();
    if mult > 1 && sep_count == 1 {
        let dot_norm = token.replace(',', ".");
        if let Some((_whole, frac)) = dot_norm.split_once('.') {
            if !frac.is_empty() && frac.len() <= 2 {
                if let Ok(v) = dot_norm.parse::<f64>() {
                    let out = (v * mult as f64).round() as i64;
                    return if out >= 1000 { out } else { 0 };
                }
            }
        }
    }
    let digits: String = token.chars().filter(|c| c.is_ascii_digit()).collect();
    let Ok(mut val) = digits.parse::<i64>() else { return 0 };
    if mult > 1 && val < 1000 {
        val = val.saturating_mul(mult);
    }
    if val < 1000 { 0 } else { val }
}

/// Official TeaMobi 15 SKH Option IDs (live verified `sv7`, `u1`, `naga`: 127..144, 233..234, 237..248, 254..255, 268).
/// Note: 210..215 are NOT SKH options (they are hidden option count / durability / sell price).
pub fn skh_set_name_from_opt(opt_id: i16, opt_name_folded: &str) -> Option<&'static str> {
    let by_id = match opt_id {
        127 | 139 => Some("Thiên Xin Hăng"),
        128 | 140 => Some("Kirin"),
        129 | 141 => Some("Songoku"),
        130 | 142 => Some("Picolo"),
        131 | 143 => Some("Ốc Tiêu"),
        132 | 144 => Some("Pikkoro Daimao"),
        133 | 136 => Some("Kakarot"),
        134 | 137 => Some("Cadic"),
        135 | 138 => Some("Nappa"),
        233 | 234 => Some("Gohan"),
        237..=240 => Some("Nail Chiến Binh Namếc"),
        241..=244 => Some("Cadic M"),
        245..=248 => Some("Thần Vũ Trụ Kaio"),
        254 | 255 => Some("Thần Hủy Diệt Champa"),
        268 => Some("Thần Hủy Diệt Beerus"),
        _ => None,
    };
    if by_id.is_some() {
        return by_id;
    }
    if opt_name_folded.is_empty() {
        return None;
    }
    if opt_name_folded.contains("set") && opt_name_folded.contains("kichhoat") {
        return Some("SKH");
    }
    None
}

/// Language-independent TeaMobi skill book `template_id -> skill_template_id` map (verified across `sv7`/`u1`/`naga`).
pub fn skill_id_from_book_template_id(tid: i16) -> Option<i8> {
    match tid {
        66..=72 => Some(0),
        94..=100 => Some(1),
        79..=84 | 86 => Some(2),
        101..=107 => Some(3),
        87..=93 => Some(4),
        108..=114 => Some(5),
        115..=121 => Some(6),
        122..=128 => Some(7),
        129..=135 => Some(8),
        300..=306 => Some(9),
        307..=313 => Some(10),
        328..=334 => Some(11),
        335..=341 => Some(12),
        314..=320 => Some(13),
        321..=327 => Some(14),
        481..=487 => Some(17),
        474..=480 => Some(18),
        434..=440 => Some(19),
        488..=494 => Some(20),
        509..=515 => Some(21),
        495..=501 => Some(22),
        502..=508 => Some(23),
        _ => None,
    }
}

pub fn is_avatar_vip(tid: i16, name_folded: &str) -> bool {
    tid == 227
        || name_folded.contains("avatarvip")
        || name_folded.contains("avatavip")
        || name_folded.contains("vipavatar")
}

/// Safe starter fashion/gift capsule matcher (VN + EN + ID). Never matches special/fantastic/broken/ticket capsules!
pub fn is_safe_gift_capsule(tid: i16, item_type: i8, name_folded: &str) -> bool {
    if matches!(
        tid,
        193 | 194 | 379 | 380 | 521 | 1523 | 1524 | 1634 | 1635 | 1690 | 1825 | 1909
    ) {
        return false;
    }
    if (0..=6).contains(&item_type) || item_type == 12 {
        return false;
    }
    if matches!(tid, 962 | 963 | 627) {
        return true;
    }
    if contains_any(
        name_folded,
        &[
            "kibi", "kybi", "dacbiet", "fantastic", "special", "broken", "rusak",
            "ticket", "tiket", "fragment", "pecahan", "radar", "maydo",
        ],
    ) {
        return false;
    }
    contains_any(
        name_folded,
        &[
            "capthoitrang", "cap7", "cap5", "fashioncapsule", "kapsulmode",
            "giftcapsule", "kapsulhadiah", "hopqua", "tuiqua", "quatanthu",
            "ruongqua", "giftbox", "kotakhadiah",
        ],
    )
}

pub fn is_wait_cooldown_notice(f: &str) -> bool {
    (f.contains("xincho") && f.contains("giay"))
        || (f.contains("wait") && (f.contains("sec") || f.contains("second")))
        || (f.contains("tunggu") && f.contains("detik"))
}

pub fn is_locked_map_notice(f: &str) -> bool {
    contains_any(
        f,
        &[
            "khongthevao", "chuahoanthanhnhiemvu", "chuatheden",
            "cannotenter", "cantenter", "finishquest", "completequest", "notunlocked", "mustfinish",
            "tidakbisamasuk", "belumselesai", "belumterbuka", "selesaikanmisi",
        ],
    )
}

pub fn is_need_potential_notice(f: &str) -> bool {
    (f.contains("canitnhat") && f.contains("tiemnang"))
        || f.contains("notenoughpotential")
        || (f.contains("needatleast") && f.contains("potential"))
        || (f.contains("potensial") && (f.contains("kurang") || f.contains("butuh") || f.contains("tidakcukup")))
        || (f.contains("potential") && (f.contains("notenough") || f.contains("insufficient")))
}

pub fn is_not_enough_gold_notice(f: &str) -> bool {
    contains_any(
        f,
        &[
            "khongduvang", "thieuvang",
            "notenoughgold", "insufficientgold", "notenoughcoin",
            "tidakcukupemas", "tidakcukupuang", "uangtidakcukup", "emastidakcukup", "kurangemas",
        ],
    )
}

pub fn is_not_enough_gem_notice(f: &str) -> bool {
    contains_any(
        f,
        &[
            "khongdungoc", "thieungoc", "khongduhongngoc", "khongduluong", "khongthemua",
            "notenoughgem", "notenoughruby", "notenoughdiamond", "cannotbuy",
            "tidakcukupgem", "tidakcukuppermata", "tidakbisamembeli", "kuranggem",
        ],
    )
}

pub fn is_cannot_sell_notice(f: &str) -> bool {
    contains_any(
        f,
        &[
            "khongtheban", "khongbanduoc",
            "cannotsell", "cantsell", "unabletosell",
            "tidakbisadijual", "tidakdapatdijual",
        ],
    )
}

pub fn is_bag_full_notice(f: &str) -> bool {
    contains_any(
        f,
        &[
            "hanhtrangday", "dauday", "khongthethuhoach",
            "bagisfull", "inventoryfull", "fullbag", "cannotpick", "cannotharvest",
            "taspenuh", "ranselpenuh", "tidakbisamemanen", "tidakbisapanen",
        ],
    ) || (contains_any(f, &["toida", "max", "maksimal"]) && contains_any(f, &["dau", "bean", "senzu", "kacang"]))
}

pub fn is_charm_word(f: &str) -> bool {
    contains_any(f, &["bua", "charm", "jimat"])
}

pub fn detect_charm_id_i18n(f: &str) -> i32 {
    if !is_charm_word(f) {
        return 0;
    }
    for &(kw, id) in &[
        ("trituex4", 672), ("intellectcharmx4", 672), ("intellectx4", 672),
        ("trituex3", 671), ("intellectcharmx3", 671), ("intellectx3", 671),
        ("tritue", 213), ("intellect", 213), ("kecerdasan", 213),
        ("manhme", 214), ("powercharm", 214), ("kekuatan", 214),
        ("datrau", 215), ("buffcharm", 215), ("kulitkerbau", 215),
        ("oaihung", 216), ("heroic", 216), ("gagah", 216),
        ("battu", 217), ("imortal", 217), ("immortal", 217), ("abadi", 217),
        ("deodai", 218), ("edurable", 218), ("endurable", 218), ("durable", 218), ("stamina", 218),
        ("thuhut", 219), ("attract", 219), ("menarik", 219),
    ] {
        if f.contains(kw) {
            return id;
        }
    }
    0
}

pub fn is_talk_option(f: &str) -> bool {
    contains_any(f, &["noichuyen", "mengobrol", "bicara"])
        || f == "chat"
        || f == "talk"
        || f.starts_with("chat")
        || f.starts_with("talk")
}

pub fn is_agree_option(f: &str) -> bool {
    contains_any(
        f,
        &[
            "dongy", "xacnhan", "agree", "accept", "confirm", "setuju", "terima",
        ],
    ) || matches!(f, "ok" | "co" | "yes" | "ya")
}

pub fn is_decline_option(f: &str) -> bool {
    matches!(
        f,
        "dong" | "khong" | "huy" | "tuchoi" | "boqua"
            | "no" | "cancel" | "close" | "reject" | "decline" | "skip"
            | "tidak" | "batal" | "tutup" | "tolak"
    ) || contains_any(
        f,
        &[
            "tuchoi", "khongcamon", "donglai", "dongmenu", "dongcua",
            "nothanks", "cancel", "decline", "reject",
            "tidakjadi", "batalkan",
        ],
    ) || f.starts_with("khongdong")
        || f.starts_with("khong")
}

pub fn is_gem_or_fast_word(f: &str) -> bool {
    let cur = f.replace("nangluong", "");
    contains_any(
        &cur,
        &[
            "ngoc", "luong", "captoc", "nhanh",
            "gem", "ruby", "diamond", "fast", "quick", "speedup", "instant",
            "permata", "cepat", "kilat",
        ],
    )
}

pub fn is_shop_menu_option(f: &str) -> bool {
    !is_decline_option(f)
        && contains_any(
            f,
            &[
                "cuahang", "shop", "store", "muaban", "mua", "ban",
                "buy", "sell", "toko", "beli", "jual",
            ],
        )
}

/// Parse duration string in VN (`ngày/giờ/phút/giây`), EN (`day/hour/hr/min/sec`), or ID (`hari/jam/menit/detik`).
pub fn parse_duration_ms_i18n(text: &str, truncated_minutes: bool) -> i64 {
    let s = fold_vi_spaces(text);
    if s.is_empty() {
        return 0;
    }
    let toks: Vec<&str> = s.split_whitespace().collect();
    let mut total_sec: i64 = 0;
    let mut saw_min_only = false;
    let mut saw_sec = false;
    for i in 0..toks.len() {
        // Support attached unit tokens like "1h", "30m", "45s", "2d" as well as separated "30 min" / "5 phút" / "5 menit"
        if let Some((val, unit)) = split_num_and_unit(toks[i]) {
            if let Some((sec, is_s)) = unit_to_sec(val, unit) {
                total_sec = total_sec.saturating_add(sec);
                if is_s { saw_sec = true; } else { saw_min_only = true; }
                continue;
            }
        }
        if i + 1 < toks.len() {
            if let Ok(val) = toks[i].parse::<i64>() {
                if val >= 0 {
                    if let Some((sec, is_s)) = unit_to_sec(val, toks[i + 1]) {
                        total_sec = total_sec.saturating_add(sec);
                        if is_s { saw_sec = true; } else { saw_min_only = true; }
                    }
                }
            }
        }
    }
    if total_sec <= 0 {
        return 0;
    }
    if truncated_minutes && saw_min_only && !saw_sec {
        total_sec += 60;
    }
    total_sec.saturating_mul(1_000)
}

fn split_num_and_unit(tok: &str) -> Option<(i64, &str)> {
    let split_at = tok.bytes().take_while(|b| b.is_ascii_digit()).count();
    if split_at == 0 || split_at == tok.len() {
        return None;
    }
    let val = tok[..split_at].parse::<i64>().ok()?;
    Some((val, &tok[split_at..]))
}

fn unit_to_sec(val: i64, u: &str) -> Option<(i64, bool)> {
    if u.starts_with("ngay") || u.starts_with("day") || u.starts_with("hari") || u == "d" || u == "n" {
        Some((val.saturating_mul(86_400), false))
    } else if u.starts_with("gio") || u.starts_with("hour") || u.starts_with("hr") || u.starts_with("jam") || u == "h" {
        Some((val.saturating_mul(3_600), false))
    } else if u.starts_with("phut") || u.starts_with("min") || u.starts_with("menit") || u == "p" || u == "m" {
        Some((val.saturating_mul(60), false))
    } else if u.starts_with("giay") || u.starts_with("sec") || u.starts_with("detik") || u == "s" {
        Some((val, true))
    } else {
        None
    }
}

pub fn is_clan_quest_text(sf: &str, mf: &str) -> bool {
    if contains_any(sf, &["truyen", "doremon", "comic", "komik", "thanmeo", "karin", "korin", "pay", "taopaipai"]) {
        return false;
    }
    contains_any(sf, &["vao1bang", "gianhapbang", "banghoi", "joinaclan", "joinclan", "gabungklan", "gabungclan", "masukklan", "masukclan", "guild"])
        || contains_any(mf, &["banghoi", "joinaclan", "clan", "klan", "guild"])
}

pub fn is_karin_quest_text(sf: &str, mf: &str) -> bool {
    contains_any(mf, &["thanmeo", "karin", "korin"])
        || (contains_any(sf, &["thanmeo", "karin", "korin"])
            && contains_any(sf, &["tapluyen", "thachdau", "practice", "challenge", "defeat", "train", "latihan", "tantang", "kalahkan"]))
}

pub fn is_received_gift_text(f: &str) -> bool {
    contains_any(
        f,
        &[
            "nhanduoc", "vuanhan", "bandanhan",
            "youreceived", "received", "yougot", "claimed",
            "andamenerima", "menerima", "mendapatkan",
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bot::charm::{detect_charm_id_from_text, parse_charm_remain_text_ms, pick_charm_buy_option, pick_free_charm_option};
    use crate::bot::daily_db::{classify_quest_text, pick_level_menu_option, resolve_mob_quest, T_GOLD, T_KILL, T_MOB};
    use crate::bot::potential::{get_gear_score, item_skh_set_name, tick_auto_equip};
    use crate::bot::quest::QuestEngine;
    use crate::bot::quest_catalog::{choose_quest_menu_index, extract_mob_keyword, extract_mob_keyword_for_task, extract_power_requirement};
    use crate::bot::skill3::{classify_skill3_book_name, is_skill3_confirm_text};
    use crate::bot::skill_learn::parse_vietnamese_duration_ms;
    use crate::state::{ItemOption, ItemSlot, SessionState};
    use crate::world::shared::{ItemTemplateMeta, SharedWorld};
    use crate::world::xmap::Navigator;

    #[test]
    fn foreign_u1_drumsticks_never_matches_drum_and_maps_en_id_mobs() {
        // Exact live u1 NV#2.0 bug reproduction: "drum" MUST NOT match inside "drumsticks"!
        assert_eq!(extract_mob_keyword("gather 10 chicken drumsticks"), "");
        assert_eq!(extract_mob_keyword_for_task("gather 10 chicken drumsticks", 2), "");
        // Standalone "drum" matches at NV#17, blocked by map-unlock guard at NV#2
        assert_eq!(extract_mob_keyword("defeat 50 drum"), "drum");
        assert_eq!(extract_mob_keyword_for_task("defeat 50 drum", 2), "");
        assert_eq!(extract_mob_keyword_for_task("defeat 50 drum", 17), "drum");
        // Live EN & ID mob families
        assert_eq!(extract_mob_keyword("knock-out 5 wooden dummies"), "mộc nhân");
        assert_eq!(extract_mob_keyword("habisi 5 boneka kayu"), "mộc nhân");
        assert_eq!(extract_mob_keyword("defeat 10 m wild boar"), "lợn lòi mẹ");
        assert_eq!(extract_mob_keyword("kalahkan 10 induk babi liar"), "lợn lòi mẹ");
        assert_eq!(extract_mob_keyword("defeat 20 fat devil"), "quỷ mập");
        assert_eq!(extract_mob_keyword("kalahkan 20 iblis gendut"), "quỷ mập");
    }

    #[test]
    fn power_requirement_supports_vn_en_id_and_decimals() {
        assert_eq!(extract_power_requirement("Đạt 1.000.000 sức mạnh"), 1_000_000);
        assert_eq!(extract_power_requirement("Đạt 1.5 triệu sức mạnh"), 1_500_000);
        assert_eq!(extract_power_requirement("Reach 1,500,000 power"), 1_500_000);
        assert_eq!(extract_power_requirement("Reach 1.5 million power"), 1_500_000);
        assert_eq!(extract_power_requirement("Reach 16k power"), 16_000);
        assert_eq!(extract_power_requirement("Capai 2 juta kekuatan"), 2_000_000);
        assert_eq!(extract_power_requirement("Capai 16 ribu kekuatan"), 16_000);
    }

    #[test]
    fn skh_recognizes_all_15_live_sets_and_rejects_non_skh_210_215() {
        let mk = |id: i16| ItemSlot { template_id: 0, quantity: 1, index_ui: 0, options: vec![ItemOption { id, param: 0 }] };
        assert_eq!(item_skh_set_name(&mk(129)), Some("Songoku"));
        assert_eq!(item_skh_set_name(&mk(233)), Some("Gohan"));
        assert_eq!(item_skh_set_name(&mk(237)), Some("Nail Chiến Binh Namếc"));
        assert_eq!(item_skh_set_name(&mk(241)), Some("Cadic M"));
        assert_eq!(item_skh_set_name(&mk(245)), Some("Thần Vũ Trụ Kaio"));
        assert_eq!(item_skh_set_name(&mk(254)), Some("Thần Hủy Diệt Champa"));
        assert_eq!(item_skh_set_name(&mk(268)), Some("Thần Hủy Diệt Beerus"));
        // 210..=215 are hidden options / durability / sell price — NOT SKH!
        for id in 210..=215 {
            assert_eq!(item_skh_set_name(&mk(id)), None, "opt {} must not be SKH", id);
        }
    }

    #[test]
    fn gift_capsule_safe_filter_and_retry_cap_prevent_naga_deadlock() {
        assert!(is_safe_gift_capsule(963, 27, "kapsulmode7hari"));
        assert!(is_safe_gift_capsule(962, 27, "5daysfashioncapsule"));
        assert!(!is_safe_gift_capsule(380, 27, "fantasticcapsule"));
        assert!(!is_safe_gift_capsule(1634, 27, "brokencapsule"));
        assert!(!is_safe_gift_capsule(1690, 27, "capsuleticket"));
        assert!(!is_safe_gift_capsule(194, 27, "specialcapsule"));

        // Simulate capsule refusing to disappear on naga -> must exit after 5 attempts instead of infinite loop
        let world = SharedWorld::load(std::path::Path::new("nonexistent"));
        if let Ok(mut m) = world.meta.write() {
            m.items.insert(963, ItemTemplateMeta { id: 963, item_type: 27, gender: 3, name: "Kapsul mode 7 hari".into(), str_require: 0 });
        }
        let mut st = SessionState::default();
        st.bag = vec![None; 20];
        st.bag[6] = Some(ItemSlot { template_id: 963, quantity: 1, index_ui: 6, options: vec![] });
        let mut q = QuestEngine::default();
        q.giftcode_done = true;
        let mut nav = Navigator::default();
        let mut out = Vec::new();
        for step in 0..8i64 {
            let res = q.run_giftcode_step(&mut st, &world, &mut nav, 1000 + step * 1600, false, &mut out);
            if step >= 5 {
                assert!(res.is_none(), "capsule loop must break after 5 tries (step={})", step);
                break;
            }
        }
        assert!(q.capsule_blocked_tids.contains(&963));
    }

    #[test]
    fn auto_equip_prefers_disguise_over_vip_avatar_and_equips_mount() {
        let world = SharedWorld::load(std::path::Path::new("nonexistent"));
        if let Ok(mut m) = world.meta.write() {
            m.items.insert(227, ItemTemplateMeta { id: 227, item_type: 5, gender: 3, name: "VIP Avatar".into(), str_require: 0 });
            m.items.insert(405, ItemTemplateMeta { id: 405, item_type: 5, gender: 3, name: "Disguise".into(), str_require: 0 });
            m.items.insert(396, ItemTemplateMeta { id: 396, item_type: 24, gender: 3, name: "Pet Super VIP".into(), str_require: 0 });
        }
        let mut st = SessionState::default();
        st.power = 4000;
        st.body = vec![None; 8];
        // Even though VIP Avatar has higher raw HP% score than Disguise +10% SD, Disguise MUST win slot 5!
        let vip = ItemSlot { template_id: 227, quantity: 1, index_ui: 5, options: vec![ItemOption { id: 77, param: 16 }] };
        let dis = ItemSlot { template_id: 405, quantity: 1, index_ui: 7, options: vec![ItemOption { id: 50, param: 10 }] };
        assert!(get_gear_score(&vip, &world) > get_gear_score(&dis, &world));
        st.body[5] = Some(vip);
        st.bag = vec![None; 10];
        st.bag[7] = Some(dis);
        st.bag[3] = Some(ItemSlot { template_id: 396, quantity: 1, index_ui: 3, options: vec![] });
        let mut out = Vec::new();
        let mut last_ms = 0;
        tick_auto_equip(&st, &world, true, false, false, false, 5000, &mut last_ms, &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].cmd, -40); // getItem(4, 7) equipping Disguise over VIP Avatar!
        assert_eq!(out[0].data, vec![4, 7]);
    }

    #[test]
    fn foreign_charms_books_dailies_menus_and_durations() {
        assert_eq!(detect_charm_id_from_text(&fold_vi("You received 1h Imortal Charm")), 217);
        assert_eq!(detect_charm_id_from_text(&fold_vi("Edurable Charm")), 218);
        assert_eq!(detect_charm_id_from_text(&fold_vi("Intellect Charm x3")), 671);
        assert_eq!(pick_free_charm_option(&["Charm shop".into(), "Free random charm".into(), "Close".into()]), Some(1));
        assert_eq!(pick_charm_buy_option(&["Free charm".into(), "1 hour charm".into(), "8 hour charm".into()], "8h"), Some(2));
        assert_eq!(parse_charm_remain_text_ms("Remaining: 2 hours"), 7_200_000);
        assert_eq!(parse_charm_remain_text_ms("Sisa 30 menit"), 1_800_000);
        assert_eq!(classify_skill3_book_name("Book of Rescure lv1"), Some(7));
        assert_eq!(classify_skill3_book_name("Buku Energy lv1"), Some(8));
        assert!(is_skill3_confirm_text("Are you sure you want to use Book of Rescure lv1?", true, 1));
        assert_eq!(skill_id_from_book_template_id(502), Some(23));
        assert_eq!(parse_vietnamese_duration_ms("5 minutes", false), (300 + 12) * 1000);
        assert_eq!(parse_vietnamese_duration_ms("2 jam 10 menit", true), (7800 + 65) * 1000);
        assert_eq!(classify_quest_text("Daily quest: Kill 20 Fat devil. Location: Black Cliff. Reward: 10k gold"), T_MOB);
        assert_eq!(resolve_mob_quest("Kill 20 Iblis Gendut. Lokasi: Jurang Hitam"), Some((38, 24, "iblisgendut")));
        assert_eq!(classify_quest_text("Defeat 5 other players. Reward: 10k gold"), T_KILL);
        assert_eq!(classify_quest_text("Collect 50000 gold. Reward: 10k"), T_GOLD);
        assert_eq!(pick_level_menu_option(&["easy".into(), "hard".into(), "superhard".into()], 1), Some(1));
        assert_eq!(pick_level_menu_option(&["mudah".into(), "sulit".into(), "sangatsulit".into()], 2), Some(2));
        assert_eq!(choose_quest_menu_index(&["Shop".into(), "Chat".into(), "Close".into()]), 1);
        assert_eq!(choose_quest_menu_index(&["Toko".into(), "Mengobrol".into(), "Tutup".into()]), 1);
    }
}
