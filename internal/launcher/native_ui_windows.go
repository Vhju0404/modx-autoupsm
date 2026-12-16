//go:build windows

package launcher

import (
	"runtime"
	"sync/atomic"
	"syscall"
	"unsafe"
)

var (
	comctl32                  = syscall.NewLazyDLL("comctl32.dll")
	gdi32                     = syscall.NewLazyDLL("gdi32.dll")
	procInitCommonControlsEx  = comctl32.NewProc("InitCommonControlsEx")
	procCreateFontW           = gdi32.NewProc("CreateFontW")
	procDeleteObject          = gdi32.NewProc("DeleteObject")
	procGetDeviceCaps         = gdi32.NewProc("GetDeviceCaps")
	procGetDC                 = user32.NewProc("GetDC")
	procReleaseDC             = user32.NewProc("ReleaseDC")
	procSendMessageW          = user32.NewProc("SendMessageW")
	procSetTimer              = user32.NewProc("SetTimer")
	procKillTimer             = user32.NewProc("KillTimer")
	procGetClientRect         = user32.NewProc("GetClientRect")
	procGetCurrentProcess     = kernel32.NewProc("GetCurrentProcess")
	procLoadCursorW           = user32.NewProc("LoadCursorW")
	procMessageBoxW           = user32.NewProc("MessageBoxW")
)

const (
	mbYesNo       = 0x00000004
	mbIconWarning = 0x00000030
	mbDefButton2  = 0x00000100
	idYes         = 6
	wsOverlappedWindow = 0x00CF0000
	wsVisible          = 0x10000000
	wsChild            = 0x40000000
	wsBorder           = 0x00800000
	wsTabStop          = 0x00010000
	wsClipChildren     = 0x02000000
	bsPushButton       = 0x00000000
	ssLeft             = 0x00000000
	ssCenterImage      = 0x00000200
	idcArrow           = 32512
	colorBtnFace       = 15

	wmSize   = 0x0005
	wmSetFont = 0x0030
	wmNotify = 0x004E
	wmTimer  = 0x0113

	wmDashShow    = wmUser + 10
	wmDashDestroy = wmUser + 11

	iccListViewClasses = 0x00000001
	lvsReport          = 0x0001
	lvsShowSelAlways   = 0x0008
	lvsExGridLines     = 0x00000001
	lvsExCheckboxes    = 0x00000004
	lvsExFullRowSelect = 0x00000020
	lvsExDoubleBuffer  = 0x00010000

	lvmFirst                  = 0x1000
	lvmDeleteItem             = lvmFirst + 8
	lvmGetNextItem            = lvmFirst + 12
	lvmGetItemState           = lvmFirst + 44
	lvmSetExtendedListViewSty = lvmFirst + 54
	lvmInsertItemW            = lvmFirst + 77
	lvmInsertColumnW          = lvmFirst + 97
	lvmSetItemTextW           = lvmFirst + 116
	lvniSelected              = 0x0002
	lvisStateImageMask        = 0xF000
	lvifText                  = 0x0001
	lvcfFmt                   = 0x0001
	lvcfWidth                 = 0x0002
	lvcfText                  = 0x0004
	lvcfSubItem               = 0x0008
	lvcfmtLeft                = 0x0000
	nmDblClk                  = ^uint32(2) // (UINT)-3

	idBtnStartVis  = 2001
	idBtnStartHL   = 2002
	idBtnStop      = 2003
	idBtnArrange   = 2004
	idBtnFlagBlack = 2005
	idBtnFlagOff   = 2006
	idBtnEcoGrid   = 2007
	idBtnPeek      = 2008
	idBtnWebUI     = 2009
	idListView     = 2100
	idStatusLabel  = 2101
	idRefreshTimer = 1
)

type initCommonControlsExStruct struct {
	dwSize uint32
	dwICC  uint32
}

type lvColumnW struct {
	mask       uint32
	fmt        int32
	cx         int32
	pszText    *uint16
	cchTextMax int32
	iSubItem   int32
	iImage     int32
	iOrder     int32
	cxMin      int32
	cxDefault  int32
	cxIdeal    int32
}

type lvItemW struct {
	mask       uint32
	iItem      int32
	iSubItem   int32
	state      uint32
	stateMask  uint32
	pszText    *uint16
	cchTextMax int32
	iImage     int32
	lParam     uintptr
	iIndent    int32
	iGroupId   int32
	cColumns   uint32
	puColumns  *uint32
	piColFmt   *int32
	iGroup     int32
}

