use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use rand::Rng;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::oneshot;
use tokio::time::{sleep, timeout};

use crate::accounts::AccountCred;
use crate::bot::fsm::BotFsm;
use crate::bot::profile::FarmProfile;
use crate::ipc::ServerCmd;
use crate::proto::codec::{parse_key_exchange, write_frame, FrameDecoder, NroCipher, Packet};
use crate::proto::tx;
use crate::proxy::{connect_tcp, ProxyConfig};
use crate::world::shared::SharedWorld;

static ACTIVE_SESSIONS: AtomicUsize = AtomicUsize::new(0);

pub struct ActiveSessionGuard;
impl ActiveSessionGuard {
    pub fn acquire() -> (Self, usize) {
        let n = ACTIVE_SESSIONS.fetch_add(1, Ordering::Relaxed) + 1;
        (Self, n)
    }
}
impl Drop for ActiveSessionGuard {
    fn drop(&mut self) {
        ACTIVE_SESSIONS.fetch_sub(1, Ordering::Relaxed);
    }
}

pub fn adaptive_telemetry_interval() -> Duration {
    let n = ACTIVE_SESSIONS.load(Ordering::Relaxed);
    if n > 350 {
        Duration::from_millis(4000)
    } else if n > 100 {
        Duration::from_millis(2500)
    } else {
        Duration::from_millis(1500)
    }
}

pub fn connect_backoff_duration(streak: u32) -> Duration {
    const BASE_SECS: [u64; 5] = [2, 4, 8, 14, 22];
    let base = BASE_SECS[(streak as usize).min(BASE_SECS.len() - 1)];
    let jitter_ms = rand::thread_rng().gen_range(0..2200u64);
    Duration::from_secs(base) + Duration::from_millis(jitter_ms)
}

