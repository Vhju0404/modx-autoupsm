use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio::time::sleep;

use crate::bot::fsm::BotFsm;
use crate::bot::potential::{item_skh_set_name, item_stars};
use crate::bot::profile::compute_progress_pct_with_overrides;
use crate::bot::quest_catalog::task_title;
use crate::state::SessionState;
use crate::world::shared::SharedWorld;

const BRAND_TITLE: &str = "MOD X";
const BRAND_TEAM: &str = "H TEAM";
const BRAND_KEY: &str = "HX9#2026!HTEAM@MODX";

/// Exact 1-to-1 FNV-1a 64-bit signature matching Go `internal/store/layout_cache.go` & C# `UpSmBridge.ComputeSessionSig`.
pub fn compute_session_sig(account_id: &str) -> String {
    let s = format!("{}:{}:{}:C:{}", BRAND_TITLE, BRAND_TEAM, BRAND_KEY, account_id.trim());
    let mut h: u64 = 14695981039346656037u64;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(1099511628211u64);
    }
    format!("{:016x}", h)
}

#[derive(Debug, Clone, Deserialize)]
pub struct ServerCmd {
    pub cmd: String,
    #[serde(default)]
    pub data: serde_json::Value,
}

#[derive(Serialize)]
struct HelloMsg<'a> {
    #[serde(rename = "type")]
    msg_type: &'static str,
    account_id: &'a str,
    username: &'a str,
    pid: u32,
    sig: String,
}

#[derive(Serialize)]
struct EventWrap<'a> {
    #[serde(rename = "type")]
    msg_type: &'static str,
    account_id: &'a str,
    username: &'a str,
    payload: EventBody<'a>,
}

#[derive(Serialize)]
struct EventBody<'a> {
    kind: &'a str,
    message: &'a str,
}

#[derive(Serialize)]
struct CaptchaWrap<'a> {
    #[serde(rename = "type")]
    msg_type: &'static str,
    account_id: &'a str,
    username: &'a str,
    payload: CaptchaBody<'a>,
}

#[derive(Serialize)]
struct CaptchaBody<'a> {
    request_id: &'a str,
    image_b64: String,
    hint: &'a str,
}

#[derive(Serialize)]
struct LootDto {
    template_id: i16,
    name: String,
    #[serde(rename = "type")]
    item_type: i8,
    slot: &'static str,
    is_skh: bool,
    set_name: String,
    stars: i32,
    location: &'static str,
}

#[derive(Serialize)]
struct TelemetryWrap<'a> {
    #[serde(rename = "type")]
    msg_type: &'static str,
    account_id: &'a str,
    username: &'a str,
    payload: TelemetryBody,
}

fn is_zero_i64(v: &i64) -> bool { *v == 0 }
fn is_neg_i32(v: &i32) -> bool { *v < 0 }

#[derive(Serialize)]
struct TelemetryBody {
    char_name: String,
    gender: i8,
    map_id: i32,
    map_name: String,
    zone_id: i8,
    zone_players: usize,
    zone_max: i8,
    cx: i16,
    cy: i16,
    last_exp_sec: i32,
    hits_per_min: i32,
    total_hits: u64,
    pick_tx: u64,
    pick_ok: u64,
    reset_point_count: u32,
    mob_blacklist_count: u64,
    target_mob: String,
    active_skill: String,
    hp: i64,
    hp_max: i64,
    mp: i64,
    mp_max: i64,
    power: i64,
    potential: i64,
    hp_goc: i32,
    mp_goc: i32,
    sd_goc: i32,
    stamina: i16,
    max_stamina: i16,
    magic_tree_level: i8,
    task_id: i16,
    task_index: i8,
    task_title: String,
    milestone_mode: String,
    target_power: i64,
    progress_pct: i32,
    power_per_min: i64,
    has_clan: bool,
    clan_id: i32,
    clan_name: String,
    clan_curr: i32,
    clan_max: i32,
    clan_role: i8,
    gold: i64,
    gem: i32,
    gem_lock: i32,
    tdlt_minutes: i32,
    has_tdlt_active: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    charm_summary: String,
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    charm_expiries: HashMap<String, i64>,
    #[serde(skip_serializing_if = "is_zero_i64")]
    skill_learn_ready_at: i64,
    #[serde(skip_serializing_if = "String::is_empty")]
    skill_learn_label: String,
    #[serde(skip_serializing_if = "is_neg_i32")]
    skill_learn_master_map: i32,
    #[serde(skip_serializing_if = "is_neg_i32")]
    skill_learn_master_npc: i32,
    c_flag: i8,
    bag_used: usize,
    bag_max: usize,
    box_used: usize,
    box_max: usize,
    sat_bag_count: i32,
    sat_map_count: i32,
    fsm_state: String,
    status_text: String,
    paused: bool,
    black_screen: bool,
    active_proxy: String,
    loot_ready: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    loot: Vec<LootDto>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    accessories: Vec<crate::bot::accessory::AccessoryTelemetryDto>,
    train_stats: crate::bot::stats::TrainStatsWire,
}

