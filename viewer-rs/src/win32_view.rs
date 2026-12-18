//! Pure Win32 GDI DIB Window (`NroViewer_HostClass`, `CreateDIBSection` + `BitBlt` + `DrawTextW`).
//! Zero DirectX, zero OpenGL, zero .NET — runs identically on Windows Server 2012 R2 -> Windows 11.

use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::atomic::Ordering;
use std::sync::Arc;

use crate::assets::AssetCache;
use crate::renderer::{render_viewer, CameraState, FrameBuffer, TextLabel};
use crate::wire::ViewerWire;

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
struct PAINTSTRUCT {
    hdc: isize,
    f_erase: i32,
    rc_paint: RECT,
    f_restore: i32,
    f_inc_update: i32,
    rgb_reserved: [u8; 32],
}

#[repr(C)]
struct BITMAPINFOHEADER {
    bi_size: u32,
    bi_width: i32,
    bi_height: i32,
    bi_planes: u16,
    bi_bit_count: u16,
    bi_compression: u32,
    bi_size_image: u32,
    bi_x_pels_per_meter: i32,
    bi_y_pels_per_meter: i32,
    bi_clr_used: u32,
    bi_clr_important: u32,
}

#[repr(C)]
struct BITMAPINFO {
    bmi_header: BITMAPINFOHEADER,
    bmi_colors: [u32; 1],
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> isize;
}

#[cfg(windows)]
#[link(name = "gdi32")]
extern "system" {
    fn CreateCompatibleDC(hdc: isize) -> isize;
    fn DeleteDC(hdc: isize) -> i32;
    fn CreateDIBSection(
        hdc: isize,
        pbmi: *const BITMAPINFO,
        usage: u32,
        ppv_bits: *mut *mut c_void,
        h_section: isize,
        offset: u32,
    ) -> isize;
    fn SelectObject(hdc: isize, h: isize) -> isize;
    fn DeleteObject(h: isize) -> i32;
    fn BitBlt(
        hdc_dest: isize,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        hdc_src: isize,
        x1: i32,
        y1: i32,
        rop: u32,
    ) -> i32;
    fn CreateFontW(
        c_height: i32, c_width: i32, c_escapement: i32, c_orientation: i32, c_weight: i32,
        b_italic: u32, b_underline: u32, b_strike_out: u32, i_char_set: u32,
        i_out_precision: u32, i_clip_precision: u32, i_quality: u32, i_pitch_and_family: u32,
        psz_face_name: *const u16,
    ) -> isize;
    fn SetBkMode(hdc: isize, mode: i32) -> i32;
    fn SetTextColor(hdc: isize, color: u32) -> u32;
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
    fn GetMessageW(lp_msg: *mut MSG, hwnd: isize, min: u32, max: u32) -> i32;
    fn TranslateMessage(lp_msg: *const MSG) -> i32;
    fn DispatchMessageW(lp_msg: *const MSG) -> isize;
    fn PostQuitMessage(code: i32);
    fn DestroyWindow(hwnd: isize) -> i32;
    fn ShowWindow(hwnd: isize, n_cmd_show: i32) -> i32;
    fn UpdateWindow(hwnd: isize) -> i32;
    fn SetTimer(hwnd: isize, id: usize, elapse_ms: u32, func: *const c_void) -> usize;
    fn KillTimer(hwnd: isize, id: usize) -> i32;
    fn GetClientRect(hwnd: isize, rc: *mut RECT) -> i32;
    fn InvalidateRect(hwnd: isize, rc: *const RECT, erase: i32) -> i32;
    fn BeginPaint(hwnd: isize, ps: *mut PAINTSTRUCT) -> isize;
    fn EndPaint(hwnd: isize, ps: *const PAINTSTRUCT) -> i32;
    fn DrawTextW(hdc: isize, lpch_text: *const u16, cch_text: i32, lprc: *mut RECT, format: u32) -> i32;
    fn LoadCursorW(h_inst: isize, name: *const u16) -> isize;
    fn LoadIconW(h_inst: isize, name: *const u16) -> isize;
    fn AdjustWindowRect(rc: *mut RECT, style: u32, menu: i32) -> i32;
}

