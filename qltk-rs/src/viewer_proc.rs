//! Manages full Pure Rust NRO v250 interactive client processes (`game\nro-client.exe`)
//! launched via `--stdin-launch` (0 secrets on CLI) for "Mở Có Hình" and "Soi Tab".
//! Mutually exclusive per-account with headless `game\nro-swarm.exe` to prevent double-login.

use std::collections::HashMap;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

use crate::model::{Account, FarmProfile, ServerConfig};
use crate::proxy::format_proxy_uri;
use crate::win32::util;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone)]
pub struct ClientLaunchSpec {
    pub account: Account,
    pub server: ServerConfig,
    pub profile: FarmProfile,
    pub proxy_str: String,
    pub proxy_type: String,
    pub hub_port: u16,
    pub relay_port: u16,
    pub clan_join_mode: String,
    pub window_title: String,
    pub privacy_mode: bool,
    pub eco_mode: String,
}

#[derive(Clone)]
pub struct ViewerWindowInfo {
    pub pid: u32,
    pub hwnd: usize,
    pub hidden: bool,
    pub open_seq: u64,
    pub group_rank: u8,
    pub stt: usize,
}

/// Extract deterministic `(group_rank, stt)` from window title so windows always auto-arrange
/// strictly in ascending STT order (`1, 2, 3, ..., 10, 11, ...`), Tab 1 first then WinDT then Skill.
pub fn parse_window_sort_key(title: &str) -> (u8, usize) {
    let group_rank = if title.contains("WinDT") {
        1
    } else if title.contains("Skill") {
        2
    } else {
        0
    };
    let digits: String = title.trim_start().chars().take_while(|c| c.is_ascii_digit()).collect();
    let stt = digits.parse::<usize>().unwrap_or(usize::MAX);
    (group_rank, stt)
}

pub struct ViewerManager {
    base_dir: PathBuf,
    inner: Arc<Mutex<ViewerInner>>,
    on_hwnd_ready: Arc<Mutex<Option<Arc<dyn Fn() + Send + Sync>>>>,
}

struct ViewerInner {
    next_seq: u64,
    windows: HashMap<String, ViewerWindowInfo>,
    last_arranged_hwnds: Vec<usize>,
}

impl ViewerManager {
    pub fn new(base_dir: PathBuf) -> Self {
        Self {
            base_dir,
            inner: Arc::new(Mutex::new(ViewerInner {
                next_seq: 1,
                windows: HashMap::new(),
                last_arranged_hwnds: Vec::new(),
            })),
            on_hwnd_ready: Arc::new(Mutex::new(None)),
        }
    }

    pub fn set_on_hwnd_ready(&self, cb: Arc<dyn Fn() + Send + Sync>) {
        *self.on_hwnd_ready.lock().unwrap_or_else(|e| e.into_inner()) = Some(cb);
    }

    pub fn resolve_client_exe(&self) -> (PathBuf, PathBuf) {
        let exe = self.base_dir.join("game").join("nro-client.exe");
        let assets = self.base_dir.join("game").join("assets");
        (exe, assets)
    }

    pub fn is_open(&self, account_id: &str) -> bool {
        let g = self.inner.lock().unwrap();
        g.windows
            .get(account_id)
            .map(|w| util::is_process_alive(w.pid))
            .unwrap_or(false)
    }

    pub fn get_pid(&self, account_id: &str) -> u32 {
        let mut g = self.inner.lock().unwrap();
        if let Some(w) = g.windows.get(account_id) {
            if util::is_process_alive(w.pid) {
                return w.pid;
            }
            g.windows.remove(account_id);
        }
        0
    }

    pub fn is_client_pid(&self, account_id: &str, pid: u32) -> bool {
        if pid == 0 {
            return false;
        }
        let g = self.inner.lock().unwrap();
        g.windows
            .get(account_id)
            .map(|w| w.pid == pid)
            .unwrap_or(false)
    }

