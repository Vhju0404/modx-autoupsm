use base64::Engine;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::sync::OnceLock;

include!(concat!(env!("OUT_DIR"), "/embedded_assets.rs"));

const BRAND_TITLE: &str = "MOD X";
const BRAND_TEAM: &str = "H TEAM";
const BRAND_FULL_NAME: &str = "MOD X · H TEAM";
const BRAND_SUBTITLE: &str = "H TEAM · Auto Up SM";
const BRAND_PAGE_TITLE: &str = "MOD X · H TEAM — Auto Up Sức Mạnh Theo Mốc";
const BRAND_WIN_PREFIX: &str = "MODX-SM";
const BRAND_TRAY_TIP: &str = "MOD X · H TEAM — Auto Up SM (24/7)";
const BRAND_TRAY_OPEN: &str = "Mở bảng QLTK Auto Up SM (MOD X · H TEAM)";
const BRAND_NOTIFY_HDR: &str = "MOD X · H TEAM — Auto Up SM";
const BRAND_HUD_HEADER: &str = "MOD X | H TEAM";
const BRAND_SESSION_KEY: &str = "HX9#2026!HTEAM@MODX";
const EXPECTED_DIGEST: &str = "8e6bf9e49b1fbd8eb987f21fa193f013f10c89d82f48152ee003eeaebbac801f";

#[derive(Debug, Clone, Serialize)]
pub struct LayoutMeta {
    pub t1: String,
    pub t2: String,
    pub full: String,
    pub sub: String,
    pub pt: String,
    pub glyph: String,
    pub fp: String,
    pub ok: bool,
}

static CACHED_LAYOUT: OnceLock<(LayoutMeta, bool)> = OnceLock::new();

fn init_layout() -> &'static (LayoutMeta, bool) {
    CACHED_LAYOUT.get_or_init(|| {
        let mut h = Sha256::new();
        h.update(format!("{}|{}|{}|{}", BRAND_TITLE, BRAND_TEAM, BRAND_FULL_NAME, BRAND_SESSION_KEY).as_bytes());
        h.update(EMBEDDED_EMBLEM_PNG);
        let sum = h.finalize();
        let sum_hex: String = sum.iter().map(|b| format!("{:02x}", b)).collect();
        let ok = sum_hex.eq_ignore_ascii_case(EXPECTED_DIGEST);
        let glyph = format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(EMBEDDED_EMBLEM_PNG)
        );
        let fp = sum_hex[..12.min(sum_hex.len())].to_ascii_uppercase();
        (
            LayoutMeta {
                t1: BRAND_TITLE.into(),
                t2: BRAND_TEAM.into(),
                full: BRAND_FULL_NAME.into(),
                sub: BRAND_SUBTITLE.into(),
                pt: BRAND_PAGE_TITLE.into(),
                glyph,
                fp,
                ok,
            },
            ok,
        )
    })
}

pub fn get_layout_meta() -> LayoutMeta {
    init_layout().0.clone()
}

pub fn runtime_integrity_ok() -> bool {
    init_layout().1
}

pub fn window_title_prefix() -> &'static str {
    BRAND_WIN_PREFIX
}

pub fn tray_tooltip_text(port: i32) -> String {
    format!("{} · :{}", BRAND_TRAY_TIP, port)
}

#[allow(dead_code)]
pub fn tray_open_label() -> &'static str {
    BRAND_TRAY_OPEN
}

pub fn notify_header_text() -> &'static str {
    BRAND_NOTIFY_HDR
}

pub fn hud_header_label() -> &'static str {
    BRAND_HUD_HEADER
}

pub fn compute_session_sig(account_id: &str) -> String {
    fnv_hex64(&format!(
        "{}:{}:{}:C:{}",
        BRAND_TITLE,
        BRAND_TEAM,
        BRAND_SESSION_KEY,
        account_id.trim()
    ))
}

pub fn compute_server_ack(account_id: &str) -> String {
    fnv_hex64(&format!(
        "{}:{}:{}:S:{}",
        BRAND_TEAM,
        BRAND_TITLE,
        BRAND_SESSION_KEY,
        account_id.trim()
    ))
}

fn fnv_hex64(s: &str) -> String {
    let mut h: u64 = 14695981039346656037u64;
    for &b in s.as_bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(1099511628211u64);
    }
    format!("{:016x}", h)
}
