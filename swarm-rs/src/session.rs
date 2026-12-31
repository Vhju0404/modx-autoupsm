use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::sync::{oneshot, OwnedSemaphorePermit};
use tokio::time::sleep;

use crate::bot::fsm::{BotEvent, BotFsm};
use crate::bot::profile::FarmProfile;
use crate::ipc::HubBridge;
use crate::proto::{rx, tx};
use crate::proxy::random_session_id;
use crate::relay::{drive_session_relay, on_server_rx, LiveRelayServer, SessionRelayCache};
pub use crate::session_conn::{
    adaptive_telemetry_interval, apply_server_cmd, backup_registered_user, connect_backoff_duration,
    create_char_busy_backoff, is_dead_sticky_exit_err, is_stop_signaled,
    preserve_login_cooldown_delay, try_acquire_create_char_slot, wait_world_warmup,
    ActiveSessionGuard, LiveConn, ServerEndpoint, SessionConfig, SessionOutcome, ViewerControl,
};
use crate::state::{ScreenPhase, SessionState};
use crate::text::{
    classify_create_char_dialog, generate_clean_char_name, CreateCharDialogAction, HAIR_IDS,
};
use crate::world::graph::MapGraph;
use crate::world::shared::SharedWorld;

/// Bench / probe helper: connect -> login -> optional KYC -> optional CreateChar -> hold in world.
pub async fn run_to_world(cfg: &SessionConfig, world: Arc<SharedWorld>, verbose: bool) -> SessionOutcome {
    let graph = Arc::new(MapGraph::nro_default());
    let mut prof = FarmProfile::default();
    prof.do_main_quest = false;
    prof.auto_up_potential = false;
    prof.auto_equip_gear = false;
    run_session_inner(cfg, world, graph, prof, None, verbose, false).await
}

/// Full 24/7 farming session: login + KYC + CreateChar + BotFsm + QLTK Hub IPC bridge.
pub async fn run_farm_session(
    cfg: &SessionConfig,
    world: Arc<SharedWorld>,
    graph: Arc<MapGraph>,
    profile: FarmProfile,
    stop_rx: Option<oneshot::Receiver<()>>,
    verbose: bool,
) -> SessionOutcome {
    run_session_inner(cfg, world, graph, profile, stop_rx, verbose, true).await
}