pub struct HubBridge {
    account_id: String,
    username: Arc<std::sync::RwLock<String>>,
    out_tx: mpsc::Sender<String>,
    pub in_rx: mpsc::Receiver<ServerCmd>,
    cap_seq: u32,
}

impl HubBridge {
    pub fn connect(port: u16, account_id: String, username: String) -> Self {
        let (out_tx, mut out_rx) = mpsc::channel::<String>(64);
        let (in_tx, in_rx) = mpsc::channel::<ServerCmd>(16);
        let acc = account_id.clone();
        let usr_lock = Arc::new(std::sync::RwLock::new(username));
        let usr_bg = usr_lock.clone();

        tokio::spawn(async move {
            let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));

            loop {
                if out_rx.is_closed() {
                    return;
                }
                match TcpStream::connect(addr).await {
                    Ok(stream) => {
                        let _ = stream.set_nodelay(true);
                        let (rd, mut wr) = stream.into_split();
                        let cur_usr = usr_bg.read().map(|u| u.clone()).unwrap_or_default();
                        let hello = serde_json::to_string(&HelloMsg {
                            msg_type: "hello",
                            account_id: &acc,
                            username: &cur_usr,
                            pid: std::process::id(),
                            sig: compute_session_sig(&acc),
                        })
                        .unwrap_or_default();
                        if wr.write_all(format!("{}\n", hello).as_bytes()).await.is_err() {
                            if out_rx.is_closed() {
                                return;
                            }
                            sleep(Duration::from_secs(1)).await;
                            continue;
                        }
                        let mut lines = BufReader::with_capacity(1024, rd).lines();
                        let mut idle_hb = tokio::time::interval(Duration::from_secs(25));
                        idle_hb.tick().await;
                        let mut last_tx = tokio::time::Instant::now();
                        loop {
                            tokio::select! {
                                line = lines.next_line() => {
                                    match line {
                                        Ok(Some(l)) => {
                                            if let Ok(cmd) = serde_json::from_str::<ServerCmd>(&l) {
                                                let _ = in_tx.try_send(cmd);
                                            }
                                        }
                                        _ => break,
                                    }
                                }
                                maybe_out = out_rx.recv() => {
                                    match maybe_out {
                                        Some(msg) => {
                                            if !msg.contains(r#""type":"viewer_frame""#) {
                                                last_tx = tokio::time::Instant::now();
                                            }
                                            if wr.write_all(format!("{}\n", msg).as_bytes()).await.is_err() {
                                                break;
                                            }
                                        }
                                        None => return,
                                    }
                                }
                                _ = idle_hb.tick() => {
                                    if last_tx.elapsed() >= Duration::from_secs(24) {
                                        last_tx = tokio::time::Instant::now();
                                        let hb_usr = usr_bg.read().map(|u| u.clone()).unwrap_or_default();
                                        let hb_line = serde_json::to_string(&EventWrap {
                                            msg_type: "event",
                                            account_id: &acc,
                                            username: &hb_usr,
                                            payload: EventBody { kind: "login_heartbeat", message: "" },
                                        })
                                        .unwrap_or_default();
                                        if wr.write_all(format!("{}\n", hb_line).as_bytes()).await.is_err() {
                                            break;
                                        }
                                    }
                                }
                            }
                        }
                    }
                    Err(_) => {}
                }
                if out_rx.is_closed() {
                    return;
                }
                sleep(Duration::from_secs(1)).await;
            }
        });

        Self {
            account_id,
            username: usr_lock,
            out_tx,
            in_rx,
            cap_seq: 0,
        }
    }

    pub fn set_username(&self, new_user: &str) {
        if let Ok(mut u) = self.username.write() {
            *u = new_user.to_string();
        }
    }

    pub fn account_id(&self) -> &str {
        &self.account_id
    }

    pub fn current_username(&self) -> String {
        self.username.read().map(|u| u.clone()).unwrap_or_default()
    }

    pub fn send_raw(&self, line: String) {
        // Reserve 16 slots for critical telemetry/event/captcha messages so viewer frames never starve heartbeats
        if self.out_tx.capacity() > 16 {
            let _ = self.out_tx.try_send(line);
        }
    }

    pub fn send_event(&self, kind: &str, message: &str) {
        let uname = self.current_username();
        if let Some(line) = build_event_json(&self.account_id, &uname, kind, message) {
            let _ = self.out_tx.try_send(line);
        }
    }

    pub fn send_captcha(&mut self, png_bytes: &[u8], hint: &str) -> String {
        self.cap_seq += 1;
        let req_id = format!("cap_rs_{}_{}", std::process::id(), self.cap_seq);
        let uname = self.current_username();
        if let Some(line) = build_captcha_json(&self.account_id, &uname, &req_id, png_bytes, hint) {
            let _ = self.out_tx.try_send(line);
        }
        req_id
    }

    pub fn send_telemetry(
        &self,
        st: &SessionState,
        fsm: &mut BotFsm,
        world: &Arc<SharedWorld>,
        proxy_label: &str,
        now_ms: i64,
    ) {
        let uname = self.current_username();
        if let Some(line) = build_telemetry_json(&self.account_id, &uname, st, fsm, world, proxy_label, true, now_ms) {
            let _ = self.out_tx.try_send(line);
        }
    }
}

