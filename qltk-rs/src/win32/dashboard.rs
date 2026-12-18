//! Pure Win32 Native QLTK Dashboard (`SysListView32` + 9 toolbar buttons, ~8MB RAM, zero Edge/WebView2).
//! 100% compatible from Windows Server 2012 R2 to Windows 11.

use std::cell::RefCell;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::Arc;

use super::util::{focus_window, is_window_visible_hwnd, trim_self_working_set, SW_HIDE, SW_RESTORE, SW_SHOW};
use super::*;

const MB_YESNO: u32 = 0x0000_0004;
const MB_ICONWARNING: u32 = 0x0000_0030;
const MB_DEFBUTTON2: u32 = 0x0000_0100;
const IDYES: i32 = 6;

const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const WS_CHILD: u32 = 0x4000_0000;
const WS_BORDER: u32 = 0x0080_0000;
const WS_TABSTOP: u32 = 0x0001_0000;
const WS_CLIPCHILDREN: u32 = 0x0200_0000;
const BS_PUSHBUTTON: u32 = 0x0000_0000;
const SS_LEFT: u32 = 0x0000_0000;
const SS_CENTERIMAGE: u32 = 0x0000_0200;
const IDC_ARROW: usize = 32512;
const IDI_APPLICATION: usize = 32512;
const COLOR_BTNFACE: isize = 15;
const IMAGE_ICON: u32 = 1;
const LR_LOADFROMFILE: u32 = 0x0000_0010;

const WM_DESTROY: u32 = 0x0002;
const WM_SIZE: u32 = 0x0005;
const WM_CLOSE: u32 = 0x0010;
const WM_SETFONT: u32 = 0x0030;
const WM_NOTIFY: u32 = 0x004E;
const WM_COMMAND: u32 = 0x0111;
const WM_TIMER: u32 = 0x0113;
const WM_USER: u32 = 0x0400;
const WM_DASH_SHOW: u32 = WM_USER + 10;
const WM_DASH_DESTROY: u32 = WM_USER + 11;

const ICC_LISTVIEW_CLASSES: u32 = 0x0000_0001;
const LVS_REPORT: u32 = 0x0001;
const LVS_SHOWSELALWAYS: u32 = 0x0008;
const LVS_EX_GRIDLINES: usize = 0x0000_0001;
const LVS_EX_CHECKBOXES: usize = 0x0000_0004;
const LVS_EX_FULLROWSELECT: usize = 0x0000_0020;
const LVS_EX_DOUBLEBUFFER: usize = 0x0001_0000;

const LVM_FIRST: u32 = 0x1000;
const LVM_DELETEITEM: u32 = LVM_FIRST + 8;
const LVM_GETNEXTITEM: u32 = LVM_FIRST + 12;
const LVM_GETITEMSTATE: u32 = LVM_FIRST + 44;
const LVM_SETEXTENDEDLISTVIEWSTYLE: u32 = LVM_FIRST + 54;
const LVM_INSERTITEMW: u32 = LVM_FIRST + 77;
const LVM_INSERTCOLUMNW: u32 = LVM_FIRST + 97;
const LVM_SETITEMTEXTW: u32 = LVM_FIRST + 116;
const LVNI_SELECTED: isize = 0x0002;
const LVIS_STATEIMAGEMASK: isize = 0xF000;
const LVIF_TEXT: u32 = 0x0001;
const LVCF_FMT: u32 = 0x0001;
const LVCF_WIDTH: u32 = 0x0002;
const LVCF_TEXT: u32 = 0x0004;
const LVCF_SUBITEM: u32 = 0x0008;
const LVCFMT_LEFT: i32 = 0x0000;
const NM_DBLCLK: u32 = u32::MAX - 2; // (UINT)-3

const ID_BTN_START_VIS: usize = 2001;
const ID_BTN_START_HL: usize = 2002;
const ID_BTN_STOP: usize = 2003;
const ID_BTN_ARRANGE: usize = 2004;
const ID_BTN_FLAG_BLACK: usize = 2005;
const ID_BTN_FLAG_OFF: usize = 2006;
const ID_BTN_ECO_GRID: usize = 2007;
const ID_BTN_PEEK: usize = 2008;
const ID_BTN_WEB_UI: usize = 2009;
const ID_LISTVIEW: usize = 2100;
const ID_STATUS_LABEL: usize = 2101;
const ID_REFRESH_TIMER: usize = 1;

