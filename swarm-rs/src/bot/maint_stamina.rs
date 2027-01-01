//! Maintenance countdown parser (1-to-1 port of Mod PC `MaintenanceGuard.cs`)
//! and Zero-Stamina Auto-Off watchdog (`cmd=-68/-69`).

use crate::bot::profile::FarmProfile;
use crate::state::SessionState;
use crate::text::fold_vi;

const FEATURE_ONLY_KEYWORDS: &[&str] = &[
    "kygui", "napthe", "napngoc", "dangky", "doimatkhau", "baove", "chatthegioi",
];

/// Strict parser mirroring `Mod PC`'s `MaintenanceGuard.TryParseMaintenanceRemainingSeconds`:
/// - Ignores player chat (`"Player: ..."`, `"nói:"`, `"chat"`).
/// - Ignores feature-only maintenance notices (`ký gửi`, `nạp thẻ`, `đăng ký`, ...).
/// - Returns `Some(0)` for active / imminent maintenance (`đang bảo trì`, `server đóng cửa`).
/// - Returns `Some(secs > 0)` when a server shutdown countdown (`giờ / phút / giây`) is found.
/// - Returns `None` for normal notices.
pub fn parse_maintenance_remaining_secs(raw: &str) -> Option<i32> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 260 {
        return None;
    }
    let low = trimmed.to_lowercase();
    // Filter player chat lines (except system prefixes like "Thông báo:" / "Hệ thống:" / "Admin:")
    if let Some(colon) = low.find(':') {
        let prefix = fold_vi(&low[..colon]);
        let is_sys_prefix = prefix.contains("thongbao")
            || prefix.contains("hethong")
            || prefix.contains("admin")
            || prefix.contains("server")
            || prefix.contains("maychu")
            || prefix.contains("baotri")
            || prefix.contains("notice")
            || prefix.contains("system");
        if !is_sys_prefix {
            return None;
        }
    }
    if low.contains("nói:") || low.contains("noi:") || low.contains("[chat]") {
        return None;
    }

    let f = fold_vi(trimmed);
    for kw in FEATURE_ONLY_KEYWORDS {
        if f.contains(kw) {
            return None;
        }
    }

    let has_maint = f.contains("baotri")
        || f.contains("maintenance")
        || f.contains("maychusetat")
        || f.contains("serversetat")
        || f.contains("hethongsetat")
        || f.contains("tamdongserver")
        || f.contains("tamdongmaychu")
        || f.contains("khoidonglaiserver")
        || f.contains("khoidonglaimaychu")
        || (f.contains("server") && f.contains("dongcua"));
    if !has_maint {
        return None;
    }

    // Active / already-closed phrases take precedence when no future countdown is present
    let has_active_phrase = f.contains("dangbaotri")
        || f.contains("vuilongquaylaisau")
        || f.contains("serverdongcua")
        || f.contains("maychudongcua")
        || f.contains("hethongdangbaotri")
        || f.contains("undermaintenance");

    let parsed_secs = extract_duration_seconds(&low);
    if let Some(secs) = parsed_secs {
        if secs > 0 && secs <= 6 * 3600 {
            return Some(secs);
        }
    }

    if has_active_phrase || f.contains("ngaybaygio") || f.contains("tronggiaylat") {
        return Some(0);
    }

    // Future warning with time-of-day like "lúc 03h30" without relative duration -> ignore here
    // (handled by daily schedule / `MaintNotice` log).
    None
}

