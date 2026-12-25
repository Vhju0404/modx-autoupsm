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
    /// TeaMobi create-char backend timeout/overload (e.g. "Nhân vật này đã tồn tại (21)" after ~21s):
    /// retry on the SAME open socket with jittered backoff without tripping QLTK circuit breaker.
    ServerBusyRetry,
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

fn has_clock_time_token(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    for i in 0..bytes.len() {
        if bytes[i].is_ascii_digit() {
            if let Some(&sep) = bytes.get(i + 1) {
                if (sep == b':' || sep == b'h' || sep == b'H')
                    && bytes.get(i + 2).map(|b| b.is_ascii_digit()).unwrap_or(false)
                {
                    return true;
                }
            }
        }
    }
    false
}

/// Strict TeaMobi maintenance notice classifier.
/// - Never treats advance schedule notices ("lúc 03h30", "sau 15 phút", "cập nhật sau 10p", "định kỳ 3:30-4:00")
///   or feature-scoped notices ("chức năng đang bảo trì") as active server-down maintenance!
pub fn classify_maintenance(raw: &str) -> MaintenanceKind {
    let f = fold_vi(raw);
    if !f.contains("baotri") && !f.contains("maintenance") {
        return MaintenanceKind::None;
    }
    // Feature-scoped maintenance (ký gửi, shop, nạp, sự kiện, chức năng) != game server offline!
    if f.contains("chucnang")
        || f.contains("tinhnang")
        || f.contains("sukien")
        || f.contains("kigui")
        || f.contains("kygui")
        || f.contains("napthe")
        || f.contains("napngoc")
        || f.contains("trangchu")
        || f.contains("diendan")
    {
        return MaintenanceKind::None;
    }
    // Advance schedule / countdown notices MUST be checked BEFORE "capnhat" or generic active tokens!
    let is_scheduled_future = f.contains("sebaotri")
        || f.contains("baotrisau")
        || f.contains("sapbaotri")
        || f.contains("baotriluc")
        || f.contains("baotrivao")
        || f.contains("thongbaobaotri")
        || has_clock_time_token(raw);
    if is_scheduled_future {
        if f.contains("gio") || f.contains("baotriluc") || f.contains("baotrivao") || has_clock_time_token(raw) {
            return MaintenanceKind::AdvanceWarning;
        }
        if f.contains("phut") {
            if let Some(mins) = extract_first_number(&f) {
                return if mins > 1 { MaintenanceKind::AdvanceWarning } else { MaintenanceKind::Imminent };
            }
            return MaintenanceKind::AdvanceWarning;
        }
        if f.contains("giay") {
            if let Some(secs) = extract_first_number(&f) {
                return if secs > 60 { MaintenanceKind::AdvanceWarning } else { MaintenanceKind::Imminent };
            }
            return MaintenanceKind::Imminent;
        }
        return MaintenanceKind::AdvanceWarning;
    }
    if f.contains("dangbaotri")
        || f.contains("serverdadong")
        || f.contains("maychudadong")
        || f.contains("hethongdadong")
        || f.contains("tamngunghoatdong")
        || f.contains("tamngungdebaotri")
        || f.contains("undermaintenance")
    {
        return MaintenanceKind::Active;
    }
    MaintenanceKind::None
}

/// Extract trailing/inline numeric error code inside parentheses, e.g. `"Nhân vật này đã tồn tại (21)"` -> `Some(21)`.
pub fn extract_paren_code(raw: &str) -> Option<i32> {
    let mut rest = raw;
    let mut last_code = None;
    while let Some(open) = rest.find('(') {
        let after = &rest[open + 1..];
        if let Some(close) = after.find(')') {
            let inner = after[..close].trim();
            if !inner.is_empty() && inner.bytes().all(|b| b.is_ascii_digit()) {
                if let Ok(n) = inner.parse::<i32>() {
                    last_code = Some(n);
                }
            }
            rest = &after[close + 1..];
        } else {
            break;
        }
    }
    last_code
}

/// Mirror `UpSmCreateChar.ClassifyCreateCharDialog`.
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
    {
        return CreateCharDialogAction::FatalAuth;
    }
    let is_exists_err = f.contains("nhanvatnaydatontai") || f.contains("datontai");
    if is_exists_err {
        if let Some(code) = extract_paren_code(raw) {
            return match code {
                6 | 9 => CreateCharDialogAction::IpLimitReopen,
                2 => CreateCharDialogAction::DataSyncReopen,
                21 => CreateCharDialogAction::ServerBusyRetry,
                _ => CreateCharDialogAction::ServerBusyRetry,
            };
        }
    }
    if f.contains("daconhanvat")
        || f.contains("nhanvatnaydatontai")
        || f.contains("dongbo")
        || f.contains("matketnoi")
        || f.contains("xincho")
    {
        return CreateCharDialogAction::DataSyncReopen;
    }
    CreateCharDialogAction::RetryName
}

/// True when TeaMobi blocks a Guest (-101 `User...`) account from changing maps at >= 1.5M SM:
/// `"Hãy vào menu chọn đăng ký để bảo vệ tài khoản"`.
pub fn is_guest_protect_wall_notice(text: &str) -> bool {
    let f = fold_vi(text);
    f.contains("dangkydebaovetaikhoan")
        || (f.contains("dangky") && f.contains("baovetaikhoan"))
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
        assert_eq!(classify_maintenance("Hệ thống sẽ bảo trì cập nhật sau 15 phút nữa"), MaintenanceKind::AdvanceWarning);
        assert_eq!(classify_maintenance("Server sẽ bảo trì lúc 03h30 - 04h00 giờ VN"), MaintenanceKind::AdvanceWarning);
        assert_eq!(classify_maintenance("Thông báo bảo trì định kỳ 03:30 - 04:00"), MaintenanceKind::AdvanceWarning);
        assert_eq!(classify_maintenance("Chức năng ký gửi đang bảo trì"), MaintenanceKind::None);
        assert_eq!(classify_maintenance("Hôm nay bảo trì xong chưa ae"), MaintenanceKind::None);
        assert_eq!(classify_maintenance("Hệ thống sẽ bảo trì sau 1 phút nữa"), MaintenanceKind::Imminent);
        assert_eq!(classify_maintenance("Server sẽ bảo trì sau 30 giây nữa"), MaintenanceKind::Imminent);
        assert_eq!(classify_maintenance("Server đang bảo trì định kỳ"), MaintenanceKind::Active);
        assert_eq!(classify_create_char_dialog("Nhân vật này đã tồn tại (6)"), CreateCharDialogAction::IpLimitReopen);
        assert_eq!(classify_create_char_dialog("Nhân vật này đã tồn tại (9)"), CreateCharDialogAction::IpLimitReopen);
        assert_eq!(classify_create_char_dialog("Nhân vật này đã tồn tại (2)"), CreateCharDialogAction::DataSyncReopen);
        assert_eq!(classify_create_char_dialog("Nhân vật này đã tồn tại (21)"), CreateCharDialogAction::ServerBusyRetry);
        assert_eq!(classify_create_char_dialog("Nhân vật này đã tồn tại (22)"), CreateCharDialogAction::ServerBusyRetry);
        assert_eq!(classify_create_char_dialog("Tên nhân vật đã tồn tại"), CreateCharDialogAction::RetryName);
        assert_eq!(extract_paren_code("Nhân vật này đã tồn tại (21)"), Some(21));
        assert_eq!(extract_paren_code("Tên nhân vật đã tồn tại"), None);
    }
}