const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
const SW_SHOW: i32 = 5;
const IDC_ARROW: usize = 32512;
const IDI_APPLICATION: usize = 32512;
const WM_DESTROY: u32 = 0x0002;
const WM_SIZE: u32 = 0x0005;
const WM_PAINT: u32 = 0x000F;
const WM_CLOSE: u32 = 0x0010;
const WM_ERASEBKGND: u32 = 0x0014;
const WM_KEYDOWN: u32 = 0x0100;
const WM_TIMER: u32 = 0x0113;
const WM_LBUTTONDOWN: u32 = 0x0201;
const SRCCOPY: u32 = 0x00CC_0020;
const DIB_RGB_COLORS: u32 = 0;
const BI_RGB: u32 = 0;
const TRANSPARENT: i32 = 1;
const DT_SINGLELINE: u32 = 0x0020;
const DT_NOPREFIX: u32 = 0x0800;
const DT_CENTER: u32 = 0x0001;
const DT_LEFT: u32 = 0x0000;
const DT_END_ELLIPSIS: u32 = 0x8000;
const ID_FRAME_TIMER: usize = 1;

struct GdiSurface {
    mem_dc: isize,
    dib: isize,
    old_bmp: isize,
    bits: *mut u32,
    w: usize,
    h: usize,
}

impl GdiSurface {
    unsafe fn ensure(&mut self, w: usize, h: usize) {
        let w = w.max(1);
        let h = h.max(1);
        if self.mem_dc != 0 && self.w == w && self.h == h {
            return;
        }
        self.destroy();
        let dc = CreateCompatibleDC(0);
        if dc == 0 {
            return;
        }
        let bmi = BITMAPINFO {
            bmi_header: BITMAPINFOHEADER {
                bi_size: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                bi_width: w as i32,
                bi_height: -(h as i32), // top-down DIB
                bi_planes: 1,
                bi_bit_count: 32,
                bi_compression: BI_RGB,
                bi_size_image: 0,
                bi_x_pels_per_meter: 0,
                bi_y_pels_per_meter: 0,
                bi_clr_used: 0,
                bi_clr_important: 0,
            },
            bmi_colors: [0],
        };
        let mut raw_bits: *mut c_void = std::ptr::null_mut();
        let dib = CreateDIBSection(dc, &bmi, DIB_RGB_COLORS, &mut raw_bits, 0, 0);
        if dib == 0 || raw_bits.is_null() {
            DeleteDC(dc);
            return;
        }
        let old = SelectObject(dc, dib);
        self.mem_dc = dc;
        self.dib = dib;
        self.old_bmp = old;
        self.bits = raw_bits as *mut u32;
        self.w = w;
        self.h = h;
    }

    unsafe fn destroy(&mut self) {
        if self.mem_dc != 0 {
            if self.old_bmp != 0 {
                SelectObject(self.mem_dc, self.old_bmp);
                self.old_bmp = 0;
            }
            if self.dib != 0 {
                DeleteObject(self.dib);
                self.dib = 0;
            }
            DeleteDC(self.mem_dc);
            self.mem_dc = 0;
        }
        self.bits = std::ptr::null_mut();
        self.w = 0;
        self.h = 0;
    }
}

struct ViewState {
    wire: Arc<ViewerWire>,
    assets: AssetCache,
    fb: FrameBuffer,
    cam: CameraState,
    surf: GdiSurface,
    font_reg: isize,
    font_bold: isize,
    last_rendered_seq: u64,
    force_redraw: bool,
}

thread_local! {
    static VIEW_STATE: RefCell<Option<ViewState>> = const { RefCell::new(None) };
}

