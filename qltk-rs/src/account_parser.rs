//! SSOT Account line parser matching `mod pc` v2.0.2-beta across ALL 3 tabs
//! (Tab 1 `Dàn Clone`, Tab 2 `Tự Tham Gia Bang`, Tab 3 `Setup Tới Win DT`).
//!
//! Supported formats:
//! - Guest `User` accounts (type=1, blank password):
//!   - `User123456` (1-col, uses default server)
//!   - `User123456|sv6` or `User123456|6` or `User123456|Super 3` (2-col where col 2 is server token!)
//!   - `User123456|sv6|` (trailing separator)
//!   - `User123456||sv6[|map|zone|tag|proxy]` (explicit empty password)
//! - Standard email/username + password accounts:
//!   - `tk|mk` (2-col, uses default server)
//!   - `tk|mk|sv[|map|zone|tag|proxy]`
//!   - `tk|mk|host:port[:u:p]` (inline proxy)

use crate::model::ServerConfig;
use crate::proxy;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedAccountLine {
    pub username: String,
    pub password: String,
    pub is_guest_user: bool,
    pub server_id: String,
    pub map_id: Option<i32>,
    pub zone_id: Option<i32>,
    pub tag: Option<String>,
    pub custom_proxy: Option<String>,
}

/// Detect whether `username` looks like a TeaMobi Guest `User...` ID (e.g. `User123456`, `user_abc`).
pub fn looks_like_guest_username(user: &str) -> bool {
    let low = user.trim().to_ascii_lowercase();
    low.starts_with("user") && low.len() >= 5 && !low.contains('@')
}

/// Resolve a server token (`"6"`, `"sv6"`, `"s6"`, `"super3"`, `"sp3"`, `"vip2"`, `"vũ trụ 6"`, ...)
/// strictly against known `servers`. Returns `Some(server_id)` ONLY if matched cleanly.
pub fn match_server_token(raw: &str, servers: &[ServerConfig]) -> Option<String> {
    let clean = raw.trim().trim_start_matches('\u{feff}').to_ascii_lowercase();
    if clean.is_empty() {
        return None;
    }
    let compact: String = clean.chars().filter(|c| !c.is_whitespace()).collect();
    // Exact ID or name match first
    for s in servers {
        if s.id.eq_ignore_ascii_case(&clean) || s.id.eq_ignore_ascii_case(&compact) {
            return Some(s.id.clone());
        }
        let sn = s.name.to_ascii_lowercase();
        let sn_c: String = sn.chars().filter(|c| !c.is_whitespace()).collect();
        if sn == clean || sn_c == compact {
            return Some(s.id.clone());
        }
    }
    // Common Vietnamese shorthand tokens (matching `mod pc/src/account/parser.go`)
    let mapped = match compact.as_str() {
        "sp1" | "super1" => Some("super1"),
        "sp2" | "super2" => Some("super2"),
        "sp3" | "super3" => Some("super3"),
        "vip2" | "v2" => Some("vip2"),
        "u1" | "universe1" => Some("u1"),
        "naga" => Some("naga"),
        _ => None,
    };
    if let Some(m) = mapped {
        if let Some(hit) = servers.iter().find(|s| s.id.eq_ignore_ascii_case(m)) {
            return Some(hit.id.clone());
        }
    }
    // Numeric forms: `1..15`, `s1..s15`, `sv1..sv15`, `vt1..vt15`, `vutru1..vutru15`
    let digits = compact
        .strip_prefix("vutru")
        .or_else(|| compact.strip_prefix("sv"))
        .or_else(|| compact.strip_prefix("vt"))
        .or_else(|| compact.strip_prefix('s'))
        .unwrap_or(&compact);
    if !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()) {
        if let Ok(num) = digits.parse::<u32>() {
            let target = format!("sv{}", num);
            if let Some(hit) = servers.iter().find(|s| s.id.eq_ignore_ascii_case(&target)) {
                return Some(hit.id.clone());
            }
        }
    }
    None
}