    pub fn get_hwnd(&self, account_id: &str) -> usize {
        let (pid, cur_hwnd) = {
            let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            match g.windows.get(account_id) {
                Some(w) => (w.pid, w.hwnd),
                None => return 0,
            }
        };
        if !util::is_process_alive(pid) {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if g.windows.get(account_id).map(|w| w.pid) == Some(pid) {
                g.windows.remove(account_id);
            }
            return 0;
        }
        if cur_hwnd != 0 && util::is_valid_window(cur_hwnd) {
            return cur_hwnd;
        }
        let found = util::find_any_main_window_by_pid(pid);
        if found != 0 {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(w) = g.windows.get_mut(account_id) {
                if w.pid == pid {
                    w.hwnd = found;
                }
            }
        }
        found
    }

    /// Spawn a real interactive full Pure Rust NRO v250 client (`game\nro-client.exe`)
    /// passing credentials and full profile config exclusively through STDIN (`--stdin-launch`).
    /// `on_closed(account_id, pid, clean_exit)` is invoked ONLY when the process exits on its own
    /// (not when terminated by `close_viewer` / `close_all`).
    pub fn open_client(
        &self,
        spec: &ClientLaunchSpec,
        width: i32,
        height: i32,
        on_closed: Arc<dyn Fn(String, u32, bool) + Send + Sync>,
    ) -> Result<u32, String> {
        let account_id = spec.account.id.as_str();
        // Reuse existing live client window if already open
        {
            let mut g = self.inner.lock().unwrap();
            if let Some(w) = g.windows.get_mut(account_id) {
                if util::is_process_alive(w.pid) {
                    if w.hwnd == 0 || !util::is_valid_window(w.hwnd) {
                        w.hwnd = util::find_any_main_window_by_pid(w.pid);
                    }
                    w.hidden = false;
                    if w.hwnd != 0 {
                        util::set_window_title(w.hwnd, &spec.window_title);
                        util::focus_window(w.hwnd);
                    }
                    return Ok(w.pid);
                } else {
                    g.windows.remove(account_id);
                }
            }
        }

        let (exe, assets) = self.resolve_client_exe();
        if !exe.is_file() {
            return Err(format!("không tìm thấy file game {}", exe.display()));
        }

        let zone_mode = if spec.account.zone_mode.is_empty() || spec.account.zone_mode == "profile" {
            spec.profile.zone_strategy.clone()
        } else {
            spec.account.zone_mode.clone()
        };
        let zone_id = if spec.account.zone_mode.is_empty() || spec.account.zone_mode == "profile" {
            spec.profile.fixed_zone_id
        } else {
            spec.account.zone_id
        };

        let payload = serde_json::json!({
            "account_id": spec.account.id,
            "username": spec.account.username,
            "password": spec.account.password,
            "server_id": spec.server.id,
            "server_name": spec.server.name,
            "host": spec.server.host,
            "port": spec.server.port,
            "proxy": format_proxy_uri(&spec.proxy_str, &spec.proxy_type),
            "hub_port": spec.hub_port,
            "relay_port": spec.relay_port,
            "window_title": spec.window_title,
            "map_id": spec.account.map_id,
            "zone_mode": zone_mode,
            "zone_id": zone_id,
            "preferred_gender": spec.account.preferred_gender,
            "auto_reg": spec.account.pending_reg,
            "is_guest_user": spec.account.is_guest_user,
            "target_task_override": spec.account.target_task_override,
            "target_power_override": spec.account.target_power_override,
            "account_role": spec.account.account_role,
            "assigned_clan_id": spec.account.assigned_clan_id,
            "assigned_clan_name": spec.account.assigned_clan_name,
            "clan_join_mode": spec.clan_join_mode,
            "privacy_mode": spec.privacy_mode,
            "eco_mode": spec.eco_mode,
            "profile": spec.profile,
        });
        let payload_json = serde_json::to_string(&payload).map_err(|e| e.to_string())?;

        // Honor user's exact configured window size (160x120..2560x1440 — e.g. 180x120 grid tabs).
        let w_clamped = width.clamp(160, 2560);
        let h_clamped = height.clamp(120, 1440);
        let eco = if spec.eco_mode.trim().is_empty() {
            "full"
        } else {
            spec.eco_mode.trim()
        };

        let mut cmd = Command::new(&exe);
        cmd.args([
            "--stdin-launch",
            "--assets",
            &assets.to_string_lossy(),
            "--width",
            &w_clamped.to_string(),
            "--height",
            &h_clamped.to_string(),
            "--eco",
            eco,
        ])
        .current_dir(exe.parent().unwrap_or(&self.base_dir))
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
        #[cfg(windows)]
        {
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("mở nro-client.exe lỗi: {}", e))?;

        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(payload_json.as_bytes());
            let _ = stdin.write_all(b"\n");
            let _ = stdin.flush();
            // Drop closes STDIN immediately so `nro-client.exe` completes `read_to_string`.
        }

