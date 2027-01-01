//! Unified 0ms two-way `Hiện <-> Ẩn` Live Relay Viewer controller across all zones
//! (Tab 1 Dàn Clone, Zone 3 Win DT `wdt_`, Zone 4 Auto Học Skill `skl_`).
//! Every account keeps its TeaMobi TCP session inside `nro-swarm.exe` Master; opening/closing
//! `nro-client.exe --relay` attaches/detaches in `<1s` with `0ms` TeaMobi disconnect & `0` relog.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::model::{Account, FarmProfile};
use crate::viewer_proc::ClientLaunchSpec;

use super::skill_tool::is_skill_session_id;
use super::windt::is_windt_session_id;
use super::Manager;

const RELAY_REQ_COOLDOWN: Duration = Duration::from_secs(3);
const RELAY_RECONNECT_GRACE: Duration = Duration::from_secs(6);
const RELAY_GLOBAL_OPEN_GAP: Duration = Duration::from_millis(140);

#[derive(Default)]
pub struct RelayViewerState {
    pub want_viewer: HashSet<String>,
    pub relay_pending_at: HashMap<String, Instant>,
    pub reconnecting_until: HashMap<String, Instant>,
    pub last_global_open_req: Option<Instant>,
}

enum ZoneKind {
    Tab1,
    WinDt,
    Skill,
}

fn zone_of(account_id: &str) -> ZoneKind {
    if is_windt_session_id(account_id) {
        ZoneKind::WinDt
    } else if is_skill_session_id(account_id) {
        ZoneKind::Skill
    } else {
        ZoneKind::Tab1
    }
}

impl Manager {
    pub fn wants_viewer(&self, account_id: &str) -> bool {
        self.relay
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .want_viewer
            .contains(account_id)
    }

    pub fn set_want_viewer(&self, account_id: &str, want: bool) {
        let mut r = self.relay.lock().unwrap_or_else(|e| e.into_inner());
        if want {
            r.want_viewer.insert(account_id.to_string());
        } else {
            r.want_viewer.remove(account_id);
            r.relay_pending_at.remove(account_id);
        }
    }

    pub fn clear_want_viewer(&self, account_id: &str) {
        let mut r = self.relay.lock().unwrap_or_else(|e| e.into_inner());
        r.want_viewer.remove(account_id);
        r.relay_pending_at.remove(account_id);
        r.reconnecting_until.remove(account_id);
    }

    pub fn mark_relay_reconnecting(&self, account_id: &str) {
        let mut r = self.relay.lock().unwrap_or_else(|e| e.into_inner());
        r.relay_pending_at.remove(account_id);
        if r.want_viewer.contains(account_id) {
            r.reconnecting_until
                .insert(account_id.to_string(), Instant::now() + RELAY_RECONNECT_GRACE);
        }
    }

    pub fn is_swarm_in_world_any_zone(&self, account_id: &str) -> bool {
        if !self.shards.is_account_active(account_id) {
            return false;
        }
        match zone_of(account_id) {
            ZoneKind::Tab1 => self
                .state
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .runtimes
                .get(account_id)
                .map(|r| r.connected && (r.map_id >= 0 || !r.char_name.is_empty()))
                .unwrap_or(false),
            ZoneKind::WinDt => self
                .windt_state
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .runtimes
                .get(account_id)
                .map(|r| r.connected && (r.map_id >= 0 || !r.char_name.is_empty()))
                .unwrap_or(false),
            ZoneKind::Skill => self
                .skill_state
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .runtimes
                .get(account_id)
                .map(|r| r.connected && (r.map_id >= 0 || !r.char_name.is_empty()))
                .unwrap_or(false),
        }
    }