pub fn normalize_server_token_or_default(raw: &str, default_sv: &str, servers: &[ServerConfig]) -> String {
    match_server_token(raw, servers).unwrap_or_else(|| default_sv.to_string())
}

/// Normalize single-account add/edit guest flag:
/// blank password on a `User*` account (or explicitly toggled guest) => `is_guest_user = true`.
pub fn normalize_single_guest_flag(username: &str, password: &str, requested_guest: bool) -> bool {
    if requested_guest {
        return true;
    }
    password.trim().is_empty() && looks_like_guest_username(username)
}

/// Parse one line of bulk account input (supports `|`, `\t`, `:`, `,`, and whitespace delimiters).
pub fn parse_account_line(
    raw_line: &str,
    default_sv: &str,
    servers: &[ServerConfig],
) -> Option<ParsedAccountLine> {
    let line = raw_line.trim().trim_start_matches('\u{feff}');
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    let tight_colon = line.contains(':')
        && !line.split(':').next().unwrap_or("").chars().any(|c| c.is_whitespace());
    let (sep, parts): (char, Vec<&str>) = if line.contains('|') {
        ('|', line.split('|').map(|s| s.trim()).collect())
    } else if line.contains('\t') {
        ('\t', line.split('\t').map(|s| s.trim()).collect())
    } else if tight_colon {
        (':', line.split(':').map(|s| s.trim()).collect())
    } else if line.contains(',') {
        (',', line.split(',').map(|s| s.trim()).collect())
    } else if line.chars().any(|c| c.is_whitespace()) {
        (' ', line.split_whitespace().collect())
    } else {
        ('|', vec![line])
    };
    let user = parts.first().copied().unwrap_or("");
    if user.is_empty() {
        return None;
    }

    let mut out = ParsedAccountLine {
        username: user.to_string(),
        password: String::new(),
        is_guest_user: false,
        server_id: default_sv.to_string(),
        map_id: None,
        zone_id: None,
        tag: None,
        custom_proxy: None,
    };

    // Case 1: 1-column `User123456`
    if parts.len() == 1 {
        if looks_like_guest_username(user) {
            out.is_guest_user = true;
            return Some(out);
        }
        return None;
    }

    // Case 2: Guest `User...` accounts with 2+ columns:
    // - `User123||sv6[|map|zone|tag|proxy]` or `User123||sv6|host:port[:u:p]`
    // - `User123|sv6[|map|zone|tag|proxy]` or `User123|sv6|` or `User123|sv6|host:port[:u:p]`
    // - `User123|host:port[:u:p]` or `User123 Super 3` (space-delimited)
    if looks_like_guest_username(user) {
        let p1 = parts[1];
        if p1.is_empty() {
            out.is_guest_user = true;
            out.password.clear();
            parse_tail_cols(&parts, 2, sep, default_sv, servers, &mut out);
            return Some(out);
        }
        if sep == ' ' && parts.len() >= 3 {
            let joined_sv = parts[1..].join(" ");
            if let Some(matched_sv) = match_server_token(&joined_sv, servers) {
                out.is_guest_user = true;
                out.password.clear();
                out.server_id = matched_sv;
                return Some(out);
            }
        }
        if let Some(matched_sv) = match_server_token(p1, servers) {
            out.is_guest_user = true;
            out.password.clear();
            out.server_id = matched_sv;
            parse_after_server_cols(&parts, 2, sep, &mut out);
            return Some(out);
        }
        if parts.len() == 2 && p1.contains(':') {
            if let Ok(prx) = proxy::parse_line(p1, "http") {
                out.is_guest_user = true;
                out.password.clear();
                out.custom_proxy = Some(proxy::normalize_raw(&prx));
                return Some(out);
            }
        }
        if sep == ':' && parts.len() >= 3 && p1.contains('.') {
            let joined = parts[1..].join(":");
            if let Ok(prx) = proxy::parse_line(&joined, "http") {
                out.is_guest_user = true;
                out.password.clear();
                out.custom_proxy = Some(proxy::normalize_raw(&prx));
                return Some(out);
            }
        }
    }

    // Case 3: Standard `tk|mk[|sv|map|zone|tag|proxy]` or space-separated `tk mk [Super 3]`
    let pass = parts[1];
    let explicit_guest = pass.is_empty() && (looks_like_guest_username(user) || (parts.len() >= 3 && line.contains("||")));
    if pass.is_empty() && !explicit_guest {
        return None;
    }
    out.password = pass.to_string();
    out.is_guest_user = explicit_guest;
    if sep == ' ' && parts.len() >= 4 {
        let tail_sv = parts[2..].join(" ");
        if let Some(matched_sv) = match_server_token(&tail_sv, servers) {
            out.server_id = matched_sv;
            return Some(out);
        }
    }
    parse_tail_cols(&parts, 2, sep, default_sv, servers, &mut out);
    Some(out)
}