fn rgb_to_colorref(rgb: u32) -> u32 {
    let r = (rgb >> 16) & 0xFF;
    let g = (rgb >> 8) & 0xFF;
    let b = rgb & 0xFF;
    (b << 16) | (g << 8) | r
}

unsafe fn draw_labels(hdc: isize, font_reg: isize, font_bold: isize, labels: &[TextLabel]) {
    SetBkMode(hdc, TRANSPARENT);
    let mut prev_font = 0isize;
    for l in labels {
        let want_font = if l.bold { font_bold } else { font_reg };
        if want_font != 0 && want_font != prev_font {
            SelectObject(hdc, want_font);
            prev_font = want_font;
        }
        let wtext = to_wide_null(&l.text);
        let len = (wtext.len().saturating_sub(1)) as i32;
        let fmt = DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS | if l.center { DT_CENTER } else { DT_LEFT };

        // Subtle 1px drop shadow for readability over bright NRO tiles
        let mut r_sh = RECT {
            left: l.x + 1,
            top: l.y + 1,
            right: l.x + l.w + 1,
            bottom: l.y + l.h + 1,
        };
        SetTextColor(hdc, 0x0000_0000);
        DrawTextW(hdc, wtext.as_ptr(), len, &mut r_sh, fmt);

        let mut r_fg = RECT {
            left: l.x,
            top: l.y,
            right: l.x + l.w,
            bottom: l.y + l.h,
        };
        SetTextColor(hdc, rgb_to_colorref(l.color));
        DrawTextW(hdc, wtext.as_ptr(), len, &mut r_fg, fmt);
    }
}