    /// Automatically request live relay viewer once a `want_viewer` session enters InWorld (`map_id >= 0`).
    /// Paces global viewer launches by `RELAY_GLOBAL_OPEN_GAP` (`140ms`) so opening 30 tabs cascades
    /// smoothly without saturating CPU/disk I/O all on the exact same millisecond.
    pub fn maybe_auto_open_relay(&self, account_id: &str) {
        if !self.is_swarm_in_world_any_zone(account_id) || self.viewers.is_open(account_id) {
            return;
        }
        let should_req = {
            let mut r = self.relay.lock().unwrap_or_else(|e| e.into_inner());
            if !r.want_viewer.contains(account_id) {
                false
            } else if r
                .last_global_open_req
                .map(|t| t.elapsed() < RELAY_GLOBAL_OPEN_GAP)
                .unwrap_or(false)
            {
                false
            } else if r
                .relay_pending_at
                .get(account_id)
                .map(|t| t.elapsed() < RELAY_REQ_COOLDOWN)
                .unwrap_or(false)
            {
                false
            } else {
                let now = Instant::now();
                r.reconnecting_until.remove(account_id);
                r.relay_pending_at.insert(account_id.to_string(), now);
                r.last_global_open_req = Some(now);
                true
            }
        };
        if should_req {
            let _ = self.hub.send_to(account_id, "open_live_relay", None);
        }
    }

    /// Spawn zero-disconnect `game\nro-client.exe --relay` attached to an active `nro-swarm` session
    /// across Tab 1, Win DT, or Auto Học Skill.
    pub fn open_live_relay_viewer(self: &Arc<Self>, account_id: &str, relay_port: u16) {
        if relay_port == 0 || !self.shards.is_account_active(account_id) || !self.wants_viewer(account_id) {
            return;
        }
        if self.viewers.focus_or_show(account_id) {
            return;
        }
        let cfg = self.store.get_settings();
        let Some((mut acc, prof, title)) = self.resolve_relay_account_and_title(account_id, cfg.privacy_mode) else {
            return;
        };
        let Some(server) = self.store.get_server_by_id(&acc.server_id) else {
            return;
        };
        let uname = acc.username.clone();
        acc.password.clear();
        acc.password_enc.clear();
        let cspec = ClientLaunchSpec {
            account: acc,
            server,
            profile: prof,
            proxy_str: "home".to_string(),
            proxy_type: "direct".to_string(),
            hub_port: 0,
            relay_port,
            clan_join_mode: String::new(),
            window_title: title,
            privacy_mode: cfg.privacy_mode,
            eco_mode: "grid".to_string(),
        };
        let mgr_weak = Arc::downgrade(self);
        let on_closed = Arc::new(move |aid: String, pid: u32, clean_exit: bool| {
            if let Some(m) = mgr_weak.upgrade() {
                if m.shards.is_account_active(&aid) {
                    if clean_exit {
                        m.handle_relay_detached(&aid);
                    } else {
                        m.handle_relay_timeout(&aid);
                    }
                } else {
                    m.handle_client_window_exit(&aid, pid, clean_exit);
                }
            }
        });
        match self.viewers.open_client(&cspec, cfg.window_width, cfg.window_height, on_closed) {
            Ok(pid) => {
                if !self.shards.is_account_active(account_id) || !self.wants_viewer(account_id) {
                    self.viewers.close_viewer(account_id);
                    return;
                }
                self.set_zone_headless_flag(account_id, false, false);
                self.add_log(
                    "INFO",
                    &uname,
                    &format!("👁 Đã mở cửa sổ 30 FPS (0ms ngắt mạng · PID={} · relay :{})", pid, relay_port),
                );
                if cfg.auto_arrange_grid {
                    self.request_debounced_arrange(true, false, 350);
                }
                self.notify_ui();
            }
            Err(e) => {
                self.relay
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .relay_pending_at
                    .remove(account_id);
                self.add_log("ERROR", &uname, &format!("Mở cửa sổ xem lỗi: {}", e));
            }
        }
    }

