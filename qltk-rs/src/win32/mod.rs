pub mod dashboard;
pub mod tray;
pub mod util;

use std::ffi::c_void;

pub fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn from_wide_buf(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

#[repr(C)]
#[derive(Debug, Default, Clone, Copy)]
pub struct RECT {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[repr(C)]
#[derive(Debug, Default, Clone, Copy)]
pub struct POINT {
    pub x: i32,
    pub y: i32,
}

#[repr(C)]
#[derive(Debug, Default, Clone, Copy)]
pub struct MSG {
    pub hwnd: isize,
    pub message: u32,
    pub wparam: usize,
    pub lparam: isize,
    pub time: u32,
    pub pt: POINT,
}

#[repr(C)]
pub struct WNDCLASSEXW {
    pub cb_size: u32,
    pub style: u32,
    pub lpfn_wnd_proc: Option<unsafe extern "system" fn(isize, u32, usize, isize) -> isize>,
    pub cb_cls_extra: i32,
    pub cb_wnd_extra: i32,
    pub h_instance: isize,
    pub h_icon: isize,
    pub h_cursor: isize,
    pub hbr_background: isize,
    pub lpsz_menu_name: *const u16,
    pub lpsz_class_name: *const u16,
    pub h_icon_sm: isize,
}

#[repr(C)]
pub struct PROCESS_MEMORY_COUNTERS {
    pub cb: u32,
    pub page_fault_count: u32,
    pub peak_working_set_size: usize,
    pub working_set_size: usize,
    pub quota_peak_paged_pool_usage: usize,
    pub quota_paged_pool_usage: usize,
    pub quota_peak_non_paged_pool_usage: usize,
    pub quota_non_paged_pool_usage: usize,
    pub pagefile_usage: usize,
    pub peak_pagefile_usage: usize,
}

#[repr(C)]
pub struct INITCOMMONCONTROLSEX {
    pub dw_size: u32,
    pub dw_icc: u32,
}

#[repr(C)]
pub struct LVCOLUMNW {
    pub mask: u32,
    pub fmt: i32,
    pub cx: i32,
    pub psz_text: *mut u16,
    pub cch_text_max: i32,
    pub i_sub_item: i32,
    pub i_image: i32,
    pub i_order: i32,
    pub cx_min: i32,
    pub cx_default: i32,
    pub cx_ideal: i32,
}

#[repr(C)]
pub struct LVITEMW {
    pub mask: u32,
    pub i_item: i32,
    pub i_sub_item: i32,
    pub state: u32,
    pub state_mask: u32,
    pub psz_text: *mut u16,
    pub cch_text_max: i32,
    pub i_image: i32,
    pub l_param: isize,
    pub i_indent: i32,
    pub i_group_id: i32,
    pub c_columns: u32,
    pub pu_columns: *mut u32,
    pub pi_col_fmt: *mut i32,
    pub i_group: i32,
}

#[repr(C)]
pub struct NMHDR {
    pub hwnd_from: isize,
    pub id_from: usize,
    pub code: u32,
}

#[repr(C)]
pub struct NOTIFYICONDATAW {
    pub cb_size: u32,
    pub hwnd: isize,
    pub u_id: u32,
    pub u_flags: u32,
    pub u_callback_message: u32,
    pub h_icon: isize,
    pub sz_tip: [u16; 128],
    pub dw_state: u32,
    pub dw_state_mask: u32,
    pub sz_info: [u16; 256],
    pub u_version: u32,
    pub sz_info_title: [u16; 64],
    pub dw_info_flags: u32,
    pub guid_item: [u8; 16],
    pub h_balloon_icon: isize,
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    pub fn CreateMutexW(lp_attr: *const c_void, b_initial_owner: i32, lp_name: *const u16) -> isize;
    pub fn CloseHandle(h: isize) -> i32;
    pub fn GetLastError() -> u32;
    pub fn GetModuleHandleW(lp_module_name: *const u16) -> isize;
    pub fn GetCurrentProcess() -> isize;
    pub fn GetCurrentThreadId() -> u32;
    pub fn OpenProcess(dw_desired_access: u32, b_inherit: i32, dw_pid: u32) -> isize;
    pub fn GetExitCodeProcess(h_process: isize, lp_exit_code: *mut u32) -> i32;
    pub fn TerminateProcess(h_process: isize, u_exit_code: u32) -> i32;
}

#[cfg(windows)]
#[link(name = "psapi")]
extern "system" {
    pub fn GetProcessMemoryInfo(h_process: isize, ppsmem_counters: *mut PROCESS_MEMORY_COUNTERS, cb: u32) -> i32;
    pub fn EmptyWorkingSet(h_process: isize) -> i32;
}

#[cfg(windows)]
#[link(name = "comctl32")]
extern "system" {
    pub fn InitCommonControlsEx(picce: *const INITCOMMONCONTROLSEX) -> i32;
}

#[cfg(windows)]
#[link(name = "shell32")]
extern "system" {
    pub fn Shell_NotifyIconW(dw_message: u32, lp_data: *const NOTIFYICONDATAW) -> i32;
}

#[cfg(windows)]
#[link(name = "gdi32")]
extern "system" {
    pub fn CreateFontW(
        c_height: i32, c_width: i32, c_escapement: i32, c_orientation: i32, c_weight: i32,
        b_italic: u32, b_underline: u32, b_strike_out: u32, i_char_set: u32,
        i_out_precision: u32, i_clip_precision: u32, i_quality: u32, i_pitch_and_family: u32,
        psz_face_name: *const u16,
    ) -> isize;
    pub fn DeleteObject(ho: isize) -> i32;
    pub fn GetDeviceCaps(hdc: isize, index: i32) -> i32;
}

#[cfg(windows)]
#[link(name = "user32")]
extern "system" {
    pub fn RegisterClassExW(lpwcx: *const WNDCLASSEXW) -> u16;
    pub fn CreateWindowExW(
        dw_ex_style: u32, lp_class_name: *const u16, lp_window_name: *const u16,
        dw_style: u32, x: i32, y: i32, n_width: i32, n_height: i32,
        hwnd_parent: isize, h_menu: isize, h_instance: isize, lp_param: *const c_void,
    ) -> isize;
    pub fn DefWindowProcW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize;
    pub fn GetMessageW(lp_msg: *mut MSG, hwnd: isize, min: u32, max: u32) -> i32;
    pub fn TranslateMessage(lp_msg: *const MSG) -> i32;
    pub fn DispatchMessageW(lp_msg: *const MSG) -> isize;
    pub fn PostQuitMessage(n_exit_code: i32);
    pub fn DestroyWindow(hwnd: isize) -> i32;
    pub fn PostMessageW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> i32;
    pub fn SendMessageW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize;
    pub fn SetTimer(hwnd: isize, id: usize, elapse_ms: u32, func: *const c_void) -> usize;
    pub fn KillTimer(hwnd: isize, id: usize) -> i32;
    pub fn GetClientRect(hwnd: isize, lp_rect: *mut RECT) -> i32;
    pub fn GetWindowRect(hwnd: isize, lp_rect: *mut RECT) -> i32;
    pub fn AdjustWindowRect(lp_rect: *mut RECT, dw_style: u32, b_menu: i32) -> i32;
    pub fn MoveWindow(hwnd: isize, x: i32, y: i32, w: i32, h: i32, repaint: i32) -> i32;
    pub fn SetWindowPos(hwnd: isize, insert_after: isize, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
    pub fn ShowWindow(hwnd: isize, n_cmd_show: i32) -> i32;
    pub fn IsWindow(hwnd: isize) -> i32;
    pub fn IsWindowVisible(hwnd: isize) -> i32;
    pub fn IsIconic(hwnd: isize) -> i32;
    pub fn IsHungAppWindow(hwnd: isize) -> i32;
    pub fn SetWindowTextW(hwnd: isize, lp_string: *const u16) -> i32;
    pub fn GetWindowTextW(hwnd: isize, lp_string: *mut u16, n_max_count: i32) -> i32;
    pub fn GetClassNameW(hwnd: isize, lp_class_name: *mut u16, n_max_count: i32) -> i32;
    pub fn EnumWindows(lp_enum_func: unsafe extern "system" fn(isize, isize) -> i32, lparam: isize) -> i32;
    pub fn GetWindowThreadProcessId(hwnd: isize, lpdw_pid: *mut u32) -> u32;
    pub fn GetForegroundWindow() -> isize;
    pub fn SetForegroundWindow(hwnd: isize) -> i32;
    pub fn AttachThreadInput(id_attach: u32, id_attach_to: u32, f_attach: i32) -> i32;
    pub fn SystemParametersInfoW(ui_action: u32, ui_param: u32, pv_param: *mut c_void, f_win_ini: u32) -> i32;
    pub fn CreatePopupMenu() -> isize;
    pub fn AppendMenuW(h_menu: isize, u_flags: u32, u_id_new_item: usize, lp_new_item: *const u16) -> i32;
    pub fn TrackPopupMenu(h_menu: isize, u_flags: u32, x: i32, y: i32, n_reserved: i32, hwnd: isize, prc_rect: *const RECT) -> i32;
    pub fn DestroyMenu(h_menu: isize) -> i32;
    pub fn GetCursorPos(lp_point: *mut POINT) -> i32;
    pub fn LoadImageW(h_inst: isize, name: *const u16, img_type: u32, cx: i32, cy: i32, fu_load: u32) -> isize;
    pub fn LoadIconW(h_inst: isize, lp_icon_name: *const u16) -> isize;
    pub fn LoadCursorW(h_inst: isize, lp_cursor_name: *const u16) -> isize;
    pub fn GetDC(hwnd: isize) -> isize;
    pub fn ReleaseDC(hwnd: isize, hdc: isize) -> i32;
    pub fn MessageBoxW(hwnd: isize, text: *const u16, caption: *const u16, u_type: u32) -> i32;
}
