use std::ffi::c_void;
use std::path::Path;
use std::process::Command;

use super::*;

pub const SW_HIDE: i32 = 0;
pub const SW_SHOWNOACTIVATE: i32 = 4;
pub const SW_SHOW: i32 = 5;
pub const SW_RESTORE: i32 = 9;
const SWP_NOSIZE: u32 = 0x0001;
const SWP_NOMOVE: u32 = 0x0002;
const SWP_NOACTIVATE: u32 = 0x0010;
const SWP_SHOWWINDOW: u32 = 0x0040;
const HWND_TOPMOST: isize = -1;
const HWND_NOTOPMOST: isize = -2;
const SPI_GETWORKAREA: u32 = 0x0030;
const WM_CLOSE: u32 = 0x0010;
const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
const PROCESS_QUERY_INFORMATION: u32 = 0x0400;
const PROCESS_VM_READ: u32 = 0x0010;
const PROCESS_SET_QUOTA: u32 = 0x0100;
const PROCESS_TERMINATE: u32 = 0x0001;
const STILL_ACTIVE: u32 = 259;
const ERROR_ALREADY_EXISTS: u32 = 183;

pub fn acquire_single_instance(name: &str) -> (isize, bool) {
    #[cfg(windows)]
    unsafe {
        let w = to_wide_null(name);
        let h = CreateMutexW(std::ptr::null(), 0, w.as_ptr());
        if h == 0 {
            return (0, true);
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            CloseHandle(h);
            return (0, false);
        }
        (h, true)
    }
    #[cfg(not(windows))]
    {
        let _ = name;
        (0, true)
    }
}

pub fn release_single_instance(h: isize) {
    #[cfg(windows)]
    if h != 0 {
        unsafe { CloseHandle(h); }
    }
}

pub fn open_app_window(url: &str) {
    let pf = std::env::var("ProgramFiles").unwrap_or_default();
    let pf86 = std::env::var("ProgramFiles(x86)").unwrap_or_default();
    let local_app = std::env::var("LOCALAPPDATA").unwrap_or_default();
    let candidates = [
        format!(r"{}\Microsoft\Edge\Application\msedge.exe", pf86),
        format!(r"{}\Microsoft\Edge\Application\msedge.exe", pf),
        format!(r"{}\Google\Chrome\Application\chrome.exe", pf),
        format!(r"{}\Google\Chrome\Application\chrome.exe", pf86),
        format!(r"{}\Google\Chrome\Application\chrome.exe", local_app),
        format!(r"{}\BraveSoftware\Brave-Browser\Application\brave.exe", pf),
    ];
    let profile_dir = std::env::temp_dir().join("ModX_AutoUpSM_UI");
    for exe in candidates {
        if Path::new(&exe).is_file() {
            let mut cmd = Command::new(&exe);
            cmd.args([
                &format!("--app={}", url),
                &format!("--user-data-dir={}", profile_dir.display()),
                "--window-size=1360,840",
                "--disable-gpu",
                "--disable-extensions",
                "--disable-component-update",
                "--no-first-run",
                "--no-default-browser-check",
                "--disable-background-networking",
                "--disable-sync",
                "--renderer-process-limit=1",
                "--disk-cache-size=1",
                "--js-flags=--max-old-space-size=96",
                "--process-per-site",
            ]);
            if cmd.spawn().is_ok() {
                return;
            }
        }
    }
    let _ = Command::new("rundll32.exe")
        .args(["url.dll,FileProtocolHandler", url])
        .spawn();
}

pub fn open_folder_explorer(dir: &Path) {
    let _ = Command::new("explorer.exe").arg(dir).spawn();
}

pub fn is_process_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    #[cfg(windows)]
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h == 0 {
            return false;
        }
        let mut code: u32 = 0;
        let ok = GetExitCodeProcess(h, &mut code);
        CloseHandle(h);
        ok != 0 && code == STILL_ACTIVE
    }
    #[cfg(not(windows))]
    { false }
}

pub fn get_process_memory_kb(pid: u32) -> (i32, i32) {
    if pid == 0 {
        return (0, 0);
    }
    #[cfg(windows)]
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, 0, pid);
        if h == 0 {
            return (0, 0);
        }
        let mut pmc: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
        pmc.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        let ok = GetProcessMemoryInfo(h, &mut pmc, pmc.cb);
        CloseHandle(h);
        if ok == 0 {
            return (0, 0);
        }
        ((pmc.pagefile_usage / 1024) as i32, (pmc.working_set_size / 1024) as i32)
    }
    #[cfg(not(windows))]
    { (0, 0) }
}

pub fn trim_self_working_set() {
    #[cfg(windows)]
    unsafe {
        let h = GetCurrentProcess();
        if h != 0 {
            EmptyWorkingSet(h);
        }
    }
}

