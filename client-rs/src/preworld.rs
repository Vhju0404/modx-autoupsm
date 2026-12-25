//! Pre-world login / reconnect / KYC / CreateChar / ChooseChar & `[Soi]` instant relay handshake.

use std::time::{Duration, Instant};

use cs_rt::current_time_millis;
use nro_game::gen::{
    mResources, mScreen, Controller, GameCanvas, LoginScr, ServerListScreen, Service, SplashScr,
};
use nro_game::platform::{send_raw_packet, GameConfig, ModConfig, ModHost, Session_ME};
use nro_swarm::proto::tx;
use nro_swarm::session_conn::create_char_busy_backoff;
use nro_swarm::state::ScreenPhase;
use nro_swarm::text::{classify_create_char_dialog, CreateCharDialogAction};

use super::UpSmBridge;
use crate::bridge_cfg::{build_next_create_char, should_rotate_sticky_after_disconnect};
use crate::hud::sync_server_list_selection;

impl UpSmBridge {
    pub(super) fn drive_preworld(&mut self, connected: bool) {
        if self.cfg.lock_target_server {
            sync_server_list_selection(
                &self.cfg.target_server_name,
                &self.cfg.target_host,
                self.cfg.target_port,
            );
        }
        let notices: Vec<String> = self
            .st
            .pending_dialog_queue
            .drain(..)
            .chain(self.st.pending_info_queue.drain(..))
            .collect();
        for notice in notices {
            let f = nro_swarm::text::fold_vi(&notice);
            if self.st.phase == ScreenPhase::RegisterKyc && self.kyc_sent_at.is_some() {
                continue;
            }
            if f.contains("xincho") && f.contains("giay") {
                let wait_s = nro_swarm::text::extract_first_number(&f).unwrap_or(15).clamp(5, 38);
                let msg = format!("Chờ cooldown đăng nhập ({}s)...", wait_s);
                self.fsm.set_state("LOGIN", &msg);
                self.next_connect_at = Some(Instant::now() + Duration::from_secs(wait_s as u64 + 1));
                self.close_main_session();
                if let Some(ref h) = self.hub {
                    h.send_event("login_heartbeat", &msg);
                }
                continue;
            }
            if f.contains("vuilongcho") || f.contains("quatai") {
                let wait_s: u64 = if f.contains("quatai") { 8 } else { 10 };
                let msg = format!("Server bận ({}) — đổi IP, chờ {}s thử lại...", notice.trim(), wait_s);
                self.fsm.set_state("LOGIN", &msg);
                self.next_connect_at = Some(Instant::now() + Duration::from_secs(wait_s));
                self.disconnect_streak = 0;
                self.rotate_sticky_proxy_if_template();
                self.close_main_session();
                if let Some(ref h) = self.hub {
                    h.send_event("login_heartbeat", &msg);
                }
                continue;
            }
            match classify_create_char_dialog(&notice) {
                CreateCharDialogAction::FatalAuth => {
                    if let Some(ref h) = self.hub {
                        h.send_event("fatal_error", &notice);
                    }
                    self.fsm.set_state("ERROR", &notice);
                }
                CreateCharDialogAction::Maintenance => {
                    if let Some(ref h) = self.hub {
                        h.send_event("server_maintenance", &notice);
                    }
                    self.fsm.set_state("LOGIN", &notice);
                }
                CreateCharDialogAction::ServerBusyRetry => {
                    self.create_sent_at = None;
                    self.create_busy_streak = self.create_busy_streak.saturating_add(1);
                    let wait_dur = create_char_busy_backoff(self.create_busy_streak);
                    let msg = format!("Chờ tạo NV ({}s): {}", wait_dur.as_secs(), notice.trim());
                    self.fsm.set_state("LOGIN", &msg);
                    if let Some(ref h) = self.hub {
                        h.send_event("create_char_busy", &msg);
                    }
                    self.next_create_at = Some(Instant::now() + wait_dur);
                }
                CreateCharDialogAction::IpLimitReopen => {
                    self.create_sent_at = None;
                    if let Some(ref h) = self.hub {
                        h.send_event("create_char_ip_limit", &notice);
                    }
                    self.rotate_sticky_proxy_if_template();
                    self.close_main_session();
                }
                CreateCharDialogAction::DataSyncReopen => {
                    self.create_sent_at = None;
                    if let Some(ref h) = self.hub {
                        h.send_event("create_char_data_sync", &notice);
                    }
                    self.close_main_session();
                }
                CreateCharDialogAction::RetryName => {
                    if self.st.phase == ScreenPhase::CreateChar {
                        self.create_sent_at = None;
                        self.next_create_at = Some(Instant::now() + Duration::from_millis(2200));
                        self.fsm.set_state("LOGIN", &format!("Tạo NV: {}", notice.trim()));
                    }
                }
                CreateCharDialogAction::Ignore => {}
            }
        }

        if connected
            && LoginScr::get_isUpdateAll()
            && !LoginScr::get_isUpdateData()
            && !LoginScr::get_isUpdateItem()
            && !LoginScr::get_isUpdateMap()
            && !LoginScr::get_isUpdateSkill()
        {
            LoginScr::set_isUpdateAll(false);
            Service::finishUpdate_a0(&Service::gI());
        }

        let is_relay = self.cfg.relay_port > 0;
        if is_relay && !connected && self.started_at.elapsed() >= Duration::from_secs(8) {
            self.quit_requested = true;
            return;
        }
        let has_auto_target = is_relay
            || self.live_auto_reg
            || self.live_is_guest
            || (!self.live_username.is_empty() && !self.live_password.is_empty());
        if self.connect_io && has_auto_target && self.fsm.fsm_state != "ERROR" {
            ModConfig::set_OverrideLoginTimer(true);
            ServerListScreen::set_isAutoConect(false);
            ServerListScreen::set_isAutoLogin(false);
            GameCanvas::set_lastTimePress(current_time_millis());
            let cur = GameCanvas::get_currentScreen();
            if is_relay
                && !cur.is_null()
                && SplashScr::is_instance(&cur)
                && SplashScr::get_splashScrStat() >= 1
            {
                SplashScr::set_splashScrStat(150);
            }
            if !cur.is_null() && !SplashScr::is_instance(&cur) {
                let now_ms = self.now_ms();
                if connected && self.st.login_retry_after_ms > 0 {
                    if now_ms >= self.st.login_retry_after_ms {
                        self.st.login_retry_after_ms = 0;
                        LoginScr::set_timeLogin(0);
                        self.login_sent = false;
                    } else {
                        let rem_s = ((self.st.login_retry_after_ms - now_ms + 999) / 1000).max(1);
                        LoginScr::set_timeLogin(rem_s.min(i16::MAX as i64) as i16);
                        self.fsm.set_state("LOGIN", &format!("Chờ cooldown vào game ({}s)...", rem_s));
                    }
                }
                if !connected && !Session_ME::get_connecting() {
                    let ready = self
                        .next_connect_at
                        .map(|t| Instant::now() >= t)
                        .unwrap_or(true);
                    if ready {
                        self.next_connect_at = Some(Instant::now() + Duration::from_secs(4));
                        self.reset_session_state();
                        GameCanvas::endDlg();
                        ModHost::ApplyTargetServer();
                        sync_server_list_selection(
                            &self.cfg.target_server_name,
                            &self.cfg.target_host,
                            self.cfg.target_port,
                        );
                        Controller::set_isConnectOK(false);
                        ServerListScreen::set_loadScreen(true);
                        if GameConfig::get_Language() != (mResources::get_language() as i32) {
                            mResources::loadLanguague_a1(GameConfig::get_Language() as i8);
                        }
                        GameCanvas::connect();
                        self.fsm.set_state("LOGIN", "Đang kết nối máy chủ...");
                    } else if let Some(next_at) = self.next_connect_at {
                        let rem_s = next_at.saturating_duration_since(Instant::now()).as_secs() + 1;
                        if rem_s >= 2 && !self.fsm.status_text.starts_with("Server bận") {
                            LoginScr::set_timeLogin(rem_s.min(i16::MAX as u64) as i16);
                            self.fsm.set_state("LOGIN", &format!("Chờ cooldown vào game ({}s)...", rem_s));
                        }
                    }
                } else if connected
                    && !self.login_sent
                    && self.st.login_retry_after_ms == 0
                    && Session_ME::get_HandshakeComplete()
                    && !Controller::get_isConnectOK()
                {
                    let hs_at = *self.handshake_ready_at.get_or_insert_with(Instant::now);
                    let info_ready = Controller::get_isGet_CLIENT_INFO() && self.st.client_info_ok;
                    let fallback = if is_relay { Duration::from_millis(120) } else { Duration::from_secs(5) };
                    if info_ready || hs_at.elapsed() >= fallback {
                        if GameCanvas::get_loginScr().is_null() {
                            GameCanvas::set_loginScr(LoginScr::new_0());
                        }
                        let ls = GameCanvas::get_loginScr();
                        if !ls.is_null() {
                            LoginScr::f(&ls).isLogin2.set(self.live_is_guest || self.live_auto_reg);
                            if ServerListScreen::is_instance(&cur) {
                                mScreen::switchToMe(&ls);
                            }
                        }
                        if !is_relay {
                            GameCanvas::startWaitDlg_a0();
                        }
                        self.login_sent = true;
                        self.login_sent_at = Some(Instant::now());
                        let pkt = if is_relay {
                            tx::login("__RELAY__", "")
                        } else if self.live_auto_reg {
                            tx::login2("")
                        } else if self.live_is_guest {
                            tx::login_with_type(&self.live_username, "", 1)
                        } else {
                            tx::login(&self.live_username, &self.live_password)
                        };
                        send_raw_packet(true, pkt.cmd, pkt.data);
                        self.fsm.set_state("LOGIN", "Đang đăng nhập vào game...");
                    }
                } else if self.login_sent
                    && self.st.login_retry_after_ms == 0
                    && self.st.phase != ScreenPhase::CreateChar
                    && self.st.phase != ScreenPhase::RegisterKyc
                    && self.st.phase != ScreenPhase::ChooseChar
                    && self
                        .login_sent_at
                        .map(|t| t.elapsed() >= Duration::from_secs(20))
                        .unwrap_or(false)
                {
                    if should_rotate_sticky_after_disconnect(&mut self.disconnect_streak) {
                        self.rotate_sticky_proxy_if_template();
                    }
                    self.next_connect_at = Some(Instant::now() + Duration::from_secs(3));
                    self.close_main_session();
                }
            }
        }

        match self.st.phase {
            ScreenPhase::RegisterKyc => {
                if self.kyc_sent_at.is_none() {
                    self.kyc_sent_at = Some(Instant::now());
                    let pkt = tx::kyc_char_info();
                    send_raw_packet(true, pkt.cmd, pkt.data);
                    self.fsm.set_state("LOGIN", "Đang khai báo 18+...");
                }
            }
            ScreenPhase::CreateChar => {
                if let Some(sent_at) = self.create_sent_at {
                    if sent_at.elapsed() >= Duration::from_secs(38) {
                        self.create_sent_at = None;
                        self.next_create_at = Some(Instant::now() + Duration::from_secs(8));
                        self.fsm.set_state("LOGIN", "Chờ tạo NV (quá 38s, thử lại)...");
                    }
                } else if self.next_create_at.map(|t| Instant::now() >= t).unwrap_or(true) {
                    self.create_attempts = self.create_attempts.saturating_add(1);
                    let (cname, pkt) = build_next_create_char(
                        &self.live_username,
                        self.cfg.preferred_gender,
                        &self.cfg.profile.char_name_prefix,
                        self.create_attempts,
                    );
                    send_raw_packet(true, pkt.cmd, pkt.data);
                    self.create_sent_at = Some(Instant::now());
                    self.next_create_at = None;
                    let msg = format!("Đang tạo nhân vật ({})...", cname);
                    self.fsm.set_state("LOGIN", &msg);
                    if let Some(ref h) = self.hub {
                        h.send_event("login_heartbeat", &msg);
                    }
                }
            }
            ScreenPhase::ChooseChar => {
                if !self.choose_sent {
                    if let Some((pid, _)) = self.st.choose_chars.first().cloned() {
                        self.choose_sent = true;
                        let pkt = tx::finish_update_char(pid);
                        send_raw_packet(true, pkt.cmd, pkt.data);
                    }
                }
            }
            _ => {}
        }
    }
}
