//! Pure Win32 System Tray Icon + Context Menu (`Shell_NotifyIconW`, Win2012R2 -> Win11).

use std::cell::RefCell;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::Arc;

use super::*;

const WM_NULL: u32 = 0x0000;
const WM_DESTROY: u32 = 0x0002;
const WM_CLOSE: u32 = 0x0010;
const WM_COMMAND: u32 = 0x0111;
const WM_USER: u32 = 0x0400;
const WM_TRAY_CALLBACK: u32 = WM_USER + 1;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_LBUTTONDBLCLK: u32 = 0x0203;
const WM_RBUTTONUP: u32 = 0x0205;

const NIM_ADD: u32 = 0x0000_0000;
const NIM_DELETE: u32 = 0x0000_0002;
const NIF_MESSAGE: u32 = 0x0000_0001;
const NIF_ICON: u32 = 0x0000_0002;
const NIF_TIP: u32 = 0x0000_0004;

const MF_STRING: u32 = 0x0000_0000;
const MF_SEPARATOR: u32 = 0x0000_0800;
const TPM_BOTTOMALIGN: u32 = 0x0020;
const TPM_LEFTALIGN: u32 = 0x0000;

const IMAGE_ICON: u32 = 1;
const LR_LOADFROMFILE: u32 = 0x0000_0010;
const IDI_APPLICATION: usize = 32512;

const CMD_TRAY_OPEN_UI: usize = 1001;
const CMD_TRAY_STOP_ALL: usize = 1002;
const CMD_TRAY_QUIT: usize = 1003;
const CMD_TRAY_OPEN_WEB: usize = 1004;
const CMD_TRAY_CHECK_UPDATE: usize = 1005;

pub struct TrayCallbacks {
    pub tooltip: String,
    pub open_ui_label: String,
    pub icon_path: String,
    pub on_open_ui: Arc<dyn Fn() + Send + Sync>,
    pub on_open_web_ui: Option<Arc<dyn Fn() + Send + Sync>>,
    pub on_check_update: Option<Arc<dyn Fn() + Send + Sync>>,
    pub on_stop_all: Arc<dyn Fn() + Send + Sync>,
    pub on_quit: Arc<dyn Fn() + Send + Sync>,
}

static TRAY_HWND: AtomicIsize = AtomicIsize::new(0);

pub fn request_tray_quit() {
    #[cfg(windows)]
    {
        let h = TRAY_HWND.load(Ordering::SeqCst);
        if h != 0 {
            unsafe {
                PostMessageW(h, WM_CLOSE, 0, 0);
            }
        }
    }
}

#[cfg(windows)]
thread_local! {
    static TRAY_CB: RefCell<Option<TrayCallbacks>> = const { RefCell::new(None) };
}

#[cfg(windows)]
unsafe fn append_menu_text(menu: isize, id: usize, text: &str) {
    let w = to_wide_null(text);
    AppendMenuW(menu, MF_STRING, id, w.as_ptr());
}

#[cfg(windows)]
unsafe fn show_tray_popup_menu(hwnd: isize) {
    let menu = CreatePopupMenu();
    if menu == 0 {
        return;
    }
    let (open_label, has_web, has_upd) = TRAY_CB.with(|cell| {
        if let Some(cb) = cell.borrow().as_ref() {
            let lbl = if cb.open_ui_label.is_empty() {
                "Mở bảng QLTK".to_string()
            } else {
                cb.open_ui_label.clone()
            };
            (lbl, cb.on_open_web_ui.is_some(), cb.on_check_update.is_some())
        } else {
            ("Mở bảng QLTK".to_string(), false, false)
        }
    });
    append_menu_text(menu, CMD_TRAY_OPEN_UI, &open_label);
    if has_web {
        append_menu_text(
            menu,
            CMD_TRAY_OPEN_WEB,
            "Mở Web Cài Đặt (Profile / Thêm Acc / Bang)",
        );
    }
    if has_upd {
        append_menu_text(menu, CMD_TRAY_CHECK_UPDATE, "Kiểm tra cập nhật (update.exe)");
    }
    append_menu_text(menu, CMD_TRAY_STOP_ALL, "Dừng toàn bộ tab game");
    AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
    append_menu_text(menu, CMD_TRAY_QUIT, "Thoát hoàn toàn");

    let mut pt = POINT::default();
    GetCursorPos(&mut pt);
    SetForegroundWindow(hwnd);
    TrackPopupMenu(
        menu,
        TPM_BOTTOMALIGN | TPM_LEFTALIGN,
        pt.x,
        pt.y,
        0,
        hwnd,
        std::ptr::null(),
    );
    PostMessageW(hwnd, WM_NULL, 0, 0);
    DestroyMenu(menu);
}