pub fn trim_process_working_set(pid: u32) {
    if pid == 0 { return; }
    #[cfg(windows)]
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_SET_QUOTA, 0, pid);
        if h != 0 {
            EmptyWorkingSet(h);
            CloseHandle(h);
        }
    }
}

pub fn kill_process(pid: u32) {
    if pid == 0 { return; }
    #[cfg(windows)]
    unsafe {
        let h = OpenProcess(PROCESS_TERMINATE, 0, pid);
        if h != 0 {
            TerminateProcess(h, 1);
            CloseHandle(h);
        }
    }
}

pub fn is_valid_window(hwnd: usize) -> bool {
    if hwnd == 0 { return false; }
    #[cfg(windows)]
    unsafe { IsWindow(hwnd as isize) != 0 }
    #[cfg(not(windows))]
    { false }
}

pub fn is_window_visible_hwnd(hwnd: usize) -> bool {
    if hwnd == 0 { return false; }
    #[cfg(windows)]
    unsafe { IsWindowVisible(hwnd as isize) != 0 }
    #[cfg(not(windows))]
    { false }
}

pub fn is_window_hung_hwnd(hwnd: usize) -> bool {
    if hwnd == 0 { return false; }
    #[cfg(windows)]
    unsafe { IsHungAppWindow(hwnd as isize) != 0 }
    #[cfg(not(windows))]
    { false }
}

pub fn set_window_title(hwnd: usize, title: &str) {
    if hwnd == 0 { return; }
    #[cfg(windows)]
    unsafe {
        let w = to_wide_null(title);
        SetWindowTextW(hwnd as isize, w.as_ptr());
    }
}

pub fn hide_window(hwnd: usize) {
    if hwnd == 0 { return; }
    #[cfg(windows)]
    unsafe { ShowWindow(hwnd as isize, SW_HIDE); }
}

pub fn raise_window_no_activate(hwnd: usize) {
    if hwnd == 0 { return; }
    #[cfg(windows)]
    unsafe {
        let h = hwnd as isize;
        if IsIconic(h) != 0 {
            ShowWindow(h, SW_RESTORE);
        } else if IsWindowVisible(h) == 0 {
            ShowWindow(h, SW_SHOWNOACTIVATE);
        }
        let fl = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
        SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, fl);
        SetWindowPos(h, HWND_NOTOPMOST, 0, 0, 0, 0, fl);
    }
}

pub fn show_and_raise_window(hwnd: usize) {
    raise_window_no_activate(hwnd);
}

pub fn focus_window(hwnd: usize) {
    if hwnd == 0 { return; }
    #[cfg(windows)]
    unsafe {
        let h = hwnd as isize;
        if IsIconic(h) != 0 {
            ShowWindow(h, SW_RESTORE);
        } else {
            ShowWindow(h, SW_SHOW);
        }
        raise_window_no_activate(hwnd);
        let fg = GetForegroundWindow();
        let cur_tid = GetCurrentThreadId();
        let fg_tid = if fg != 0 { GetWindowThreadProcessId(fg, std::ptr::null_mut()) } else { 0 };
        if fg_tid != 0 && fg_tid != cur_tid {
            AttachThreadInput(cur_tid, fg_tid, 1);
            SetForegroundWindow(h);
            AttachThreadInput(cur_tid, fg_tid, 0);
        } else {
            SetForegroundWindow(h);
        }
    }
}

pub fn resize_window_hwnd(hwnd: usize, width: i32, height: i32) {
    if hwnd == 0 { return; }
    #[cfg(windows)]
    unsafe {
        let h = hwnd as isize;
        let mut cur = RECT::default();
        if GetWindowRect(h, &mut cur) != 0 {
            let mut adj = RECT { left: 0, top: 0, right: width.clamp(160, 2560), bottom: height.clamp(120, 1440) };
            AdjustWindowRect(&mut adj, 0x00CF_0000 /* WS_OVERLAPPEDWINDOW */, 0);
            MoveWindow(h, cur.left, cur.top, adj.right - adj.left, adj.bottom - adj.top, 1);
        }
    }
}

#[cfg(windows)]
struct FindWindowCtx {
    target_pid: u32,
    include_hidden: bool,
    found: usize,
}

