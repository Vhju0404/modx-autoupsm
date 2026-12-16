use crate::text::fold_vi;

pub const T_NONE: i32 = 0;
pub const T_MOB: i32 = 1;
pub const T_GOLD: i32 = 2;
pub const T_KILL: i32 = 3;
pub const T_THIEF: i32 = 4;

pub struct MobEntry {
    pub name_fold: &'static str,
    pub map_id: u16,
    pub template_id: i16,
}

pub const MOBS: &[MobEntry] = &[
    // VN + EN + ID mob names (verified from live sv7/u1/naga UPDATE_MAP dumps)
    MobEntry { name_fold: "khunglongme", map_id: 2, template_id: 4 },
    MobEntry { name_fold: "indukdinosaurus", map_id: 2, template_id: 4 },
    MobEntry { name_fold: "mdinosaur", map_id: 2, template_id: 4 },
    MobEntry { name_fold: "lonloime", map_id: 9, template_id: 5 },
    MobEntry { name_fold: "indukbabiliar", map_id: 9, template_id: 5 },
    MobEntry { name_fold: "mwildboar", map_id: 9, template_id: 5 },
    MobEntry { name_fold: "quydatme", map_id: 16, template_id: 6 },
    MobEntry { name_fold: "indukdirtdevil", map_id: 16, template_id: 6 },
    MobEntry { name_fold: "mgroundevil", map_id: 16, template_id: 6 },
    MobEntry { name_fold: "khunglong", map_id: 1, template_id: 1 },
    MobEntry { name_fold: "dinosaurus", map_id: 1, template_id: 1 },
    MobEntry { name_fold: "dinosaur", map_id: 1, template_id: 1 },
    MobEntry { name_fold: "lonloi", map_id: 8, template_id: 2 },
    MobEntry { name_fold: "wildboar", map_id: 8, template_id: 2 },
    MobEntry { name_fold: "babiliar", map_id: 8, template_id: 2 },
    MobEntry { name_fold: "quydat", map_id: 15, template_id: 3 },
    MobEntry { name_fold: "groundevil", map_id: 15, template_id: 3 },
    MobEntry { name_fold: "dirtdevil", map_id: 15, template_id: 3 },
    MobEntry { name_fold: "thanlanme", map_id: 4, template_id: 10 },
    MobEntry { name_fold: "indukpterosaurs", map_id: 4, template_id: 10 },
    MobEntry { name_fold: "mpterosaurs", map_id: 4, template_id: 10 },
    MobEntry { name_fold: "philongme", map_id: 12, template_id: 11 },
    MobEntry { name_fold: "induknagaterbang", map_id: 12, template_id: 11 },
    MobEntry { name_fold: "mflyingdragon", map_id: 12, template_id: 11 },
    MobEntry { name_fold: "quybayme", map_id: 18, template_id: 12 },
    MobEntry { name_fold: "indukiblisterbang", map_id: 18, template_id: 12 },
    MobEntry { name_fold: "mflyingdevil", map_id: 18, template_id: 12 },
    MobEntry { name_fold: "thanlanbay", map_id: 3, template_id: 7 },
    MobEntry { name_fold: "pterosaurs", map_id: 3, template_id: 7 },
    MobEntry { name_fold: "philong", map_id: 11, template_id: 8 },
    MobEntry { name_fold: "flyingdragon", map_id: 11, template_id: 8 },
    MobEntry { name_fold: "nagaterbang", map_id: 11, template_id: 8 },
    MobEntry { name_fold: "quybay", map_id: 17, template_id: 9 },
    MobEntry { name_fold: "flyingdevil", map_id: 17, template_id: 9 },
    MobEntry { name_fold: "iblisterbang", map_id: 17, template_id: 9 },
    MobEntry { name_fold: "ocmuonhon", map_id: 29, template_id: 13 },
    MobEntry { name_fold: "hermitcrabs", map_id: 29, template_id: 13 },
    MobEntry { name_fold: "ocsen", map_id: 33, template_id: 14 },
    MobEntry { name_fold: "snail", map_id: 33, template_id: 14 },
    MobEntry { name_fold: "siput", map_id: 33, template_id: 14 },
    MobEntry { name_fold: "heoxaydame", map_id: 37, template_id: 15 },
    MobEntry { name_fold: "indukbabisaiya", map_id: 37, template_id: 15 },
    MobEntry { name_fold: "msaiyaboar", map_id: 37, template_id: 15 },
    MobEntry { name_fold: "heorungme", map_id: 28, template_id: 19 },
    MobEntry { name_fold: "indukbabi", map_id: 28, template_id: 19 },
    MobEntry { name_fold: "mboar", map_id: 28, template_id: 19 },
    MobEntry { name_fold: "heoxanhme", map_id: 32, template_id: 20 },
    MobEntry { name_fold: "indukbabihijau", map_id: 32, template_id: 20 },
    MobEntry { name_fold: "mgreenskinboar", map_id: 32, template_id: 20 },
    MobEntry { name_fold: "alien", map_id: 36, template_id: 21 },
    MobEntry { name_fold: "heorung", map_id: 27, template_id: 16 },
    MobEntry { name_fold: "heodaxanh", map_id: 31, template_id: 17 },
    MobEntry { name_fold: "greenskinboar", map_id: 31, template_id: 17 },
    MobEntry { name_fold: "babihijau", map_id: 31, template_id: 17 },
    MobEntry { name_fold: "heoxayda", map_id: 35, template_id: 18 },
    MobEntry { name_fold: "saiyaboar", map_id: 35, template_id: 18 },
    MobEntry { name_fold: "babisaiya", map_id: 35, template_id: 18 },
    MobEntry { name_fold: "bulon", map_id: 30, template_id: 22 },
    MobEntry { name_fold: "ukulele", map_id: 34, template_id: 23 },
    MobEntry { name_fold: "quymap", map_id: 38, template_id: 24 },
    MobEntry { name_fold: "fatdevil", map_id: 38, template_id: 24 },
    MobEntry { name_fold: "iblisgendut", map_id: 38, template_id: 24 },
    MobEntry { name_fold: "tambourine", map_id: 6, template_id: 25 },
    MobEntry { name_fold: "drum", map_id: 10, template_id: 26 },
    MobEntry { name_fold: "akkuman", map_id: 19, template_id: 27 },
    MobEntry { name_fold: "khongtac", map_id: 29, template_id: 31 },
    MobEntry { name_fold: "hijack", map_id: 29, template_id: 31 },
    MobEntry { name_fold: "quydauto", map_id: 33, template_id: 32 },
    MobEntry { name_fold: "bigheaddevil", map_id: 33, template_id: 32 },
    MobEntry { name_fold: "quydianguc", map_id: 37, template_id: 33 },
    MobEntry { name_fold: "helldevil", map_id: 37, template_id: 33 },
    MobEntry { name_fold: "nappa", map_id: 68, template_id: 39 },
    MobEntry { name_fold: "soldier", map_id: 70, template_id: 40 },
    MobEntry { name_fold: "appule", map_id: 71, template_id: 41 },
    MobEntry { name_fold: "raspberry", map_id: 71, template_id: 42 },
    MobEntry { name_fold: "thanlanxanh", map_id: 72, template_id: 43 },
    MobEntry { name_fold: "greenlizard", map_id: 72, template_id: 43 },
    MobEntry { name_fold: "quydaunhon", map_id: 64, template_id: 44 },
    MobEntry { name_fold: "sharpheadevil", map_id: 64, template_id: 44 },
    MobEntry { name_fold: "quydauvang", map_id: 63, template_id: 45 },
    MobEntry { name_fold: "yellowheadevil", map_id: 63, template_id: 45 },
    MobEntry { name_fold: "quydatim", map_id: 66, template_id: 46 },
    MobEntry { name_fold: "purpleskinevil", map_id: 66, template_id: 46 },
    MobEntry { name_fold: "quygia", map_id: 67, template_id: 47 },
    MobEntry { name_fold: "oldevil", map_id: 67, template_id: 47 },
    MobEntry { name_fold: "casau", map_id: 73, template_id: 48 },
    MobEntry { name_fold: "crocodiles", map_id: 73, template_id: 48 },
    MobEntry { name_fold: "doidaxanh", map_id: 67, template_id: 49 },
    MobEntry { name_fold: "blueskinbat", map_id: 67, template_id: 49 },
    MobEntry { name_fold: "quychim", map_id: 81, template_id: 50 },
    MobEntry { name_fold: "evilbird", map_id: 81, template_id: 50 },
    MobEntry { name_fold: "linhdautroc", map_id: 74, template_id: 51 },
    MobEntry { name_fold: "skinheadsoldier", map_id: 74, template_id: 51 },
    MobEntry { name_fold: "linhtaidai", map_id: 76, template_id: 52 },
    MobEntry { name_fold: "longearssoldier", map_id: 76, template_id: 52 },
    MobEntry { name_fold: "linhvutru", map_id: 77, template_id: 53 },
    MobEntry { name_fold: "spacesoldier", map_id: 77, template_id: 53 },
    MobEntry { name_fold: "khilongden", map_id: 82, template_id: 54 },
    MobEntry { name_fold: "blackmonkey", map_id: 82, template_id: 54 },
    MobEntry { name_fold: "khigiapsat", map_id: 83, template_id: 55 },
    MobEntry { name_fold: "ironmonkey", map_id: 83, template_id: 55 },
    MobEntry { name_fold: "khilongdo", map_id: 79, template_id: 56 },
    MobEntry { name_fold: "redmonkey", map_id: 79, template_id: 56 },
    MobEntry { name_fold: "khilongvang", map_id: 80, template_id: 57 },
    MobEntry { name_fold: "yellowmonkey", map_id: 80, template_id: 57 },
    MobEntry { name_fold: "xenconcap1", map_id: 92, template_id: 58 },
    MobEntry { name_fold: "celljrlevel1", map_id: 92, template_id: 58 },
    MobEntry { name_fold: "xenconcap2", map_id: 93, template_id: 59 },
    MobEntry { name_fold: "celljrlevel2", map_id: 93, template_id: 59 },
    MobEntry { name_fold: "xenconcap3", map_id: 94, template_id: 60 },
    MobEntry { name_fold: "celljrlevel3", map_id: 94, template_id: 60 },
    MobEntry { name_fold: "xenconcap4", map_id: 96, template_id: 61 },
    MobEntry { name_fold: "celljrlevel4", map_id: 96, template_id: 61 },
    MobEntry { name_fold: "xenconcap5", map_id: 97, template_id: 62 },
    MobEntry { name_fold: "celljrlevel5", map_id: 97, template_id: 62 },
    MobEntry { name_fold: "xenconcap6", map_id: 98, template_id: 63 },
    MobEntry { name_fold: "celljrlevel6", map_id: 98, template_id: 63 },
    MobEntry { name_fold: "xenconcap7", map_id: 99, template_id: 64 },
    MobEntry { name_fold: "celljrlevel7", map_id: 99, template_id: 64 },
    MobEntry { name_fold: "xenconcap8", map_id: 100, template_id: 65 },
    MobEntry { name_fold: "celljrlevel8", map_id: 100, template_id: 65 },
    MobEntry { name_fold: "taitim", map_id: 106, template_id: 66 },
    MobEntry { name_fold: "purpleear", map_id: 106, template_id: 66 },
    MobEntry { name_fold: "abo", map_id: 107, template_id: 67 },
    MobEntry { name_fold: "kado", map_id: 109, template_id: 68 },
    MobEntry { name_fold: "daxanh", map_id: 110, template_id: 69 },
    MobEntry { name_fold: "greenskin", map_id: 110, template_id: 69 },
    MobEntry { name_fold: "mocnhan", map_id: 14, template_id: 0 },
    MobEntry { name_fold: "woodendummy", map_id: 14, template_id: 0 },
    MobEntry { name_fold: "bonekakayu", map_id: 14, template_id: 0 },
];

