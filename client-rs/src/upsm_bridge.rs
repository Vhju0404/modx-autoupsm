//! Clean SSOT bridge connecting `nro_game::GameApp` (real 1-to-1 TeaMobi v250 Pure Rust client)
//! directly to `nro_swarm::bot::fsm::BotFsm` + `ClientHubBridge`.
//! Zero duplicated bot logic: visible full client runs the exact same 104-test-verified FSM as `nro-swarm`.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};

use nro_game::gen::{Char, GameCanvas, LoginScr};
use nro_game::platform::{
    send_raw_packet, set_disconnect_tap, set_global_proxy, set_hud_painter,
    set_mask_credentials, set_packet_tap, set_service_tx_filter, set_suppress_zone_panel,
    GameConfig, Session_ME, Session_ME2,
};
use nro_swarm::bot::fsm::BotFsm;
use nro_swarm::proto::codec::Packet;
use nro_swarm::proto::{rx, tx};
use nro_swarm::session::backup_registered_user;
use nro_swarm::session_conn::{apply_fsm_server_cmd, preserve_login_cooldown_delay};
use nro_swarm::state::{ScreenPhase, SessionState};
use nro_swarm::world::graph::MapGraph;
use nro_swarm::world::shared::SharedWorld;

pub use crate::bridge_cfg::{
    build_initial_fsm, format_proxy_spec, next_sticky_proxy_rotation,
    should_rotate_sticky_after_disconnect, UpSmBridgeConfig,
};
use crate::hub_bridge::{dispatch_bot_event, ClientHubBridge};
use crate::hud::{
    apply_profile_visuals, apply_relay_sync_to_bridge, dismiss_obstructing_popups,
    paint_upsm_hud_overlay, pin_bot_visual_position, render_upsm_hud_snapshot, reset_hud_overlay,
    sync_game_visual_for_tx, tick_profile_world_effects,
};

thread_local! {
    static RX_TAP_QUEUE: RefCell<VecDeque<(bool, i8, Vec<u8>)>> = const { RefCell::new(VecDeque::new()) };
    static DISCONNECT_TAP_QUEUE: RefCell<VecDeque<bool>> = const { RefCell::new(VecDeque::new()) };
    static BOT_DRIVING_ACTIVE: Cell<bool> = const { Cell::new(false) };
}

const MAX_TAP_QUEUE: usize = 2048;

pub struct UpSmBridge {
    pub cfg: UpSmBridgeConfig,
    pub world: Arc<SharedWorld>,
    pub graph: Arc<MapGraph>,
    pub st: SessionState,
    pub fsm: BotFsm,
    pub hub: Option<ClientHubBridge>,
    pub show_hud: bool,
    pub mask_credentials: bool,
    pub black_screen: bool,
    pub measured_fps: u32,
    pub quit_requested: bool,
    connect_io: bool,

    started_at: Instant,
    last_bot_tick_at: Instant,
    last_tele_at: Instant,
    last_login_hb_at: Instant,
    last_map_id: u16,
    proxy_label: String,

    live_auto_reg: bool,
    live_is_guest: bool,
    live_username: String,
    live_password: String,
    login_sent: bool,
    login_sent_at: Option<Instant>,
    handshake_ready_at: Option<Instant>,
    next_connect_at: Option<Instant>,
    pending_reg_ack_user: Option<String>,
    last_reg_ack_emit: Instant,

    kyc_sent_at: Option<Instant>,
    create_sent_at: Option<Instant>,
    next_create_at: Option<Instant>,
    create_attempts: u32,
    create_busy_streak: u32,
    choose_sent: bool,

    captcha_sent_seq: u64,
    captcha_sent_at: Option<Instant>,
    captcha_retries: u8,
    pending_captcha_chars: VecDeque<char>,
    last_captcha_char_at: Instant,
    ever_connected_relay: bool,
    last_relay_hits: u32,
    disconnect_streak: u8,
    next_sec_reconnect_at: Option<Instant>,
}