#[cfg(windows)]
unsafe extern "system" fn enum_find_window_proc(hwnd: isize, lparam: isize) -> i32 {
    let ctx = &mut *(lparam as *mut FindWindowCtx);
    let mut pid: u32 = 0;
    GetWindowThreadProcessId(hwnd, &mut pid);
    if pid != ctx.target_pid {
        return 1;
    }
    let mut cls_buf = [0u16; 128];
    let n = GetClassNameW(hwnd, cls_buf.as_mut_ptr(), cls_buf.len() as i32);
    let cls = if n > 0 { from_wide_buf(&cls_buf[..n as usize]) } else { String::new() };
    if cls == "NroViewer_HostClass" || cls == "NroClient250_HostClass" {
        ctx.found = hwnd as usize;
        return 0;
    }
    if !ctx.include_hidden && IsWindowVisible(hwnd) != 0 {
        let low = cls.to_ascii_lowercase();
        if !low.contains("ime") && !low.contains("tooltip") && !low.contains("uac") {
            let mut rc = RECT::default();
            if GetWindowRect(hwnd, &mut rc) != 0 && (rc.right - rc.left) >= 100 && (rc.bottom - rc.top) >= 80 {
                if ctx.found == 0 {
                    ctx.found = hwnd as usize;
                }
            }
        }
    }
    1
}

pub fn find_any_main_window_by_pid(pid: u32) -> usize {
    if pid == 0 { return 0; }
    #[cfg(windows)]
    unsafe {
        let mut ctx = FindWindowCtx { target_pid: pid, include_hidden: false, found: 0 };
        EnumWindows(enum_find_window_proc, &mut ctx as *mut FindWindowCtx as isize);
        if ctx.found != 0 {
            return ctx.found;
        }
        ctx.include_hidden = true;
        EnumWindows(enum_find_window_proc, &mut ctx as *mut FindWindowCtx as isize);
        ctx.found
    }
    #[cfg(not(windows))]
    { 0 }
}

pub fn arrange_grid_with_options(hwnds: &[usize], target_w: i32, target_h: i32, bring_to_front: bool) {
    #[cfg(windows)]
    unsafe {
        let mut wa = RECT { left: 0, top: 0, right: 1920, bottom: 1032 };
        let _ = SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut wa as *mut RECT as *mut c_void, 0);
        let area_w = (wa.right - wa.left).max(400);
        let area_h = (wa.bottom - wa.top).max(300);
        let def_w = target_w.clamp(160, area_w);
        let def_h = target_h.clamp(120, area_h);

        let mut x = wa.left;
        let mut y = wa.top;
        let mut row_max_h = 0i32;

        for &h_raw in hwnds {
            if h_raw == 0 { continue; }
            let h = h_raw as isize;
            if IsWindow(h) == 0 { continue; }
            if bring_to_front {
                if IsIconic(h) != 0 {
                    ShowWindow(h, SW_RESTORE);
                } else if IsWindowVisible(h) == 0 {
                    ShowWindow(h, SW_SHOWNOACTIVATE);
                }
            } else if IsWindowVisible(h) == 0 || IsIconic(h) != 0 {
                continue;
            }
            let mut rc = RECT::default();
            let (w, ht) = if GetWindowRect(h, &mut rc) != 0 {
                let rw = rc.right - rc.left;
                let rh = rc.bottom - rc.top;
                if rw > 100 && rh > 80 && rw <= area_w && rh <= area_h {
                    (rw, rh)
                } else {
                    (def_w, def_h)
                }
            } else {
                (def_w, def_h)
            };
            if x > wa.left && x + w > wa.right {
                x = wa.left;
                y += row_max_h;
                row_max_h = 0;
            }
            if y + ht > wa.bottom {
                y = wa.top;
            }
            MoveWindow(h, x, y, w, ht, 1);
            if bring_to_front {
                raise_window_no_activate(h_raw);
            }
            x += w;
            if ht > row_max_h {
                row_max_h = ht;
            }
        }
    }
    #[cfg(not(windows))]
    { let _ = (hwnds, target_w, target_h, bring_to_front); }
}

#[cfg(windows)]
unsafe extern "system" fn enum_crash_dialogs_proc(hwnd: isize, _lparam: isize) -> i32 {
    if IsWindowVisible(hwnd) == 0 {
        return 1;
    }
    let mut tbuf = [0u16; 256];
    let tn = GetWindowTextW(hwnd, tbuf.as_mut_ptr(), tbuf.len() as i32);
    if tn <= 0 { return 1; }
    let title = from_wide_buf(&tbuf[..tn as usize]).to_ascii_lowercase();
    let mut cbuf = [0u16; 128];
    let cn = GetClassNameW(hwnd, cbuf.as_mut_ptr(), cbuf.len() as i32);
    let cls = if cn > 0 { from_wide_buf(&cbuf[..cn as usize]).to_ascii_lowercase() } else { String::new() };
    let is_crash = title.contains("fatal error")
        || ((title.contains("nro-swarm.exe") || title.contains("nro-client.exe") || title.contains("nro-viewer.exe") || title.contains("nroclient250.exe"))
            && (cls == "#32770" || title.contains("application error") || title.contains("stopped working")));
    if is_crash {
        PostMessageW(hwnd, WM_CLOSE, 0, 0);
    }
    1
}

pub fn close_crash_dialogs() {
    #[cfg(windows)]
    unsafe {
        EnumWindows(enum_crash_dialogs_proc, 0);
    }
}