/// Minimum main quest ID required to enter `map_id` (mirrors `UpSmDailyDb.MinTaskForMap` 1-to-1).
pub fn min_task_for_map(map_id: u16) -> i32 {
    match map_id {
        0 | 7 | 14 | 21..=23 | 39..=41 => 0,
        1 | 8 | 15 => 2,
        42..=44 => 3, // Vách núi Aru/Moori/Kakarot (Bà Hạt Mít) — mở từ NV #3 Tìm sao băng
        2 | 9 | 16 | 24..=26 => 4,
        3 | 11 | 17 => 7,
        4 | 12 | 18 => 8,
        46 | 47 => 9,
        45 | 48 => 10,
        5 | 13 | 20 => 11,
        27 | 28 | 31 | 32 | 35 | 36 => 13, // Heo rừng / Da xanh / Xayda
        29 | 33 | 37 => 14,                // Nam Kamê / Nam Guru / Thung lũng Đen (mở sau khi xong NV #13)
        30 | 34 | 38 | 84 => 15,           // Đảo Bulông / Đông Nam Guru / Bờ vực Đen / Siêu thị
        6 | 10 | 19 => 17,                 // Đông Karin / Thung lũng Namek / TP Vegeta
        63..=83 => 20,
        92..=103 => 24,
        105..=110 => 28,
        m if m >= 155 => 32,
        _ => 0,
    }
}