/// Extract Vietnamese / English duration components (`X giờ Y phút Z giây`, `X phút`, `X giây`, `Xh Yp`)
/// without pulling in a regex dependency.
fn extract_duration_seconds(low: &str) -> Option<i32> {
    // Reject wall-clock time like "lúc 03h30" / "vào lúc 3h" so it isn't misread as "3 hours remaining"
    let f = fold_vi(low);
    let is_wall_clock_only = (f.contains("luc") || f.contains("vaoluc") || f.contains("tu0"))
        && !f.contains("sau")
        && !f.contains("con")
        && !f.contains("trong");
    if is_wall_clock_only {
        return None;
    }

    let chars: Vec<char> = low.chars().collect();
    let n = chars.len();
    let mut i = 0usize;
    let mut total_secs: i32 = 0;
    let mut matched_any = false;

    while i < n {
        if !chars[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let start = i;
        while i < n && chars[i].is_ascii_digit() {
            i += 1;
        }
        let num_str: String = chars[start..i].iter().collect();
        let Ok(val) = num_str.parse::<i32>() else { continue };
        // Skip whitespace after number
        let mut j = i;
        while j < n && chars[j].is_whitespace() {
            j += 1;
        }
        // Collect unit word (letters only, fold accents)
        let ustart = j;
        while j < n && chars[j].is_alphabetic() {
            j += 1;
        }
        if j == ustart {
            continue;
        }
        let unit_raw: String = chars[ustart..j].iter().collect();
        let unit = fold_vi(&unit_raw);

        // Guard against clock format like "03h30" (digit immediately after "h")
        let digit_after_unit = j < n && chars[j].is_ascii_digit();
        if (unit == "h" || unit == "gio") && digit_after_unit {
            continue;
        }

        match unit.as_str() {
            "gio" | "tieng" | "h" | "hr" | "hour" | "hours" if (1..=6).contains(&val) => {
                total_secs = total_secs.saturating_add(val * 3600);
                matched_any = true;
            }
            "phut" | "p" | "m" | "min" | "mins" | "minute" | "minutes" if (1..=360).contains(&val) => {
                total_secs = total_secs.saturating_add(val * 60);
                matched_any = true;
            }
            "giay" | "s" | "sec" | "secs" | "second" | "seconds" if (1..=3600).contains(&val) => {
                total_secs = total_secs.saturating_add(val);
                matched_any = true;
            }
            _ => {}
        }
        i = j;
    }

    if matched_any { Some(total_secs) } else { None }
}

/// Zero-Stamina Auto-Off watchdog:
/// Guards against startup race (`world_entered_ms < 5s`), missing `-69` (`max_stamina <= 0`),
/// and transient 0-stamina spikes while eating a bean, then cleanly requests offline exit.
#[derive(Default)]
pub struct StaminaWatchdog {
    zero_since_ms: i64,
    notice_seen_ms: i64,
    triggered: bool,
}

impl StaminaWatchdog {
    pub fn on_reconnect(&mut self) {
        self.zero_since_ms = 0;
        self.notice_seen_ms = 0;
        self.triggered = false;
    }

    pub fn on_server_notice(&mut self, text: &str, now_ms: i64) {
        let f = fold_vi(text);
        if f.contains("hettheluc") || f.contains("khongdutheluc") || f.contains("thelucdahet") {
            self.notice_seen_ms = now_ms;
        }
    }

    pub fn tick(
        &mut self,
        st: &SessionState,
        prof: &FarmProfile,
        world_entered_ms: i64,
        now_ms: i64,
    ) -> Option<String> {
        if !prof.stop_on_zero_stamina || self.triggered || !st.in_world() || st.is_loading_map || st.is_die {
            return None;
        }
        if world_entered_ms <= 0 || now_ms - world_entered_ms < 5_000 {
            return None;
        }
        if st.max_stamina <= 0 {
            return None;
        }
        if st.stamina > 0 {
            self.zero_since_ms = 0;
            return None;
        }
        if self.zero_since_ms == 0 {
            self.zero_since_ms = now_ms;
        }
        let notice_recent = self.notice_seen_ms > 0 && now_ms - self.notice_seen_ms <= 15_000;
        let grace_ms = if notice_recent || !st.has_bean_in_bag() { 2_500 } else { 5_000 };
        if now_ms - self.zero_since_ms >= grace_ms {
            self.triggered = true;
            return Some(format!("Hết thể lực (0/{}) -> tự động Off", st.max_stamina));
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::ScreenPhase;

    #[test]
    fn maint_parser_extracts_exact_countdown_and_filters_noise() {
        assert_eq!(parse_maintenance_remaining_secs("Server sẽ bảo trì sau 15 phút nữa"), Some(900));
        assert_eq!(parse_maintenance_remaining_secs("Thông báo: Máy chủ sẽ tắt sau 1 giờ 30 phút để bảo trì"), Some(5400));
        assert_eq!(parse_maintenance_remaining_secs("Hệ thống sẽ bảo trì trong 45 giây"), Some(45));
        assert_eq!(parse_maintenance_remaining_secs("Server đang bảo trì, vui lòng quay lại sau"), Some(0));
        assert_eq!(parse_maintenance_remaining_secs("Game đang bảo trì lúc 03h30"), Some(0));
        assert_eq!(parse_maintenance_remaining_secs("Thông báo: Bảo trì định kỳ lúc 03h30 hằng ngày"), None);
        // Must ignore player chat & feature-only notices
        assert_eq!(parse_maintenance_remaining_secs("goku123: server sẽ bảo trì sau 5 phút"), None);
        assert_eq!(parse_maintenance_remaining_secs("Hệ thống ký gửi sẽ bảo trì sau 10 phút"), None);
        assert_eq!(parse_maintenance_remaining_secs("Chức năng nạp thẻ đang bảo trì"), None);
    }

    #[test]
    fn stamina_watchdog_guards_startup_recovers_on_bean_and_offs_when_sustained_zero() {
        let mut wd = StaminaWatchdog::default();
        let mut prof = FarmProfile::default();
        prof.stop_on_zero_stamina = true;
        let mut st = SessionState::default();
        st.phase = ScreenPhase::InWorld;
        st.char_name = "tester".into();
        st.stamina = 0;
        st.max_stamina = 1000;

        // 1. Startup < 5s -> must NOT trigger
        assert!(wd.tick(&st, &prof, 1_000, 4_500).is_none());
        // 2. At 6s -> arms zero_since_ms, still within 2.5s grace (no bean in bag)
        assert!(wd.tick(&st, &prof, 1_000, 6_000).is_none());
        assert!(wd.tick(&st, &prof, 1_000, 8_000).is_none());
        // 3. Bean restores stamina -> resets grace timer
        st.stamina = 1000;
        assert!(wd.tick(&st, &prof, 1_000, 8_600).is_none());
        // 4. Hits 0 again and stays 0 for 2.6s without beans -> triggers clean offline exit
        st.stamina = 0;
        assert!(wd.tick(&st, &prof, 1_000, 10_000).is_none());
        let msg = wd.tick(&st, &prof, 1_000, 12_600).expect("must trigger zero stamina off");
        assert!(msg.contains("Hết thể lực"));
        // 5. Idempotent: does not re-fire once triggered
        assert!(wd.tick(&st, &prof, 1_000, 15_000).is_none());
    }
}