#[derive(Debug, Clone)]
pub struct NativeRow {
    pub id: String,
    pub account: String,
    pub server: String,
    pub state: String,
    pub map_zone: String,
    pub task: String,
    pub power: String,
    pub hits: String,
    pub tdlt: String,
    pub flag: String,
    pub status: String,
}

pub struct NativeDashboardConfig {
    pub title: String,
    pub icon_path: String,
    pub start_minimized: bool,
    pub get_snapshot: Arc<dyn Fn() -> (String, Vec<NativeRow>) + Send + Sync>,
    pub on_start_visible: Arc<dyn Fn(Vec<String>) + Send + Sync>,
    pub on_start_headless: Arc<dyn Fn(Vec<String>) + Send + Sync>,
    pub on_stop: Arc<dyn Fn(Vec<String>) + Send + Sync>,
    pub on_arrange: Arc<dyn Fn() + Send + Sync>,
    pub on_set_flag: Arc<dyn Fn(Vec<String>, i32) + Send + Sync>,
    pub on_set_eco: Arc<dyn Fn(Vec<String>, String) + Send + Sync>,
    pub on_peek_or_focus: Arc<dyn Fn(String) + Send + Sync>,
    pub on_open_web_ui: Arc<dyn Fn() + Send + Sync>,
}

static NATIVE_DASH_HWND: AtomicIsize = AtomicIsize::new(0);

pub fn show_native_dashboard() {
    #[cfg(windows)]
    {
        let h = NATIVE_DASH_HWND.load(Ordering::SeqCst);
        if h != 0 {
            unsafe {
                PostMessageW(h, WM_DASH_SHOW, 0, 0);
            }
        }
    }
}

pub fn close_native_dashboard() {
    #[cfg(windows)]
    {
        let h = NATIVE_DASH_HWND.load(Ordering::SeqCst);
        if h != 0 {
            unsafe {
                PostMessageW(h, WM_DASH_DESTROY, 0, 0);
            }
        }
    }
}

pub fn start_native_dashboard(cfg: NativeDashboardConfig) {
    #[cfg(windows)]
    {
        let _ = std::thread::Builder::new()
            .name("qltk-native-dash".into())
            .spawn(move || run_native_dashboard_thread(cfg));
    }
    #[cfg(not(windows))]
    {
        let _ = cfg;
    }
}

#[cfg(windows)]
struct DashState {
    cfg: NativeDashboardConfig,
    sys_dpi: i32,
    lv_hwnd: isize,
    status_hwnd: isize,
    font_hwnd: isize,
    eco_btn_hwnd: isize,
    eco_grid_active: bool,
    row_ids: Vec<String>,
    cached_cols: Vec<Vec<String>>,
    tick_count: u32,
}

#[cfg(windows)]
thread_local! {
    static DASH_STATE: RefCell<Option<DashState>> = const { RefCell::new(None) };
}

#[cfg(windows)]
impl DashState {
    fn sc(&self, px: i32) -> i32 {
        (px * self.sys_dpi + 48) / 96
    }

    unsafe fn get_selected_ids(&self) -> (Vec<String>, bool) {
        if self.lv_hwnd == 0 || self.row_ids.is_empty() {
            return (Vec::new(), false);
        }
        let mut checked = Vec::new();
        for (i, id) in self.row_ids.iter().enumerate() {
            let st = SendMessageW(self.lv_hwnd, LVM_GETITEMSTATE, i, LVIS_STATEIMAGEMASK);
            if ((st as usize) >> 12) == 2 {
                checked.push(id.clone());
            }
        }
        if !checked.is_empty() {
            return (checked, true);
        }
        let mut selected = Vec::new();
        let mut idx: usize = usize::MAX; // -1
        loop {
            let next = SendMessageW(self.lv_hwnd, LVM_GETNEXTITEM, idx, LVNI_SELECTED);
            if next < 0 || (next as usize) >= self.row_ids.len() {
                break;
            }
            selected.push(self.row_ids[next as usize].clone());
            idx = next as usize;
        }
        if !selected.is_empty() {
            return (selected, true);
        }
        (Vec::new(), false)
    }