fn parse_tail_cols(
    parts: &[&str],
    start: usize,
    sep: char,
    default_sv: &str,
    servers: &[ServerConfig],
    out: &mut ParsedAccountLine,
) {
    if parts.len() <= start {
        return;
    }
    // Inline proxy formats: `tk|mk|host:port[:u:p]` or `tk:mk:host:port[:u:p]`
    if parts.len() == start + 1 && parts[start].contains(':') {
        if let Ok(prx) = proxy::parse_line(parts[start], "http") {
            out.custom_proxy = Some(proxy::normalize_raw(&prx));
            return;
        }
    }
    if sep == ':' && parts.len() >= start + 2 && parts[start].contains('.') {
        let joined = parts[start..].join(":");
        if let Ok(prx) = proxy::parse_line(&joined, "http") {
            out.custom_proxy = Some(proxy::normalize_raw(&prx));
            return;
        }
    }
    if let Some(&sv_tok) = parts.get(start) {
        if !sv_tok.is_empty() {
            out.server_id = normalize_server_token_or_default(sv_tok, default_sv, servers);
        }
    }
    parse_after_server_cols(parts, start + 1, sep, out);
}

fn parse_after_server_cols(parts: &[&str], start: usize, sep: char, out: &mut ParsedAccountLine) {
    if parts.len() <= start {
        return;
    }
    if parts.len() == start + 1 && parts[start].contains(':') {
        if let Ok(prx) = proxy::parse_line(parts[start], "http") {
            out.custom_proxy = Some(proxy::normalize_raw(&prx));
            return;
        }
    }
    if sep == ':' && parts.len() >= start + 2 && parts[start].contains('.') {
        let joined = parts[start..].join(":");
        if let Ok(prx) = proxy::parse_line(&joined, "http") {
            out.custom_proxy = Some(proxy::normalize_raw(&prx));
            return;
        }
    }
    if let Some(&m_tok) = parts.get(start) {
        if let Ok(m) = m_tok.parse::<i32>() {
            out.map_id = Some(m);
        }
    }
    if let Some(&z_tok) = parts.get(start + 1) {
        if let Ok(z) = z_tok.parse::<i32>() {
            out.zone_id = Some(z);
        }
    }
    if let Some(&t_tok) = parts.get(start + 2) {
        if !t_tok.is_empty() {
            out.tag = Some(t_tok.to_string());
        }
    }
    if let Some(&p_tok) = parts.get(start + 3) {
        if let Ok(prx) = proxy::parse_line(p_tok, "http") {
            out.custom_proxy = Some(proxy::normalize_raw(&prx));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::defaults::default_official_servers;

    #[test]
    fn parses_all_mod_pc_user_and_standard_account_variants() {
        let svs = default_official_servers();

        let p1 = parse_account_line("User123456", "sv6", &svs).unwrap();
        assert!(p1.is_guest_user && p1.password.is_empty() && p1.server_id == "sv6");

        let p2 = parse_account_line("User123456|super3", "sv1", &svs).unwrap();
        assert!(p2.is_guest_user && p2.password.is_empty() && p2.server_id == "super3");

        let p3 = parse_account_line("User123456|13|", "sv1", &svs).unwrap();
        assert!(p3.is_guest_user && p3.password.is_empty() && p3.server_id == "sv13");

        let p4 = parse_account_line("User123456||sp2", "sv1", &svs).unwrap();
        assert!(p4.is_guest_user && p4.password.is_empty() && p4.server_id == "super2");

        let p5 = parse_account_line("test@gmail.com|pass123|Super 3|37|13|farm", "sv1", &svs).unwrap();
        assert!(!p5.is_guest_user && p5.password == "pass123" && p5.server_id == "super3");
        assert_eq!(p5.map_id, Some(37));
        assert_eq!(p5.zone_id, Some(13));
        assert_eq!(p5.tag.as_deref(), Some("farm"));

        // Non-guest blank password without `||` must be rejected
        assert!(parse_account_line("regularuser|", "sv1", &svs).is_none());
        assert!(normalize_single_guest_flag("User998877", "", false));
        assert!(!normalize_single_guest_flag("abc@gmail.com", "pw", false));

        // Multi-column guest User without `||` and inline proxy variants
        let p6 = parse_account_line("User16325001|sv7|37|2|lo1", "sv1", &svs).unwrap();
        assert!(p6.is_guest_user && p6.password.is_empty() && p6.server_id == "sv7");
        assert_eq!(p6.map_id, Some(37));
        assert_eq!(p6.zone_id, Some(2));
        assert_eq!(p6.tag.as_deref(), Some("lo1"));

        let p7 = parse_account_line("User16325002||super3|103.1.2.3:8080:u:p", "sv1", &svs).unwrap();
        assert!(p7.is_guest_user && p7.password.is_empty() && p7.server_id == "super3");
        assert!(p7.custom_proxy.as_deref().unwrap_or("").contains("103.1.2.3:8080"));

        let p8 = parse_account_line("User16325003|103.1.2.3:8080:u:p", "super3", &svs).unwrap();
        assert!(p8.is_guest_user && p8.password.is_empty() && p8.server_id == "super3");
        assert!(p8.custom_proxy.as_deref().unwrap_or("").contains("103.1.2.3:8080"));

        // Numeric normal accounts with passwords remain standard (is_guest_user = false)
        let p9 = parse_account_line("0900000010|secret123|super3", "sv1", &svs).unwrap();
        assert!(!p9.is_guest_user && p9.password == "secret123" && p9.server_id == "super3");

        // Space-separated formats (tk mk, tk mk sv, tk mk Super 3, User sv, tk mk inline-proxy)
        let s1 = parse_account_line("0900000011 pass123 super3", "sv1", &svs).unwrap();
        assert!(!s1.is_guest_user && s1.username == "0900000011" && s1.password == "pass123" && s1.server_id == "super3");

        let s2 = parse_account_line("0900000012 pass456 Super 3", "sv1", &svs).unwrap();
        assert!(!s2.is_guest_user && s2.password == "pass456" && s2.server_id == "super3");

        let s3 = parse_account_line("0900000013 pass789", "super3", &svs).unwrap();
        assert!(!s3.is_guest_user && s3.password == "pass789" && s3.server_id == "super3");

        let s4 = parse_account_line("User16325099 Super 3", "sv1", &svs).unwrap();
        assert!(s4.is_guest_user && s4.password.is_empty() && s4.server_id == "super3");

        let s5 = parse_account_line("0900000014 pass000 103.1.2.3:8080:u:p", "super3", &svs).unwrap();
        assert!(!s5.is_guest_user && s5.password == "pass000" && s5.server_id == "super3");
        assert!(s5.custom_proxy.as_deref().unwrap_or("").contains("103.1.2.3:8080"));
    }
}