    /// Invoked when `nro-swarm` reports `relay_timeout` (viewer failed to attach before timeout)
    /// or `nro-client.exe` crashed before showing a window. Preserves `want_viewer=true` so the
    /// next telemetry tick cleanly retries opening the window instead of silently flipping to headless!
    pub fn handle_relay_timeout(&self, account_id: &str) {
        self.viewers.close_viewer(account_id);
        let mut r = self.relay.lock().unwrap_or_else(|e| e.into_inner());
        r.relay_pending_at.remove(account_id);
        drop(r);
        self.auto_arrange_if_enabled(true);
        self.notify_ui();
    }

    /// Invoked when user closes the relay viewer (`X`) OR `nro-swarm` reports `relay_detached`.
    /// Preserves `want_viewer=true` ONLY when `nro-swarm` is mid-reconnect (`relay_reconnecting`).
    pub fn handle_relay_detached(&self, account_id: &str) {
        let (reconnecting, had_want) = {
            let mut r = self.relay.lock().unwrap_or_else(|e| e.into_inner());
            r.relay_pending_at.remove(account_id);
            let is_recon = r
                .reconnecting_until
                .get(account_id)
                .map(|&until| Instant::now() < until)
                .unwrap_or(false);
            if is_recon {
                (true, false)
            } else {
                r.reconnecting_until.remove(account_id);
                let had = r.want_viewer.remove(account_id);
                (false, had)
            }
        };
        if reconnecting {
            self.auto_arrange_if_enabled(true);
            self.notify_ui();
            return;
        }
        if matches!(zone_of(account_id), ZoneKind::Tab1) {
            let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if st.desired_running.contains(account_id) {
                st.launch_mode_override.insert(account_id.to_string(), "headless".into());
            }
        }
        self.set_zone_headless_flag(account_id, true, true);
        if had_want && self.shards.is_account_active(account_id) {
            let uname = self.lookup_username_any_zone(account_id);
            self.add_log("INFO", &uname, "👻 Đã đóng cửa sổ xem — acc vẫn chạy ẩn (0ms ngắt mạng)");
        }
        self.auto_arrange_if_enabled(true);
        self.notify_ui();
    }

    /// Synchronous 0ms two-way mode switch (`Hiện <-> Ẩn`) for an account ALREADY active in `nro-swarm`.
    /// Returns `true` if handled on an active swarm session, `false` if not active in swarm yet.
    pub fn switch_active_swarm_mode(&self, account_id: &str, visible: bool) -> bool {
        if !self.shards.is_account_active(account_id) {
            return false;
        }
        if visible {
            self.set_want_viewer(account_id, true);
            if matches!(zone_of(account_id), ZoneKind::Tab1) {
                self.state
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .launch_mode_override
                    .insert(account_id.to_string(), "visible".into());
            }
            self.set_zone_headless_flag(account_id, false, false);
            if self.viewers.focus_or_show(account_id) {
                self.notify_ui();
                return true;
            }
            if self.is_swarm_in_world_any_zone(account_id) {
                {
                    let mut r = self.relay.lock().unwrap_or_else(|e| e.into_inner());
                    r.relay_pending_at.insert(account_id.to_string(), Instant::now());
                }
                let _ = self.hub.send_to(account_id, "open_live_relay", None);
            }
            self.notify_ui();
            return true;
        }
        self.set_want_viewer(account_id, false);
        if matches!(zone_of(account_id), ZoneKind::Tab1) {
            self.state
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .launch_mode_override
                .insert(account_id.to_string(), "headless".into());
        }
        let closed = self.viewers.close_viewer(account_id);
        self.set_zone_headless_flag(account_id, true, true);
        if closed {
            let uname = self.lookup_username_any_zone(account_id);
            self.add_log("INFO", &uname, "👻 Chuyển sang chạy ẩn (0ms ngắt mạng, giữ nguyên phiên)");
            self.auto_arrange_if_enabled(true);
        }
        self.notify_ui();
        true
    }