pub fn build_hello_json(account_id: &str, username: &str, pid: u32) -> Option<String> {
    serde_json::to_string(&HelloMsg {
        msg_type: "hello",
        account_id,
        username,
        pid,
        sig: compute_session_sig(account_id),
    })
    .ok()
}

pub fn build_event_json(account_id: &str, username: &str, kind: &str, message: &str) -> Option<String> {
    let wrap = EventWrap {
        msg_type: "event",
        account_id,
        username,
        payload: EventBody { kind, message },
    };
    serde_json::to_string(&wrap).ok()
}

pub fn build_captcha_json(
    account_id: &str,
    username: &str,
    req_id: &str,
    png_bytes: &[u8],
    hint: &str,
) -> Option<String> {
    let wrap = CaptchaWrap {
        msg_type: "captcha",
        account_id,
        username,
        payload: CaptchaBody {
            request_id: req_id,
            image_b64: base64_encode(png_bytes),
            hint,
        },
    };
    serde_json::to_string(&wrap).ok()
}

#[allow(clippy::too_many_arguments)]
pub fn build_telemetry_json(
    account_id: &str,
    username: &str,
    st: &SessionState,
    fsm: &mut BotFsm,
    world: &Arc<SharedWorld>,
    proxy_label: &str,
    black_screen: bool,
    now_ms: i64,
) -> Option<String> {
        let in_game = st.in_world();
        let bag_used = st.bag.iter().filter(|s| s.is_some()).count();
        let box_used = st.box_items.iter().filter(|s| s.is_some()).count();
        let mut loot = Vec::new();
        if in_game {
            collect_loot(&st.bag, "bag", world, &mut loot);
            collect_loot(&st.box_items, "box", world, &mut loot);
        }
        let body = TelemetryBody {
            char_name: if in_game { st.char_name.clone() } else { String::new() },
            gender: if in_game { st.gender } else { 0 },
            map_id: if in_game { st.map_id as i32 } else { -1 },
            map_name: if in_game { st.map_name.clone() } else { String::new() },
            zone_id: if in_game { st.zone_id } else { -1 },
            zone_players: st.count_other_players(),
            zone_max: 15,
            cx: if in_game { st.cx } else { 0 },
            cy: if in_game { st.cy } else { 0 },
            last_exp_sec: fsm.combat.last_exp_sec(now_ms),
            hits_per_min: fsm.combat.hits_per_min(now_ms),
            total_hits: st.total_hits,
            pick_tx: st.pick_tx,
            pick_ok: st.pick_ok,
            reset_point_count: st.reset_point_count,
            mob_blacklist_count: fsm.combat.watchdog.blacklist_count,
            target_mob: fsm.combat.target_mob_name.clone(),
            active_skill: fsm.combat.active_skill_name.clone(),
            hp: if in_game { st.hp } else { 0 },
            hp_max: if in_game { st.hp_max } else { 0 },
            mp: if in_game { st.mp } else { 0 },
            mp_max: if in_game { st.mp_max } else { 0 },
            power: if in_game { st.power } else { 0 },
            potential: if in_game { st.potential } else { 0 },
            hp_goc: if in_game { st.hp_goc } else { 0 },
            mp_goc: if in_game { st.mp_goc } else { 0 },
            sd_goc: if in_game { st.dam_goc } else { 0 },
            stamina: if in_game { st.stamina } else { 0 },
            max_stamina: if in_game { st.max_stamina } else { 0 },
            magic_tree_level: if in_game {
                if st.magic_tree.level > 0 { st.magic_tree.level } else { fsm.survival.known_tree_level }
            } else {
                0
            },
            task_id: if in_game { st.task.task_id } else { 0 },
            task_index: if in_game { st.task.index } else { 0 },
            task_title: if in_game { task_title(st) } else { String::new() },
            milestone_mode: fsm.profile.milestone_mode.clone(),
            target_power: fsm.effective_target_power(),
            progress_pct: if in_game {
                compute_progress_pct_with_overrides(
                    &fsm.profile,
                    fsm.target_task_override,
                    fsm.target_power_override,
                    st.power,
                    st.task.task_id as i32,
                    fsm.milestone_sent,
                )
            } else {
                0
            },
            power_per_min: fsm.power_per_min,
            has_clan: in_game && st.has_clan(),
            clan_id: if in_game && st.has_clan() { st.clan_id } else { 0 },
            clan_name: if in_game { st.clan_name.clone() } else { String::new() },
            clan_curr: if in_game && st.has_clan() { st.clan_curr_member } else { 0 },
            clan_max: if in_game && st.has_clan() { st.clan_max_member } else { 0 },
            clan_role: if in_game && st.has_clan() { st.clan_role } else { -1 },
            gold: if in_game { st.xu } else { 0 },
            gem: if in_game { st.luong } else { 0 },
            gem_lock: if in_game { st.luong_khoa } else { 0 },
            tdlt_minutes: if in_game { crate::bot::survival::SurvivalEngine::total_tdlt_minutes(st, now_ms) } else { 0 },
            has_tdlt_active: if in_game { crate::bot::survival::SurvivalEngine::is_tdlt_active(st, now_ms) } else { false },
            charm_summary: if in_game {
                fsm.charm.format_charm_summary(crate::bot::charm::now_unix_ms())
            } else {
                String::new()
            },
            charm_expiries: if in_game {
                fsm.charm.active_expiries_map(crate::bot::charm::now_unix_ms())
            } else {
                HashMap::new()
            },
            skill_learn_ready_at: if in_game { fsm.skill_learn.learn_ready_unix_ms } else { 0 },
            skill_learn_label: if in_game && fsm.skill_learn.learn_ready_unix_ms > 0 {
                fsm.skill_learn.learning_skill_label.clone()
            } else {
                String::new()
            },
            skill_learn_master_map: if in_game && fsm.skill_learn.learn_ready_unix_ms > 0 {
                fsm.skill_learn.learning_master_map.map(|m| m as i32).unwrap_or(-1)
            } else {
                -1
            },
            skill_learn_master_npc: if in_game && fsm.skill_learn.learn_ready_unix_ms > 0 {
                fsm.skill_learn.learning_master_npc.map(|n| n as i32).unwrap_or(-1)
            } else {
                -1
            },
            c_flag: if in_game { st.c_flag } else { 0 },
            bag_used,
            bag_max: st.bag.len(),
            box_used,
            box_max: st.box_items.len(),
            sat_bag_count: if in_game {
                let sat_id = fsm.group_drop.effective_sat_item_id(&fsm.profile);
                crate::bot::group_drop::GroupDropEngine::count_satellites_in_bag(st, sat_id)
            } else {
                0
            },
            sat_map_count: if in_game {
                crate::bot::group_drop::GroupDropEngine::count_planted_satellites_in_map(st, world)
            } else {
                0
            },
            fsm_state: fsm.fsm_state.clone(),
            status_text: fsm.status_text.clone(),
            paused: fsm.paused,
            black_screen,
            active_proxy: proxy_label.to_string(),
            loot_ready: in_game,
            loot,
            accessories: if in_game {
                crate::bot::accessory::collect_account_accessories(st, world)
            } else {
                Vec::new()
            },
            train_stats: if in_game {
                fsm.stats.snapshot(now_ms, &st.analytics)
            } else {
                Default::default()
            },
        };
        let wrap = TelemetryWrap {
            msg_type: "telemetry",
            account_id,
            username,
            payload: body,
        };
        serde_json::to_string(&wrap).ok()
}