unsafe extern "system" fn viewer_wnd_proc(
    hwnd: isize,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    match msg {
        WM_ERASEBKGND => return 1,
        WM_SIZE => {
            VIEW_STATE.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(st) = guard.as_mut() {
                        st.force_redraw = true;
                    }
                }
            });
            InvalidateRect(hwnd, std::ptr::null(), 0);
            return 0;
        }
        WM_TIMER => {
            if wparam == ID_FRAME_TIMER {
                let need = VIEW_STATE.with(|cell| {
                    let Ok(guard) = cell.try_borrow() else { return false };
                    let Some(st) = guard.as_ref() else { return false };
                    let cur = st.wire.seq.load(Ordering::Relaxed);
                    let has_floats = st
                        .wire
                        .model
                        .lock()
                        .map(|m| !m.dmg_floats.is_empty())
                        .unwrap_or(false);
                    st.force_redraw || cur != st.last_rendered_seq || has_floats
                });
                if need {
                    InvalidateRect(hwnd, std::ptr::null(), 0);
                }
            }
            return 0;
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            if hdc != 0 {
                let mut rc = RECT::default();
                GetClientRect(hwnd, &mut rc);
                let cw = (rc.right - rc.left).max(1) as usize;
                let ch = (rc.bottom - rc.top).max(1) as usize;
                VIEW_STATE.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut() {
                        if let Some(st) = guard.as_mut() {
                            st.fb.resize(cw, ch);
                            st.surf.ensure(cw, ch);
                            let cur_seq = st.wire.seq.load(Ordering::Relaxed);
                            let labels = {
                                let model = st.wire.model.lock().unwrap();
                                render_viewer(&mut st.fb, &model, &mut st.assets, &mut st.cam)
                            };
                            st.last_rendered_seq = cur_seq;
                            st.force_redraw = false;

                            if !st.surf.bits.is_null() && st.surf.mem_dc != 0 {
                                let total = cw * ch;
                                std::ptr::copy_nonoverlapping(st.fb.pixels.as_ptr(), st.surf.bits, total);
                                draw_labels(st.surf.mem_dc, st.font_reg, st.font_bold, &labels);
                                BitBlt(hdc, 0, 0, cw as i32, ch as i32, st.surf.mem_dc, 0, 0, SRCCOPY);
                            }
                        }
                    }
                });
            }
            EndPaint(hwnd, &ps);
            return 0;
        }
        WM_LBUTTONDOWN => {
            let mx = (lparam & 0xFFFF) as i16 as i32;
            let my = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            VIEW_STATE.with(|cell| {
                if let Ok(guard) = cell.try_borrow() {
                    if let Some(st) = guard.as_ref() {
                        // 1. Check NPC menu clicks first
                        for &(rx, ry, rw, rh, idx) in &st.cam.menu_rects {
                            if mx >= rx && mx <= rx + rw && my >= ry && my <= ry + rh {
                                let npc_id = st
                                    .wire
                                    .model
                                    .lock()
                                    .ok()
                                    .and_then(|m| m.frame.as_ref().map(|f| f.menu_npc_id))
                                    .unwrap_or(-1);
                                st.wire.send_cmd(
                                    "viewer_menu",
                                    Some(serde_json::json!({ "npc_id": npc_id, "select": idx })),
                                );
                                return;
                            }
                        }
                        let wx = mx + st.cam.cam_x;
                        let wy = my + st.cam.cam_y;
                        // 2. Check NPC click hitbox
                        let hit_npc = st.wire.model.lock().ok().and_then(|m| {
                            let f = m.frame.as_ref()?;
                            for npc in &f.npcs {
                                if (npc.x as i32 - wx).abs() <= 22 && (npc.y as i32 - 14 - wy).abs() <= 28 {
                                    return Some(npc.id);
                                }
                            }
                            None
                        });
                        if let Some(npc_id) = hit_npc {
                            st.wire.send_cmd("viewer_click_npc", Some(serde_json::json!(npc_id)));
                        } else {
                            st.wire.send_cmd(
                                "viewer_click_move",
                                Some(serde_json::json!({ "x": wx, "y": wy })),
                            );
                        }
                    }
                }
            });
            return 0;
        }
        WM_KEYDOWN => {
            let vk = wparam as u32;
            VIEW_STATE.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(st) = guard.as_mut() {
                        match vk {
                            0x50 => {
                                let paused = st
                                    .wire
                                    .model
                                    .lock()
                                    .ok()
                                    .and_then(|m| m.frame.as_ref().map(|f| f.paused))
                                    .unwrap_or(false);
                                st.wire.send_cmd(if paused { "resume" } else { "pause" }, None);
                            }
                            0x45 => {
                                let next = {
                                    let mut m = st.wire.model.lock().unwrap();
                                    let cur = m
                                        .eco_override
                                        .as_deref()
                                        .or_else(|| m.frame.as_ref().map(|f| f.eco_mode.as_str()))
                                        .unwrap_or("lite");
                                    let nxt = match cur {
                                        "grid" => "blackout",
                                        "blackout" => "lite",
                                        _ => "grid",
                                    };
                                    m.eco_override = Some(nxt.to_string());
                                    nxt.to_string()
                                };
                                st.wire.send_cmd("set_eco_mode", Some(serde_json::json!(next)));
                                st.force_redraw = true;
                            }
                            0x46 => {
                                let flag = st
                                    .wire
                                    .model
                                    .lock()
                                    .ok()
                                    .and_then(|m| m.frame.as_ref().map(|f| f.c_flag))
                                    .unwrap_or(0);
                                let next_flag = if flag == 8 { 0 } else { 8 };
                                st.wire.send_cmd("set_flag", Some(serde_json::json!(next_flag)));
                            }
                            0x31..=0x39 => {
                                let sel = (vk - 0x31) as usize;
                                let info = st.wire.model.lock().ok().and_then(|m| {
                                    let f = m.frame.as_ref()?;
                                    if sel < f.menu_options.len() {
                                        Some(f.menu_npc_id)
                                    } else {
                                        None
                                    }
                                });
                                if let Some(npc_id) = info {
                                    st.wire.send_cmd(
                                        "viewer_menu",
                                        Some(serde_json::json!({ "npc_id": npc_id, "select": sel })),
                                    );
                                }
                            }
                            _ => {}
                        }
                    }
                }
            });
            return 0;
        }
        WM_CLOSE => {
            KillTimer(hwnd, ID_FRAME_TIMER);
            DestroyWindow(hwnd);
            return 0;
        }
        WM_DESTROY => {
            VIEW_STATE.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(st) = guard.as_mut() {
                        st.surf.destroy();
                        if st.font_reg != 0 {
                            DeleteObject(st.font_reg);
                            st.font_reg = 0;
                        }
                        if st.font_bold != 0 {
                            DeleteObject(st.font_bold);
                            st.font_bold = 0;
                        }
                        st.wire.stop();
                    }
                }
            });
            PostQuitMessage(0);
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