    unsafe fn get_selected_or_all_ids(&self, fallback_all: bool) -> Vec<String> {
        let (ids, ok) = self.get_selected_ids();
        if ok {
            return ids;
        }
        if fallback_all {
            return self.row_ids.clone();
        }
        Vec::new()
    }

    unsafe fn layout_controls(&self, parent: isize) {
        let mut rc = RECT::default();
        GetClientRect(parent, &mut rc);
        let w = rc.right - rc.left;
        let h = rc.bottom - rc.top;
        if w < self.sc(300) || h < self.sc(200) {
            return;
        }
        let pad = self.sc(8);
        let top_bar_h = self.sc(44);
        let bot_bar_h = self.sc(28);
        if self.lv_hwnd != 0 {
            MoveWindow(
                self.lv_hwnd,
                pad,
                top_bar_h,
                w - pad * 2,
                h - top_bar_h - bot_bar_h - self.sc(6),
                1,
            );
        }
        if self.status_hwnd != 0 {
            MoveWindow(
                self.status_hwnd,
                self.sc(10),
                h - bot_bar_h,
                w - self.sc(20),
                self.sc(22),
                1,
            );
        }
    }

    unsafe fn refresh_rows(&mut self) {
        if self.lv_hwnd == 0 {
            return;
        }
        let (summary, rows) = (self.cfg.get_snapshot)();
        if self.status_hwnd != 0 {
            let ws = to_wide_null(&summary);
            SetWindowTextW(self.status_hwnd, ws.as_ptr());
        }
        while self.row_ids.len() > rows.len() {
            let last = self.row_ids.len() - 1;
            SendMessageW(self.lv_hwnd, LVM_DELETEITEM, last, 0);
            self.row_ids.pop();
            self.cached_cols.pop();
        }
        for (i, r) in rows.into_iter().enumerate() {
            let vals = vec![
                (i + 1).to_string(),
                r.account,
                r.server,
                r.state,
                r.map_zone,
                r.task,
                r.power,
                r.hits,
                r.tdlt,
                r.flag,
                r.status,
            ];
            if i >= self.row_ids.len() {
                let mut w0 = to_wide_null(&vals[0]);
                let mut item: LVITEMW = std::mem::zeroed();
                item.mask = LVIF_TEXT;
                item.i_item = i as i32;
                item.psz_text = w0.as_mut_ptr();
                SendMessageW(self.lv_hwnd, LVM_INSERTITEMW, 0, &item as *const LVITEMW as isize);
                self.row_ids.push(r.id);
                let mut row_cache = vec![String::new(); vals.len()];
                row_cache[0] = vals[0].clone();
                for sub in 1..vals.len() {
                    let mut ws = to_wide_null(&vals[sub]);
                    let mut sub_item: LVITEMW = std::mem::zeroed();
                    sub_item.i_sub_item = sub as i32;
                    sub_item.psz_text = ws.as_mut_ptr();
                    SendMessageW(
                        self.lv_hwnd,
                        LVM_SETITEMTEXTW,
                        i,
                        &sub_item as *const LVITEMW as isize,
                    );
                    row_cache[sub] = vals[sub].clone();
                }
                self.cached_cols.push(row_cache);
            } else {
                self.row_ids[i] = r.id;
                for sub in 0..vals.len() {
                    if self.cached_cols[i][sub] == vals[sub] {
                        continue;
                    }
                    let mut ws = to_wide_null(&vals[sub]);
                    let mut sub_item: LVITEMW = std::mem::zeroed();
                    sub_item.i_sub_item = sub as i32;
                    sub_item.psz_text = ws.as_mut_ptr();
                    SendMessageW(
                        self.lv_hwnd,
                        LVM_SETITEMTEXTW,
                        i,
                        &sub_item as *const LVITEMW as isize,
                    );
                    self.cached_cols[i][sub] = vals[sub].clone();
                }
            }
        }
    }
}

