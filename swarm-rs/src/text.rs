use rand::Rng;

pub const HAIR_IDS: [[i8; 3]; 3] = [[64, 30, 31], [9, 29, 32], [6, 27, 28]];

const BLOCKED_TOKENS: &[&str] = &[
    "dm", "dkm", "dcm", "cl", "vl", "cc", "dit", "lon", "cac", "buoi", "sex", "admin", "gm", "mod",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MaintenanceKind {
    None,
    AdvanceWarning,
    Imminent,
    Active,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreateCharDialogAction {
    Ignore,
    RetryName,
    DataSyncReopen,
    Maintenance,
    FatalAuth,
    IpLimitReopen,
}

/// Vietnamese diacritic folder matching `ModConfig.Fold` (ASCII lowercase alphanumeric only).
pub fn fold_vi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        let m = match ch {
            'a'..='z' | '0'..='9' => ch,
            'A'..='Z' => (ch as u8 + 32) as char,
            'á' | 'à' | 'ả' | 'ã' | 'ạ' | 'ă' | 'ắ' | 'ằ' | 'ẳ' | 'ẵ' | 'ặ'
            | 'â' | 'ấ' | 'ầ' | 'ẩ' | 'ẫ' | 'ậ'
            | 'Á' | 'À' | 'Ả' | 'Ã' | 'Ạ' | 'Ă' | 'Ắ' | 'Ằ' | 'Ẳ' | 'Ẵ' | 'Ặ'
            | 'Â' | 'Ấ' | 'Ầ' | 'Ẩ' | 'Ẫ' | 'Ậ' => 'a',
            'é' | 'è' | 'ẻ' | 'ẽ' | 'ẹ' | 'ê' | 'ế' | 'ề' | 'ể' | 'ễ' | 'ệ'
            | 'É' | 'È' | 'Ẻ' | 'Ẽ' | 'Ẹ' | 'Ê' | 'Ế' | 'Ề' | 'Ể' | 'Ễ' | 'Ệ' => 'e',
            'í' | 'ì' | 'ỉ' | 'ĩ' | 'ị' | 'Í' | 'Ì' | 'Ỉ' | 'Ĩ' | 'Ị' => 'i',
            'ó' | 'ò' | 'ỏ' | 'õ' | 'ọ' | 'ô' | 'ố' | 'ồ' | 'ổ' | 'ỗ' | 'ộ'
            | 'ơ' | 'ớ' | 'ờ' | 'ở' | 'ỡ' | 'ợ'
            | 'Ó' | 'Ò' | 'Ỏ' | 'Õ' | 'Ọ' | 'Ô' | 'Ố' | 'Ồ' | 'Ổ' | 'Ỗ' | 'Ộ'
            | 'Ơ' | 'Ớ' | 'Ờ' | 'Ở' | 'Ỡ' | 'Ợ' => 'o',
            'ú' | 'ù' | 'ủ' | 'ũ' | 'ụ' | 'ư' | 'ứ' | 'ừ' | 'ử' | 'ữ' | 'ự'
            | 'Ú' | 'Ù' | 'Ủ' | 'Ũ' | 'Ụ' | 'Ư' | 'Ứ' | 'Ừ' | 'Ử' | 'Ữ' | 'Ự' => 'u',
            'ý' | 'ỳ' | 'ỷ' | 'ỹ' | 'ỵ' | 'Ý' | 'Ỳ' | 'Ỷ' | 'Ỹ' | 'Ỵ' => 'y',
            'đ' | 'Đ' => 'd',
            _ => continue,
        };
        out.push(m);
    }
    out
}