        let pid = child.id();
        let (group_rank, stt) = parse_window_sort_key(&spec.window_title);
        {
            let mut g = self.inner.lock().unwrap();
            let seq = g.next_seq;
            g.next_seq += 1;
            g.windows.insert(
                account_id.to_string(),
                ViewerWindowInfo {
                    pid,
                    hwnd: 0,
                    hidden: false,
                    open_seq: seq,
                    group_rank,
                    stt,
                },
            );
        }

        let inner_c = self.inner.clone();
        let ready_cb_slot = self.on_hwnd_ready.clone();
        let aid = account_id.to_string();
        let title_owned = spec.window_title.clone();
        std::thread::spawn(move || {
            for _ in 0..250 {
                let h = util::find_any_main_window_by_pid(pid);
                if h != 0 {
                    util::set_window_title(h, &title_owned);
                    let mut updated = false;
                    {
                        let mut g = inner_c.lock().unwrap_or_else(|e| e.into_inner());
                        if let Some(w) = g.windows.get_mut(&aid) {
                            if w.pid == pid {
                                w.hwnd = h;
                                updated = true;
                            }
                        }
                    }
                    if updated {
                        let cb = ready_cb_slot.lock().unwrap_or_else(|e| e.into_inner()).clone();
                        if let Some(cb) = cb {
                            cb();
                        }
                    }
                    break;
                }
                if !util::is_process_alive(pid) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            let clean_exit = child
                .wait()
                .map(|st| st.success())
                .unwrap_or(false);
            let removed = {
                let mut g = inner_c.lock().unwrap();
                if g.windows.get(&aid).map(|w| w.pid) == Some(pid) {
                    g.windows.remove(&aid)
                } else {
                    None
                }
            };
            if removed.is_some() {
                (on_closed)(aid, pid, clean_exit);
            }
        });

        Ok(pid)
    }

    pub fn close_viewer(&self, account_id: &str) -> bool {
        let pid = {
            let mut g = self.inner.lock().unwrap();
            g.windows.remove(account_id).map(|w| w.pid)
        };
        if let Some(pid) = pid {
            util::kill_process(pid);
            true
        } else {
            false
        }
    }

    pub fn close_all(&self) {
        let pids: Vec<u32> = {
            let mut g = self.inner.lock().unwrap();
            g.windows.drain().map(|(_, w)| w.pid).collect()
        };
        for pid in pids {
            util::kill_process(pid);
        }
    }

    pub fn set_title(&self, account_id: &str, title: &str) {
        let (group_rank, stt) = parse_window_sort_key(title);
        {
            let mut g = self.inner.lock().unwrap();
            if let Some(w) = g.windows.get_mut(account_id) {
                w.group_rank = group_rank;
                w.stt = stt;
            }
        }
        let h = self.get_hwnd(account_id);
        if h != 0 {
            util::set_window_title(h, title);
        }
    }

