use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex as StdMutex, OnceLock};
use std::time::{Duration, Instant};

use tokio::sync::oneshot;
use tokio::time::sleep;

use crate::bot::fsm::{BotEvent, BotFsm};
use crate::bot::profile::FarmProfile;
use crate::ipc::HubBridge;
use crate::proto::{rx, tx};
use crate::proxy::random_session_id;
pub use crate::session_conn::{
    adaptive_telemetry_interval, apply_server_cmd, connect_backoff_duration, wait_world_warmup,
    ActiveSessionGuard, LiveConn, ServerEndpoint, SessionConfig, SessionOutcome,
};
use crate::state::{ScreenPhase, SessionState};
use crate::text::{
    classify_create_char_dialog, generate_clean_char_name, CreateCharDialogAction, HAIR_IDS,
};
use crate::world::graph::MapGraph;
use crate::world::shared::SharedWorld;

pub(crate) fn is_kyc_wait_notice(f: &str) -> bool {
    f.contains("xincho")
        || f.contains("pleasewait")
        || f.contains("harapmenunggu")
        || f.contains("silakantunggu")
        || f.contains("tunggu")
}

pub(crate) fn is_kyc_rejection_notice(f: &str) -> bool {
    [
        "khonghople", "vuilongdien", "chuadaydu",
        "invalid", "pleasefill", "tidakvalid", "tidaklengkap",
    ]
    .iter()
    .any(|k| f.contains(k))
}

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
    fsm.clan.configure(
        &cfg.account_role,
        cfg.assigned_clan_id,
        &cfg.assigned_clan_name,
        &cfg.clan_join_mode,
    );
    fsm.clan_create.configure_role(&cfg.account_role);
    fsm.challenge.configure_pvp_dummy(cfg.account_role == "pvp_dummy", cfg.preferred_gender);

    let mut live_auto_reg = cfg.auto_reg;
    let mut live_is_guest = cfg.is_guest_user;
    let mut live_preferred_gender = cfg.preferred_gender;
    let mut live_username = cfg.cred.username.clone();
    let mut live_password = cfg.cred.password.clone();
    let mut pending_reg_ack_user: Option<String> = None;
    let mut last_reg_ack_emit = Instant::now();

    let mut sticky_sid = if cfg.base_proxy.is_sticky_template() {
        random_session_id()
    } else {
        String::new()
    };

    let mut created_new = false;
    let mut kyc_filled = false;
    let mut conn_err_streak: u32 = 0;
    let mut last_login_hb_at: Option<Instant> = None;
    let max_attempts: u32 = if farm_enabled && cfg.farm_max_secs == 0 { u32::MAX } else { 8 };
    let mut attempt: u32 = 0;

    while attempt < max_attempts {
        attempt += 1;
        if let Some(rx_s) = stop_rx.as_mut() {
            if rx_s.try_recv().is_ok() {
                if let Some(b) = bridge.take() { b.flush_and_close().await; }
                return SessionOutcome::StoppedByControl;
            }
        }
        if farm_enabled && cfg.farm_max_secs > 0 && start_epoch.elapsed().as_secs() >= cfg.farm_max_secs {
            if let Some(b) = bridge.take() { b.flush_and_close().await; }
            return SessionOutcome::StoppedByControl;
        }

        let active_proxy = if sticky_sid.is_empty() {
            cfg.base_proxy.clone()
        } else {
            cfg.base_proxy.with_session_id(&sticky_sid)
        };
        let proxy_label = active_proxy.masked_label();
        fsm.set_state("LOGIN", &format!("Kết nối {}:{}...", cfg.server.host, cfg.server.port));
        if last_login_hb_at.map(|t| t.elapsed() >= Duration::from_secs(10)).unwrap_or(true) {
            last_login_hb_at = Some(Instant::now());
            if let Some(b) = bridge.as_ref() {
                b.send_event("login_heartbeat", &fsm.status_text);
            }
        }

        let connect_res = if let Some(rx_s) = stop_rx.as_mut() {
            tokio::select! {
                _ = rx_s => {
                    if let Some(b) = bridge.take() { b.flush_and_close().await; }
                    return SessionOutcome::StoppedByControl;
                }
                res = LiveConn::connect_and_handshake(&active_proxy, &cfg.server, &world.info_blob) => res,
            }
        } else {
            LiveConn::connect_and_handshake(&active_proxy, &cfg.server, &world.info_blob).await
        };
        let mut conn = match connect_res {
            Ok(c) => {
                conn_err_streak = 0;
                c
            }
            Err(e) => {
                if verbose {
                    println!("[{}] connect err: {}", cfg.cred.username, e);
                }
                if cfg.base_proxy.is_sticky_template() {
                    sticky_sid = random_session_id();
                }
                let wait_dur = connect_backoff_duration(conn_err_streak);
                conn_err_streak = conn_err_streak.saturating_add(1);
                if last_login_hb_at.map(|t| t.elapsed() >= Duration::from_secs(10)).unwrap_or(true) {
                    last_login_hb_at = Some(Instant::now());
                    let short = format!("Chờ proxy ({}, thử lại {}s)", e.kind(), wait_dur.as_secs());
                    fsm.set_state("LOGIN", &short);
                    if let Some(b) = bridge.as_ref() {
                        b.send_event("login_heartbeat", &short);
                    }
                }
                if sleep_or_stop(&mut stop_rx, wait_dur).await {
                    if let Some(b) = bridge.take() { b.flush_and_close().await; }
                    return SessionOutcome::StoppedByControl;
                }
                continue;
            }
        };

        let mut st = SessionState::default();
        fsm.on_reconnect();
        st.phase = ScreenPhase::Handshake;
        st.key_ready = true;
        let connected_at = Instant::now();
        let mut last_rx_at = Instant::now();
        let mut login_sent = false;
        let mut kyc_sent_at: Option<Instant> = None;
        let mut create_sent_at: Option<Instant> = None;
        let mut create_attempts: u32 = 0;
        let mut choose_sent = false;
        let mut need_reconnect_delay: Option<Duration> = None;
        let mut rotate_sticky_on_reconnect = false;
        let mut last_tick_at = Instant::now();
        let mut last_tele_at = Instant::now();
        let mut last_log_at = Instant::now();
        let mut captcha_sent_seq: u64 = 0;
        let mut captcha_sent_at: Option<Instant> = None;
        let mut captcha_retries: u8 = 0;
        let mut last_map_id: u16 = u16::MAX;
        let mut world_entered_at: Option<Instant> = None;

        loop {
            if let Some(rx_s) = stop_rx.as_mut() {
                if rx_s.try_recv().is_ok() {
                    conn.shutdown().await;
                    if let Some(b) = bridge.take() { b.flush_and_close().await; }
                    return SessionOutcome::StoppedByControl;
                }
            }
            if farm_enabled && cfg.farm_max_secs > 0 && start_epoch.elapsed().as_secs() >= cfg.farm_max_secs {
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

            if let Some(b) = bridge.as_mut() {
                while let Ok(cmd) = b.in_rx.try_recv() {
                    if apply_server_cmd(
                        cmd,
                        &mut fsm,
                        &mut conn,
                        now_ms(),
                        &mut pending_reg_ack_user,
                        &mut live_is_guest,
                        &mut live_preferred_gender,
                    ).await {
                        conn.shutdown().await;
                        if let Some(b) = bridge.take() { b.flush_and_close().await; }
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

            match conn.recv_timeout(Duration::from_millis(120)).await {
                Ok(Some(pkt)) => {
                    last_rx_at = Instant::now();
                    let replies = rx::handle_packet(&pkt, &mut st, &world, now_ms());
                    // Lưu NGAY acc User (-101) trước khi gửi reply/drain để EOF cùng burst không bao giờ làm mất acc!
                    commit_registered_user_if_any(
                        &mut st,
                        cfg,
                        bridge.as_ref(),
                        &mut live_auto_reg,
                        &mut live_is_guest,
                        &mut live_username,
                        &mut live_password,
                        &mut pending_reg_ack_user,
                        &mut last_reg_ack_emit,
                        &mut last_rx_at,
                    );
                    if !replies.is_empty() && conn.send_all(&replies).await.is_err() {
                        need_reconnect_delay = Some(Duration::from_secs(4));
                        break;
                    }
                    for _ in 0..32 {
                        match conn.recv_timeout(Duration::from_millis(1)).await {
                            Ok(Some(p2)) => {
                                last_rx_at = Instant::now();
                                let r2 = rx::handle_packet(&p2, &mut st, &world, now_ms());
                                commit_registered_user_if_any(
                                    &mut st,
                                    cfg,
                                    bridge.as_ref(),
                                    &mut live_auto_reg,
                                    &mut live_is_guest,
                                    &mut live_username,
                                    &mut live_password,
                                    &mut pending_reg_ack_user,
                                    &mut last_reg_ack_emit,
                                    &mut last_rx_at,
                                );
                                if !r2.is_empty() && conn.send_all(&r2).await.is_err() {
                                    need_reconnect_delay = Some(Duration::from_secs(4));
                                    break;
                                }
                            }
                            Ok(None) => break,
                            Err(_) => {
                                need_reconnect_delay = Some(Duration::from_secs(5));
                                break;
                            }
                        }
                    }
                    if need_reconnect_delay.is_some() {
                        break;
                    }
                }
                Ok(None) => {}
                Err(e) => {
                    if verbose {
                        println!("[{}] socket closed: {}", cfg.cred.username, e);
                    }
                    need_reconnect_delay = Some(Duration::from_secs(if kyc_sent_at.is_some() { 7 } else { 5 }));
                    break;
                }
            }

            commit_registered_user_if_any(
                &mut st,
                cfg,
                bridge.as_ref(),
                &mut live_auto_reg,
                &mut live_is_guest,
                &mut live_username,
                &mut live_password,
                &mut pending_reg_ack_user,
                &mut last_reg_ack_emit,
                &mut last_rx_at,
            );

            let preworld_silence_secs = if st.phase == ScreenPhase::CreateChar && create_sent_at.is_some() {
                42
            } else {
                18
            };
            if st.phase != ScreenPhase::InWorld && last_rx_at.elapsed() >= Duration::from_secs(preworld_silence_secs) {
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
                let notices: Vec<String> = st
                    .pending_dialog_queue
                    .drain(..)
                    .chain(st.pending_info_queue.drain(..))
                    .collect();
                for notice in notices {
                    let f = crate::text::fold_vi(&notice);
                    if st.phase == ScreenPhase::RegisterKyc {
                        if kyc_sent_at.is_some() && is_kyc_wait_notice(&f) {
                            continue;
                        }
                        if is_kyc_rejection_notice(&f) {
                            kyc_sent_at = None;
                            if let Some(b) = bridge.as_ref() {
                                b.send_event("login_status", &format!("Khai báo 18+: {}", notice));
                            }
                            continue;
                        }
                    }
                    if crate::bot::i18n::is_wait_cooldown_notice(&f) {
                        let wait_s = crate::text::extract_first_number(&f).unwrap_or(15).clamp(5, 38) as u64;
                        let msg = format!("Chờ cooldown đăng nhập ({}s)...", wait_s);
                        fsm.set_state("LOGIN", &msg);
                        if let Some(b) = bridge.as_ref() {
                            b.send_event("login_heartbeat", &msg);
                        }
                        need_reconnect_delay = Some(Duration::from_secs(wait_s + 2));
                        break;
                    }
                    match classify_create_char_dialog(&notice) {
                        CreateCharDialogAction::FatalAuth => {
                            if let Some(b) = bridge.take() {
                                b.send_event("fatal_error", &notice);
                                b.flush_and_close().await;
                            }
                            conn.shutdown().await;
                            return SessionOutcome::FatalAuth(notice);
                        }
                        CreateCharDialogAction::Maintenance => {
                            if let Some(b) = bridge.take() {
                                b.send_event("server_maintenance", &notice);
                                b.flush_and_close().await;
                            }
                            conn.shutdown().await;
                            return SessionOutcome::Maintenance(notice);
                        }
                        CreateCharDialogAction::IpLimitReopen => {
                            if let Some(b) = bridge.as_ref() { b.send_event("create_char_ip_limit", &notice); }
                            if cfg.base_proxy.is_sticky_template() {
                                if bridge.is_some() {
                                    // Go QLTK điều phối xoay session + mở lại sạch (tránh 2 bên tự xoay đâm nhau)
                                    need_reconnect_delay = Some(Duration::from_secs(12));
                                    rotate_sticky_on_reconnect = true;
                                } else {
                                    rotate_sticky_on_reconnect = true;
                                    need_reconnect_delay = Some(Duration::from_secs(6));
                                }
                                break;
                            } else {
                                if let Some(b) = bridge.take() { b.flush_and_close().await; }
                                conn.shutdown().await;
                                return SessionOutcome::Error(format!("IP limit (6/9): {}", notice));
                            }
                        }
                        CreateCharDialogAction::DataSyncReopen => {
                            let benign_wait_only = is_kyc_wait_notice(&f)
                                && !f.contains("matketnoi")
                                && !f.contains("disconnect")
                                && !f.contains("dongbo")
                                && !f.contains("datontai")
                                && !f.contains("alreadyexist")
                                && !f.contains("sudahada");
                            if st.phase != ScreenPhase::CreateChar && benign_wait_only {
                                continue;
                            }
                            if let Some(b) = bridge.as_ref() { b.send_event("data_sync_reopen", &notice); }
                            need_reconnect_delay = Some(Duration::from_secs(18));
                            break;
                        }
                        CreateCharDialogAction::RetryName => {
                            if st.phase == ScreenPhase::CreateChar {
                                create_sent_at = Instant::now().checked_sub(Duration::from_secs(33));
                            }
                        }
                        CreateCharDialogAction::Ignore => {}
                    }
                }
                if need_reconnect_delay.is_some() {
                    break;
                }
            }

            match st.phase {
                ScreenPhase::RegisterKyc => {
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
                    let due = create_sent_at.map(|t| t.elapsed() >= Duration::from_secs(35)).unwrap_or(true);
                    if due {
                        create_attempts += 1;
                        if create_attempts > 5 {
                            rotate_sticky_on_reconnect = true;
                            need_reconnect_delay = Some(Duration::from_secs(8));
                            break;
                        }
                        sleep(Duration::from_millis(850)).await;
                        let gender = if (0..=2).contains(&live_preferred_gender) {
                            live_preferred_gender
                        } else {
                            static NEXT_AUTO_GENDER: AtomicUsize = AtomicUsize::new(0);
                            (NEXT_AUTO_GENDER.fetch_add(1, Ordering::Relaxed) % 3) as i8
                        };
                        let hair = HAIR_IDS[gender as usize][((create_attempts - 1) % 3) as usize];
                        let cname = generate_clean_char_name(&cfg.char_name_prefix, create_attempts);
                        if conn.send(&tx::create_char(&cname, gender, hair)).await.is_err() {
                            need_reconnect_delay = Some(Duration::from_secs(5));
                            break;
                        }
                        created_new = true;
                        create_sent_at = Some(Instant::now());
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
                        if cfg.skip_if_exists && !created_new {
                            let out = SessionOutcome::AlreadyHasChar {
                                char_name: st.char_name.clone(),
                                map_id: st.map_id,
                            };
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
                    if last_tick_at.elapsed() >= Duration::from_millis(80) {
                        last_tick_at = Instant::now();
                        let tms = now_ms();
                        let (pkts, evs) = fsm.tick(&mut st, &graph, &world, tms);
                        if !pkts.is_empty() && conn.send_all(&pkts).await.is_err() {
                            need_reconnect_delay = Some(Duration::from_secs(5));
                            break;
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
                                    if let Some(b) = bridge.take() {
                                        b.send_event("server_maintenance", &m);
                                        b.flush_and_close().await;
                                    }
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
                                BotEvent::Custom(kind, m) => {
                                    if let Some(b) = bridge.as_ref() { b.send_event(&kind, &m); }
                                }
                                BotEvent::FatalExit(m) => {
                                    fsm.set_state("ERROR", &m);
                                    if let Some(b) = bridge.take() {
                                        b.send_telemetry(&st, &mut fsm, &world, &proxy_label, tms);
                                        b.send_event("fatal_error", &m);
                                        b.flush_and_close().await;
                                    }
                                    conn.shutdown().await;
                                    return SessionOutcome::FatalAuth(m);
                                }
                                BotEvent::RequestExit => {
                                    if let Some(b) = bridge.take() {
                                        b.send_telemetry(&st, &mut fsm, &world, &proxy_label, tms);
                                        b.flush_and_close().await;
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

        conn.shutdown().await;
        if rotate_sticky_on_reconnect && cfg.base_proxy.is_sticky_template() {
            sticky_sid = random_session_id();
        }
        if sleep_or_stop(&mut stop_rx, need_reconnect_delay.unwrap_or(Duration::from_secs(5))).await {
            if let Some(b) = bridge.take() { b.flush_and_close().await; }
            return SessionOutcome::StoppedByControl;
        }
    }

    SessionOutcome::Error("exhausted attempts".into())
}

async fn sleep_or_stop(stop_rx: &mut Option<oneshot::Receiver<()>>, dur: Duration) -> bool {
    let Some(rx) = stop_rx.as_mut() else {
        sleep(dur).await;
        return false;
    };
    tokio::select! {
        _ = sleep(dur) => false,
        _ = rx => true,
    }
}

#[allow(clippy::too_many_arguments)]
fn commit_registered_user_if_any(
    st: &mut SessionState,
    cfg: &SessionConfig,
    bridge: Option<&HubBridge>,
    live_auto_reg: &mut bool,
    live_is_guest: &mut bool,
    live_username: &mut String,
    live_password: &mut String,
    pending_reg_ack_user: &mut Option<String>,
    last_reg_ack_emit: &mut Instant,
    last_rx_at: &mut Instant,
) {
    if let Some(real_user) = st.registered_user.take() {
        *live_auto_reg = false;
        *live_is_guest = true;
        *live_username = real_user.clone();
        live_password.clear();
        *last_rx_at = Instant::now();
        *pending_reg_ack_user = Some(real_user.clone());
        *last_reg_ack_emit = Instant::now();
        if let Some(b) = bridge {
            b.set_username(&real_user);
            b.send_event("user_registered", &real_user);
        }
        if cfg.account_role != "pvp_dummy" {
            backup_registered_user(real_user, cfg.server.id.clone());
        }
    }
}

fn backup_registered_user(real_user: String, server_id: String) {
    static BACKUP_LOCK: OnceLock<StdMutex<()>> = OnceLock::new();
    let mu = BACKUP_LOCK.get_or_init(|| StdMutex::new(()));
    tokio::task::spawn_blocking(move || {
        let _guard = match mu.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        let dir = std::path::Path::new("reg_backup");
        let _ = std::fs::create_dir_all(dir);
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("registered_users.txt"))
        {
            let _ = writeln!(f, "{}||{}", real_user.trim(), server_id.trim());
        }
    });
}

#[cfg(test)]
mod kyc_notice_tests {
    use super::{is_kyc_rejection_notice, is_kyc_wait_notice};
    use crate::text::{classify_create_char_dialog, fold_vi, CreateCharDialogAction};

    #[test]
    fn register_kyc_never_swallows_fatal_or_rejection_dialogs() {
        assert_eq!(classify_create_char_dialog("Tài khoản hoặc mật khẩu không chính xác"), CreateCharDialogAction::FatalAuth);
        assert_eq!(classify_create_char_dialog("Server đang bảo trì"), CreateCharDialogAction::Maintenance);
        assert!(is_kyc_wait_notice(&fold_vi("Xin chờ giây lát...")));
        assert!(!is_kyc_wait_notice(&fold_vi("Tài khoản không chính xác")));
        assert!(is_kyc_rejection_notice(&fold_vi("Thông tin chưa đầy đủ hoặc không hợp lệ")));
    }
}
