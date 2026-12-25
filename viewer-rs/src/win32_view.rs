//! Pure Win32 GDI 30 FPS Host Window (`NroViewer_HostClass`) powered by `nro-render::Win32DibPresenter`.
//! Matches `nro-rust-client-dev` smoothness spec: `timeBeginPeriod(1)` + `PeekMessageW(PM_REMOVE)` +
//! `Instant`-paced 33ms fixed-step tick + direct `present_hwnd` + `MsgWaitForMultipleObjectsEx(QS_ALLINPUT)`.
//! Zero DirectX, zero OpenGL, zero .NET — pure Win Server 2012 R2 -> Win 11 `msvcrt.dll` ABI.

use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::Arc;
use std::time::{Duration, Instant};

use nro_modkit::EcoMode;
use nro_render::Win32DibPresenter;

use crate::state_sync::ViewerRenderer;
use crate::wire::{ViewerModel, ViewerWire};

fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct RECT {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct POINT {
    x: i32,
    y: i32,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct MSG {
    hwnd: isize,
    message: u32,
    wparam: usize,
    lparam: isize,
    time: u32,
    pt: POINT,
}

#[repr(C)]
struct WNDCLASSEXW {
    cb_size: u32,
    style: u32,
    lpfn_wnd_proc: Option<unsafe extern "system" fn(isize, u32, usize, isize) -> isize>,
    cb_cls_extra: i32,
    cb_wnd_extra: i32,
    h_instance: isize,
    h_icon: isize,
    h_cursor: isize,
    hbr_background: isize,
    lpsz_menu_name: *const u16,
    lpsz_class_name: *const u16,
    h_icon_sm: isize,
}

#[repr(C)]
#[derive(Default)]
struct PAINTSTRUCT {
    hdc: isize,
    f_erase: i32,
    rc_paint: RECT,
    f_restore: i32,
    f_inc_update: i32,
    rgb_reserved: [u8; 32],
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> isize;
}

#[cfg(windows)]
#[link(name = "winmm")]
extern "system" {
    fn timeBeginPeriod(period: u32) -> u32;
    fn timeEndPeriod(period: u32) -> u32;
}

#[cfg(windows)]
#[link(name = "user32")]
extern "system" {
    fn RegisterClassExW(lpwcx: *const WNDCLASSEXW) -> u16;
    fn CreateWindowExW(
        dw_ex_style: u32, lp_class_name: *const u16, lp_window_name: *const u16,
        dw_style: u32, x: i32, y: i32, n_width: i32, n_height: i32,
        hwnd_parent: isize, h_menu: isize, h_instance: isize, lp_param: *const c_void,
    ) -> isize;
    fn DefWindowProcW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn PeekMessageW(lp_msg: *mut MSG, hwnd: isize, min: u32, max: u32, remove: u32) -> i32;
    fn MsgWaitForMultipleObjectsEx(
        count: u32, handles: *const isize, milliseconds: u32, wake_mask: u32, flags: u32,
    ) -> u32;
    fn TranslateMessage(lp_msg: *const MSG) -> i32;
    fn DispatchMessageW(lp_msg: *const MSG) -> isize;
    fn PostQuitMessage(code: i32);
    fn DestroyWindow(hwnd: isize) -> i32;
    fn ShowWindow(hwnd: isize, n_cmd_show: i32) -> i32;
    fn UpdateWindow(hwnd: isize) -> i32;
    fn GetClientRect(hwnd: isize, rc: *mut RECT) -> i32;
    fn BeginPaint(hwnd: isize, ps: *mut PAINTSTRUCT) -> isize;
    fn EndPaint(hwnd: isize, ps: *const PAINTSTRUCT) -> i32;
    fn LoadCursorW(h_inst: isize, name: *const u16) -> isize;
    fn AdjustWindowRect(rc: *mut RECT, style: u32, menu: i32) -> i32;
}

const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
const WM_DESTROY: u32 = 0x0002;
const WM_SIZE: u32 = 0x0005;
const WM_PAINT: u32 = 0x000F;
const WM_CLOSE: u32 = 0x0010;
const WM_QUIT: u32 = 0x0012;
const WM_ERASEBKGND: u32 = 0x0014;
const WM_KEYDOWN: u32 = 0x0100;
const WM_LBUTTONDOWN: u32 = 0x0201;
const PM_REMOVE: u32 = 0x0001;
const QS_ALLINPUT: u32 = 0x04FF;
const SW_SHOW: i32 = 5;
const IDC_ARROW: usize = 32512;
const VK_SPACE: usize = 0x20;
const VK_H: usize = 0x48;
const VK_F1: usize = 0x70;
const VK_F2: usize = 0x71;
const VK_F3: usize = 0x72;
const VK_F4: usize = 0x73;

struct HostState {
    hwnd: isize,
    width: i32,
    height: i32,
    renderer: ViewerRenderer,
    presenter: Win32DibPresenter,
    wire: Option<Arc<ViewerWire>>,
    offline_model: ViewerModel,
    painted_any: bool,
    quit: bool,
    perf_log: bool,
    perf_window_start: Instant,
    perf_frames: u32,
    perf_render_us_sum: u64,
}

thread_local! {
    static HOST: RefCell<Option<HostState>> = const { RefCell::new(None) };
}

impl HostState {
    fn tick_and_present(&mut self) {
        let t0 = Instant::now();
        if let Some(ref w) = self.wire {
            if let Ok(mut g) = w.model.lock() {
                self.renderer.sync_and_render(&mut g, Some(w.as_ref()));
            }
        } else {
            self.renderer.sync_and_render(&mut self.offline_model, None);
        }
        let frame = self.renderer.pipeline.frame();
        if self.presenter.copy_from_frame(frame)
            && self.presenter.present_hwnd(self.hwnd, self.width, self.height)
        {
            self.painted_any = true;
        }
        let elapsed_us = t0.elapsed().as_micros() as u64;
        self.perf_frames = self.perf_frames.saturating_add(1);
        self.perf_render_us_sum = self.perf_render_us_sum.saturating_add(elapsed_us);

        if self.perf_log && self.perf_window_start.elapsed() >= Duration::from_secs(2) {
            let secs = self.perf_window_start.elapsed().as_secs_f64().max(0.001);
            let fps = (self.perf_frames as f64) / secs;
            let avg_ms = (self.perf_render_us_sum as f64) / (self.perf_frames.max(1) as f64) / 1000.0;
            println!(
                "[VIEWER_PERF] fps={:.1} avg_ms={:.2} size={}x{} zoom={} eco={:?}",
                fps,
                avg_ms,
                self.width,
                self.height,
                self.renderer.zoom,
                self.renderer.eco.mode
            );
            self.perf_frames = 0;
            self.perf_render_us_sum = 0;
            self.perf_window_start = Instant::now();
        }
    }

    fn handle_click(&mut self, x: i32, y: i32) {
        let Some(ref wire) = self.wire else { return };
        // 1. Check bottom interactive NPC menu buttons first
        for &(x0, y0, x1, y1, idx) in &self.renderer.menu_rects {
            if x >= x0 && x <= x1 && y >= y0 && y <= y1 {
                let npc_id = wire
                    .model
                    .lock()
                    .ok()
                    .and_then(|g| g.frame.as_ref().map(|f| f.menu_npc_id))
                    .unwrap_or(-1);
                if npc_id >= 0 {
                    wire.send_cmd(
                        "viewer_menu",
                        Some(serde_json::json!({ "npc_id": npc_id, "select": idx })),
                    );
                }
                return;
            }
        }
        // 2. Ignore clicks on top-left HUD bar
        if y < 52 && x < 210 {
            return;
        }
        // 3. Click on NPC -> open menu; otherwise move character
        let (wx, wy) = self.renderer.screen_to_world(x, y);
        let clicked_npc = wire.model.lock().ok().and_then(|g| {
            g.frame.as_ref().and_then(|f| {
                f.npcs
                    .iter()
                    .find(|n| (n.x as i32 - wx).abs() <= 22 && (n.y as i32 - 18 - wy).abs() <= 28)
                    .map(|n| n.id)
            })
        });
        if let Some(nid) = clicked_npc {
            wire.send_cmd("viewer_click_npc", Some(serde_json::json!({ "npc_id": nid })));
        } else {
            wire.send_cmd(
                "viewer_click_move",
                Some(serde_json::json!({ "x": wx.max(24), "y": wy.max(24) })),
            );
        }
    }

    fn handle_key(&mut self, vk: usize) {
        match vk {
            VK_F1 => self.apply_eco(EcoMode::Full, "full"),
            VK_F2 => self.apply_eco(EcoMode::Lite, "lite"),
            VK_F3 => self.apply_eco(EcoMode::Grid, "grid"),
            VK_F4 => self.apply_eco(EcoMode::Blackout, "blackout"),
            VK_H => self.renderer.toggle_mod_hud(),
            VK_SPACE => {
                if let Some(ref wire) = self.wire {
                    let paused = wire
                        .model
                        .lock()
                        .ok()
                        .and_then(|g| g.frame.as_ref().map(|f| f.paused))
                        .unwrap_or(false);
                    wire.send_cmd(if paused { "resume" } else { "pause" }, None);
                }
            }
            _ => {}
        }
    }

    fn apply_eco(&mut self, mode: EcoMode, label: &str) {
        self.renderer.set_eco_mode(mode);
        if let Some(ref wire) = self.wire {
            if let Ok(mut g) = wire.model.lock() {
                g.eco_override = Some(label.to_string());
            }
            wire.send_cmd("set_eco_mode", Some(serde_json::json!({ "mode": label })));
        }
    }
}

unsafe extern "system" fn wnd_proc(hwnd: isize, msg: u32, wp: usize, lp: isize) -> isize {
    match msg {
        WM_ERASEBKGND => 1,
        WM_SIZE => {
            let mut rc = RECT::default();
            GetClientRect(hwnd, &mut rc);
            let w = (rc.right - rc.left).max(240);
            let h = (rc.bottom - rc.top).max(160);
            HOST.with(|cell| {
                if let Some(st) = cell.borrow_mut().as_mut() {
                    if w != st.width || h != st.height {
                        st.width = w;
                        st.height = h;
                        st.renderer.resize(w, h);
                        st.presenter.ensure_size(w, h);
                    }
                }
            });
            0
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            HOST.with(|cell| {
                if let Some(st) = cell.borrow_mut().as_mut() {
                    if st.presenter.is_ready() {
                        let _ = st.presenter.present_hdc(hdc, st.width, st.height);
                    }
                }
            });
            EndPaint(hwnd, &ps);
            0
        }
        WM_LBUTTONDOWN => {
            let x = (lp & 0xFFFF) as i16 as i32;
            let y = ((lp >> 16) & 0xFFFF) as i16 as i32;
            HOST.with(|cell| {
                if let Some(st) = cell.borrow_mut().as_mut() {
                    st.handle_click(x, y);
                }
            });
            0
        }
        WM_KEYDOWN => {
            HOST.with(|cell| {
                if let Some(st) = cell.borrow_mut().as_mut() {
                    st.handle_key(wp);
                }
            });
            0
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            HOST.with(|cell| {
                if let Some(st) = cell.borrow_mut().as_mut() {
                    st.quit = true;
                    if let Some(ref w) = st.wire {
                        w.stop();
                    }
                    st.presenter.destroy();
                }
            });
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

pub fn run_viewer_window(
    title: &str,
    width: i32,
    height: i32,
    wire: Option<Arc<ViewerWire>>,
    renderer: ViewerRenderer,
    smoke_ms: Option<u64>,
) -> bool {
    let w = width.clamp(240, 1920);
    let h = height.clamp(160, 1080);
    let perf_log = std::env::var("NRO_PERF_LOG").ok().as_deref() == Some("1");

    unsafe {
        timeBeginPeriod(1);
        let hinst = GetModuleHandleW(std::ptr::null());
        let cls_name = to_wide_null("NroViewer_HostClass");
        let wc = WNDCLASSEXW {
            cb_size: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0x0003, // CS_HREDRAW | CS_VREDRAW
            lpfn_wnd_proc: Some(wnd_proc),
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: hinst,
            h_icon: 0,
            h_cursor: LoadCursorW(0, IDC_ARROW as *const u16),
            hbr_background: 0,
            lpsz_menu_name: std::ptr::null(),
            lpsz_class_name: cls_name.as_ptr(),
            h_icon_sm: 0,
        };
        RegisterClassExW(&wc);

        let mut rc = RECT { left: 0, top: 0, right: w, bottom: h };
        AdjustWindowRect(&mut rc, WS_OVERLAPPEDWINDOW, 0);
        let title_w = to_wide_null(title);
        let hwnd = CreateWindowExW(
            0,
            cls_name.as_ptr(),
            title_w.as_ptr(),
            WS_OVERLAPPEDWINDOW,
            0x8000_0000u32 as i32,
            0x8000_0000u32 as i32,
            rc.right - rc.left,
            rc.bottom - rc.top,
            0,
            0,
            hinst,
            std::ptr::null(),
        );
        if hwnd == 0 {
            timeEndPeriod(1);
            return false;
        }

        let presenter = Win32DibPresenter::with_size(w, h);
        HOST.with(|cell| {
            *cell.borrow_mut() = Some(HostState {
                hwnd,
                width: w,
                height: h,
                renderer,
                presenter,
                wire,
                offline_model: ViewerModel::default(),
                painted_any: false,
                quit: false,
                perf_log,
                perf_window_start: Instant::now(),
                perf_frames: 0,
                perf_render_us_sum: 0,
            });
        });

        ShowWindow(hwnd, SW_SHOW);
        UpdateWindow(hwnd);

        // Smooth 30 FPS fixed-step Win32 loop (33ms cadence, zero busy-spin)
        const FRAME_STEP: Duration = Duration::from_millis(33);
        let start_at = Instant::now();
        let mut next_frame = Instant::now();
        let mut msg = MSG::default();

        loop {
            let mut got_quit = false;
            while PeekMessageW(&mut msg, 0, 0, 0, PM_REMOVE) != 0 {
                if msg.message == WM_QUIT {
                    got_quit = true;
                    break;
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if got_quit {
                break;
            }
            if let Some(ms) = smoke_ms {
                if start_at.elapsed() >= Duration::from_millis(ms) {
                    DestroyWindow(hwnd);
                    continue;
                }
            }

            let now = Instant::now();
            if now >= next_frame {
                HOST.with(|cell| {
                    if let Some(st) = cell.borrow_mut().as_mut() {
                        if !st.quit {
                            st.tick_and_present();
                        }
                    }
                });
                next_frame = now + FRAME_STEP;
            }

            let wait_ms = next_frame
                .saturating_duration_since(Instant::now())
                .as_millis()
                .min(33) as u32;
            if wait_ms > 0 {
                MsgWaitForMultipleObjectsEx(0, std::ptr::null(), wait_ms, QS_ALLINPUT, 0);
            }
        }

        let painted = HOST.with(|cell| {
            let p = cell.borrow().as_ref().map(|s| s.painted_any).unwrap_or(false);
            *cell.borrow_mut() = None;
            p
        });
        timeEndPeriod(1);
        painted
    }
}