type nmHdr struct {
	hwndFrom uintptr
	idFrom   uintptr
	code     uint32
}

// NativeRow biểu diễn 1 dòng tài khoản trên bảng Win32 siêu nhẹ (~10MB RAM, không mở Edge).
type NativeRow struct {
	ID       string
	Account  string
	Server   string
	State    string
	MapZone  string
	Task     string
	Power    string
	Hits     string
	TDLT     string
	Flag     string
	Status   string
	Running  bool
	Headless bool
}

// NativeDashboardConfig cấu hình callback cho cửa sổ QLTK Win32 thuần.
type NativeDashboardConfig struct {
	Title           string
	IconPath        string
	StartMinimized  bool
	GetSnapshot     func() (summary string, rows []NativeRow)
	OnStartVisible  func(ids []string)
	OnStartHeadless func(ids []string)
	OnStop          func(ids []string)
	OnArrange       func()
	OnSetFlag       func(ids []string, flag int)
	OnSetEco        func(ids []string, mode string)
	OnPeekOrFocus   func(id string)
	OnOpenWebUI     func()
}

var (
	nativeDashHwnd atomic.Uintptr
	nativeDashCfg  NativeDashboardConfig
)

// TrimSelfWorkingSet cắt trang RAM lạnh của chính tiến trình Go QLTK (giữ ~8-15MB WS).
func TrimSelfWorkingSet() {
	h, _, _ := procGetCurrentProcess.Call()
	if h != 0 {
		_, _, _ = procEmptyWorkingSet.Call(h)
	}
}

// ShowNativeDashboard hiện và đưa cửa sổ QLTK Win32 siêu nhẹ lên màn hình.
func ShowNativeDashboard() {
	if h := nativeDashHwnd.Load(); h != 0 {
		_, _, _ = procPostMessageW.Call(h, wmDashShow, 0, 0)
	}
}

// CloseNativeDashboard đóng hẳn cửa sổ QLTK Win32 khi tắt ứng dụng.
func CloseNativeDashboard() {
	if h := nativeDashHwnd.Load(); h != 0 {
		_, _, _ = procPostMessageW.Call(h, wmDashDestroy, 0, 0)
	}
}

// StartNativeDashboard khởi chạy bảng QLTK Win32 gốc (~8-15MB RAM, không tốn 500MB Edge) trên luồng UI riêng.
func StartNativeDashboard(cfg NativeDashboardConfig) {
	nativeDashCfg = cfg
	go runNativeDashboardThread()
}