    /// Instant 0ms two-way mode switch (`Hiện <-> Ẩn`) for any account across Tab 1, Win DT, Skill Tool.
    /// If the account is currently stopped, launches it directly in the requested mode.
    pub async fn switch_account_mode(self: &Arc<Self>, account_id: &str, visible: bool) -> Result<(), String> {
        if self.switch_active_swarm_mode(account_id, visible) {
            return Ok(());
        }

        // Not active in Swarm yet -> start in requested mode for the owning zone
        let id_vec = vec![account_id.to_string()];
        match zone_of(account_id) {
            ZoneKind::WinDt => { let _ = self.start_windt_accounts(&id_vec, visible).await; }
            ZoneKind::Skill => self.start_skill_accounts(&id_vec, visible).await,
            ZoneKind::Tab1 => {
                if visible {
                    self.start_visible(&id_vec).await;
                } else {
                    self.start_headless(&id_vec).await;
                }
            }
        }
        Ok(())
    }

    pub async fn switch_accounts_mode(self: &Arc<Self>, ids: &[String], visible: bool) {
        for id in ids {
            let _ = self.switch_account_mode(id, visible).await;
        }
    }

    fn resolve_relay_account_and_title(&self, account_id: &str, privacy: bool) -> Option<(Account, FarmProfile, String)> {
        match zone_of(account_id) {
            ZoneKind::WinDt => {
                let acc = self.store.get_windt_account_by_id(account_id)?;
                let sv_name = self.store.get_server_by_id(&acc.server_id).map(|s| s.name).unwrap_or_else(|| acc.server_id.clone());
                let prof = self.build_windt_farm_profile_for_account(&acc);
                let title = self.build_windt_window_title(&acc, &sv_name, privacy, false);
                Some((acc, prof, title))
            }
            ZoneKind::Skill => {
                let acc = self.store.get_skill_account_by_id(account_id)?;
                let sv_name = self.store.get_server_by_id(&acc.server_id).map(|s| s.name).unwrap_or_else(|| acc.server_id.clone());
                let prof = self.store.get_skill_config().to_farm_profile();
                let title = self.build_skill_window_title(&acc, &sv_name, privacy, false);
                Some((acc, prof, title))
            }
            ZoneKind::Tab1 => {
                let acc = self.store.get_account_by_id(account_id)?;
                let sv_name = self.store.get_server_by_id(&acc.server_id).map(|s| s.name).unwrap_or_else(|| acc.server_id.clone());
                let prof = self.store.get_profile_by_id(&acc.profile_id).unwrap_or_default();
                let title = self.build_window_title(&acc, &sv_name, privacy);
                Some((acc, prof, title))
            }
        }
    }

    fn lookup_username_any_zone(&self, account_id: &str) -> String {
        match zone_of(account_id) {
            ZoneKind::WinDt => self.store.get_windt_account_by_id(account_id).map(|a| a.username),
            ZoneKind::Skill => self.store.get_skill_account_by_id(account_id).map(|a| a.username),
            ZoneKind::Tab1 => self.store.get_account_by_id(account_id).map(|a| a.username),
        }
        .unwrap_or_else(|| account_id.to_string())
    }

    fn set_zone_headless_flag(&self, account_id: &str, headless: bool, clear_hwnd: bool) {
        match zone_of(account_id) {
            ZoneKind::Tab1 => {
                if let Some(rt) = self.state.lock().unwrap_or_else(|e| e.into_inner()).runtimes.get_mut(account_id) {
                    rt.headless = headless;
                    if clear_hwnd { rt.hwnd = 0; }
                }
            }
            ZoneKind::WinDt => {
                if let Some(rt) = self.windt_state.lock().unwrap_or_else(|e| e.into_inner()).runtimes.get_mut(account_id) {
                    rt.headless = headless;
                    if clear_hwnd { rt.hwnd = 0; }
                }
            }
            ZoneKind::Skill => {
                if let Some(rt) = self.skill_state.lock().unwrap_or_else(|e| e.into_inner()).runtimes.get_mut(account_id) {
                    rt.headless = headless;
                    if clear_hwnd { rt.hwnd = 0; }
                }
            }
        }
    }
}