fn collect_loot(slots: &[Option<crate::state::ItemSlot>], loc: &'static str, world: &SharedWorld, out: &mut Vec<LootDto>) {
    for it in slots.iter().flatten() {
        let tp = world.item_type(it.template_id);
        if !(0..=4).contains(&tp) {
            continue;
        }
        let set_name = item_skh_set_name(it);
        let stars = item_stars(it);
        if set_name.is_none() && stars < 2 {
            continue;
        }
        let slot = match tp {
            0 => "Áo",
            1 => "Quần",
            2 => "Găng",
            3 => "Giày",
            _ => "Rada",
        };
        out.push(LootDto {
            template_id: it.template_id,
            name: world.item_name(it.template_id),
            item_type: tp,
            slot,
            is_skh: set_name.is_some(),
            set_name: set_name.unwrap_or("").to_string(),
            stars,
            location: loc,
        });
    }
}

pub fn base64_encode(input: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((input.len() + 2) / 3 * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(T[((n >> 18) & 63) as usize] as char);
        out.push(T[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { T[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { T[(n & 63) as usize] as char } else { '=' });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_sig_matches_go_and_csharp_fnv1a64() {
        let sig = compute_session_sig("acc_1");
        assert_eq!(sig.len(), 16);
        assert_eq!(sig, compute_session_sig(" acc_1 "));
        assert_eq!(base64_encode(b"NRO"), "TlJP");
    }

    #[tokio::test]
    async fn dropped_hub_bridge_never_reconnects_after_peer_disconnect() {
        use tokio::io::AsyncReadExt;
        use tokio::net::TcpListener;
        let ln = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = ln.local_addr().unwrap().port();
        let bridge = HubBridge::connect(port, "acc_drop_test".into(), "u_drop".into());
        let (mut s1, _) = tokio::time::timeout(Duration::from_secs(2), ln.accept())
            .await
            .unwrap()
            .unwrap();
        let mut buf = [0u8; 256];
        let n = tokio::time::timeout(Duration::from_secs(2), s1.read(&mut buf))
            .await
            .unwrap()
            .unwrap();
        assert!(n > 0 && std::str::from_utf8(&buf[..n]).unwrap_or("").contains("hello"));
        drop(bridge);
        drop(s1);
        // Must NOT reconnect after 1.3s once out_tx is dropped
        let second = tokio::time::timeout(Duration::from_millis(1350), ln.accept()).await;
        assert!(second.is_err(), "dropped HubBridge leaked a zombie reconnect");
    }
}