impl UpSmBridge {
    pub fn new(
        world: Arc<SharedWorld>,
        cfg: UpSmBridgeConfig,
        connect_ipc: bool,
        initial_proxy_label: String,
    ) -> Self {
        let fsm = build_initial_fsm(&cfg);

        let hub = if connect_ipc && cfg.hub_port > 0 && !cfg.account_id.is_empty() {
            Some(ClientHubBridge::connect(
                cfg.hub_port,
                cfg.account_id.clone(),
                cfg.username.clone(),
            ))
        } else {
            None
        };

        RX_TAP_QUEUE.with(|q| q.borrow_mut().clear());
        DISCONNECT_TAP_QUEUE.with(|q| q.borrow_mut().clear());
        reset_hud_overlay();

        set_packet_tap(Some(Box::new(|is_main, cmd, data| {
            RX_TAP_QUEUE.with(|q| {
                let mut dq = q.borrow_mut();
                if dq.len() >= MAX_TAP_QUEUE {
                    dq.pop_front();
                }
                dq.push_back((is_main, cmd, data.to_vec()));
            });
        })));

        set_disconnect_tap(Some(Box::new(|is_main| {
            DISCONNECT_TAP_QUEUE.with(|q| {
                let mut dq = q.borrow_mut();
                if dq.len() >= 32 {
                    dq.pop_front();
                }
                dq.push_back(is_main);
            });
        })));

        set_hud_painter(Some(Box::new(paint_upsm_hud_overlay)));
        set_suppress_zone_panel(true);
        // Suppress empty `androidPack("")` (cmd=126) always, AND suppress `nro-game`'s stray local-gravity
        // `Service::charMove` (`cmd=-7`) whenever BotFsm or Relay owns movement (restored immediately on Pause!).
        set_service_tx_filter(Some(Box::new(|cmd| {
            if cmd == 126 {
                return false;
            }
            if cmd == -7 && BOT_DRIVING_ACTIVE.with(|c| c.get()) {
                return false;
            }
            true
        })));

        let live_auto_reg = cfg.auto_reg;
        let live_is_guest = cfg.is_guest_user;
        let live_username = cfg.username.clone();
        let live_password = cfg.password.clone();
        let mask_credentials = cfg.privacy_mode;

        Self {
            cfg,
            world, graph: Arc::new(MapGraph::nro_default()), st: SessionState::default(), fsm, hub,
            show_hud: true, mask_credentials, black_screen: false, measured_fps: 30, quit_requested: false,
            connect_io: connect_ipc, started_at: Instant::now(), last_bot_tick_at: Instant::now(),
            last_tele_at: Instant::now(), last_login_hb_at: Instant::now(), last_map_id: u16::MAX,
            proxy_label: initial_proxy_label, live_auto_reg, live_is_guest, live_username, live_password,
            login_sent: false, login_sent_at: None, handshake_ready_at: None, next_connect_at: None,
            pending_reg_ack_user: None, last_reg_ack_emit: Instant::now(), kyc_sent_at: None,
            create_sent_at: None, next_create_at: None, create_attempts: 0, create_busy_streak: 0,
            choose_sent: false, captcha_sent_seq: 0, captcha_sent_at: None, captcha_retries: 0,
            pending_captcha_chars: VecDeque::new(), last_captcha_char_at: Instant::now(),
            ever_connected_relay: false, last_relay_hits: 0, disconnect_streak: 0,
            next_sec_reconnect_at: None,
        }
    }

    pub fn send_relay_pause_toggle(&self) {
        if self.cfg.relay_port > 0 {
            send_raw_packet(
                true,
                nro_swarm::relay::RELAY_SYNC_CMD,
                vec![if self.fsm.paused { 1 } else { 0 }],
            );
        }
    }

    fn now_ms(&self) -> i64 {
        self.started_at.elapsed().as_millis() as i64
    }

    fn reset_session_state(&mut self) {
        self.st = SessionState::default();
        self.fsm.on_reconnect();
        LoginScr::set_timeLogin(0);
        self.last_map_id = u16::MAX;
        self.login_sent = false;
        self.login_sent_at = None;
        self.handshake_ready_at = None;
        self.kyc_sent_at = None;
        self.create_sent_at = None;
        self.choose_sent = false;
        self.captcha_sent_seq = 0;
        self.captcha_sent_at = None;
        self.pending_captcha_chars.clear();
    }

    /// Close both sockets AND reset `SessionState` immediately (`Session_ME::close` clears
    /// incoming events without emitting `Disconnected`, so failing to reset here would leave
    /// stale `st.client_info_ok = true` on reconnect and cause infinite `[2]` rejections on Super 3!).
    fn close_main_session(&mut self) {
        Session_ME::close(&Session_ME::gI());
        Session_ME2::close(&Session_ME2::gI());
        self.reset_session_state();
    }