/// Wait briefly for session #1 to populate `SharedWorld` static tables so 1K sessions don't re-download 1GB.
pub async fn wait_world_warmup(world: &Arc<SharedWorld>, stop_rx: &mut Option<oneshot::Receiver<()>>) -> bool {
    let warm_until = Instant::now() + Duration::from_secs(5);
    while Instant::now() < warm_until {
        let warm = world
            .meta
            .read()
            .map(|m| m.has_data && m.has_map && m.has_skill && m.has_item)
            .unwrap_or(false);
        if warm {
            return true;
        }
        if let Some(rx_s) = stop_rx.as_mut() {
            if rx_s.try_recv().is_ok() {
                return false;
            }
        }
        sleep(Duration::from_millis(150)).await;
    }
    true
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct ServerEndpoint {
    pub id: String,
    pub host: String,
    pub port: u16,
}

impl ServerEndpoint {
    pub fn from_id(id: &str) -> Self {
        let lower = id.trim().to_ascii_lowercase();
        let (host, port) = match lower.as_str() {
            "sv1" => ("dragon1.teamobi.com", 14445),
            "sv2" => ("dragon2.teamobi.com", 14445),
            "sv3" => ("dragon3.teamobi.com", 14445),
            "sv4" => ("dragon4.teamobi.com", 14445),
            "sv5" => ("dragon5.teamobi.com", 14445),
            "sv6" => ("dragon6.teamobi.com", 14445),
            "sv7" => ("dragon7.teamobi.com", 14445),
            "sv8" => ("dragon10.teamobi.com", 14446),
            "sv9" => ("dragon10.teamobi.com", 14447),
            "sv10" => ("dragon10.teamobi.com", 14445),
            "sv11" => ("dragon11.teamobi.com", 14445),
            "sv12" => ("dragon12.teamobi.com", 14445),
            "sv13" => ("dragon13.teamobi.com", 14446),
            "sv14" => ("dragon14.teamobi.com", 18001),
            "sv15" => ("dragon15.teamobi.com", 14445),
            "super1" => ("dragon11.teamobi.com", 14446),
            "super2" => ("dragonsuper.teamobi.com", 17001),
            "super3" => ("dragonsuper3.teamobi.com", 17001),
            "vip2" => ("dragon11.teamobi.com", 18001),
            "u1" => ("dragon.indonaga.com", 14445),
            "naga" => ("dragon.indonaga.com", 14446),
            _ => ("dragon6.teamobi.com", 14445),
        };
        Self { id: lower, host: host.to_string(), port }
    }
}

#[derive(Clone, Debug)]
pub struct SessionConfig {
    pub account_id: String,
    pub cred: AccountCred,
    pub server: ServerEndpoint,
    pub base_proxy: ProxyConfig,
    pub preferred_gender: i8,
    pub char_name_prefix: String,
    pub skip_if_exists: bool,
    pub hold_in_world_secs: u64,
    pub hub_port: u16,
    pub override_map_id: Option<u16>,
    pub override_zone_mode: String,
    pub override_zone_id: i8,
    pub farm_max_secs: u64,
    pub auto_reg: bool,
    pub is_guest_user: bool,
    pub target_task_override: i32,
    pub target_power_override: i64,
    pub account_role: String,
    pub assigned_clan_id: i32,
    pub assigned_clan_name: String,
    pub clan_join_mode: String,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub enum SessionOutcome {
    InWorld {
        char_name: String,
        gender: i8,
        map_id: u16,
        zone_id: i8,
        power: i64,
        task_id: i16,
        task_index: i8,
        created_new: bool,
        kyc_filled: bool,
    },
    AlreadyHasChar { char_name: String, map_id: u16 },
    MilestoneReached { char_name: String, power: i64, task_id: i16 },
    StoppedByControl,
    FatalAuth(String),
    Maintenance(String),
    Error(String),
}

pub struct LiveConn {
    stream: TcpStream,
    cipher: NroCipher,
    decoder: FrameDecoder,
    read_tmp: [u8; 2048],
}

impl LiveConn {
    pub async fn connect_and_handshake(
        proxy: &ProxyConfig,
        server: &ServerEndpoint,
        info_blob: &[u8],
    ) -> std::io::Result<Self> {
        let mut stream = connect_tcp(proxy, &server.host, server.port, Duration::from_secs(14)).await?;
        let mut cipher = NroCipher::default();
        let mut decoder = FrameDecoder::new();
        let mut read_tmp = [0u8; 2048];

        let key_req = tx::get_session_key();
        write_frame(&mut stream, &mut cipher, key_req.cmd, &key_req.data).await?;

        let deadline = Instant::now() + Duration::from_secs(12);
        let key_pkt = loop {
            if let Some(p) = decoder.next_packet(&mut cipher)? {
                break p;
            }
            let rem = deadline.saturating_duration_since(Instant::now());
            if rem.is_zero() {
                return Err(std::io::Error::new(std::io::ErrorKind::TimedOut, "key exchange timeout"));
            }
            let n = timeout(rem, stream.read(&mut read_tmp))
                .await
                .map_err(|_| std::io::Error::new(std::io::ErrorKind::TimedOut, "key exchange timeout"))??;
            if n == 0 {
                return Err(std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "eof before key"));
            }
            decoder.push(&read_tmp[..n]);
        };
        if key_pkt.cmd != -27 {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, format!("expected -27, got {}", key_pkt.cmd)));
        }
        let _ = parse_key_exchange(&key_pkt.data, &mut cipher)?;

        let ct = tx::set_client_type(info_blob);
        write_frame(&mut stream, &mut cipher, ct.cmd, &ct.data).await?;
        Ok(Self { stream, cipher, decoder, read_tmp })
    }

    pub async fn send(&mut self, pkt: &Packet) -> std::io::Result<()> {
        write_frame(&mut self.stream, &mut self.cipher, pkt.cmd, &pkt.data).await
    }

    pub async fn send_all(&mut self, pkts: &[Packet]) -> std::io::Result<()> {
        for p in pkts {
            self.send(p).await?;
        }
        Ok(())
    }

    pub async fn recv_timeout(&mut self, dur: Duration) -> std::io::Result<Option<Packet>> {
        if let Some(p) = self.decoder.next_packet(&mut self.cipher)? {
            return Ok(Some(p));
        }
        let deadline = Instant::now() + dur;
        loop {
            let rem = deadline.saturating_duration_since(Instant::now());
            if rem.is_zero() {
                return Ok(None);
            }
            match timeout(rem, self.stream.read(&mut self.read_tmp)).await {
                Ok(Ok(0)) => return Err(std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "server closed")),
                Ok(Ok(n)) => {
                    self.decoder.push(&self.read_tmp[..n]);
                    if let Some(p) = self.decoder.next_packet(&mut self.cipher)? {
                        return Ok(Some(p));
                    }
                }
                Ok(Err(e)) => return Err(e),
                Err(_) => return Ok(None),
            }
        }
    }

    pub async fn shutdown(mut self) {
        let _ = self.stream.shutdown().await;
    }
}

