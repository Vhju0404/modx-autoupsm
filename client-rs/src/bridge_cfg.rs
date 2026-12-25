//! Bridge configuration and proxy URI formatting for `nro-client.exe`.

use nro_swarm::bot::profile::FarmProfile;
use nro_swarm::proxy::{ProxyConfig, ProxyKind};

#[derive(Clone)]
pub struct UpSmBridgeConfig {
    pub account_id: String,
    pub username: String,
    pub password: String,
    pub server_id: String,
    pub target_server_name: String,
    pub target_host: String,
    pub target_port: u16,
    pub lock_target_server: bool,
    pub hub_port: u16,
    pub relay_port: u16,
    pub base_proxy: ProxyConfig,
    pub preferred_gender: i8,
    pub override_map_id: Option<u16>,
    pub override_zone_mode: String,
    pub override_zone_id: i8,
    pub auto_reg: bool,
    pub is_guest_user: bool,
    pub target_task_override: i32,
    pub target_power_override: i64,
    pub account_role: String,
    pub assigned_clan_id: i32,
    pub assigned_clan_name: String,
    pub clan_join_mode: String,
    pub privacy_mode: bool,
    pub profile: FarmProfile,
}

pub fn format_proxy_spec(p: &ProxyConfig) -> String {
    let scheme = match p.kind {
        ProxyKind::Direct => return String::new(),
        ProxyKind::Socks5 => "socks5",
        ProxyKind::Http => "http",
    };
    if p.username.is_empty() {
        format!("{}://{}:{}", scheme, p.host, p.port)
    } else {
        format!("{}://{}:{}@{}:{}", scheme, p.username, p.password, p.host, p.port)
    }
}

pub const STICKY_ROTATE_AFTER_FAILS: u8 = 3;

/// Keep the current live sticky IP across transient single disconnects;
/// only rotate after `STICKY_ROTATE_AFTER_FAILS` consecutive failures without reaching InWorld.
pub fn should_rotate_sticky_after_disconnect(streak: &mut u8) -> bool {
    *streak = streak.saturating_add(1);
    if *streak >= STICKY_ROTATE_AFTER_FAILS {
        *streak = 0;
        true
    } else {
        false
    }
}

/// Rotate sticky proxy session ID if template supports it, returning `(masked_label, proxy_uri)`.
pub fn next_sticky_proxy_rotation(base_proxy: &ProxyConfig) -> Option<(String, String)> {
    if !base_proxy.is_sticky_template() {
        return None;
    }
    let sid = nro_swarm::proxy::random_session_id();
    let next = base_proxy.with_session_id(&sid);
    Some((next.masked_label(), format_proxy_spec(&next)))
}

/// Build next deterministic `create_char` packet + display name for pre-world auto char creation.
pub fn build_next_create_char(
    username: &str,
    preferred_gender: i8,
    name_prefix: &str,
    attempt: u32,
) -> (String, nro_swarm::proto::codec::Packet) {
    let gender = if (0..=2).contains(&preferred_gender) {
        preferred_gender
    } else {
        let h: usize = username.bytes().map(|b| b as usize).sum();
        ((h + attempt as usize) % 3) as i8
    };
    let hair = nro_swarm::text::HAIR_IDS[gender as usize][((attempt - 1) % 3) as usize];
    let cname = nro_swarm::text::generate_clean_char_name(name_prefix, attempt);
    let pkt = nro_swarm::proto::tx::create_char(&cname, gender, hair);
    (cname, pkt)
}

/// Build an initialized `BotFsm` from `UpSmBridgeConfig` (shared SSOT config mapping).
pub fn build_initial_fsm(cfg: &UpSmBridgeConfig) -> nro_swarm::bot::fsm::BotFsm {
    let mut fsm = nro_swarm::bot::fsm::BotFsm::new(cfg.profile.clone());
    fsm.override_map_id = cfg.override_map_id;
    fsm.override_zone_mode = cfg.override_zone_mode.clone();
    fsm.override_zone_id = cfg.override_zone_id;
    fsm.target_task_override = cfg.target_task_override;
    fsm.target_power_override = cfg.target_power_override;
    fsm.configure_clan_roles(
        &cfg.account_role,
        cfg.assigned_clan_id,
        &cfg.assigned_clan_name,
        &cfg.clan_join_mode,
    );
    fsm.challenge
        .configure_pvp_dummy(cfg.account_role == "pvp_dummy", cfg.preferred_gender);
    fsm.set_state(
        "LOGIN",
        if cfg.relay_port > 0 {
            "Đang kết nối Soi Tab 0 thoát game..."
        } else {
            "Đang kết nối Client Rust Full..."
        },
    );
    fsm
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sticky_disconnect_keeps_live_ip_until_three_consecutive_failures() {
        let mut streak = 0u8;
        assert!(!should_rotate_sticky_after_disconnect(&mut streak));
        assert_eq!(streak, 1);
        assert!(!should_rotate_sticky_after_disconnect(&mut streak));
        assert_eq!(streak, 2);
        assert!(should_rotate_sticky_after_disconnect(&mut streak));
        assert_eq!(streak, 0);
    }
}