    /// Advance tapped packets, Hub IPC commands, pre-world registration/char creation,
    /// and the SSOT `BotFsm` every 80ms. Returns `(quit, main_disconnected)`.
    pub fn tick(&mut self, connected: bool) -> (bool, bool) {
        set_suppress_zone_panel(!self.fsm.paused);
        let now_ms = self.now_ms();
        let is_relay = self.cfg.relay_port > 0;
        BOT_DRIVING_ACTIVE.with(|c| c.set(self.st.in_world() && (is_relay || !self.fsm.paused)));
        if is_relay && connected {
            self.ever_connected_relay = true;
        }
        let mut main_disconnected = false;

        // 1. Drain tapped RX packets FIRST so same-tick `cmd=-26`/`cmd=122`/`cmd=-101` + TCP FIN
        // alerts are never wiped by disconnect cleanup before being processed!
        let mut drained = 0usize;
        while drained < 256 {
            let Some((_is_main, cmd, data)) = RX_TAP_QUEUE.with(|q| q.borrow_mut().pop_front()) else {
                break;
            };
            drained += 1;
            if cmd == nro_swarm::relay::RELAY_SYNC_CMD {
                if let Some(frame) = nro_swarm::relay::decode_relay_sync_frame(&data) {
                    apply_relay_sync_to_bridge(&frame, &mut self.st, &mut self.fsm, &mut self.mask_credentials, self.black_screen, &mut self.last_relay_hits);
                }
                continue;
            }
            let pkt = Packet { cmd, data };
            let _ = rx::handle_packet(&pkt, &mut self.st, &self.world, now_ms);
        }

        // 2. Drain disconnect notifications (preserving active `cmd=122` cooldown & dying-socket dialogs!)
        while let Some(is_main) = DISCONNECT_TAP_QUEUE.with(|q| q.borrow_mut().pop_front()) {
            if is_main {
                main_disconnected = true;
                if is_relay {
                    if self.ever_connected_relay || self.started_at.elapsed() >= Duration::from_secs(12) {
                        self.quit_requested = true;
                    }
                    self.reset_session_state();
                    continue;
                }
                let preserved = preserve_login_cooldown_delay(
                    Duration::ZERO,
                    self.st.login_retry_after_ms,
                    now_ms,
                );
                if !preserved.is_zero() {
                    let target = Instant::now() + preserved;
                    self.next_connect_at = Some(
                        self.next_connect_at
                            .map(|cur| cur.max(target))
                            .unwrap_or(target),
                    );
                }
                let saved_reg = self.st.registered_user.take();
                let saved_dlgs = std::mem::take(&mut self.st.pending_dialog_queue);
                let saved_infos = std::mem::take(&mut self.st.pending_info_queue);
                self.reset_session_state();
                self.st.registered_user = saved_reg;
                self.st.pending_dialog_queue = saved_dlgs;
                self.st.pending_info_queue = saved_infos;
                // Keep live sticky IP across `cmd=122` cooldown & transient drops; rotate only after 3 fails.
                if preserved.is_zero() && should_rotate_sticky_after_disconnect(&mut self.disconnect_streak) {
                    self.rotate_sticky_proxy_if_template();
                }
            } else if !is_relay {
                self.next_sec_reconnect_at = Some(Instant::now() + Duration::from_secs(4));
            }
        }

        // Auto-reconnect secondary asset socket (`Session_ME2`) if server supports it and it dropped mid-session.
        if !is_relay
            && connected
            && self.st.in_world()
            && GameConfig::get_ConnectSecondary()
            && !GameConfig::get_SecondaryServerIp().as_str().is_empty()
            && GameConfig::get_SecondaryServerPort() > 0
            && !Session_ME2::isConnected(&Session_ME2::gI())
            && !Session_ME2::get_connecting()
        {
            let ready = self.next_sec_reconnect_at.map(|t| Instant::now() >= t).unwrap_or(true);
            if ready {
                self.next_sec_reconnect_at = Some(Instant::now() + Duration::from_secs(8));
                GameCanvas::connect2();
            }
        }

        // 3. Drain QLTK Hub commands
        if let Some(ref hub) = self.hub {
            while let Ok(cmd) = hub.in_rx.try_recv() {
                let outcome = apply_fsm_server_cmd(
                    &cmd,
                    &mut self.fsm,
                    now_ms,
                    &mut self.pending_reg_ack_user,
                    &mut self.live_is_guest,
                );
                if cmd.cmd == "profile_update" {
                    apply_profile_visuals(&self.fsm.profile, self.black_screen);
                }
                if outcome.exit {
                    self.quit_requested = true;
                }
                if outcome.reset_xmap {
                    nro_swarm::world::xmap_reset::manual_hard_reset(&mut self.fsm.nav, &mut self.st, now_ms);
                    self.fsm.set_state("TRAVEL", "Đã Reset Xmap thủ công");
                }
                if let Some(en) = outcome.set_privacy {
                    self.mask_credentials = en;
                    set_mask_credentials(en);
                }
                if let Some(ans) = outcome.captcha_answer {
                    if self.st.captcha_seq > 0 && !ans.is_empty() {
                        self.st.captcha_answer_started_seq = self.st.captcha_seq;
                    }
                    for ch in ans.chars() {
                        self.pending_captcha_chars.push_back(ch);
                    }
                }
            }
        }

        // 4. Emit paced captcha answer chars (150ms apart, never blocks main UI thread)
        if !self.pending_captcha_chars.is_empty()
            && self.last_captcha_char_at.elapsed() >= Duration::from_millis(150)
        {
            if let Some(ch) = self.pending_captcha_chars.pop_front() {
                self.last_captcha_char_at = Instant::now();
                let pkt = tx::mob_captcha_char(ch);
                send_raw_packet(true, pkt.cmd, pkt.data);
                if self.pending_captcha_chars.is_empty() && self.st.captcha_seq > 0 {
                    self.st.captcha_answer_sent_seq = self.st.captcha_seq;
                }
            }
        }

        // 5. Re-emit pending guest `user_registered` ACK every 3s until QLTK acknowledges
        if let Some(ref reg_user) = self.pending_reg_ack_user {
            if self.last_reg_ack_emit.elapsed() >= Duration::from_secs(3) {
                self.last_reg_ack_emit = Instant::now();
                if let Some(ref h) = self.hub {
                    h.send_event("user_registered", reg_user);
                }
            }
        }

        // Handle newly registered guest user (`cmd=-101`)
        if let Some(real_user) = self.st.registered_user.take() {
            self.live_auto_reg = false;
            self.live_is_guest = true;
            self.live_username = real_user.clone();
            self.live_password.clear();
            self.pending_reg_ack_user = Some(real_user.clone());
            self.last_reg_ack_emit = Instant::now();
            if let Some(ref h) = self.hub {
                h.set_username(&real_user);
                h.send_event("user_registered", &real_user);
            }
            if self.cfg.account_role != "pvp_dummy" {
                backup_registered_user(real_user.clone(), self.cfg.server_id.clone());
            }
            if connected && !main_disconnected {
                self.login_sent = true;
                self.login_sent_at = Some(Instant::now());
                let p_login = tx::login_with_type(&real_user, "", 1);
                send_raw_packet(true, p_login.cmd, p_login.data);
            }
        }

        // 6. Pre-world login / KYC / CreateChar / ChooseChar automation
        if self.st.phase != ScreenPhase::InWorld {
            self.drive_preworld(connected);
            if self.last_login_hb_at.elapsed() >= Duration::from_secs(8) {
                self.last_login_hb_at = Instant::now();
                let status = if self.st.phase == ScreenPhase::SyncingStatic {
                    "Đang đồng bộ dữ liệu game...".to_string()
                } else if !self.fsm.status_text.is_empty() {
                    self.fsm.status_text.clone()
                } else {
                    "Đang kết nối máy chủ...".to_string()
                };
                if let Some(ref h) = self.hub {
                    h.send_event("login_heartbeat", &status);
                }
            }
        } else if is_relay {
            // Zero-disconnect live relay mode: `nro-swarm` drives BotFsm/Captcha/Hub; client renders 30FPS!
            tick_profile_world_effects(&self.fsm.profile, self.fsm.paused);
            if !self.fsm.paused {
                dismiss_obstructing_popups();
                if !self.st.is_loading_map {
                    pin_bot_visual_position(self.st.cx, self.st.cy, self.st.cdir);
                }
            }
        } else {
            self.disconnect_streak = 0;
            // 7. InWorld bot execution (80ms cadence)
            tick_profile_world_effects(&self.fsm.profile, self.fsm.paused);
            if self.st.map_id != self.last_map_id && !self.st.is_loading_map {
                self.last_map_id = self.st.map_id;
                self.fsm.on_map_loaded(self.st.map_id, now_ms);
            }

            if !self.fsm.paused {
                dismiss_obstructing_popups();
            } else {
                let me = Char::myCharz();
                if !me.is_null() {
                    let x = me.r().cx.get().clamp(i16::MIN as i32, i16::MAX as i32) as i16;
                    let y = me.r().cy.get().clamp(i16::MIN as i32, i16::MAX as i32) as i16;
                    self.st.cx = x;
                    self.st.cy = y;
                    self.st.cx_send = x;
                    self.st.cy_send = y;
                }
            }

            // Captcha auto-solve forwarding
            if let Some(cap) = self.st.captcha.as_ref() {
                let is_new = cap.seq != self.captcha_sent_seq;
                let need_retry = !is_new
                    && self.captcha_retries < 4
                    && self
                        .captcha_sent_at
                        .map(|t| t.elapsed() >= Duration::from_secs(7))
                        .unwrap_or(false);
                if is_new || need_retry {
                    if is_new {
                        self.captcha_sent_seq = cap.seq;
                        self.captcha_retries = 0;
                    } else {
                        self.captcha_retries += 1;
                    }
                    self.captcha_sent_at = Some(Instant::now());
                    let png = cap.png_bytes.clone();
                    let hint = cap.challenge.clone();
                    if let Some(ref mut h) = self.hub {
                        h.send_captcha(&png, &hint);
                    }
                }
            } else {
                self.captcha_sent_seq = 0;
                self.captcha_sent_at = None;
                self.captcha_retries = 0;
            }

            if self.last_bot_tick_at.elapsed() >= Duration::from_millis(20) {
                self.last_bot_tick_at = Instant::now();
                let (pkts, evs) = self.fsm.tick(&mut self.st, &self.graph, &self.world, now_ms);
                for p in pkts {
                    sync_game_visual_for_tx(p.cmd, &p.data);
                    send_raw_packet(true, p.cmd, p.data);
                }
                for ev in evs {
                    let (req_exit, close_sess) = dispatch_bot_event(
                        self.hub.as_ref(),
                        ev,
                        &self.st,
                        &mut self.fsm,
                        &self.world,
                        &self.proxy_label,
                        self.black_screen,
                        now_ms,
                    );
                    if close_sess {
                        self.next_connect_at =
                            Some(Instant::now() + Duration::from_millis(1500));
                        self.close_main_session();
                    }
                    if req_exit {
                        self.quit_requested = true;
                    }
                }
            }
            if !self.fsm.paused && !self.st.is_loading_map {
                pin_bot_visual_position(self.st.cx, self.st.cy, self.st.cdir);
            }

            if self.last_tele_at.elapsed() >= Duration::from_millis(1500) {
                self.last_tele_at = Instant::now();
                if let Some(ref h) = self.hub {
                    h.send_telemetry(
                        &self.st,
                        &mut self.fsm,
                        &self.world,
                        &self.proxy_label,
                        self.black_screen,
                        now_ms,
                    );
                }
            }
        }

        self.update_hud_snapshot();
        (self.quit_requested, main_disconnected)
    }

    fn rotate_sticky_proxy_if_template(&mut self) {
        if let Some((label, spec)) = next_sticky_proxy_rotation(&self.cfg.base_proxy) {
            self.proxy_label = label;
            set_global_proxy(&spec);
        }
    }

    fn update_hud_snapshot(&self) {
        render_upsm_hud_snapshot(
            self.show_hud,
            self.mask_credentials,
            self.measured_fps,
            self.cfg.relay_port > 0,
            self.fsm.paused,
            &self.fsm.status_text,
            &self.st,
        );
    }

    pub fn shutdown(&mut self) {
        BOT_DRIVING_ACTIVE.with(|c| c.set(false));
        set_packet_tap(None);
        set_disconnect_tap(None);
        set_service_tx_filter(None);
        set_hud_painter(None);
        if let Some(ref h) = self.hub {
            h.stop();
        }
    }
}

#[path = "preworld.rs"]
mod preworld;