pub fn is_map_accessible_for_task(map_id: u16, current_task_id: i32) -> bool {
    current_task_id >= min_task_for_map(map_id)
}

pub fn step_down_unlocked_group_map<F>(target_map: u16, current_task_id: i32, mut is_locked: F) -> Option<u16>
where
    F: FnMut(u16) -> bool,
{
    if current_task_id < 14 {
        return None;
    }
    let chain: &[u16] = match target_map {
        38 | 19 | 63..=83 | 105..=110 => &[19, 38, 37],
        34 | 10 => &[34, 33],
        30 | 6 | 92..=103 => &[30, 29],
        _ => return None,
    };
    chain
        .iter()
        .copied()
        .find(|&m| is_map_accessible_for_task(m, current_task_id) && !is_locked(m))
}

pub fn is_daily_quest_message(folded: &str) -> bool {
    if folded.is_empty() {
        return false;
    }
    if folded.contains("nhiemvucuabanla")
        && !folded.contains("nhiemvucapdo")
        && !folded.contains("thoigiannhannhiemvu")
        && !folded.contains("diadiem")
        && !folded.contains("bomong")
    {
        return false;
    }
    [
        "thoigiannhannhiemvu", "nhiemvucapdo", "nhiemvuhangngay", "diadiem",
        "antrom", "hanguoi", "nguoichoi", "nhatvang",
        "dailyquest", "questlevel", "location", "pickgold", "collectgold", "defeatplayer", "killplayer", "thief",
        "misiharian", "tingkatmisi", "lokasi", "kumpulkanemas", "kalahkanpemain", "pencuri",
    ]
    .iter()
    .any(|k| folded.contains(k))
        || (folded.contains("danhbai") && folded.contains("nguoi"))
}