/// Vietnamese diacritic folder preserving single ASCII spaces between tokens (mirrors `ModConfig.FoldWithSpaces`).
pub fn fold_vi_spaces(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_space = true;
    for ch in s.chars() {
        let m = match ch {
            'a'..='z' | '0'..='9' => ch,
            'A'..='Z' => (ch as u8 + 32) as char,
            'á' | 'à' | 'ả' | 'ã' | 'ạ' | 'ă' | 'ắ' | 'ằ' | 'ẳ' | 'ẵ' | 'ặ'
            | 'â' | 'ấ' | 'ầ' | 'ẩ' | 'ẫ' | 'ậ'
            | 'Á' | 'À' | 'Ả' | 'Ã' | 'Ạ' | 'Ă' | 'Ắ' | 'Ằ' | 'Ẳ' | 'Ẵ' | 'Ặ'
            | 'Â' | 'Ấ' | 'Ầ' | 'Ẩ' | 'Ẫ' | 'Ậ' => 'a',
            'é' | 'è' | 'ẻ' | 'ẽ' | 'ẹ' | 'ê' | 'ế' | 'ề' | 'ể' | 'ễ' | 'ệ'
            | 'É' | 'È' | 'Ẻ' | 'Ẽ' | 'Ẹ' | 'Ê' | 'Ế' | 'Ề' | 'Ể' | 'Ễ' | 'Ệ' => 'e',
            'í' | 'ì' | 'ỉ' | 'ĩ' | 'ị' | 'Í' | 'Ì' | 'Ỉ' | 'Ĩ' | 'Ị' => 'i',
            'ó' | 'ò' | 'ỏ' | 'õ' | 'ọ' | 'ô' | 'ố' | 'ồ' | 'ổ' | 'ỗ' | 'ộ'
            | 'ơ' | 'ớ' | 'ờ' | 'ở' | 'ỡ' | 'ợ'
            | 'Ó' | 'Ò' | 'Ỏ' | 'Õ' | 'Ọ' | 'Ô' | 'Ố' | 'Ồ' | 'Ổ' | 'Ỗ' | 'Ộ'
            | 'Ơ' | 'Ớ' | 'Ờ' | 'Ở' | 'Ỡ' | 'Ợ' => 'o',
            'ú' | 'ù' | 'ủ' | 'ũ' | 'ụ' | 'ư' | 'ứ' | 'ừ' | 'ử' | 'ữ' | 'ự'
            | 'Ú' | 'Ù' | 'Ủ' | 'Ũ' | 'Ụ' | 'Ư' | 'Ứ' | 'Ừ' | 'Ử' | 'Ữ' | 'Ự' => 'u',
            'ý' | 'ỳ' | 'ỷ' | 'ỹ' | 'ỵ' | 'Ý' | 'Ỳ' | 'Ỷ' | 'Ỹ' | 'Ỵ' => 'y',
            'đ' | 'Đ' => 'd',
            _ => {
                if !prev_space {
                    out.push(' ');
                    prev_space = true;
                }
                continue;
            }
        };
        out.push(m);
        prev_space = false;
    }
    out.trim().to_string()
}

pub fn extract_first_number(s: &str) -> Option<i32> {
    let mut val: i32 = 0;
    let mut found = false;
    for b in s.bytes() {
        if b.is_ascii_digit() {
            found = true;
            val = val.saturating_mul(10).saturating_add((b - b'0') as i32);
        } else if found {
            break;
        }
    }
    if found { Some(val) } else { None }
}