func runNativeDashboardThread() {
	runtime.LockOSThread()
	defer runtime.UnlockOSThread()

	icc := initCommonControlsExStruct{
		dwSize: uint32(unsafe.Sizeof(initCommonControlsExStruct{})),
		dwICC:  iccListViewClasses,
	}
	_, _, _ = procInitCommonControlsEx.Call(uintptr(unsafe.Pointer(&icc)))

	hInst, _, _ := procGetModuleHandleW.Call(0)
	clsName, _ := syscall.UTF16PtrFromString("ModXHTeamAutoUpSM_NativeDash")
	titleStr := nativeDashCfg.Title
	if titleStr == "" {
		titleStr = "MOD X · Auto Up SM (QLTK Siêu Nhẹ)"
	}
	titlePtr, _ := syscall.UTF16PtrFromString(titleStr)

	var hIcon uintptr
	if nativeDashCfg.IconPath != "" {
		if p, err := syscall.UTF16PtrFromString(nativeDashCfg.IconPath); err == nil {
			hIcon, _, _ = procLoadImageW.Call(0, uintptr(unsafe.Pointer(p)), imageIcon, 32, 32, lrLoadFromFile)
		}
	}
	if hIcon == 0 {
		hIcon, _, _ = procLoadIconW.Call(0, idiApplication)
	}
	hCursor, _, _ := procLoadCursorW.Call(0, idcArrow)

	var (
		lvHwnd        uintptr
		statusHwnd    uintptr
		fontHwnd      uintptr
		ecoBtnHwnd    uintptr
		ecoGridActive bool
		rowIDs        []string
		cachedCols    [][]string
		tickCount     int
	)

	sysDPI := 96
	if hdc, _, _ := procGetDC.Call(0); hdc != 0 {
		if d, _, _ := procGetDeviceCaps.Call(hdc, 90); d >= 96 && d <= 384 {
			sysDPI = int(d)
		}
		_, _, _ = procReleaseDC.Call(0, hdc)
	}
	sc := func(px int) int {
		return (px*sysDPI + 48) / 96
	}

	getSelectedIDs := func() ([]string, bool) {
		if lvHwnd == 0 || len(rowIDs) == 0 {
			return nil, false
		}
		var checked []string
		for i, id := range rowIDs {
			st, _, _ := procSendMessageW.Call(lvHwnd, lvmGetItemState, uintptr(i), lvisStateImageMask)
			if (st >> 12) == 2 {
				checked = append(checked, id)
			}
		}
		if len(checked) > 0 {
			return checked, true
		}
		var selected []string
		idx := ^uintptr(0) // -1
		for {
			next, _, _ := procSendMessageW.Call(lvHwnd, lvmGetNextItem, idx, lvniSelected)
			if int32(next) < 0 || int(next) >= len(rowIDs) {
				break
			}
			selected = append(selected, rowIDs[next])
			idx = next
		}
		if len(selected) > 0 {
			return selected, true
		}
		return nil, false
	}

	getSelectedOrAllIDs := func(fallbackAll bool) []string {
		if ids, ok := getSelectedIDs(); ok {
			return ids
		}
		if fallbackAll && len(rowIDs) > 0 {
			out := make([]string, len(rowIDs))
			copy(out, rowIDs)
			return out
		}
		return nil
	}

	confirmStopAll := func(parent uintptr, total int) bool {
		msg, _ := syscall.UTF16PtrFromString("Chưa tích chọn tài khoản nào.\nBạn có chắc muốn DỪNG TOÀN BỘ " + itoaSimple(total) + " tài khoản không?")
		capPtr, _ := syscall.UTF16PtrFromString("Xác nhận dừng tất cả")
		ret, _, _ := procMessageBoxW.Call(parent, uintptr(unsafe.Pointer(msg)), uintptr(unsafe.Pointer(capPtr)), mbYesNo|mbIconWarning|mbDefButton2)
		return ret == idYes
	}

	refreshRows := func() {
		if lvHwnd == 0 || nativeDashCfg.GetSnapshot == nil {
			return
		}
		summary, rows := nativeDashCfg.GetSnapshot()
		if statusHwnd != 0 {
			if p, err := syscall.UTF16PtrFromString(summary); err == nil {
				_, _, _ = procSetWindowTextW.Call(statusHwnd, uintptr(unsafe.Pointer(p)))
			}
		}
		for len(rowIDs) > len(rows) {
			last := len(rowIDs) - 1
			_, _, _ = procSendMessageW.Call(lvHwnd, lvmDeleteItem, uintptr(last), 0)
			rowIDs = rowIDs[:last]
			cachedCols = cachedCols[:last]
		}
		for i, r := range rows {
			vals := []string{
				itoaSimple(i + 1),
				r.Account,
				r.Server,
				r.State,
				r.MapZone,
				r.Task,
				r.Power,
				r.Hits,
				r.TDLT,
				r.Flag,
				r.Status,
			}
			if i >= len(rowIDs) {
				p0, _ := syscall.UTF16PtrFromString(vals[0])
				item := lvItemW{mask: lvifText, iItem: int32(i), pszText: p0}
				_, _, _ = procSendMessageW.Call(lvHwnd, lvmInsertItemW, 0, uintptr(unsafe.Pointer(&item)))
				rowIDs = append(rowIDs, r.ID)
				cachedCols = append(cachedCols, make([]string, len(vals)))
				cachedCols[i][0] = vals[0]
				for sub := 1; sub < len(vals); sub++ {
					ps, _ := syscall.UTF16PtrFromString(vals[sub])
					subItem := lvItemW{iSubItem: int32(sub), pszText: ps}
					_, _, _ = procSendMessageW.Call(lvHwnd, lvmSetItemTextW, uintptr(i), uintptr(unsafe.Pointer(&subItem)))
					cachedCols[i][sub] = vals[sub]
				}
			} else {
				rowIDs[i] = r.ID
				for sub := 0; sub < len(vals); sub++ {
					if cachedCols[i][sub] == vals[sub] {
						continue
					}
					ps, _ := syscall.UTF16PtrFromString(vals[sub])
					subItem := lvItemW{iSubItem: int32(sub), pszText: ps}
					_, _, _ = procSendMessageW.Call(lvHwnd, lvmSetItemTextW, uintptr(i), uintptr(unsafe.Pointer(&subItem)))
					cachedCols[i][sub] = vals[sub]
				}
			}
		}
	}

	layoutControls := func(parent uintptr) {
		var rc rect
		_, _, _ = procGetClientRect.Call(parent, uintptr(unsafe.Pointer(&rc)))
		w := int(rc.Right - rc.Left)
		h := int(rc.Bottom - rc.Top)
		if w < sc(300) || h < sc(200) {
			return
		}
		pad := sc(8)
		topBarH := sc(44)
		botBarH := sc(28)
		if lvHwnd != 0 {
			_, _, _ = procMoveWindow.Call(lvHwnd, uintptr(pad), uintptr(topBarH), uintptr(w-pad*2), uintptr(h-topBarH-botBarH-sc(6)), 1)
		}
		if statusHwnd != 0 {
			_, _, _ = procMoveWindow.Call(statusHwnd, uintptr(sc(10)), uintptr(h-botBarH), uintptr(w-sc(20)), uintptr(sc(22)), 1)
		}
	}

	wndProc := syscall.NewCallback(func(hwnd uintptr, msg uint32, wParam, lParam uintptr) uintptr {
		switch msg {
		case wmSize:
			layoutControls(hwnd)
			return 0
		case wmTimer:
			if wParam == idRefreshTimer {
				tickCount++
				if IsWindowVisible(hwnd) {
					refreshRows()
				}
				if tickCount%30 == 0 {
					TrimSelfWorkingSet()
				}
			}
			return 0
		case wmCommand:
			id := uint32(wParam & 0xFFFF)
			switch id {
			case idBtnStartVis:
				if nativeDashCfg.OnStartVisible != nil {
					ids := getSelectedOrAllIDs(true)
					go nativeDashCfg.OnStartVisible(ids)
				}
			case idBtnStartHL:
				if nativeDashCfg.OnStartHeadless != nil {
					ids := getSelectedOrAllIDs(true)
					go nativeDashCfg.OnStartHeadless(ids)
				}
			case idBtnStop:
				if nativeDashCfg.OnStop != nil {
					ids, explicit := getSelectedIDs()
					if !explicit {
						if len(rowIDs) == 0 || !confirmStopAll(hwnd, len(rowIDs)) {
							return 0
						}
						ids = make([]string, len(rowIDs))
						copy(ids, rowIDs)
					}
					go nativeDashCfg.OnStop(ids)
				}
			case idBtnArrange:
				if nativeDashCfg.OnArrange != nil {
					go nativeDashCfg.OnArrange()
				}
			case idBtnFlagBlack:
				if nativeDashCfg.OnSetFlag != nil {
					ids := getSelectedOrAllIDs(true)
					go nativeDashCfg.OnSetFlag(ids, 8)
				}
			case idBtnFlagOff:
				if nativeDashCfg.OnSetFlag != nil {
					ids := getSelectedOrAllIDs(true)
					go nativeDashCfg.OnSetFlag(ids, 0)
				}
			case idBtnEcoGrid:
				if nativeDashCfg.OnSetEco != nil {
					ids := getSelectedOrAllIDs(true)
					ecoGridActive = !ecoGridActive
					mode := "lite"
					nextLabel := "⚡ Ẩn Map (Lưới)"
					if ecoGridActive {
						mode = "grid"
						nextLabel = "◈ Hiện Đủ Map"
					}
					if ecoBtnHwnd != 0 {
						if p, err := syscall.UTF16PtrFromString(nextLabel); err == nil {
							_, _, _ = procSetWindowTextW.Call(ecoBtnHwnd, uintptr(unsafe.Pointer(p)))
						}
					}
					go nativeDashCfg.OnSetEco(ids, mode)
				}
			case idBtnPeek:
				if nativeDashCfg.OnPeekOrFocus != nil {
					ids := getSelectedOrAllIDs(false)
					if len(ids) > 0 {
						go nativeDashCfg.OnPeekOrFocus(ids[0])
					}
				}
			case idBtnWebUI:
				if nativeDashCfg.OnOpenWebUI != nil {
					go nativeDashCfg.OnOpenWebUI()
				}
			}
			return 0
		case wmNotify:
			if lParam != 0 {
				hdr := (*nmHdr)(*(*unsafe.Pointer)(unsafe.Pointer(&lParam)))
				if hdr.hwndFrom == lvHwnd && hdr.code == nmDblClk && nativeDashCfg.OnPeekOrFocus != nil {
					ids := getSelectedOrAllIDs(false)
					if len(ids) > 0 {
						go nativeDashCfg.OnPeekOrFocus(ids[0])
					}
				}
			}
			return 0
		case wmDashShow:
			_, _, _ = procShowWindow.Call(hwnd, swRestore)
			FocusWindow(hwnd)
			refreshRows()
			return 0
		case wmClose:
			_, _, _ = procShowWindow.Call(hwnd, swHide)
			TrimSelfWorkingSet()
			return 0
		case wmDashDestroy:
			_, _, _ = procKillTimer.Call(hwnd, idRefreshTimer)
			_, _, _ = procDestroyWindow.Call(hwnd)
			return 0
		case wmDestroy:
			if fontHwnd != 0 {
				_, _, _ = procDeleteObject.Call(fontHwnd)
				fontHwnd = 0
			}
			_, _, _ = procPostQuitMessage.Call(0)
			return 0
		}
		r, _, _ := procDefWindowProcW.Call(hwnd, uintptr(msg), wParam, lParam)
		return r
	})

	wc := wndClassExW{
		cbSize:        uint32(unsafe.Sizeof(wndClassExW{})),
		lpfnWndProc:   wndProc,
		hInstance:     hInst,
		hIcon:         hIcon,
		hIconSm:       hIcon,
		hCursor:       hCursor,
		hbrBackground: colorBtnFace + 1,
		lpszClassName: clsName,
	}
	_, _, _ = procRegisterClassExW.Call(uintptr(unsafe.Pointer(&wc)))

	hwnd, _, _ := procCreateWindowExW.Call(
		0,
		uintptr(unsafe.Pointer(clsName)),
		uintptr(unsafe.Pointer(titlePtr)),
		wsOverlappedWindow|wsClipChildren,
		uintptr(sc(100)), uintptr(sc(80)), uintptr(sc(1120)), uintptr(sc(580)),
		0, 0, hInst, 0,
	)
	if hwnd == 0 {
		return
	}
	nativeDashHwnd.Store(hwnd)
	defer nativeDashHwnd.Store(0)

	fontFace, _ := syscall.UTF16PtrFromString("Segoe UI")
	fontHeight := int32(-sc(13))
	fontHwnd, _, _ = procCreateFontW.Call(
		uintptr(uint32(fontHeight)),
		0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0,
		uintptr(unsafe.Pointer(fontFace)),
	)

	btnCls, _ := syscall.UTF16PtrFromString("BUTTON")
	type btnSpec struct {
		id   uintptr
		text string
		w    int
	}
	buttons := []btnSpec{
		{idBtnStartVis, "▶ Mở Có Hình", 104},
		{idBtnStartHL, "● Treo Ngầm", 94},
		{idBtnStop, "■ Dừng", 68},
		{idBtnArrange, "⊞ Xếp Lưới", 86},
		{idBtnFlagBlack, "⚑ Cờ Đen", 80},
		{idBtnFlagOff, "⚐ Tắt Cờ", 74},
		{idBtnEcoGrid, "⚡ Ẩn Map (Lưới)", 118},
		{idBtnPeek, "◉ Soi Tab", 80},
		{idBtnWebUI, "🌐 Web Cài Đặt (Profile/Acc/Bang)", 236},
	}
	bx := sc(8)
	by := sc(8)
	bhPx := sc(28)
	gapPx := sc(6)
	for _, b := range buttons {
		tp, _ := syscall.UTF16PtrFromString(b.text)
		bw := sc(b.w)
		bh, _, _ := procCreateWindowExW.Call(
			0, uintptr(unsafe.Pointer(btnCls)), uintptr(unsafe.Pointer(tp)),
			wsChild|wsVisible|wsTabStop|bsPushButton,
			uintptr(bx), uintptr(by), uintptr(bw), uintptr(bhPx),
			hwnd, b.id, hInst, 0,
		)
		if bh != 0 && fontHwnd != 0 {
			_, _, _ = procSendMessageW.Call(bh, wmSetFont, fontHwnd, 1)
		}
		if b.id == idBtnEcoGrid {
			ecoBtnHwnd = bh
		}
		bx += bw + gapPx
	}

	lvCls, _ := syscall.UTF16PtrFromString("SysListView32")
	lvHwnd, _, _ = procCreateWindowExW.Call(
		0, uintptr(unsafe.Pointer(lvCls)), 0,
		wsChild|wsVisible|wsBorder|lvsReport|lvsShowSelAlways,
		uintptr(sc(8)), uintptr(sc(44)), uintptr(sc(1088)), uintptr(sc(464)),
		hwnd, idListView, hInst, 0,
	)
	if lvHwnd != 0 {
		if fontHwnd != 0 {
			_, _, _ = procSendMessageW.Call(lvHwnd, wmSetFont, fontHwnd, 1)
		}
		ex := uintptr(lvsExFullRowSelect | lvsExGridLines | lvsExCheckboxes | lvsExDoubleBuffer)
		_, _, _ = procSendMessageW.Call(lvHwnd, lvmSetExtendedListViewSty, ex, ex)

		cols := []struct {
			title string
			w     int32
		}{
			{"#", int32(sc(46))},
			{"Tài khoản / NV", int32(sc(150))},
			{"SV", int32(sc(58))},
			{"Trạng thái", int32(sc(76))},
			{"Map / Khu", int32(sc(90))},
			{"NV", int32(sc(56))},
			{"SM (+SM/p)", int32(sc(128))},
			{"Đòn/p", int32(sc(56))},
			{"TĐLT", int32(sc(64))},
			{"Cờ", int32(sc(46))},
			{"Chi tiết", int32(sc(290))},
		}
		for i, c := range cols {
			tp, _ := syscall.UTF16PtrFromString(c.title)
			col := lvColumnW{
				mask:     lvcfFmt | lvcfWidth | lvcfText | lvcfSubItem,
				fmt:      lvcfmtLeft,
				cx:       c.w,
				pszText:  tp,
				iSubItem: int32(i),
			}
			_, _, _ = procSendMessageW.Call(lvHwnd, lvmInsertColumnW, uintptr(i), uintptr(unsafe.Pointer(&col)))
		}
	}

	stCls, _ := syscall.UTF16PtrFromString("STATIC")
	stInit, _ := syscall.UTF16PtrFromString("QLTK Siêu Nhẹ (~10MB RAM · không mở Edge) — Bấm 🌐 Web Cài Đặt khi cần sửa Profile / Thêm Acc / Bang")
	statusHwnd, _, _ = procCreateWindowExW.Call(
		0, uintptr(unsafe.Pointer(stCls)), uintptr(unsafe.Pointer(stInit)),
		wsChild|wsVisible|ssLeft|ssCenterImage,
		uintptr(sc(10)), uintptr(sc(514)), uintptr(sc(1084)), uintptr(sc(22)),
		hwnd, idStatusLabel, hInst, 0,
	)
	if statusHwnd != 0 && fontHwnd != 0 {
		_, _, _ = procSendMessageW.Call(statusHwnd, wmSetFont, fontHwnd, 1)
	}

	layoutControls(hwnd)
	refreshRows()
	_, _, _ = procSetTimer.Call(hwnd, idRefreshTimer, 1000, 0)
	if !nativeDashCfg.StartMinimized {
		_, _, _ = procShowWindow.Call(hwnd, swShow)
	}
	TrimSelfWorkingSet()

	var m winMsg
	for {
		ret, _, _ := procGetMessageW.Call(uintptr(unsafe.Pointer(&m)), 0, 0, 0)
		if int32(ret) <= 0 {
			break
		}
		_, _, _ = procTranslateMessage.Call(uintptr(unsafe.Pointer(&m)))
		_, _, _ = procDispatchMessageW.Call(uintptr(unsafe.Pointer(&m)))
	}
}

func itoaSimple(n int) string {
	if n == 0 {
		return "0"
	}
	var buf [16]byte
	i := len(buf)
	neg := n < 0
	if neg {
		n = -n
	}
	for n > 0 {
		i--
		buf[i] = byte('0' + n%10)
		n /= 10
	}
	if neg {
		i--
		buf[i] = '-'
	}
	return string(buf[i:])
}