pub fn classify_quest_text(raw: &str) -> i32 {
    let folded = fold_vi(raw);
    if folded.is_empty() {
        return T_NONE;
    }
    let s = ["phanthuong", "reward", "hadiah"]
        .iter()
        .filter_map(|k| folded.find(k))
        .filter(|&c| c > 0)
        .min()
        .map(|cut| &folded[..cut])
        .unwrap_or(&folded);
    if ["antrom", "tentrom", "thief", "pencuri"].iter().any(|k| s.contains(k)) {
        return T_THIEF;
    }
    if ["diadiem", "location", "lokasi"].iter().any(|k| s.contains(k)) {
        return T_MOB;
    }
    if ((s.contains("nhat") || s.contains("pick") || s.contains("collect") || s.contains("kumpul") || s.contains("ambil"))
        && ["vang", "gold", "emas"].iter().any(|k| s.contains(k)))
        || ["nhatvang", "pickgold", "collectgold", "kumpulkanemas"].iter().any(|k| s.contains(k))
    {
        return T_GOLD;
    }
    // NEVER match bare "nguoi": Vietnamese NPC greeting "Ngươi..." folds to "nguoi"!
    if [
        "hanguoi", "gietnguoi", "tieudietnguoi", "nguoichoi",
        "killplayer", "defeatplayer", "otherplayer", "players",
        "kalahkanpemain", "bunuhpemain", "pemainlain",
    ]
    .iter()
    .any(|k| s.contains(k))
        || (s.contains("danhbai") && s.contains("nguoi"))
    {
        return T_KILL;
    }
    if ["vang", "gold", "emas"].iter().any(|k| s.contains(k))
        && ["nhiemvu", "nhat", "quest", "misi"].iter().any(|k| s.contains(k))
    {
        return T_GOLD;
    }
    if ["nhiemvuhangngay", "dailyquest", "misiharian"].iter().any(|k| s.contains(k))
        && ["ha", "tieudiet", "kill", "defeat", "habisi", "kalahkan"].iter().any(|k| s.contains(k))
    {
        return T_MOB;
    }
    T_NONE
}