/// Mirror `SessionGuard.ClassifyMaintenanceNotice` (VN + EN + ID).
pub fn classify_maintenance(raw: &str) -> MaintenanceKind {
    let f = fold_vi(raw);
    if !f.contains("baotri") && !f.contains("maintenance") && !f.contains("perbaikan") {
        return MaintenanceKind::None;
    }
    if f.contains("dangbaotri")
        || f.contains("capnhat")
        || f.contains("dadong")
        || f.contains("tamngung")
        || f.contains("undermaintenance")
        || f.contains("serverisupdating")
        || f.contains("sedangperbaikan")
        || f.contains("sedangmaintenance")
    {
        return MaintenanceKind::Active;
    }
    if f.contains("sebaotri")
        || f.contains("baotrisau")
        || f.contains("sapbaotri")
        || f.contains("willmaintain")
        || f.contains("maintenancein")
        || f.contains("akanperbaikan")
        || f.contains("akanmaintenance")
    {
        if f.contains("gio") || f.contains("hour") || f.contains("jam") {
            return MaintenanceKind::AdvanceWarning;
        }
        if f.contains("phut") || f.contains("min") || f.contains("menit") {
            if let Some(mins) = extract_first_number(&f) {
                return if mins > 1 {
                    MaintenanceKind::AdvanceWarning
                } else {
                    MaintenanceKind::Imminent
                };
            }
        }
        if f.contains("giay") || f.contains("sec") || f.contains("detik") {
            return MaintenanceKind::Imminent;
        }
    }
    MaintenanceKind::Active
}

/// Mirror `UpSmCreateChar.ClassifyCreateCharDialog` (VN + EN + ID).
pub fn classify_create_char_dialog(raw: &str) -> CreateCharDialogAction {
    let f = fold_vi(raw);
    if f.is_empty() {
        return CreateCharDialogAction::Ignore;
    }
    match classify_maintenance(raw) {
        MaintenanceKind::AdvanceWarning => return CreateCharDialogAction::Ignore,
        MaintenanceKind::Active | MaintenanceKind::Imminent => return CreateCharDialogAction::Maintenance,
        MaintenanceKind::None => {}
    }
    if f.contains("saitaikhoan")
        || f.contains("saimatkhau")
        || f.contains("khongchinhxac")
        || f.contains("bikhoa")
        || f.contains("vinhvien")
        || f.contains("wrongpassword")
        || f.contains("wrongaccount")
        || f.contains("incorrect")
        || f.contains("invalidaccount")
        || f.contains("invalidpassword")
        || f.contains("accountlocked")
        || f.contains("accountbanned")
        || f.contains("banned")
        || f.contains("akunsalah")
        || f.contains("katasandisalah")
        || f.contains("passwordsalah")
        || f.contains("terkunci")
        || f.contains("diblokir")
    {
        return CreateCharDialogAction::FatalAuth;
    }
    if f.contains("nhanvatnaydatontai6")
        || f.contains("nhanvatnaydatontai9")
        || f.contains("datontai6")
        || f.contains("datontai9")
        || f.contains("alreadyexists6")
        || f.contains("alreadyexists9")
        || f.contains("sudahada6")
        || f.contains("sudahada9")
        || ((f.contains("alreadyexists") || f.contains("alreadyexist") || f.contains("sudahada") || f.contains("datontai"))
            && (f.ends_with('6') || f.ends_with('9')))
    {
        return CreateCharDialogAction::IpLimitReopen;
    }
    if f.contains("daconhanvat")
        || f.contains("nhanvatnaydatontai")
        || f.contains("datontai2")
        || f.contains("alreadyexists2")
        || f.contains("alreadyexist2")
        || f.contains("sudahada2")
        || f.contains("alreadyhaveacharacter")
        || f.contains("alreadyhasacharacter")
        || f.contains("characteralreadyexists")
        || f.contains("sudahmemilikikarakter")
        || f.contains("sudahpunyakarakter")
        || f.contains("karakterinisudahada")
        || f.contains("dongbo")
        || f.contains("matketnoi")
        || f.contains("xincho")
        || f.contains("pleasewait")
        || f.contains("silakantunggu")
        || f.contains("tunggu")
        || f.contains("disconnect")
    {
        return CreateCharDialogAction::DataSyncReopen;
    }
    CreateCharDialogAction::RetryName
}