    pub fn toggle_hidden(&self, account_id: &str) -> Option<bool> {
        let mut g = self.inner.lock().unwrap();
        let w = g.windows.get_mut(account_id)?;
        if !util::is_process_alive(w.pid) {
            g.windows.remove(account_id);
            return None;
        }
        if w.hwnd == 0 || !util::is_valid_window(w.hwnd) {
            w.hwnd = util::find_any_main_window_by_pid(w.pid);
        }
        w.hidden = !w.hidden;
        if w.hwnd != 0 {
            if w.hidden {
                util::hide_window(w.hwnd);
            } else {
                util::show_and_raise_window(w.hwnd);
            }
        }
        Some(w.hidden)
    }

    pub fn focus_or_show(&self, account_id: &str) -> bool {
        let mut g = self.inner.lock().unwrap();
        if let Some(w) = g.windows.get_mut(account_id) {
            if !util::is_process_alive(w.pid) {
                g.windows.remove(account_id);
                return false;
            }
            if w.hwnd == 0 || !util::is_valid_window(w.hwnd) {
                w.hwnd = util::find_any_main_window_by_pid(w.pid);
            }
            w.hidden = false;
            if w.hwnd != 0 {
                util::focus_window(w.hwnd);
                return true;
            }
        }
        false
    }

    pub fn resize_all(&self, width: i32, height: i32) {
        let w = width.clamp(160, 2560);
        let h = height.clamp(120, 1440);
        let hwnds = self.visible_hwnds_ordered();
        for hwnd in hwnds {
            util::resize_window_hwnd(hwnd, w, h);
        }
    }

    pub fn visible_hwnds_ordered(&self) -> Vec<usize> {
        // Snapshot under lock, then run Win32 PID/HWND resolution OUTSIDE the mutex
        // so EnumWindows never blocks telemetry/watchdog callers of is_open()/get_hwnd().
        let snap: Vec<(String, u32, usize, bool, u8, usize, u64)> = {
            let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.windows
                .iter()
                .map(|(aid, w)| (aid.clone(), w.pid, w.hwnd, w.hidden, w.group_rank, w.stt, w.open_seq))
                .collect()
        };
        let mut entries: Vec<(u8, usize, u64, usize)> = Vec::new();
        let mut dead: Vec<(String, u32)> = Vec::new();
        let mut discovered: Vec<(String, u32, usize)> = Vec::new();
        for (aid, pid, mut hwnd, hidden, group_rank, stt, open_seq) in snap {
            if !util::is_process_alive(pid) {
                dead.push((aid, pid));
                continue;
            }
            if hidden {
                continue;
            }
            if hwnd == 0 || !util::is_valid_window(hwnd) {
                hwnd = util::find_any_main_window_by_pid(pid);
                if hwnd != 0 {
                    discovered.push((aid, pid, hwnd));
                }
            }
            if hwnd != 0 {
                entries.push((group_rank, stt, open_seq, hwnd));
            }
        }
        if !dead.is_empty() || !discovered.is_empty() {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            for (aid, pid) in dead {
                if g.windows.get(&aid).map(|w| w.pid) == Some(pid) {
                    g.windows.remove(&aid);
                }
            }
            for (aid, pid, hwnd) in discovered {
                if let Some(w) = g.windows.get_mut(&aid) {
                    if w.pid == pid {
                        w.hwnd = hwnd;
                    }
                }
            }
        }
        entries.sort_by_key(|(grp, stt, seq, _)| (*grp, *stt, *seq));
        entries.into_iter().map(|(_, _, _, h)| h).collect()
    }

    pub fn take_hwnds_if_layout_changed(&self, force: bool) -> Option<Vec<usize>> {
        let hwnds = self.visible_hwnds_ordered();
        let mut g = self.inner.lock().unwrap();
        if !force && g.last_arranged_hwnds == hwnds {
            return None;
        }
        g.last_arranged_hwnds = hwnds.clone();
        if hwnds.is_empty() {
            return None;
        }
        Some(hwnds)
    }
}