async fn run_session_inner(
    cfg: &SessionConfig,
    world: Arc<SharedWorld>,
    graph: Arc<MapGraph>,
    profile: FarmProfile,
    mut stop_rx: Option<oneshot::Receiver<()>>,
    verbose: bool,
    farm_enabled: bool,
) -> SessionOutcome {
    let (_session_guard, session_rank) = ActiveSessionGuard::acquire();
    let start_epoch = Instant::now();
    let now_ms = || start_epoch.elapsed().as_millis() as i64;

    if session_rank > 1 && !wait_world_warmup(&world, &mut stop_rx).await {
        return SessionOutcome::StoppedByControl;
    }

    let mut bridge = if cfg.hub_port > 0 {
        Some(HubBridge::connect(cfg.hub_port, cfg.account_id.clone(), cfg.cred.username.clone()))
    } else {
        None
    };

    let mut fsm = BotFsm::new(profile);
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
    fsm.challenge.configure_pvp_dummy(cfg.account_role == "pvp_dummy", cfg.preferred_gender);

    let mut live_auto_reg = cfg.auto_reg;
    let mut live_is_guest = cfg.is_guest_user;
    let mut live_username = cfg.cred.username.clone();
    let mut live_password = cfg.cred.password.clone();
    let mut pending_reg_ack_user: Option<String> = None;
    let mut last_reg_ack_emit = Instant::now();

    // Preserve per-account concrete `-session-<id>` allocated by QLTK; only mint if `{session}` is unexpanded.
    let mut sticky_sid = if cfg.base_proxy.kind != crate::proxy::ProxyKind::Direct
        && cfg.base_proxy.username.contains("{session}")
    {
        random_session_id()
    } else {
        String::new()
    };

    let mut created_new = false;
    let mut kyc_filled = false;
    let mut create_attempts: u32 = 0;
    let mut conn_err_streak: u32 = 0;
    let mut last_login_hb_at: Option<Instant> = None;
    let mut viewer = ViewerControl::default();
    let mut ever_in_world = false;
    let mut saved_analytics = crate::bot::stats_combat::CombatAnalytics::default();
    let mut saved_totals: (u64, u64, u32, i64, i64, i64) = (0, 0, 0, 0, 0, 0);
    let max_attempts: u32 = if farm_enabled && cfg.farm_max_secs == 0 { u32::MAX } else { 8 };
    let mut attempt: u32 = 0;

    while attempt < max_attempts {
        attempt += 1;
        if is_stop_signaled(&mut stop_rx) {
            return SessionOutcome::StoppedByControl;
        }
        if farm_enabled && cfg.farm_max_secs > 0 && start_epoch.elapsed().as_secs() >= cfg.farm_max_secs {
            return SessionOutcome::StoppedByControl;
        }

        let active_proxy = if sticky_sid.is_empty() {
            cfg.base_proxy.clone()
        } else {
            cfg.base_proxy.with_session_id(&sticky_sid)
        };
        let proxy_label = active_proxy.masked_label();
        fsm.set_state("LOGIN", &format!("Kết nối {}:{}...", cfg.server.host, cfg.server.port));
        if last_login_hb_at.map(|t| t.elapsed() >= Duration::from_secs(12)).unwrap_or(true) {
            last_login_hb_at = Some(Instant::now());
            if let Some(b) = bridge.as_ref() {
                b.send_event("login_heartbeat", &fsm.status_text);
            }
        }

        let mut conn = match LiveConn::connect_and_handshake(&active_proxy, &cfg.server, &world.info_blob).await {
            Ok(mut c) => {
                conn_err_streak = 0;
                c.set_keep_visual_cmds(viewer.attached);
                c
            }
            Err(e) => {
                let err_str = e.to_string();
                if verbose {
                    println!("[{}] connect err: {}", cfg.cred.username, err_str);
                }
                let dead_exit = cfg.base_proxy.is_sticky_template() && is_dead_sticky_exit_err(&err_str);
                let first_err = conn_err_streak == 0;
                let wait_dur = if dead_exit {
                    connect_backoff_duration(if conn_err_streak < 6 { 1 } else { 2 })
                } else {
                    connect_backoff_duration(conn_err_streak)
                };
                conn_err_streak = conn_err_streak.saturating_add(1);
                // Rotate immediately on dead residential exit (`SOCKS5 rep=0x01/04/05/06`, HTTP 502/503/504);
                // keep live sticky IP across transient single hiccups and rotate every 3 consecutive errors.
                if dead_exit || (cfg.base_proxy.is_sticky_template() && conn_err_streak % 3 == 0) {
                    sticky_sid = random_session_id();
                }
                if first_err || dead_exit || last_login_hb_at.map(|t| t.elapsed() >= Duration::from_secs(10)).unwrap_or(true) {
                    last_login_hb_at = Some(Instant::now());
                    let detail: String = err_str.chars().take(72).collect();
                    let tag = if dead_exit { "đổi IP, " } else { "" };
                    let short = format!("Chờ proxy ({}, {}thử lại {}s)", detail, tag, wait_dur.as_secs());
                    fsm.set_state("LOGIN", &short);
                    if let Some(b) = bridge.as_ref() {
                        b.send_event("login_heartbeat", &short);
                    }
                }
                if sleep_or_stop_hb(&mut stop_rx, wait_dur, bridge.as_ref(), &fsm.status_text, &mut last_login_hb_at).await {
                    return SessionOutcome::StoppedByControl;
                }
                continue;
            }
        };

        let mut st = SessionState::default();
        st.analytics = std::mem::take(&mut saved_analytics);
        st.analytics.clear_map_life();
        (st.total_hits, st.mobs_killed, st.deaths, st.gained_power_accum, st.gained_potential_accum, st.gained_gold_accum) = saved_totals;
        if ever_in_world { fsm.stats.relogs = fsm.stats.relogs.saturating_add(1); }
        fsm.on_reconnect();
        st.phase = ScreenPhase::Handshake;
        st.key_ready = true;
        let connected_at = Instant::now();
        let mut last_rx_at = Instant::now();
        let mut login_sent = false;
        let mut kyc_sent_at: Option<Instant> = None;
        let mut create_sent_at: Option<Instant> = None;
        let mut create_permit: Option<OwnedSemaphorePermit> = None;
        let mut next_create_at: Option<Instant> = None;
        let mut create_busy_streak: u32 = 0;
        let mut choose_sent = false;
        let mut need_reconnect_delay: Option<Duration> = None;
        let mut rotate_sticky_on_reconnect = false;
        let mut last_tick_at = Instant::now();
        let mut last_tele_at = Instant::now();
        let mut last_viewer_at = Instant::now();
        let mut viewer_last_map_seq: u64 = u64::MAX;
        let mut last_log_at = Instant::now();
        let mut captcha_sent_seq: u64 = 0;
        let mut captcha_sent_at: Option<Instant> = None;
        let mut captcha_retries: u8 = 0;
        let mut last_map_id: u16 = u16::MAX;
        let mut world_entered_at: Option<Instant> = None;
        let mut relay_cache = SessionRelayCache::default();
        let mut live_relay: Option<LiveRelayServer> = None;

        loop {
            if is_stop_signaled(&mut stop_rx) {
                conn.shutdown().await;
                return SessionOutcome::StoppedByControl;
            }
            if farm_enabled && cfg.farm_max_secs > 0 && start_epoch.elapsed().as_secs() >= cfg.farm_max_secs {
                let out = SessionOutcome::InWorld {
                    char_name: st.char_name.clone(), gender: st.gender, map_id: st.map_id,
                    zone_id: st.zone_id, power: st.power, task_id: st.task.task_id,
                    task_index: st.task.index, created_new, kyc_filled,
                };
                conn.shutdown().await;
                return out;
            }

            if let Some(b) = bridge.as_mut() {
                while let Ok(cmd) = b.in_rx.try_recv() {
                    if apply_server_cmd(cmd, &mut fsm, &mut st, &world, &mut conn, now_ms(), &mut pending_reg_ack_user, &mut live_is_guest, &mut viewer).await {
                        conn.shutdown().await;
                        return SessionOutcome::StoppedByControl;
                    }
                }
            }

            if let Some(ref reg_user) = pending_reg_ack_user {
                if last_reg_ack_emit.elapsed() >= Duration::from_secs(3) {
                    last_reg_ack_emit = Instant::now();
                    if let Some(b) = bridge.as_ref() {
                        b.send_event("user_registered", reg_user);
                    }
                }
            }

            let mut socket_eof_err: Option<String> = None;
            let relay_handshaking = live_relay.as_ref().map(|r| !r.is_live()).unwrap_or(false);
            let tick_cadence = Duration::from_millis(16);
            let poll_dur = if relay_handshaking {
                Duration::from_millis(2)
            } else if st.phase == ScreenPhase::InWorld {
                tick_cadence.saturating_sub(last_tick_at.elapsed()).max(Duration::from_millis(2))
            } else {
                Duration::from_millis(80)
            };
            match conn.recv_timeout(poll_dur).await {
                Ok(Some(pkt)) => {
                    last_rx_at = Instant::now();
                    let replies = rx::handle_packet(&pkt, &mut st, &world, now_ms());
                    on_server_rx(&pkt, &world, &mut relay_cache, &mut live_relay, st.char_id);
                    if !replies.is_empty() && conn.send_all(&replies).await.is_err() {
                        need_reconnect_delay = Some(Duration::from_secs(4));
                        socket_eof_err = Some("send_replies_err".into());
                    }
                    if socket_eof_err.is_none() {
                        for _ in 0..32 {
                            match conn.recv_timeout(Duration::from_millis(1)).await {
                                Ok(Some(p2)) => {
                                    last_rx_at = Instant::now();
                                    let r2 = rx::handle_packet(&p2, &mut st, &world, now_ms());
                                    on_server_rx(&p2, &world, &mut relay_cache, &mut live_relay, st.char_id);
                                    if !r2.is_empty() && conn.send_all(&r2).await.is_err() {
                                        need_reconnect_delay = Some(Duration::from_secs(4));
                                        socket_eof_err = Some("send_replies2_err".into());
                                        break;
                                    }
                                }
                                Ok(None) => break,
                                Err(e) => {
                                    need_reconnect_delay = Some(Duration::from_secs(5));
                                    socket_eof_err = Some(e.to_string());
                                    break;
                                }
                            }
                        }
                    }
                }
                Ok(None) => {}
                Err(e) => {
                    if verbose {
                        println!("[{}] socket closed: {}", cfg.cred.username, e);
                    }
                    need_reconnect_delay = Some(Duration::from_secs(if kyc_sent_at.is_some() { 7 } else { 5 }));
                    socket_eof_err = Some(e.to_string());
                }
            }
            if socket_eof_err.is_none()
                && !drive_session_relay(&mut live_relay, &mut viewer, &mut conn, bridge.as_ref(), &world, &relay_cache, &mut st, &mut fsm).await
            {
                need_reconnect_delay = Some(Duration::from_secs(4));
            }

            // Always process registered_user + pre-world dialogs BEFORE breaking on TCP EOF
            // (TeaMobi frequently sends cmd=-26/-25 alert followed immediately by TCP FIN!).
            if let Some(real_user) = st.registered_user.take() {
                live_auto_reg = false;
                live_is_guest = true;
                live_username = real_user.clone();
                live_password.clear();
                last_rx_at = Instant::now();
                pending_reg_ack_user = Some(real_user.clone());
                last_reg_ack_emit = Instant::now();
                if let Some(b) = bridge.as_ref() {
                    b.set_username(&real_user);
                    b.send_event("user_registered", &real_user);
                }
                if cfg.account_role != "pvp_dummy" {
                    backup_registered_user(real_user, cfg.server.id.clone());
                }
            }

            if st.phase != ScreenPhase::InWorld {
                let had_notices = !st.pending_dialog_queue.is_empty() || !st.pending_info_queue.is_empty();
                let notices: Vec<String> = st
                    .pending_dialog_queue
                    .drain(..)
                    .chain(st.pending_info_queue.drain(..))
                    .collect();
                for notice in notices {
                    if verbose {
                        println!("[{}] DIALOG: {}", cfg.cred.username, notice.trim());
                    }
                    let f = crate::text::fold_vi(&notice);
                    if st.phase == ScreenPhase::RegisterKyc && kyc_sent_at.is_some() {
                        continue;
                    }
                    if f.contains("xincho") && f.contains("giay") {
                        let wait_s = crate::text::extract_first_number(&f).unwrap_or(15).clamp(5, 38) as u64;
                        let msg = format!("Chờ cooldown đăng nhập ({}s)...", wait_s);
                        fsm.set_state("LOGIN", &msg);
                        if let Some(b) = bridge.as_ref() {
                            b.send_event("login_heartbeat", &msg);
                        }
                        need_reconnect_delay = Some(Duration::from_secs(wait_s + 2));
                        break;
                    }
                    if f.contains("vuilongcho") || f.contains("quatai") {
                        let wait_s: u64 = if f.contains("quatai") { 8 } else { 10 };
                        let msg = format!("Server bận ({}) — chờ {}s thử lại...", notice.trim(), wait_s);
                        fsm.set_state("LOGIN", &msg);
                        if let Some(b) = bridge.as_ref() {
                            b.send_event("login_heartbeat", &msg);
                        }
                        rotate_sticky_on_reconnect = true;
                        need_reconnect_delay = Some(Duration::from_secs(wait_s));
                        break;
                    }
                    match classify_create_char_dialog(&notice) {
                        CreateCharDialogAction::FatalAuth => {
                            if let Some(b) = bridge.as_ref() { b.send_event("fatal_error", &notice); }
                            conn.shutdown().await;
                            return SessionOutcome::FatalAuth(notice);
                        }
                        CreateCharDialogAction::Maintenance => {
                            if let Some(b) = bridge.as_ref() { b.send_event("server_maintenance", &notice); }
                            conn.shutdown().await;
                            return SessionOutcome::Maintenance(notice);
                        }
                        CreateCharDialogAction::IpLimitReopen => {
                            create_permit = None;
                            create_sent_at = None;
                            if let Some(b) = bridge.as_ref() { b.send_event("create_char_ip_limit", &notice); }
                            if cfg.base_proxy.is_sticky_template() {
                                rotate_sticky_on_reconnect = true;
                                need_reconnect_delay = Some(Duration::from_secs(6));
                                break;
                            } else {
                                conn.shutdown().await;
                                return SessionOutcome::Error(format!("IP limit (6/9): {}", notice));
                            }
                        }
                        CreateCharDialogAction::ServerBusyRetry => {
                            create_permit = None;
                            create_sent_at = None;
                            last_rx_at = Instant::now();
                            create_busy_streak = create_busy_streak.saturating_add(1);
                            let wait_dur = create_char_busy_backoff(create_busy_streak);
                            let msg = format!(
                                "Chờ tạo NV ({}s): {}",
                                wait_dur.as_secs(),
                                notice.trim()
                            );
                            fsm.set_state("LOGIN", &msg);
                            if let Some(b) = bridge.as_ref() {
                                b.send_event("create_char_busy", &msg);
                            }
                            if create_busy_streak >= 6 {
                                rotate_sticky_on_reconnect = true;
                                need_reconnect_delay = Some(Duration::from_secs(22));
                                break;
                            }
                            next_create_at = Some(Instant::now() + wait_dur);
                        }
                        CreateCharDialogAction::DataSyncReopen => {
                            create_permit = None;
                            create_sent_at = None;
                            if let Some(b) = bridge.as_ref() { b.send_event("create_char_data_sync", &notice); }
                            need_reconnect_delay = Some(Duration::from_secs(18));
                            break;
                        }
                        CreateCharDialogAction::RetryName => {
                            if st.phase == ScreenPhase::CreateChar {
                                create_permit = None;
                                create_sent_at = None;
                                next_create_at = Some(Instant::now() + Duration::from_millis(2200));
                                let msg = format!("Tạo NV: {}", notice.trim());
                                fsm.set_state("LOGIN", &msg);
                                if let Some(b) = bridge.as_ref() {
                                    b.send_event("login_heartbeat", &msg);
                                }
                            }
                        }
                        CreateCharDialogAction::Ignore => {
                            if cfg.account_role == "pvp_dummy" || live_auto_reg {
                                if let Some(b) = bridge.as_ref() {
                                    b.send_event("login_heartbeat", &format!("notice={}", notice.trim()));
                                }
                            }
                        }
                    }
                }
                if !had_notices {
                    if let Some(ref eof) = socket_eof_err {
                        if cfg.account_role == "pvp_dummy" || live_auto_reg {
                            if let Some(b) = bridge.as_ref() {
                                b.send_event("login_heartbeat", &format!("eof(phase={:?}, {})", st.phase, eof));
                            }
                        }
                    }
                }
            }
            if let Some(base_d) = need_reconnect_delay {
                need_reconnect_delay = Some(preserve_login_cooldown_delay(base_d, st.login_retry_after_ms, now_ms()));
                break;
            }

            if st.phase != ScreenPhase::CreateChar && create_permit.is_some() {
                create_permit = None;
                create_sent_at = None;
            }
            let now_cur = now_ms();
            if st.login_retry_after_ms > 0 {
                if now_cur >= st.login_retry_after_ms {
                    st.login_retry_after_ms = 0;
                    login_sent = false;
                } else {
                    let rem_s = ((st.login_retry_after_ms - now_cur + 999) / 1000).max(1);
                    fsm.set_state("LOGIN", &format!("Chờ cooldown vào game ({}s)...", rem_s));
                }
            }
            let preworld_silence_secs = if st.login_retry_after_ms > 0 {
                60
            } else if st.phase == ScreenPhase::CreateChar {
                if create_sent_at.is_some() { 48 } else { 300 }
            } else if st.phase == ScreenPhase::RegisterKyc {
                25
            } else {
                18
            };
            if st.phase != ScreenPhase::InWorld && last_rx_at.elapsed() >= Duration::from_secs(preworld_silence_secs) {
                create_permit = None;
                rotate_sticky_on_reconnect = true;
                need_reconnect_delay = Some(Duration::from_secs(2));
                break;
            }

            if !login_sent && (st.client_info_ok || connected_at.elapsed() >= Duration::from_secs(3)) {
                let login_pkt = if live_auto_reg {
                    tx::login2("")
                } else if live_is_guest {
                    tx::login_with_type(&live_username, "", 1)
                } else {
                    tx::login(&live_username, &live_password)
                };
                if conn.send(&login_pkt).await.is_err() {
                    need_reconnect_delay = Some(Duration::from_secs(4));
                    break;
                }
                login_sent = true;
                st.phase = ScreenPhase::LoggingIn;
            }

            if st.phase != ScreenPhase::InWorld {
                if last_login_hb_at.map(|t| t.elapsed() >= Duration::from_secs(10)).unwrap_or(true) {
                    last_login_hb_at = Some(Instant::now());
                    if let Some(b) = bridge.as_ref() {
                        let hb_txt = match st.phase {
                            ScreenPhase::CreateChar => {
                                if !fsm.status_text.is_empty() && fsm.status_text.contains("tạo NV") {
                                    fsm.status_text.clone()
                                } else if create_sent_at.is_some() {
                                    "Đang tạo nhân vật...".to_string()
                                } else {
                                    "Chờ lượt tạo NV...".to_string()
                                }
                            }
                            ScreenPhase::RegisterKyc => "Đang khai báo 18+...".to_string(),
                            _ => format!("phase={:?}", st.phase),
                        };
                        b.send_event("login_heartbeat", &hb_txt);
                    }
                }
            }

            match st.phase {
                ScreenPhase::RegisterKyc => {
                    create_permit = None;
                    if kyc_sent_at.is_none() {
                        sleep(Duration::from_millis(650)).await;
                        let _ = conn.send(&tx::kyc_char_info()).await;
                        kyc_sent_at = Some(Instant::now());
                        kyc_filled = true;
                    } else if kyc_sent_at.unwrap().elapsed() >= Duration::from_secs(8) {
                        need_reconnect_delay = Some(Duration::from_secs(6));
                        break;
                    }
                }
                ScreenPhase::CreateChar => {
                    if let Some(sent_at) = create_sent_at {
                        if sent_at.elapsed() >= Duration::from_secs(38) {
                            create_permit = None;
                            create_sent_at = None;
                            next_create_at = Some(Instant::now() + Duration::from_secs(8));
                            fsm.set_state("LOGIN", "Chờ tạo NV (quá 38s, thử lại)...");
                        }
                    } else if next_create_at.map(|t| Instant::now() >= t).unwrap_or(true) {
                        if let Some(permit) = try_acquire_create_char_slot() {
                            create_attempts = create_attempts.saturating_add(1);
                            if create_attempts > 20 {
                                drop(permit);
                                rotate_sticky_on_reconnect = true;
                                need_reconnect_delay = Some(Duration::from_secs(12));
                                break;
                            }
                            create_permit = Some(permit);
                            sleep(Duration::from_millis(600)).await;
                            let gender = if (0..=2).contains(&cfg.preferred_gender) {
                                cfg.preferred_gender
                            } else {
                                let h: usize = cfg.cred.username.bytes().map(|b| b as usize).sum();
                                ((h + create_attempts as usize) % 3) as i8
                            };
                            let hair = HAIR_IDS[gender as usize][((create_attempts - 1) % 3) as usize];
                            let cname = generate_clean_char_name(&cfg.char_name_prefix, create_attempts);
                            if conn.send(&tx::create_char(&cname, gender, hair)).await.is_err() {
                                create_permit = None;
                                need_reconnect_delay = Some(Duration::from_secs(5));
                                break;
                            }
                            created_new = true;
                            create_sent_at = Some(Instant::now());
                            next_create_at = None;
                            let msg = format!("Đang tạo nhân vật ({})...", cname);
                            fsm.set_state("LOGIN", &msg);
                            if let Some(b) = bridge.as_ref() {
                                b.send_event("login_heartbeat", &msg);
                            }
                        } else if !fsm.status_text.contains("Chờ tạo NV") {
                            fsm.set_state("LOGIN", "Chờ lượt tạo NV...");
                        }
                    }
                }
                ScreenPhase::ChooseChar => {
                    if !choose_sent {
                        if let Some((pid, _)) = st.choose_chars.first().cloned() {
                            let _ = conn.send(&tx::finish_update_char(pid)).await;
                            choose_sent = true;
                        }
                    }
                }
                ScreenPhase::InWorld => {
                    if world_entered_at.is_none() {
                        world_entered_at = Some(Instant::now());
                        ever_in_world = true;
                        if cfg.skip_if_exists && !created_new {
                            let out = SessionOutcome::AlreadyHasChar { char_name: st.char_name.clone(), map_id: st.map_id };
                            conn.shutdown().await;
                            return out;
                        }
                    }
                    if st.map_id != last_map_id && !st.is_loading_map {
                        last_map_id = st.map_id;
                        fsm.on_map_loaded(st.map_id, now_ms());
                        if verbose {
                            println!("[{}] MAP {} '{}' ({},{})", cfg.cred.username, st.map_id, st.map_name, st.cx, st.cy);
                        }
                    }
                    if !farm_enabled {
                        if world_entered_at.unwrap().elapsed().as_secs() >= cfg.hold_in_world_secs {
                            let out = SessionOutcome::InWorld {
                                char_name: st.char_name.clone(),
                                gender: st.gender,
                                map_id: st.map_id,
                                zone_id: st.zone_id,
                                power: st.power,
                                task_id: st.task.task_id,
                                task_index: st.task.index,
                                created_new,
                                kyc_filled,
                            };
                            conn.shutdown().await;
                            return out;
                        }
                        continue;
                    }
                    if let Some(cap) = st.captcha.as_ref() {
                        let is_new = cap.seq != captcha_sent_seq;
                        let need_retry = !is_new
                            && captcha_retries < 4
                            && captcha_sent_at.map(|t| t.elapsed() >= Duration::from_secs(7)).unwrap_or(false);
                        if is_new || need_retry {
                            if is_new {
                                captcha_sent_seq = cap.seq;
                                captcha_retries = 0;
                            } else {
                                captcha_retries += 1;
                            }
                            captcha_sent_at = Some(Instant::now());
                            if let Some(b) = bridge.as_mut() {
                                b.send_captcha(&cap.png_bytes, &cap.challenge);
                            }
                        }
                    } else {
                        captcha_sent_seq = 0;
                        captcha_sent_at = None;
                        captcha_retries = 0;
                    }
                    if last_tick_at.elapsed() >= Duration::from_millis(16) {
                        last_tick_at = Instant::now();
                        let tms = now_ms();
                        let (pkts, evs) = fsm.tick(&mut st, &graph, &world, tms);
                        if !pkts.is_empty() && conn.send_all(&pkts).await.is_err() {
                            need_reconnect_delay = Some(Duration::from_secs(5));
                            break;
                        }
                        if let Some(ref mut r) = live_relay {
                            r.send_sync(&st, &fsm, viewer.privacy_mode, false);
                        }
                        for ev in evs {
                            match ev {
                                BotEvent::QuestInfo(m) => {
                                    if verbose { println!("[{}] INFO: {}", cfg.cred.username, m); }
                                    if let Some(b) = bridge.as_ref() { b.send_event("quest_info", &m); }
                                }
                                BotEvent::MaintNotice(m) => {
                                    if let Some(b) = bridge.as_ref() { b.send_event("maint_notice", &m); }
                                }
                                BotEvent::ServerMaintenance(m) => {
                                    if let Some(b) = bridge.as_ref() { b.send_event("server_maintenance", &m); }
                                    conn.shutdown().await;
                                    return SessionOutcome::Maintenance(m);
                                }
                                BotEvent::MilestoneDone(m) => {
                                    if verbose { println!("[{}] MILESTONE: {}", cfg.cred.username, m); }
                                    if let Some(b) = bridge.as_ref() {
                                        b.send_telemetry(&st, &mut fsm, &world, &proxy_label, tms);
                                        b.send_event("milestone_done", &m);
                                    }
                                }
                                BotEvent::StuckRestart(m) => {
                                    if let Some(b) = bridge.as_ref() { b.send_event("stuck", &m); }
                                    need_reconnect_delay = Some(Duration::from_secs(6));
                                    break;
                                }
                                BotEvent::FastRelog(m) => {
                                    if let Some(b) = bridge.as_ref() { b.send_event("quest_info", &m); }
                                    need_reconnect_delay = Some(Duration::from_millis(1500));
                                    break;
                                }
                                BotEvent::Custom(kind, m) => {
                                    if let Some(b) = bridge.as_ref() { b.send_event(&kind, &m); }
                                }
                                BotEvent::RequestExit => {
                                    if let Some(b) = bridge.as_ref() {
                                        b.send_telemetry(&st, &mut fsm, &world, &proxy_label, tms);
                                    }
                                    conn.shutdown().await;
                                    return SessionOutcome::MilestoneReached {
                                        char_name: st.char_name.clone(),
                                        power: st.power,
                                        task_id: st.task.task_id,
                                    };
                                }
                            }
                        }
                        if need_reconnect_delay.is_some() {
                            break;
                        }
                    }
                    if last_tele_at.elapsed() >= adaptive_telemetry_interval() {
                        last_tele_at = Instant::now();
                        if let Some(b) = bridge.as_ref() {
                            b.send_telemetry(&st, &mut fsm, &world, &proxy_label, now_ms());
                        }
                    }
                    if viewer.attached && (viewer.force_full_map || last_viewer_at.elapsed() >= Duration::from_millis(100)) {
                        if viewer.force_full_map {
                            viewer.force_full_map = false;
                            viewer_last_map_seq = u64::MAX;
                        }
                        last_viewer_at = Instant::now();
                        if let Some(b) = bridge.as_ref() {
                            let uname = b.current_username();
                            if let Some(line) = crate::viewer_wire::build_viewer_frame_json(
                                b.account_id(),
                                &uname,
                                &st,
                                &mut fsm,
                                &world,
                                &viewer.eco_mode,
                                now_ms(),
                                &mut viewer_last_map_seq,
                            ) {
                                b.send_raw(line);
                            }
                        }
                    }
                    if verbose && last_log_at.elapsed() >= Duration::from_secs(4) {
                        last_log_at = Instant::now();
                        println!(
                            "[{}] {} | map={} K{} ({},{}) | SM={} TN={} | NV#{}.{} | [{}] {}",
                            cfg.cred.username, st.char_name, st.map_id, st.zone_id, st.cx, st.cy,
                            st.power, st.potential, st.task.task_id, st.task.index, fsm.fsm_state, fsm.status_text
                        );
                    }
                }
                _ => {}
            }
        }

        saved_analytics = std::mem::take(&mut st.analytics);
        saved_totals = (st.total_hits, st.mobs_killed, st.deaths, st.gained_power_accum, st.gained_potential_accum, st.gained_gold_accum);
        if let Some(r) = live_relay.take() {
            if let Some(b) = bridge.as_ref() { b.send_event("relay_reconnecting", ""); }
            if r.paused_by_relay { fsm.paused = false; }
        }
        drop(create_permit);
        conn.shutdown().await;
        if rotate_sticky_on_reconnect && cfg.base_proxy.is_sticky_template() {
            sticky_sid = random_session_id();
        }
        let delay = need_reconnect_delay.unwrap_or(Duration::from_secs(5));
        if sleep_or_stop_hb(&mut stop_rx, delay, bridge.as_ref(), &fsm.status_text, &mut last_login_hb_at).await {
            return SessionOutcome::StoppedByControl;
        }
    }

    SessionOutcome::Error("exhausted attempts".into())
}