/// True when TeaMobi blocks a Guest (-101 `User...`) account from changing maps at >= 1.5M SM (VN + EN + ID).
pub fn is_guest_protect_wall_notice(text: &str) -> bool {
    let f = fold_vi(text);
    f.contains("dangkydebaovetaikhoan")
        || (f.contains("dangky") && f.contains("baovetaikhoan"))
        || (f.contains("register") && f.contains("protect") && f.contains("account"))
        || (f.contains("daftar") && f.contains("melindungi") && f.contains("akun"))
}

/// Generate clean `[a-z0-9]` 7-9 char name starting with letter, avoiding blocked tokens.
pub fn generate_clean_char_name(prefix: &str, attempt: u32) -> String {
    const LETTERS: &[u8] = b"abcdefghjkmnpqrstuvwxyz";
    const DIGITS: &[u8] = b"0123456789";
    let mut rng = rand::thread_rng();

    for _ in 0..16 {
        let mut s = String::with_capacity(10);
        if attempt <= 2 && !prefix.trim().is_empty() && !prefix.eq_ignore_ascii_case("mx") {
            for c in prefix.trim().chars().take(6) {
                let lc = c.to_ascii_lowercase();
                if lc.is_ascii_alphanumeric() {
                    s.push(lc);
                }
            }
            if s.bytes().next().map(|b| b.is_ascii_digit()).unwrap_or(false) {
                s.replace_range(0..1, &(LETTERS[rng.gen_range(0..LETTERS.len())] as char).to_string());
            }
        }
        let target_len = if !s.is_empty() {
            (s.len() + 3).clamp(6, 9)
        } else {
            rng.gen_range(7..=9)
        };
        if s.is_empty() {
            s.push(LETTERS[rng.gen_range(0..LETTERS.len())] as char);
        }
        while s.len() < target_len {
            let need_digit = target_len - s.len() <= 2;
            let pool = if need_digit && rng.gen_bool(0.6) { DIGITS } else { LETTERS };
            s.push(pool[rng.gen_range(0..pool.len())] as char);
        }
        if !BLOCKED_TOKENS.iter().any(|tok| s.contains(tok)) {
            return s;
        }
    }
    format!("zrx{:05}", rng.gen_range(10000..99999))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifiers_match_csharp_ground_truth() {
        assert_eq!(classify_maintenance("Hệ thống sẽ bảo trì sau 25 phút nữa"), MaintenanceKind::AdvanceWarning);
        assert_eq!(classify_maintenance("Hệ thống sẽ bảo trì sau 1 phút nữa"), MaintenanceKind::Imminent);
        assert_eq!(classify_maintenance("Server đang bảo trì định kỳ"), MaintenanceKind::Active);
        assert_eq!(classify_create_char_dialog("Nhân vật này đã tồn tại (6)"), CreateCharDialogAction::IpLimitReopen);
        assert_eq!(classify_create_char_dialog("Nhân vật này đã tồn tại (9)"), CreateCharDialogAction::IpLimitReopen);
        assert_eq!(classify_create_char_dialog("Nhân vật này đã tồn tại (2)"), CreateCharDialogAction::DataSyncReopen);
        assert_eq!(classify_create_char_dialog("This character already exists (6)"), CreateCharDialogAction::IpLimitReopen);
        assert_eq!(classify_create_char_dialog("This character already exists (9)"), CreateCharDialogAction::IpLimitReopen);
        assert_eq!(classify_create_char_dialog("This character already exists (2)"), CreateCharDialogAction::DataSyncReopen);
        assert_eq!(classify_create_char_dialog("Karakter ini sudah ada (6)"), CreateCharDialogAction::IpLimitReopen);
        assert_eq!(classify_create_char_dialog("Karakter ini sudah ada (9)"), CreateCharDialogAction::IpLimitReopen);
        assert_eq!(classify_create_char_dialog("Karakter ini sudah ada (2)"), CreateCharDialogAction::DataSyncReopen);
        assert_eq!(classify_create_char_dialog("Tên nhân vật đã tồn tại"), CreateCharDialogAction::RetryName);
    }
}