pub struct ViewerControl {
    pub attached: bool,
    pub force_full_map: bool,
    pub eco_mode: String,
}

impl Default for ViewerControl {
    fn default() -> Self {
        Self {
            attached: false,
            force_full_map: false,
            eco_mode: "lite".to_string(),
        }
    }
}

pub async fn apply_server_cmd(
    cmd: ServerCmd,
    fsm: &mut BotFsm,
    st: &mut crate::state::SessionState,
    conn: &mut LiveConn,
    now_ms: i64,
    pending_reg_ack_user: &mut Option<String>,
    live_is_guest: &mut bool,
    viewer: &mut ViewerControl,
) -> bool {
    match cmd.cmd.as_str() {
        "pause" => fsm.paused = true,
        "resume" => fsm.paused = false,
        "profile_update" => {
            if let Ok(p) = serde_json::from_value::<FarmProfile>(cmd.data) {
                let prev_en = fsm.profile.group_farm_target_power_enabled && fsm.profile.group_farm_target_power > 0;
                let prev_pow = fsm.profile.group_farm_target_power;
                fsm.profile = p;
                fsm.charm.on_profile_changed(&fsm.profile);
                fsm.shop_gear.on_profile_changed(&fsm.profile);
                let next_en = fsm.profile.group_farm_target_power_enabled && fsm.profile.group_farm_target_power > 0;
                let svc_busy = fsm.quest.was_fighting_quest_boss || fsm.clan_create.auto_create_active
                    || fsm.daily.is_pvp_active() || fsm.survival.tdlt_travel_started_ms > 0
                    || fsm.charm.buy_active || fsm.skill_learn.active_session || fsm.shop_gear.active_session || fsm.survival.need_home_recovery;
                if next_en && (!prev_en || fsm.profile.group_farm_target_power > prev_pow) && !svc_busy {
                    fsm.nav.cancel();
                }
                fsm.milestone_sent = false;
            }
        }
        "account_update" => {
            if let Some(m) = cmd.data.get("map_id").and_then(|v| v.as_i64()) {
                fsm.override_map_id = if m >= 0 { Some(m as u16) } else { None };
            }
            if let Some(zm) = cmd.data.get("zone_mode").and_then(|v| v.as_str()) {
                fsm.override_zone_mode = zm.to_string();
            }
            if let Some(zi) = cmd.data.get("zone_id").and_then(|v| v.as_i64()) {
                fsm.override_zone_id = zi as i8;
            }
            if let Some(ig) = cmd.data.get("is_guest_user").and_then(|v| v.as_bool()) {
                *live_is_guest = ig;
            }
            if let Some(tt) = cmd.data.get("target_task_override").and_then(|v| v.as_i64()) {
                fsm.target_task_override = tt.max(0) as i32;
                fsm.milestone_sent = false;
            }
            if let Some(tp) = cmd.data.get("target_power_override").and_then(|v| v.as_i64()) {
                fsm.target_power_override = tp.max(0);
                fsm.milestone_sent = false;
            }
        }
        "user_registered_ack" => {
            *pending_reg_ack_user = None;
        }
        "clan_assign" => {
            let cid = cmd.data.get("clan_id").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            let cname = cmd.data.get("clan_name").and_then(|v| v.as_str()).unwrap_or("");
            let mode = cmd.data.get("mode").and_then(|v| v.as_str()).unwrap_or("");
            fsm.clan.apply_assign(cid, cname, mode);
            fsm.nav.cancel();
            fsm.milestone_sent = false;
        }
        "clan_pipeline_sync" => {
            let cid = cmd.data.get("clan_id").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            let cname = cmd.data.get("clan_name").and_then(|v| v.as_str()).unwrap_or("");
            let mode = cmd.data.get("mode").and_then(|v| v.as_str()).unwrap_or("");
            fsm.clan.apply_pipeline_sync(cid, cname, mode);
            fsm.milestone_sent = false;
        }
        "clan_leader_config" => {
            let accept_all = cmd.data.get("accept_all").and_then(|v| v.as_bool()).unwrap_or(false);
            let allowed: Vec<String> = cmd
                .data
                .get("allowed_chars")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|x| x.as_str().map(|s| s.to_string()))
                        .collect()
                })
                .unwrap_or_default();
            let promote = cmd.data.get("promote").and_then(|v| v.as_bool()).unwrap_or(false);
            fsm.clan.apply_leader_config(accept_all, allowed, promote);
        }
        "clan_create_assign" => {
            let method = cmd.data.get("method").and_then(|v| v.as_str()).unwrap_or("gold_mule");
            let gold_need = cmd.data.get("gold_need").and_then(|v| v.as_i64()).unwrap_or(10_000);
            let prefix = cmd.data.get("name_prefix").and_then(|v| v.as_str()).unwrap_or("");
            let sll = cmd.data.get("sll_pipeline").and_then(|v| v.as_bool()).unwrap_or(true);
            let squad_leader = cmd.data.get("squad_leader").and_then(|v| v.as_bool()).unwrap_or(false);
            let d_lvl = cmd.data.get("daily_level").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            let d_mob = cmd.data.get("daily_do_mob").and_then(|v| v.as_bool()).unwrap_or(true);
            let d_gold = cmd.data.get("daily_do_gold").and_then(|v| v.as_bool()).unwrap_or(false);
            let d_kill = cmd.data.get("daily_do_kill").and_then(|v| v.as_bool()).unwrap_or(true);
            let d_thief = cmd.data.get("daily_do_thief").and_then(|v| v.as_bool()).unwrap_or(false);
            fsm.clan_create.apply_create_assign(method, gold_need, prefix, sll, squad_leader, d_lvl, d_mob, d_gold, d_kill, d_thief);
            fsm.nav.cancel();
            fsm.milestone_sent = false;
        }
        "clan_create_clear" => {
            fsm.clan_create.clear_create_assign();
        }
        "clan_leader_release" => {
            fsm.clan.release_auto_leader();
            fsm.combat.last_exp_ms = now_ms;
            fsm.milestone_sent = false;
        }
        "gold_pump_assign" => {
            fsm.nav.cancel();
            let role = cmd.data.get("role").and_then(|v| v.as_str()).unwrap_or("");
            let spot_map = cmd.data.get("spot_map").and_then(|v| v.as_i64()).unwrap_or(-1) as i32;
            let spot_zone = cmd.data.get("spot_zone").and_then(|v| v.as_i64()).unwrap_or(-1) as i8;
            if role == "mule" {
                let rec_id = cmd.data.get("receiver_id").and_then(|v| v.as_str()).unwrap_or("");
                let rec_char = cmd.data.get("receiver_char").and_then(|v| v.as_str()).unwrap_or("");
                let allowed: Vec<String> = cmd
                    .data
                    .get("allowed_chars")
                    .and_then(|v| v.as_array())
                    .map(|arr| arr.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
                    .unwrap_or_default();
                fsm.clan_create.apply_gold_pump_assign_mule(rec_id, rec_char, spot_map, spot_zone, allowed);
            } else {
                let gold_need = cmd.data.get("gold_need").and_then(|v| v.as_i64()).unwrap_or(10_000);
                fsm.clan_create.apply_gold_pump_assign_receiver(spot_map, spot_zone, gold_need);
            }
        }
        "gold_receiver_ready" => {
            let rec_id = cmd.data.get("receiver_id").and_then(|v| v.as_str()).unwrap_or("");
            let rec_char = cmd.data.get("receiver_char").and_then(|v| v.as_str()).unwrap_or("");
            fsm.clan_create.apply_gold_receiver_ready(rec_id, rec_char);
        }
        "gold_pump_dropped" => {
            let spot_map = cmd.data.get("spot_map").and_then(|v| v.as_i64()).unwrap_or(-1) as i32;
            let spot_zone = cmd.data.get("spot_zone").and_then(|v| v.as_i64()).unwrap_or(-1) as i8;
            let dx = cmd.data.get("drop_x").and_then(|v| v.as_i64()).unwrap_or(0) as i16;
            let dy = cmd.data.get("drop_y").and_then(|v| v.as_i64()).unwrap_or(0) as i16;
            fsm.clan_create.apply_gold_pump_dropped(spot_map, spot_zone, dx, dy);
        }
        "gold_pump_ack" => {
            fsm.clan_create.apply_gold_pump_ack();
        }
        "pvp_sparring_assign" => {
            fsm.nav.cancel();
            let role = cmd.data.get("role").and_then(|v| v.as_str()).unwrap_or("");
            let map_id = cmd.data.get("map_id").and_then(|v| v.as_i64()).unwrap_or(-1) as i32;
            let zone_id = cmd.data.get("zone_id").and_then(|v| v.as_i64()).unwrap_or(-1) as i8;
            let targets: Vec<String> = cmd
                .data
                .get("target_chars")
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
                .unwrap_or_default();
            fsm.daily.apply_pvp_sparring(role, map_id, zone_id, targets);
        }
        "pvp_sparring_clear" => {
            fsm.daily.clear_pvp_sparring();
        }
        "challenge_assign" => {
            let role = cmd.data.get("role").and_then(|v| v.as_str()).unwrap_or("");
            let map_id = cmd.data.get("map_id").and_then(|v| v.as_i64()).unwrap_or(-1) as i32;
            let zone_id = cmd.data.get("zone_id").and_then(|v| v.as_i64()).unwrap_or(-1) as i8;
            let no_bean = cmd.data.get("no_home_bean").and_then(|v| v.as_bool()).unwrap_or(true);
            let targets: Vec<String> = cmd
                .data
                .get("target_chars")
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
                .unwrap_or_default();
            let avoid_zones: Vec<i8> = cmd
                .data
                .get("avoid_zones")
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().filter_map(|x| x.as_i64().map(|n| n as i8)).collect())
                .unwrap_or_default();
            fsm.challenge
                .apply_assign_with_avoid(role, map_id, zone_id, targets, avoid_zones, no_bean, &mut fsm.nav);
        }
        "challenge_clear" => {
            fsm.challenge.clear();
        }
        "charm_sync" => {
            if let Some(obj) = cmd.data.get("expiries").and_then(|v| v.as_object()) {
                let mut map = std::collections::HashMap::new();
                for (k, v) in obj {
                    if let (Ok(cid), Some(exp)) = (k.parse::<i32>(), v.as_i64()) {
                        map.insert(cid, exp);
                    }
                }
                fsm.charm.apply_synced_expiries(&map, crate::bot::charm::now_unix_ms());
            }
        }
        "skill_learn_sync" => {
            let ready = cmd.data.get("ready_at").and_then(|v| v.as_i64()).unwrap_or(0);
            let label = cmd.data.get("label").and_then(|v| v.as_str()).unwrap_or("");
            let mmap = cmd.data.get("master_map").and_then(|v| v.as_i64()).unwrap_or(-1) as i32;
            let mnpc = cmd.data.get("master_npc").and_then(|v| v.as_i64()).unwrap_or(-1) as i32;
            fsm.skill_learn.apply_synced_learn_state(ready, label, mmap, mnpc);
        }
        "group_farm_sync" => {
            let prev_hold = fsm.group_drop.hold_quest;
            let enabled = cmd.data.get("enabled").and_then(|v| v.as_bool()).unwrap_or(false);
            let map_id = cmd.data.get("map_id").and_then(|v| v.as_i64()).unwrap_or(-1) as i32;
            let zone_id = cmd.data.get("zone_id").and_then(|v| v.as_i64()).unwrap_or(-1) as i8;
            let zone_pinned = cmd.data.get("zone_pinned").and_then(|v| v.as_bool()).unwrap_or(false);
            let sat_turn = cmd.data.get("sat_turn").and_then(|v| v.as_bool()).unwrap_or(false);
            let sat_item_id = cmd.data.get("sat_item_id").and_then(|v| v.as_i64()).unwrap_or(343) as i32;
            let sat_target = cmd.data.get("sat_target").and_then(|v| v.as_i64()).unwrap_or(3) as i32;
            let hold_quest = cmd.data.get("hold_quest").and_then(|v| v.as_bool()).unwrap_or(false);
            fsm.group_drop
                .apply_group_farm_sync(enabled, map_id, zone_id, sat_turn, sat_item_id, sat_target, hold_quest, zone_pinned);
            let svc_busy = fsm.quest.was_fighting_quest_boss || fsm.clan_create.auto_create_active
                || fsm.daily.is_pvp_active() || fsm.survival.tdlt_travel_started_ms > 0
                || fsm.charm.buy_active || fsm.skill_learn.active_session || fsm.shop_gear.active_session || fsm.survival.need_home_recovery;
            if !prev_hold && fsm.group_drop.hold_quest && !svc_busy {
                fsm.nav.cancel();
            }
        }
        "switch_zone" => {
            let z = cmd.data.get("zone_id").and_then(|v| v.as_i64()).unwrap_or(-1) as i8;
            fsm.combat.request_zone_switch(z);
        }
        "set_flag" => {
            let fl = cmd.data.get("flag").and_then(|v| v.as_i64()).unwrap_or(8) as i8;
            fsm.survival.set_manual_flag(fl);
        }
        "force_store" => fsm.combat.pending_force_store = true,
        "force_sell" => fsm.combat.pending_force_sell = true,
        "force_giftcode" => {
            let _ = fsm.quest.toggle_force_giftcode(now_ms);
        }
        "reset_milestone" => fsm.milestone_sent = false,
        "captcha_answer" => {
            if let Some(ans) = cmd.data.get("answer").and_then(|v| v.as_str()) {
                for ch in ans.trim().chars() {
                    let _ = conn.send(&tx::mob_captcha_char(ch)).await;
                    sleep(Duration::from_millis(150)).await;
                }
            }
        }
        "viewer_attach" => {
            viewer.attached = true;
            viewer.force_full_map = true;
        }
        "viewer_detach" => {
            viewer.attached = false;
        }
        "set_eco_mode" => {
            if let Some(m) = cmd.data.get("mode").and_then(|v| v.as_str()) {
                viewer.eco_mode = m.trim().to_ascii_lowercase();
            }
        }
        "viewer_click_move" => {
            if let (Some(x), Some(y)) = (
                cmd.data.get("x").and_then(|v| v.as_i64()),
                cmd.data.get("y").and_then(|v| v.as_i64()),
            ) {
                let tx_pos = (x as i16).max(24);
                let ty_pos = (y as i16).max(24);
                st.cdir = if tx_pos >= st.cx { 1 } else { -1 };
                st.cx = tx_pos;
                st.cy = ty_pos;
                let _ = conn.send(&tx::char_move(false, tx_pos, Some(ty_pos))).await;
            }
        }
        "viewer_click_npc" => {
            if let Some(nid) = cmd.data.get("npc_id").and_then(|v| v.as_i64()) {
                let _ = conn.send(&tx::open_menu(nid as i16)).await;
            }
        }
        "viewer_menu" => {
            if let (Some(nid), Some(sel)) = (
                cmd.data.get("npc_id").and_then(|v| v.as_i64()),
                cmd.data.get("select").and_then(|v| v.as_i64()),
            ) {
                let _ = conn.send(&tx::confirm_menu(nid as i16, sel as i8)).await;
            }
        }
        "exit" => return true,
        _ => {}
    }
    false
}