async fn sleep_or_stop(stop_rx: &mut Option<oneshot::Receiver<()>>, dur: Duration) -> bool {
    if is_stop_signaled(stop_rx) {
        return true;
    }
    let Some(rx) = stop_rx.as_mut() else {
        sleep(dur).await;
        return false;
    };
    let stopped = tokio::select! {
        _ = sleep(dur) => false,
        _ = rx => true,
    };
    if stopped {
        *stop_rx = None;
    }
    stopped
}

/// Sleep while keeping QLTK's 75s heartbeat watchdog alive during long login-cooldown / proxy-backoff waits.
/// Only advances `last_hb_at` when an actual `login_heartbeat` packet is emitted (never fakes a send on short sleeps).
async fn sleep_or_stop_hb(
    stop_rx: &mut Option<oneshot::Receiver<()>>,
    mut rem: Duration,
    bridge: Option<&HubBridge>,
    status: &str,
    last_hb_at: &mut Option<Instant>,
) -> bool {
    const CHUNK: Duration = Duration::from_secs(12);
    while rem > Duration::ZERO {
        let step = rem.min(CHUNK);
        if sleep_or_stop(stop_rx, step).await {
            return true;
        }
        rem = rem.saturating_sub(step);
        if last_hb_at.map(|t| t.elapsed() >= CHUNK).unwrap_or(true) {
            *last_hb_at = Some(Instant::now());
            if let Some(b) = bridge {
                b.send_event("login_heartbeat", status);
            }
        }
    }
    false
}