pub fn run_viewer_window(
    title: &str,
    width: i32,
    height: i32,
    wire: Arc<ViewerWire>,
    assets: AssetCache,
) {
    #[cfg(windows)]
    unsafe {
        let h_inst = GetModuleHandleW(std::ptr::null());
        let cls = to_wide_null("NroViewer_HostClass");
        let title_w = to_wide_null(title);

        let h_icon = {
            let ic = LoadIconW(h_inst, 1usize as *const u16);
            if ic != 0 {
                ic
            } else {
                LoadIconW(0, IDI_APPLICATION as *const u16)
            }
        };
        let h_cursor = LoadCursorW(0, IDC_ARROW as *const u16);

        let face = to_wide_null("Segoe UI");
        let font_reg = CreateFontW(-12, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr());
        let font_bold = CreateFontW(-12, 0, 0, 0, 700, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr());

        VIEW_STATE.with(|cell| {
            *cell.borrow_mut() = Some(ViewState {
                wire,
                assets,
                fb: FrameBuffer::new(width.max(1) as usize, height.max(1) as usize),
                cam: CameraState::default(),
                surf: GdiSurface {
                    mem_dc: 0,
                    dib: 0,
                    old_bmp: 0,
                    bits: std::ptr::null_mut(),
                    w: 0,
                    h: 0,
                },
                font_reg,
                font_bold,
                last_rendered_seq: 0,
                force_redraw: true,
            });
        });

        let wc = WNDCLASSEXW {
            cb_size: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfn_wnd_proc: Some(viewer_wnd_proc),
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: h_inst,
            h_icon,
            h_cursor,
            hbr_background: 0,
            lpsz_menu_name: std::ptr::null(),
            lpsz_class_name: cls.as_ptr(),
            h_icon_sm: h_icon,
        };
        RegisterClassExW(&wc);

        let mut rc = RECT {
            left: 0,
            top: 0,
            right: width.clamp(240, 1280),
            bottom: height.clamp(160, 768),
        };
        AdjustWindowRect(&mut rc, WS_OVERLAPPEDWINDOW, 0);
        let win_w = rc.right - rc.left;
        let win_h = rc.bottom - rc.top;

        let hwnd = CreateWindowExW(
            0,
            cls.as_ptr(),
            title_w.as_ptr(),
            WS_OVERLAPPEDWINDOW,
            120,
            90,
            win_w,
            win_h,
            0,
            0,
            h_inst,
            std::ptr::null(),
        );
        if hwnd == 0 {
            return;
        }
        SetTimer(hwnd, ID_FRAME_TIMER, 40, std::ptr::null()); // 25 FPS smooth
        ShowWindow(hwnd, SW_SHOW);
        UpdateWindow(hwnd);

        let mut m = MSG::default();
        while GetMessageW(&mut m, 0, 0, 0) > 0 {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }

        VIEW_STATE.with(|cell| {
            *cell.borrow_mut() = None;
        });
    }
    #[cfg(not(windows))]
    {
        let _ = (title, width, height, wire, assets);
    }
}