#[cfg(windows)]
unsafe extern "system" fn dash_wnd_proc(
    hwnd: isize,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    match msg {
        WM_SIZE => {
            DASH_STATE.with(|cell| {
                if let Ok(guard) = cell.try_borrow() {
                    if let Some(st) = guard.as_ref() {
                        st.layout_controls(hwnd);
                    }
                }
            });
            return 0;
        }
        WM_TIMER => {
            if wparam == ID_REFRESH_TIMER {
                DASH_STATE.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut() {
                        if let Some(st) = guard.as_mut() {
                            st.tick_count = st.tick_count.wrapping_add(1);
                            if is_window_visible_hwnd(hwnd as usize) {
                                st.refresh_rows();
                            }
                            if st.tick_count % 30 == 0 {
                                trim_self_working_set();
                            }
                        }
                    }
                });
            }
            return 0;
        }
        WM_COMMAND => {
            let id = wparam & 0xFFFF;
            // Extract action while borrowing, execute Win32 modal dialogs & callbacks outside RefCell borrow!
            enum DashAction {
                None,
                StartVis(Arc<dyn Fn(Vec<String>) + Send + Sync>, Vec<String>),
                StartHL(Arc<dyn Fn(Vec<String>) + Send + Sync>, Vec<String>),
                Stop(Arc<dyn Fn(Vec<String>) + Send + Sync>, Vec<String>),
                ConfirmStopAll(Arc<dyn Fn(Vec<String>) + Send + Sync>, Vec<String>),
                Arrange(Arc<dyn Fn() + Send + Sync>),
                Flag(Arc<dyn Fn(Vec<String>, i32) + Send + Sync>, Vec<String>, i32),
                Eco(Arc<dyn Fn(Vec<String>, String) + Send + Sync>, Vec<String>, String),
                Peek(Arc<dyn Fn(String) + Send + Sync>, String),
                WebUI(Arc<dyn Fn() + Send + Sync>),
            }
            let action = DASH_STATE.with(|cell| {
                let Ok(mut guard) = cell.try_borrow_mut() else {
                    return DashAction::None;
                };
                let Some(st) = guard.as_mut() else {
                    return DashAction::None;
                };
                match id {
                    ID_BTN_START_VIS => {
                        let ids = st.get_selected_or_all_ids(true);
                        DashAction::StartVis(st.cfg.on_start_visible.clone(), ids)
                    }
                    ID_BTN_START_HL => {
                        let ids = st.get_selected_or_all_ids(true);
                        DashAction::StartHL(st.cfg.on_start_headless.clone(), ids)
                    }
                    ID_BTN_STOP => {
                        let (ids, explicit) = st.get_selected_ids();
                        if explicit {
                            DashAction::Stop(st.cfg.on_stop.clone(), ids)
                        } else if !st.row_ids.is_empty() {
                            DashAction::ConfirmStopAll(st.cfg.on_stop.clone(), st.row_ids.clone())
                        } else {
                            DashAction::None
                        }
                    }
                    ID_BTN_ARRANGE => DashAction::Arrange(st.cfg.on_arrange.clone()),
                    ID_BTN_FLAG_BLACK => {
                        let ids = st.get_selected_or_all_ids(true);
                        DashAction::Flag(st.cfg.on_set_flag.clone(), ids, 8)
                    }
                    ID_BTN_FLAG_OFF => {
                        let ids = st.get_selected_or_all_ids(true);
                        DashAction::Flag(st.cfg.on_set_flag.clone(), ids, 0)
                    }
                    ID_BTN_ECO_GRID => {
                        let ids = st.get_selected_or_all_ids(true);
                        st.eco_grid_active = !st.eco_grid_active;
                        let (mode, label) = if st.eco_grid_active {
                            ("grid".to_string(), "◈ Hiện Đủ Map")
                        } else {
                            ("lite".to_string(), "⚡ Ẩn Map (Lưới)")
                        };
                        if st.eco_btn_hwnd != 0 {
                            let wl = to_wide_null(label);
                            SetWindowTextW(st.eco_btn_hwnd, wl.as_ptr());
                        }
                        DashAction::Eco(st.cfg.on_set_eco.clone(), ids, mode)
                    }
                    ID_BTN_PEEK => {
                        let ids = st.get_selected_or_all_ids(false);
                        if let Some(first) = ids.into_iter().next() {
                            DashAction::Peek(st.cfg.on_peek_or_focus.clone(), first)
                        } else {
                            DashAction::None
                        }
                    }
                    ID_BTN_WEB_UI => DashAction::WebUI(st.cfg.on_open_web_ui.clone()),
                    _ => DashAction::None,
                }
            });
            match action {
                DashAction::None => {}
                DashAction::StartVis(f, ids) => { std::thread::spawn(move || f(ids)); }
                DashAction::StartHL(f, ids) => { std::thread::spawn(move || f(ids)); }
                DashAction::Stop(f, ids) => { std::thread::spawn(move || f(ids)); }
                DashAction::ConfirmStopAll(f, ids) => {
                    let msg_w = to_wide_null(&format!(
                        "Chưa tích chọn tài khoản nào.\nBạn có chắc muốn DỪNG TOÀN BỘ {} tài khoản không?",
                        ids.len()
                    ));
                    let cap_w = to_wide_null("Xác nhận dừng tất cả");
                    let ret = MessageBoxW(
                        hwnd,
                        msg_w.as_ptr(),
                        cap_w.as_ptr(),
                        MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2,
                    );
                    if ret == IDYES {
                        std::thread::spawn(move || f(ids));
                    }
                }
                DashAction::Arrange(f) => { std::thread::spawn(move || f()); }
                DashAction::Flag(f, ids, fl) => { std::thread::spawn(move || f(ids, fl)); }
                DashAction::Eco(f, ids, m) => { std::thread::spawn(move || f(ids, m)); }
                DashAction::Peek(f, id) => { std::thread::spawn(move || f(id)); }
                DashAction::WebUI(f) => { std::thread::spawn(move || f()); }
            }
            return 0;
        }
        WM_NOTIFY => {
            if lparam != 0 {
                let hdr = &*(lparam as *const NMHDR);
                if hdr.code != NM_DBLCLK {
                    return 0;
                }
                let peek_opt = DASH_STATE.with(|cell| {
                    let guard = cell.try_borrow().ok()?;
                    let st = guard.as_ref()?;
                    if hdr.hwnd_from == st.lv_hwnd {
                        let ids = st.get_selected_or_all_ids(false);
                        ids.into_iter()
                            .next()
                            .map(|id| (st.cfg.on_peek_or_focus.clone(), id))
                    } else {
                        None
                    }
                });
                if let Some((f, id)) = peek_opt {
                    std::thread::spawn(move || f(id));
                }
            }
            return 0;
        }
        WM_DASH_SHOW => {
            ShowWindow(hwnd, SW_RESTORE);
            focus_window(hwnd as usize);
            DASH_STATE.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(st) = guard.as_mut() {
                        st.refresh_rows();
                    }
                }
            });
            return 0;
        }
        WM_CLOSE => {
            ShowWindow(hwnd, SW_HIDE);
            trim_self_working_set();
            return 0;
        }
        WM_DASH_DESTROY => {
            KillTimer(hwnd, ID_REFRESH_TIMER);
            DestroyWindow(hwnd);
            return 0;
        }
        WM_DESTROY => {
            DASH_STATE.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(st) = guard.as_mut() {
                        if st.font_hwnd != 0 {
                            DeleteObject(st.font_hwnd);
                            st.font_hwnd = 0;
                        }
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

#[cfg(windows)]
fn run_native_dashboard_thread(cfg: NativeDashboardConfig) {
    unsafe {
        let icc = INITCOMMONCONTROLSEX {
            dw_size: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
            dw_icc: ICC_LISTVIEW_CLASSES,
        };
        InitCommonControlsEx(&icc);

        let h_inst = GetModuleHandleW(std::ptr::null());
        let cls_name = to_wide_null("ModXHTeamAutoUpSM_NativeDash");
        let title_str = if cfg.title.is_empty() {
            "MOD X · Auto Up SM (QLTK Full Rust Siêu Nhẹ)".to_string()
        } else {
            cfg.title.clone()
        };
        let title_w = to_wide_null(&title_str);

        let mut h_icon = 0isize;
        if !cfg.icon_path.is_empty() {
            let p = to_wide_null(&cfg.icon_path);
            h_icon = LoadImageW(0, p.as_ptr(), IMAGE_ICON, 32, 32, LR_LOADFROMFILE);
        }
        if h_icon == 0 {
            h_icon = LoadIconW(0, IDI_APPLICATION as *const u16);
        }
        let h_cursor = LoadCursorW(0, IDC_ARROW as *const u16);

        let mut sys_dpi = 96i32;
        let hdc = GetDC(0);
        if hdc != 0 {
            let d = GetDeviceCaps(hdc, 90);
            if (96..=384).contains(&d) {
                sys_dpi = d;
            }
            ReleaseDC(0, hdc);
        }
        let sc = |px: i32| (px * sys_dpi + 48) / 96;

        let start_min = cfg.start_minimized;
        DASH_STATE.with(|cell| {
            *cell.borrow_mut() = Some(DashState {
                cfg,
                sys_dpi,
                lv_hwnd: 0,
                status_hwnd: 0,
                font_hwnd: 0,
                eco_btn_hwnd: 0,
                eco_grid_active: false,
                row_ids: Vec::new(),
                cached_cols: Vec::new(),
                tick_count: 0,
            });
        });

        let wc = WNDCLASSEXW {
            cb_size: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfn_wnd_proc: Some(dash_wnd_proc),
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: h_inst,
            h_icon,
            h_cursor,
            hbr_background: COLOR_BTNFACE + 1,
            lpsz_menu_name: std::ptr::null(),
            lpsz_class_name: cls_name.as_ptr(),
            h_icon_sm: h_icon,
        };
        RegisterClassExW(&wc);

        let hwnd = CreateWindowExW(
            0,
            cls_name.as_ptr(),
            title_w.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            sc(100),
            sc(80),
            sc(1120),
            sc(580),
            0,
            0,
            h_inst,
            std::ptr::null(),
        );
        if hwnd == 0 {
            return;
        }
        NATIVE_DASH_HWND.store(hwnd, Ordering::SeqCst);

        let font_face = to_wide_null("Segoe UI");
        let font_hwnd = CreateFontW(
            -sc(13),
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            font_face.as_ptr(),
        );

        let btn_cls = to_wide_null("BUTTON");
        let buttons: &[(usize, &str, i32)] = &[
            (ID_BTN_START_VIS, "▶ Mở Có Hình", 104),
            (ID_BTN_START_HL, "● Treo Ngầm", 94),
            (ID_BTN_STOP, "■ Dừng", 68),
            (ID_BTN_ARRANGE, "⊞ Xếp Lưới", 86),
            (ID_BTN_FLAG_BLACK, "⚑ Cờ Đen", 80),
            (ID_BTN_FLAG_OFF, "⚐ Tắt Cờ", 74),
            (ID_BTN_ECO_GRID, "⚡ Ẩn Map (Lưới)", 118),
            (ID_BTN_PEEK, "◉ Soi Tab", 80),
            (ID_BTN_WEB_UI, "🌐 Web Cài Đặt (Profile/Acc/Bang)", 236),
        ];
        let mut bx = sc(8);
        let by = sc(8);
        let bh_px = sc(28);
        let gap_px = sc(6);
        let mut eco_btn_hwnd = 0isize;
        for &(id, text, w_px) in buttons {
            let tw = to_wide_null(text);
            let bw = sc(w_px);
            let bh = CreateWindowExW(
                0,
                btn_cls.as_ptr(),
                tw.as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON,
                bx,
                by,
                bw,
                bh_px,
                hwnd,
                id as isize,
                h_inst,
                std::ptr::null(),
            );
            if bh != 0 && font_hwnd != 0 {
                SendMessageW(bh, WM_SETFONT, font_hwnd as usize, 1);
            }
            if id == ID_BTN_ECO_GRID {
                eco_btn_hwnd = bh;
            }
            bx += bw + gap_px;
        }

        let lv_cls = to_wide_null("SysListView32");
        let lv_hwnd = CreateWindowExW(
            0,
            lv_cls.as_ptr(),
            std::ptr::null(),
            WS_CHILD | WS_VISIBLE | WS_BORDER | LVS_REPORT | LVS_SHOWSELALWAYS,
            sc(8),
            sc(44),
            sc(1088),
            sc(464),
            hwnd,
            ID_LISTVIEW as isize,
            h_inst,
            std::ptr::null(),
        );
        if lv_hwnd != 0 {
            if font_hwnd != 0 {
                SendMessageW(lv_hwnd, WM_SETFONT, font_hwnd as usize, 1);
            }
            let ex = LVS_EX_FULLROWSELECT | LVS_EX_GRIDLINES | LVS_EX_CHECKBOXES | LVS_EX_DOUBLEBUFFER;
            SendMessageW(lv_hwnd, LVM_SETEXTENDEDLISTVIEWSTYLE, ex, ex as isize);

            let cols: &[(&str, i32)] = &[
                ("#", 46),
                ("Tài khoản / NV", 150),
                ("SV", 58),
                ("Trạng thái", 76),
                ("Map / Khu", 90),
                ("NV", 56),
                ("SM (+SM/p)", 128),
                ("Đòn/p", 56),
                ("TĐLT", 64),
                ("Cờ", 46),
                ("Chi tiết", 290),
            ];
            for (i, &(title, w_px)) in cols.iter().enumerate() {
                let mut tw = to_wide_null(title);
                let mut col: LVCOLUMNW = std::mem::zeroed();
                col.mask = LVCF_FMT | LVCF_WIDTH | LVCF_TEXT | LVCF_SUBITEM;
                col.fmt = LVCFMT_LEFT;
                col.cx = sc(w_px);
                col.psz_text = tw.as_mut_ptr();
                col.i_sub_item = i as i32;
                SendMessageW(lv_hwnd, LVM_INSERTCOLUMNW, i, &col as *const LVCOLUMNW as isize);
            }
        }

        let st_cls = to_wide_null("STATIC");
        let st_init = to_wide_null(
            "FULL RUST Win32 (~8MB RAM · không mở Edge) — Bấm 🌐 Web Cài Đặt khi cần sửa Profile / Thêm Acc / Bang",
        );
        let status_hwnd = CreateWindowExW(
            0,
            st_cls.as_ptr(),
            st_init.as_ptr(),
            WS_CHILD | WS_VISIBLE | SS_LEFT | SS_CENTERIMAGE,
            sc(10),
            sc(514),
            sc(1084),
            sc(22),
            hwnd,
            ID_STATUS_LABEL as isize,
            h_inst,
            std::ptr::null(),
        );
        if status_hwnd != 0 && font_hwnd != 0 {
            SendMessageW(status_hwnd, WM_SETFONT, font_hwnd as usize, 1);
        }

        DASH_STATE.with(|cell| {
            if let Some(st) = cell.borrow_mut().as_mut() {
                st.lv_hwnd = lv_hwnd;
                st.status_hwnd = status_hwnd;
                st.font_hwnd = font_hwnd;
                st.eco_btn_hwnd = eco_btn_hwnd;
                st.layout_controls(hwnd);
                st.refresh_rows();
            }
        });

        SetTimer(hwnd, ID_REFRESH_TIMER, 1000, std::ptr::null());
        if !start_min {
            ShowWindow(hwnd, SW_SHOW);
        }
        trim_self_working_set();

        let mut m = MSG::default();
        while GetMessageW(&mut m, 0, 0, 0) > 0 {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }

        NATIVE_DASH_HWND.store(0, Ordering::SeqCst);
        DASH_STATE.with(|cell| {
            *cell.borrow_mut() = None;
        });
    }
}