#[cfg(windows)]
unsafe extern "system" fn tray_wnd_proc(
    hwnd: isize,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    match msg {
        WM_TRAY_CALLBACK => {
            let ev = (lparam as u32) & 0xFFFF;
            if ev == WM_LBUTTONDBLCLK || ev == WM_LBUTTONUP {
                let f_opt = TRAY_CB.with(|c| c.borrow().as_ref().map(|cb| cb.on_open_ui.clone()));
                if let Some(f) = f_opt {
                    std::thread::spawn(move || f());
                }
            } else if ev == WM_RBUTTONUP {
                show_tray_popup_menu(hwnd);
            }
            return 0;
        }
        WM_COMMAND => {
            let id = wparam & 0xFFFF;
            match id {
                CMD_TRAY_OPEN_UI => {
                    let f_opt = TRAY_CB.with(|c| c.borrow().as_ref().map(|cb| cb.on_open_ui.clone()));
                    if let Some(f) = f_opt {
                        std::thread::spawn(move || f());
                    }
                }
                CMD_TRAY_OPEN_WEB => {
                    let f_opt = TRAY_CB.with(|c| {
                        c.borrow()
                            .as_ref()
                            .and_then(|cb| cb.on_open_web_ui.clone())
                    });
                    if let Some(f) = f_opt {
                        std::thread::spawn(move || f());
                    }
                }
                CMD_TRAY_CHECK_UPDATE => {
                    let f_opt = TRAY_CB.with(|c| {
                        c.borrow()
                            .as_ref()
                            .and_then(|cb| cb.on_check_update.clone())
                    });
                    if let Some(f) = f_opt {
                        std::thread::spawn(move || f());
                    }
                }
                CMD_TRAY_STOP_ALL => {
                    let f_opt = TRAY_CB.with(|c| c.borrow().as_ref().map(|cb| cb.on_stop_all.clone()));
                    if let Some(f) = f_opt {
                        std::thread::spawn(move || f());
                    }
                }
                CMD_TRAY_QUIT => {
                    PostMessageW(hwnd, WM_CLOSE, 0, 0);
                }
                _ => {}
            }
            return 0;
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            return 0;
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

pub fn run_tray_loop(cb: TrayCallbacks) {
    #[cfg(windows)]
    unsafe {
        let icon_path = cb.icon_path.clone();
        let tooltip = if cb.tooltip.is_empty() {
            "Auto Up SM (24/7)".to_string()
        } else {
            cb.tooltip.clone()
        };
        let on_quit = cb.on_quit.clone();
        TRAY_CB.with(|c| *c.borrow_mut() = Some(cb));

        let h_inst = GetModuleHandleW(std::ptr::null());
        let cls_name = to_wide_null("ModXHTeamAutoUpSM_TrayWnd");

        let wc = WNDCLASSEXW {
            cb_size: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfn_wnd_proc: Some(tray_wnd_proc),
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: h_inst,
            h_icon: 0,
            h_cursor: 0,
            hbr_background: 0,
            lpsz_menu_name: std::ptr::null(),
            lpsz_class_name: cls_name.as_ptr(),
            h_icon_sm: 0,
        };
        RegisterClassExW(&wc);

        let hwnd = CreateWindowExW(
            0,
            cls_name.as_ptr(),
            cls_name.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            h_inst,
            std::ptr::null(),
        );
        if hwnd == 0 {
            on_quit();
            return;
        }
        TRAY_HWND.store(hwnd, Ordering::SeqCst);

        let mut h_icon = 0isize;
        if !icon_path.is_empty() {
            let p = to_wide_null(&icon_path);
            h_icon = LoadImageW(0, p.as_ptr(), IMAGE_ICON, 16, 16, LR_LOADFROMFILE);
        }
        if h_icon == 0 {
            h_icon = LoadIconW(0, IDI_APPLICATION as *const u16);
        }

        let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
        nid.cb_size = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hwnd = hwnd;
        nid.u_id = 1;
        nid.u_flags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        nid.u_callback_message = WM_TRAY_CALLBACK;
        nid.h_icon = h_icon;
        let tip_w: Vec<u16> = tooltip.encode_utf16().collect();
        let copy_len = tip_w.len().min(nid.sz_tip.len() - 1);
        nid.sz_tip[..copy_len].copy_from_slice(&tip_w[..copy_len]);
        Shell_NotifyIconW(NIM_ADD, &nid);

        let mut m = MSG::default();
        while GetMessageW(&mut m, 0, 0, 0) > 0 {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }

        Shell_NotifyIconW(NIM_DELETE, &nid);
        TRAY_HWND.store(0, Ordering::SeqCst);
        TRAY_CB.with(|c| *c.borrow_mut() = None);
        on_quit();
    }
    #[cfg(not(windows))]
    {
        (cb.on_quit)();
    }
}