pub fn resolve_mob_quest(raw: &str) -> Option<(u16, i16, &'static str)> {
    let folded = fold_vi(raw);
    let s = ["phanthuong", "reward", "hadiah"]
        .iter()
        .filter_map(|k| folded.find(k))
        .filter(|&c| c > 0)
        .min()
        .map(|cut| &folded[..cut])
        .unwrap_or(&folded);
    let spaced = crate::text::fold_vi_spaces(raw);
    let mut best: Option<(usize, u16, i16, &'static str)> = None;
    for m in MOBS {
        if m.name_fold == "drum" && !crate::bot::i18n::contains_word_phrase(&spaced, "drum") {
            continue;
        }
        if s.contains(m.name_fold) && best.map(|(bl, _, _, _)| m.name_fold.len() > bl).unwrap_or(true) {
            best = Some((m.name_fold.len(), m.map_id, m.template_id, m.name_fold));
        }
    }
    if best.is_none() {
        if crate::bot::i18n::contains_word_phrase(&spaced, "boar") || crate::bot::i18n::contains_word_phrase(&spaced, "babi") {
            return Some((27, 16, "heorung"));
        }
    }
    best.map(|(_, map_id, tpl, name)| (map_id, tpl, name))
}

pub fn pick_level_menu_option(folded_opts: &[String], level: i32) -> Option<usize> {
    let has_diff_menu = folded_opts.iter().any(|f| {
        f == "kho" || f.starts_with("kho") || f.contains("sieukho")
            || f == "hard" || f.contains("superhard") || f.contains("veryhard")
            || f == "sulit" || f.contains("sangatsulit")
    });
    if !has_diff_menu {
        return None;
    }
    for (i, f) in folded_opts.iter().enumerate() {
        match level {
            2 => {
                if ["sieukho", "superhard", "veryhard", "sangatsulit"].iter().any(|k| f.contains(k)) {
                    return Some(i);
                }
            }
            1 => {
                if ["sieukho", "superhard", "veryhard", "sangatsulit"].iter().any(|k| f.contains(k)) {
                    continue;
                }
                if f == "kho" || f.starts_with("kho") || f.contains("hard") || f.contains("sulit") {
                    return Some(i);
                }
            }
            _ => {
                if f == "de" || f.starts_with("de") || f == "easy" || f.starts_with("easy") || f == "mudah" || f.starts_with("mudah") {
                    return Some(i);
                }
            }
        }
    }
    None
}

pub fn pick_alternate_daily_zone<F>(cur_zone: i8, zones: &[crate::state::ZoneEntry], mut is_blocked: F) -> i8
where
    F: FnMut(i8) -> bool,
{
    if let Some(z) = zones
        .iter()
        .filter(|z| z.zone_id != cur_zone && z.num_players < z.max_players.max(15) && !is_blocked(z.zone_id))
        .min_by_key(|z| z.num_players)
    {
        return z.zone_id;
    }
    for step in 1..=15i8 {
        let cand = (cur_zone.max(0) + step) % 15;
        if !is_blocked(cand) {
            return cand;
        }
    }
    (cur_zone.max(0) + 1) % 15
}

/// Safe rendezvous X for Bò Mộng PvP sparring (well clear of x<=60 left portal & x>=mapW-60 right portal).
pub fn compute_daily_pvp_stand_x(map_w: i16) -> i16 {
    let w = if map_w > 300 { map_w } else { 1200 };
    220i16.clamp(150, (w - 150).max(150))
}

/// Clamp hunter attack X outside edge portal hitboxes so hunter never gets sucked out of the zone while punching.
pub fn clamp_daily_pvp_attack_x(victim_x: i16, map_w: i16) -> i16 {
    let w = if map_w > 300 { map_w } else { 1200 };
    victim_x.clamp(130, (w - 130).max(130))
}

pub fn try_extract_fraction(text: &str) -> Option<(i32, i32)> {
    let b = text.as_bytes();
    for (i, &ch) in b.iter().enumerate() {
        if ch != b'/' { continue; }
        let mut le = i;
        while le > 0 && b[le - 1] == b' ' && (i - le) < 2 { le -= 1; }
        let mut l = le;
        while l > 0 && (b[l - 1].is_ascii_digit() || b[l - 1] == b'.' || b[l - 1] == b',') { l -= 1; }
        let mut rs = i + 1;
        while rs < b.len() && b[rs] == b' ' && (rs - (i + 1)) < 2 { rs += 1; }
        let mut r = rs;
        while r < b.len() && (b[r].is_ascii_digit() || b[r] == b'.' || b[r] == b',') { r += 1; }
        if (l > 0 && (b[l - 1] == b'/' || b[l - 1] == b':'))
            || (r < b.len() && (b[r] == b'/' || b[r] == b':'))
        { continue; }
        if l >= le || rs >= r || (le - l) > 10 || (r - rs) > 10 { continue; }
        let (ls, rstr) = (&text[l..le], &text[rs..r]);
        if !ls.as_bytes()[0].is_ascii_digit() || !ls.as_bytes()[ls.len() - 1].is_ascii_digit()
            || !rstr.as_bytes()[0].is_ascii_digit() || !rstr.as_bytes()[rstr.len() - 1].is_ascii_digit()
        { continue; }
        let lc: String = ls.chars().filter(|c| c.is_ascii_digit()).collect();
        let rc: String = rstr.chars().filter(|c| c.is_ascii_digit()).collect();
        if lc.len() > 8 || rc.len() > 8 { continue; }
        if let (Ok(a), Ok(tot)) = (lc.parse::<i32>(), rc.parse::<i32>()) {
            if a >= 0 && tot > 0 && a <= tot && tot <= 10_000_000 { return Some((a, tot)); }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn daily_db_classifies_and_filters_unopened_maps() {
        assert_eq!(classify_quest_text("Tiêu diệt 20 Khủng long mẹ. Địa điểm: Thung lũng tre. Phần thưởng: 10k vàng"), T_MOB);
        assert_eq!(resolve_mob_quest("Tiêu diệt 20 Khủng long mẹ. Địa điểm: Thung lũng tre"), Some((2, 4, "khunglongme")));
        assert_eq!(classify_quest_text("Đánh bại 5 người chơi khác. Phần thưởng: 10k vàng"), T_KILL);
        assert_eq!(classify_quest_text("Hạ 5 người chơi. Thời gian nhận nhiệm vụ..."), T_KILL);
        assert_eq!(classify_quest_text("Ngươi muốn làm nhiệm vụ gì?"), T_NONE);
        assert_eq!(compute_daily_pvp_stand_x(1200), 220);
        assert_eq!(clamp_daily_pvp_attack_x(60, 1200), 130);
        assert_eq!(clamp_daily_pvp_attack_x(1180, 1200), 1070);
        assert!(!is_daily_quest_message(&fold_vi("Ngươi muốn làm nhiệm vụ gì?")));
        assert!(is_daily_quest_message(&fold_vi("Hạ 5 người chơi. Thời gian nhận nhiệm vụ")));
        assert_eq!(classify_quest_text("Nhặt 10000 vàng. Phần thưởng: 5k vàng"), T_GOLD);
        assert!(is_map_accessible_for_task(2, 10));
        assert!(!is_map_accessible_for_task(42, 2)); // Bà Hạt Mít mở từ NV #3
        assert!(is_map_accessible_for_task(42, 3));
        assert!(!is_map_accessible_for_task(37, 13)); // Phải xong Heo rừng mới qua 37
        assert!(is_map_accessible_for_task(37, 14));
        assert!(!is_map_accessible_for_task(38, 14));
        assert!(is_map_accessible_for_task(38, 15));
        assert_eq!(step_down_unlocked_group_map(38, 12, |_| false), None);
        assert_eq!(step_down_unlocked_group_map(38, 14, |_| false), Some(37));
        assert_eq!(step_down_unlocked_group_map(38, 15, |_| false), Some(38));
        assert!(!is_map_accessible_for_task(68, 12)); // Nappa requires NV #20
        assert!(!is_map_accessible_for_task(92, 20)); // Future requires NV #24
        assert_eq!(pick_level_menu_option(&["de".into(), "kho".into(), "sieukho".into()], 1), Some(1));
        assert_eq!(pick_level_menu_option(&["de".into(), "sieukho".into()], 1), None);
        assert_eq!(pick_level_menu_option(&["noichuyende".into(), "nhiemvuhangngay".into(), "nhiemvuthanh".into()], 0), None);
    }

    #[test]
    fn daily_fraction_and_pvp_sparring_settle_before_zone_switch() {
        use crate::bot::daily::{try_extract_fraction, DailyEngine};
        use crate::state::SessionState;
        use crate::world::xmap::Navigator;
        assert_eq!(try_extract_fraction("Thời gian tìm set kích hoạt đến 2027/01/13 01:50:05"), None);
        assert_eq!(try_extract_fraction("Hạn dùng 01/12/2026"), None);
        assert_eq!(try_extract_fraction("Tiêu diệt Khủng long mẹ 10/10"), Some((10, 10)));
        assert_eq!(try_extract_fraction("Hạ 3/5 người chơi"), Some((3, 5)));
        assert_eq!(try_extract_fraction("Nhiệm vụ cấp độ Dễ: Hạ 20 Heo rừng Địa điểm Rừng Bamboo Đã hạ được 0 / 20 Thời gian"), Some((0, 20)));
        assert_eq!(try_extract_fraction("Đã hạ được 20 / 20"), Some((20, 20)));
        assert_eq!(try_extract_fraction("Đã nhặt được 0 / 8.300 (0%)"), Some((0, 8300)));
        assert_eq!(try_extract_fraction("Đã nhặt được 8.300 / 8.300 (100%)"), Some((8300, 8300)));

        let mut eng = DailyEngine::default();
        eng.apply_pvp_sparring("target", 15, 7, vec![]);
        let mut nav = Navigator::default();
        let mut st = SessionState::default();
        st.map_id = 15;
        st.zone_id = 0;
        st.map_entered_ms = 10_000;
        st.hp = 500;
        let mut out = Vec::new();
        // Before 1800ms settle after entering Map 15, MUST NOT send request_change_zone(7) (prevents ghost-zone zp=0!)
        let _ = eng.tick_sparring_target(&mut st, &mut nav, 10_900, &mut out);
        assert!(!out.iter().any(|p| p.cmd == 21), "sparring target must wait 1800ms map settle");
        // After 1800ms settle, sends request_change_zone(7)
        let _ = eng.tick_sparring_target(&mut st, &mut nav, 12_000, &mut out);
        assert!(out.iter().any(|p| p.cmd == 21));

        // Preserve Bo Mong menu tier1 reward/cancel regression check
        use crate::bot::daily::{select_bo_mong_menu_option, select_bo_mong_menu_option_with_prompt};
        let tier1 = vec!["nhiemvuthanh".into(), "nhiemvuhangngay".into(), "hoanthanhnhanh".into(), "dong".into()];
        let (mut g, mut qt, mut cb, mut ps) = (1u8, T_MOB, 0u32, 0u8);
        assert_eq!(select_bo_mong_menu_option(&tier1, 0, &mut g, &mut qt, &mut cb, &mut ps), Some(1));
        assert_eq!(select_bo_mong_menu_option_with_prompt(&["dongy".into(), "tuchoi".into()], "hoanthanhnhanh1buocnhiemvu200ngocxanh", 0, &mut g, &mut qt, &mut cb, &mut ps), Some(1));
        assert_eq!(select_bo_mong_menu_option(&["nhanthuong".into(), "dong".into()], 0, &mut g, &mut qt, &mut cb, &mut ps), Some(0));
        assert_eq!(select_bo_mong_menu_option(&["de".into(), "kho".into(), "sieukho".into()], 0, &mut g, &mut qt, &mut cb, &mut ps), Some(0));
        assert_eq!((g, qt), (0u8, T_NONE));
        g = 2u8;
        assert_eq!(select_bo_mong_menu_option(&tier1, 0, &mut g, &mut qt, &mut cb, &mut ps), Some(1));
    }

    #[test]
    fn bo_mong_unblocked_at_nv12_sll_and_moc3_hold_and_json_false_persists() {
        use crate::bot::fsm::BotFsm;
        use crate::bot::profile::FarmProfile;
        use crate::state::SessionState;
        use crate::world::graph::MapGraph;
        use crate::world::shared::SharedWorld;
        // 1. Go JSON with daily_do_kill=false / daily_do_mob=false MUST stay false (never default back to true)
        let parsed: FarmProfile = serde_json::from_str(r#"{"auto_daily_quest":true,"daily_do_mob":false,"daily_do_kill":false}"#).unwrap();
        assert!(parsed.auto_daily_quest && !parsed.daily_do_mob && !parsed.daily_do_kill);
        // 2. NV#12 waiting to join/create clan (profile_clan_mode empty, e.g. SLL pipeline) -> is_active_main_quest_step = false
        let mut prof12 = FarmProfile::default();
        prof12.do_main_quest = true;
        prof12.profile_clan_mode = String::new();
        prof12.auto_daily_quest = true;
        let mut st12 = SessionState::default();
        st12.task.task_id = 12;
        st12.task.sub_names = vec!["Vào 1 bang hội".into()];
        let q = crate::bot::quest::QuestEngine::default();
        let surv = crate::bot::survival::SurvivalEngine::default();
        assert!(!q.is_active_main_quest_step(&st12, &prof12, &surv, 0, false));
        // 3. Mốc 3 at NV#15.1 (hold_quest_for_group = true, stats < 10k/1k/300) with auto_daily_quest=true MUST head to Map 47 Bò Mộng!
        let mut prof15 = FarmProfile::default();
        prof15.milestone_mode = "moc_3_map12k".into();
        prof15.do_main_quest = false;
        prof15.auto_daily_quest = true;
        prof15.auto_buy_tdlt = false;
        prof15.auto_buy_charm = false;
        prof15.auto_learn_skills = false;
        prof15.auto_shop_gear_enabled = false;
        prof15.auto_sell_trash = false;
        let mut fsm = BotFsm::new(prof15);
        fsm.quest.giftcode_done = true;
        let mut st15 = SessionState::default();
        st15.phase = crate::state::ScreenPhase::InWorld;
        st15.char_id = 1001;
        st15.char_name = "Hero15".into();
        st15.map_id = 37;
        st15.bag = vec![None; 20];
        st15.skill_ids = vec![0];
        st15.hp = 5_000;
        st15.hp_max = 5_000;
        st15.mp = 500;
        st15.mp_max = 500;
        st15.hp_goc = 5_000;
        st15.mp_goc = 500;
        st15.dam_goc = 200;
        st15.power = 2_500_000;
        st15.clan_id = 99;
        st15.task.task_id = 15;
        st15.task.index = 1;
        let graph = MapGraph::nro_default();
        let world = SharedWorld::load(std::path::Path::new("nonexistent"));
        let (_out, _ev) = fsm.tick(&mut st15, &graph, &world, 10_000);
        assert_eq!(fsm.nav.target_map, Some(47), "Mốc 3 at NV#15.1 with auto_daily_quest=true MUST navigate to Map 47 Bò Mộng");
    }
}
