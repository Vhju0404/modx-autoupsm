//! Tracks pure-Rust Live 2D Viewer processes (`game\nro-viewer.exe`) opened for
//! "Mở Có Hình" or "Soi Tab", enabling instant Headless <-> Visible switching with ZERO relog!

use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::win32::util;

#[derive(Clone)]
pub struct ViewerWindowInfo {
    pub pid: u32,
    pub hwnd: usize,
    pub is_peek: bool,
    pub hidden: bool,
    pub open_seq: u64,
}

pub struct ViewerManager {
    base_dir: PathBuf,
    inner: Arc<Mutex<ViewerInner>>,
}

struct ViewerInner {
    next_seq: u64,
    windows: HashMap<String, ViewerWindowInfo>,
}

impl ViewerManager {
    pub fn new(base_dir: PathBuf) -> Self {
        Self {
            base_dir,
            inner: Arc::new(Mutex::new(ViewerInner {
                next_seq: 1,
                windows: HashMap::new(),
            })),
        }
    }

    pub fn resolve_viewer_exe(&self) -> (PathBuf, PathBuf) {
        let exe = self.base_dir.join("game").join("nro-viewer.exe");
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

    pub fn get_hwnd(&self, account_id: &str) -> usize {
        let mut g = self.inner.lock().unwrap();
        if let Some(w) = g.windows.get_mut(account_id) {
            if !util::is_process_alive(w.pid) {
                g.windows.remove(account_id);
                return 0;
            }
            if w.hwnd == 0 || !util::is_valid_window(w.hwnd) {
                w.hwnd = util::find_any_main_window_by_pid(w.pid);
            }
            return w.hwnd;
        }
        0
    }

    pub fn open_viewer(
        &self,
        account_id: &str,
        title: &str,
        hub_port: u16,
        width: i32,
        height: i32,
        eco_mode: &str,
        is_peek: bool,
        on_closed: Arc<dyn Fn(String, bool) + Send + Sync>,
    ) -> Result<u32, String> {
        // Reuse existing live viewer window if already open
        {
            let mut g = self.inner.lock().unwrap();
            if let Some(w) = g.windows.get_mut(account_id) {
                if util::is_process_alive(w.pid) {
                    if w.hwnd == 0 || !util::is_valid_window(w.hwnd) {
                        w.hwnd = util::find_any_main_window_by_pid(w.pid);
                    }
                    w.hidden = false;
                    if w.hwnd != 0 {
                        util::set_window_title(w.hwnd, title);
                        util::focus_window(w.hwnd);
                    }
                    return Ok(w.pid);
                } else {
                    g.windows.remove(account_id);
                }
            }
        }

        let (exe, assets) = self.resolve_viewer_exe();
        if !exe.is_file() {
            return Err(format!("không tìm thấy {}", exe.display()));
        }

        let w_clamped = width.clamp(240, 1280);
        let h_clamped = height.clamp(160, 768);
        let mut child = Command::new(&exe)
            .args([
                "--account-id", account_id,
                "--hub-port", &hub_port.to_string(),
                "--title", title,
                "--assets", &assets.to_string_lossy(),
                "--width", &w_clamped.to_string(),
                "--height", &h_clamped.to_string(),
                "--eco", eco_mode,
            ])
            .current_dir(exe.parent().unwrap_or(&self.base_dir))
            .spawn()
            .map_err(|e| format!("mở nro-viewer.exe lỗi: {}", e))?;

        let pid = child.id();
        {
            let mut g = self.inner.lock().unwrap();
            let seq = g.next_seq;
            g.next_seq += 1;
            g.windows.insert(
                account_id.to_string(),
                ViewerWindowInfo {
                    pid,
                    hwnd: 0,
                    is_peek,
                    hidden: false,
                    open_seq: seq,
                },
            );
        }

        let inner_c = self.inner.clone();
        let aid = account_id.to_string();
        let title_owned = title.to_string();
        std::thread::spawn(move || {
            // Discover HWND shortly after spawn
            for _ in 0..40 {
                let h = util::find_any_main_window_by_pid(pid);
                if h != 0 {
                    util::set_window_title(h, &title_owned);
                    let mut g = inner_c.lock().unwrap();
                    if let Some(w) = g.windows.get_mut(&aid) {
                        if w.pid == pid {
                            w.hwnd = h;
                        }
                    }
                    break;
                }
                if !util::is_process_alive(pid) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(80));
            }
            let _ = child.wait();
            let removed = {
                let mut g = inner_c.lock().unwrap();
                if g.windows.get(&aid).map(|w| w.pid) == Some(pid) {
                    g.windows.remove(&aid)
                } else {
                    None
                }
            };
            if let Some(info) = removed {
                (on_closed)(aid, info.is_peek);
            }
        });

        Ok(pid)
    }

    pub fn close_viewer(&self, account_id: &str) {
        let pid = {
            let mut g = self.inner.lock().unwrap();
            g.windows.remove(account_id).map(|w| w.pid)
        };
        if let Some(pid) = pid {
            util::kill_process(pid);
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
        let w = width.clamp(160, 1280);
        let h = height.clamp(120, 768);
        let hwnds = self.visible_hwnds_ordered();
        for hwnd in hwnds {
            util::resize_window_hwnd(hwnd, w, h);
        }
    }

    pub fn visible_hwnds_ordered(&self) -> Vec<usize> {
        let mut g = self.inner.lock().unwrap();
        let mut entries: Vec<(u64, usize)> = Vec::new();
        let mut dead = Vec::new();
        for (aid, w) in g.windows.iter_mut() {
            if !util::is_process_alive(w.pid) {
                dead.push(aid.clone());
                continue;
            }
            if w.hidden {
                continue;
            }
            if w.hwnd == 0 || !util::is_valid_window(w.hwnd) {
                w.hwnd = util::find_any_main_window_by_pid(w.pid);
            }
            if w.hwnd != 0 {
                entries.push((w.open_seq, w.hwnd));
            }
        }
        for d in dead {
            g.windows.remove(&d);
        }
        entries.sort_by_key(|(seq, _)| *seq);
        entries.into_iter().map(|(_, h)| h).collect()
    }
}
