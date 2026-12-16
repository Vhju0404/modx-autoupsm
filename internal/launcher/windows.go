//go:build windows

package launcher

import (
	"bytes"
	"encoding/json"
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"strconv"
	"strings"
	"sync"
	"syscall"
	"time"
	"unsafe"

	"hteam/modx-autoskh/internal/model"
)

var (
	kernel32                  = syscall.NewLazyDLL("kernel32.dll")
	procCreateMutexW          = kernel32.NewProc("CreateMutexW")
	procGetCurrentThreadId    = kernel32.NewProc("GetCurrentThreadId")
	psapi                     = syscall.NewLazyDLL("psapi.dll")
	procGetProcessMemoryInfo  = psapi.NewProc("GetProcessMemoryInfo")
	procEmptyWorkingSet       = psapi.NewProc("EmptyWorkingSet")
	user32                    = syscall.NewLazyDLL("user32.dll")
	procEnumWindows           = user32.NewProc("EnumWindows")
	procGetWindowThreadProcID = user32.NewProc("GetWindowThreadProcessId")
	procIsWindow              = user32.NewProc("IsWindow")
	procIsWindowVisible       = user32.NewProc("IsWindowVisible")
	procIsIconic              = user32.NewProc("IsIconic")
	procGetWindowTextW        = user32.NewProc("GetWindowTextW")
	procGetClassNameW         = user32.NewProc("GetClassNameW")
	procSetWindowTextW        = user32.NewProc("SetWindowTextW")
	procMoveWindow            = user32.NewProc("MoveWindow")
	procSetWindowPos          = user32.NewProc("SetWindowPos")
	procGetWindowRect         = user32.NewProc("GetWindowRect")
	procGetForegroundWindow   = user32.NewProc("GetForegroundWindow")
	procSetForegroundWindow   = user32.NewProc("SetForegroundWindow")
	procAttachThreadInput     = user32.NewProc("AttachThreadInput")
	procShowWindow            = user32.NewProc("ShowWindow")
	procSystemParametersInfoW = user32.NewProc("SystemParametersInfoW")
	procIsHungAppWindow       = user32.NewProc("IsHungAppWindow")
	procPostMessageW          = user32.NewProc("PostMessageW")
)

const (
	swHide                  = 0
	swShowNoActivate        = 4
	swShow                  = 5
	swRestore               = 9
	swpNoSize               = 0x0001
	swpNoMove               = 0x0002
	swpNoActivate           = 0x0010
	swpShowWindow           = 0x0040
	hwndTopMost             = ^uintptr(0)
	hwndNoTopMost           = ^uintptr(1)
	spiGetWorkArea          = 0x0030
	wmClose                 = 0x0010
	processQueryLimitedInfo = 0x1000
	processQueryInformation = 0x0400
	processVMRead           = 0x0010
	processSetQuota         = 0x0100
	processTerminate        = 0x0001
	errorAlreadyExists      = 183
)

type rect struct {
	Left, Top, Right, Bottom int32
}

type processMemoryCounters struct {
	CB                         uint32
	PageFaultCount             uint32
	PeakWorkingSetSize         uintptr
	WorkingSetSize             uintptr
	QuotaPeakPagedPoolUsage    uintptr
	QuotaPagedPoolUsage        uintptr
	QuotaPeakNonPagedPoolUsage uintptr
	QuotaNonPagedPoolUsage     uintptr
	PagefileUsage              uintptr
	PeakPagefileUsage          uintptr
}

// LaunchSpec tham số đầy đủ để khởi chạy 1 tab game sạch.
type LaunchSpec struct {
	GameExePath  string
	RuntimeDir   string
	Account      model.Account
	Server       model.ServerConfig
	Profile      model.FarmProfile
	ProxyStr     string // "home" hoặc "host:port:user:pass"
	ProxyType    string // "http" | "socks5"
	SocketPort   int
	WindowWidth  int
	WindowHeight int
	Headless     bool
	HideWindow   bool
	PrivacyMode   bool
	DisplayAlias  string
	TitlePrefix   string
	ClanJoinMode  string
	LaunchSeq     uint64
	OnWindowReady func(pid int, hwnd uintptr)
}

// LaunchResult thông tin tiến trình vừa mở.
type LaunchResult struct {
	PID   int
	HWND  uintptr
	Title string
}

// AcquireSingleInstance giữ mutex đặt tên để tránh mở trùng 2 bản QLTK đụng cổng.
func AcquireSingleInstance(name string) (uintptr, bool) {
	p, err := syscall.UTF16PtrFromString(name)
	if err != nil {
		return 0, true
	}
	h, _, lastErr := procCreateMutexW.Call(0, 0, uintptr(unsafe.Pointer(p)))
	if h == 0 {
		return 0, true
	}
	if errno, ok := lastErr.(syscall.Errno); ok && errno == errorAlreadyExists {
		_ = syscall.CloseHandle(syscall.Handle(h))
		return 0, false
	}
	return h, true
}

// ReleaseSingleInstance giải phóng mutex khi thoát hoàn toàn.
func ReleaseSingleInstance(h uintptr) {
	if h != 0 {
		_ = syscall.CloseHandle(syscall.Handle(h))
	}
}

// OpenAppWindow mở giao diện QLTK dạng cửa sổ app gọn gàng (Edge/Chrome --app) hoặc trình duyệt mặc định (Win 2012 R2).
func OpenAppWindow(url string) {
	pf := os.Getenv("ProgramFiles")
	pf86 := os.Getenv("ProgramFiles(x86)")
	localApp := os.Getenv("LOCALAPPDATA")

	candidates := []string{
		filepath.Join(pf86, "Microsoft", "Edge", "Application", "msedge.exe"),
		filepath.Join(pf, "Microsoft", "Edge", "Application", "msedge.exe"),
		filepath.Join(pf, "Google", "Chrome", "Application", "chrome.exe"),
		filepath.Join(pf86, "Google", "Chrome", "Application", "chrome.exe"),
		filepath.Join(localApp, "Google", "Chrome", "Application", "chrome.exe"),
		filepath.Join(pf, "BraveSoftware", "Brave-Browser", "Application", "brave.exe"),
	}
	uiProfileDir := filepath.Join(os.TempDir(), "ModX_AutoUpSM_UI")
	for _, exe := range candidates {
		if exe == "" {
			continue
		}
		if _, err := os.Stat(exe); err == nil {
			cmd := exec.Command(exe,
				"--app="+url,
				"--user-data-dir="+uiProfileDir,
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
				"--disable-features=msEdgeSidebarV2,msUndersideButton,Translate,OptimizationHints,msHubApps",
			)
			if err := cmd.Start(); err == nil {
				go func() { _ = cmd.Wait() }()
				return
			}
		}
	}
	// Fallback cho VPS Win Server 2012 R2 không có Edge/Chrome
	cmd := exec.Command("rundll32.exe", "url.dll,FileProtocolHandler", url)
	if err := cmd.Start(); err == nil {
		go func() { _ = cmd.Wait() }()
	}
}

// FormatProxyURI chuẩn hóa proxy từ QLTK ("home" | "host:port" | "host:port:user:pass" | URI) sang chuẩn ModProxy.
func FormatProxyURI(raw, proxyType string) string {
	s := strings.TrimSpace(raw)
	if s == "" || strings.EqualFold(s, "home") || strings.EqualFold(s, "direct") {
		return ""
	}
	if strings.Contains(s, "://") {
		return s
	}
	scheme := strings.ToLower(strings.TrimSpace(proxyType))
	if scheme != "socks5" {
		scheme = "http"
	}
	parts := strings.Split(s, ":")
	if len(parts) == 2 {
		return fmt.Sprintf("%s://%s:%s", scheme, parts[0], parts[1])
	}
	if len(parts) >= 4 {
		pass := strings.Join(parts[3:], ":")
		return fmt.Sprintf("%s://%s:%s@%s:%s", scheme, parts[2], pass, parts[0], parts[1])
	}
	return s
}

// BuildLaunchPayload tạo gói JSON truyền qua STDIN cho NroClient250.exe --stdin-launch (không lộ mật khẩu trên CLI).
func BuildLaunchPayload(spec LaunchSpec, profilePath, winTitle string) ([]byte, error) {
	zoneMode := spec.Account.ZoneMode
	if zoneMode == "" || zoneMode == "profile" {
		zoneMode = spec.Profile.ZoneStrategy
	}
	zoneID := spec.Account.ZoneID
	if spec.Account.ZoneMode == "" || spec.Account.ZoneMode == "profile" {
		zoneID = spec.Profile.FixedZoneID
	}

	ecoMode := "lite"
	if spec.Headless || spec.Profile.BlackScreenVPS {
		ecoMode = "blackout"
	}
	fps := spec.Profile.TargetFPS
	if fps < 6 || fps > 60 {
		fps = 12
	}
	spd := spec.Profile.GameSpeed
	if spd < 1.0 {
		spd = 2.0
	} else if spd > 4.0 {
		spd = 4.0
	}

	payload := map[string]interface{}{
		"accountId":   spec.Account.ID,
		"username":    spec.Account.Username,
		"password":    spec.Account.Password,
		"customHost":  spec.Server.Host,
		"customPort":  spec.Server.Port,
		"proxy":       FormatProxyURI(spec.ProxyStr, spec.ProxyType),
		"ipcPort":     spec.SocketPort,
		"windowTitle": winTitle,
		"hidden":      spec.Headless || spec.HideWindow,
		"ecoMode":     ecoMode,
		"speed":       spd,
		"fps":         fps,
		"maskCred":    spec.PrivacyMode,
		"autoRelog":   true,
		"extra": map[string]string{
			"upsmProtocol":        "1",
			"profileFile":         profilePath,
			"serverId":            spec.Server.ID,
			"mapId":               strconv.Itoa(spec.Account.MapID),
			"zoneMode":            zoneMode,
			"zoneId":              strconv.Itoa(zoneID),
			"cx":                  strconv.Itoa(spec.Account.CoordX),
			"cy":                  strconv.Itoa(spec.Account.CoordY),
			"gender":              strconv.Itoa(spec.Account.PreferredGender),
			"titleExpiry":         strconv.FormatInt(spec.Account.TitleExpiryMs, 10),
			"autoRegUser":         boolFlagStr(spec.Account.PendingReg),
			"isGuestUser":         boolFlagStr(spec.Account.IsGuestUser),
			"targetTaskOverride":  strconv.Itoa(spec.Account.TargetTaskOverride),
			"targetPowerOverride": strconv.FormatInt(spec.Account.TargetPowerOverride, 10),
			"accountRole":         spec.Account.AccountRole,
			"assignedClanId":      strconv.Itoa(spec.Account.AssignedClanID),
			"assignedClanName":    spec.Account.AssignedClanName,
			"clanJoinMode":        spec.ClanJoinMode,
		},
	}
	return json.Marshal(payload)
}

// StartGame ghi profile JSON riêng của acc rồi mở NroClient250.exe (--stdin-launch) và đặt tên cửa sổ.
func StartGame(spec LaunchSpec) (LaunchResult, error) {
	exePath := spec.GameExePath
	if !filepath.IsAbs(exePath) {
		cand := exePath
		if wd, err := os.Getwd(); err == nil {
			cand = filepath.Join(wd, exePath)
		}
		if _, err := os.Stat(cand); err != nil {
			if selfExe, err2 := os.Executable(); err2 == nil {
				alt := filepath.Join(filepath.Dir(selfExe), exePath)
				if _, err3 := os.Stat(alt); err3 == nil {
					cand = alt
				}
			}
		}
		exePath = cand
	}
	if _, err := os.Stat(exePath); err != nil {
		return LaunchResult{}, fmt.Errorf("không tìm thấy file game: %s", exePath)
	}

	// Ghi file cấu hình profile riêng cho acc (tránh xung đột giữa các tab)
	profilePath := filepath.Join(spec.RuntimeDir, fmt.Sprintf("profile_%s.json", sanitizeFile(spec.Account.ID)))
	if b, err := json.Marshal(spec.Profile); err == nil {
		_ = os.WriteFile(profilePath, b, 0o600)
	}

	titleName := spec.Account.Username
	if spec.PrivacyMode {
		if strings.TrimSpace(spec.DisplayAlias) != "" {
			titleName = spec.DisplayAlias
		} else {
			titleName = "Acc ***"
		}
	}
	pfx := strings.TrimSpace(spec.TitlePrefix)
	if pfx == "" {
		pfx = "MODX-SM"
	}
	title := fmt.Sprintf("%s | %s | %s", pfx, titleName, spec.Server.Name)

	stdinPayload, err := BuildLaunchPayload(spec, profilePath, title)
	if err != nil {
		return LaunchResult{}, fmt.Errorf("lỗi đóng gói launch JSON: %w", err)
	}

	winW := spec.WindowWidth
	winH := spec.WindowHeight
	if winW <= 0 {
		winW = 380
	} else if winW < 160 {
		winW = 160
	}
	if winH <= 0 {
		winH = 240
	} else if winH < 120 {
		winH = 120
	}

	args := []string{
		"--size", fmt.Sprintf("%dx%d", winW, winH),
		"--stdin-launch",
	}

	cmd := exec.Command(exePath, args...)
	cmd.Dir = filepath.Dir(exePath)
	cmd.Stdin = bytes.NewReader(append(stdinPayload, '\n'))
	if spec.Headless || spec.HideWindow {
		cmd.SysProcAttr = &syscall.SysProcAttr{HideWindow: true}
	}
	if err := cmd.Start(); err != nil {
		return LaunchResult{}, fmt.Errorf("lỗi mở game: %w", err)
	}
	pid := cmd.Process.Pid
	go func() {
		_ = cmd.Wait()
	}()

	if spec.Headless {
		return LaunchResult{PID: pid, HWND: 0, Title: title}, nil
	}
	// Không block luồng mở tab chờ cửa sổ hiện! Trả PID ngay lập tức (<30ms)
	// và tìm HWND / đặt tiêu đề / ẩn cửa sổ bất đồng bộ ở nền để mở 5-50 tab siêu nhanh.
	go func(targetPID int, winTitle string, hide bool, onReady func(int, uintptr)) {
		deadline := time.Now().Add(12 * time.Second)
		for time.Now().Before(deadline) {
			hwnd := FindAnyMainWindowByPID(targetPID)
			if hwnd != 0 {
				SetWindowTitle(hwnd, winTitle)
				if hide {
					HideWindow(hwnd)
				}
				if onReady != nil {
					onReady(targetPID, hwnd)
				}
				return
			}
			if !IsProcessAlive(targetPID) {
				return
			}
			time.Sleep(120 * time.Millisecond)
		}
	}(pid, title, spec.HideWindow, spec.OnWindowReady)

	return LaunchResult{PID: pid, HWND: 0, Title: title}, nil
}

// IsProcessAlive kiểm tra PID còn đang sống hay đã thoát (tương thích Win 7 / Win 2012 R2 -> Win 11).
func IsProcessAlive(pid int) bool {
	if pid <= 0 {
		return false
	}
	h, err := syscall.OpenProcess(processQueryLimitedInfo, false, uint32(pid))
	if err != nil {
		return false
	}
	defer syscall.CloseHandle(h)
	var code uint32
	if err := syscall.GetExitCodeProcess(h, &code); err != nil {
		return false
	}
	return code == 259 // STILL_ACTIVE
}

// GetProcessMemoryKB đọc Private Commit (KB) & WorkingSet (KB) thật của 1 tiến trình qua psapi.dll.
func GetProcessMemoryKB(pid int) (privKB int, wsKB int) {
	if pid <= 0 {
		return 0, 0
	}
	h, err := syscall.OpenProcess(processQueryInformation|processVMRead, false, uint32(pid))
	if err != nil {
		h, err = syscall.OpenProcess(processQueryLimitedInfo, false, uint32(pid))
		if err != nil {
			return 0, 0
		}
	}
	defer syscall.CloseHandle(h)
	var pmc processMemoryCounters
	pmc.CB = uint32(unsafe.Sizeof(pmc))
	r, _, _ := procGetProcessMemoryInfo.Call(uintptr(h), uintptr(unsafe.Pointer(&pmc)), uintptr(pmc.CB))
	if r == 0 {
		return 0, 0
	}
	privKB = int(pmc.PagefileUsage / 1024)
	wsKB = int(pmc.WorkingSetSize / 1024)
	if privKB <= 0 && wsKB > 0 {
		privKB = wsKB
	}
	return privKB, wsKB
}

// GetProcessMemoryMB đọc WorkingSet RAM thật (MB) của 1 tiến trình game qua psapi.dll (chuẩn Win 2012 R2+).
func GetProcessMemoryMB(pid int) int {
	_, wsKB := GetProcessMemoryKB(pid)
	return wsKB / 1024
}

// TrimProcessWorkingSet gọi EmptyWorkingSet (psapi.dll) thu gọn phần RAM rảnh của tab game.
func TrimProcessWorkingSet(pid int) {
	if pid <= 0 {
		return
	}
	h, err := syscall.OpenProcess(processQueryInformation|processSetQuota, false, uint32(pid))
	if err != nil {
		return
	}
	defer syscall.CloseHandle(h)
	_, _, _ = procEmptyWorkingSet.Call(uintptr(h))
}

// KillProcess diệt tiến trình game an toàn.
func KillProcess(pid int) error {
	if pid <= 0 {
		return nil
	}
	h, err := syscall.OpenProcess(processTerminate, false, uint32(pid))
	if err != nil {
		return nil
	}
	defer syscall.CloseHandle(h)
	return syscall.TerminateProcess(h, 1)
}

// IsWindowHung kiểm tra cửa sổ game có bị treo (Not Responding) không.
func IsWindowHung(hwnd uintptr) bool {
	if hwnd == 0 {
		return false
	}
	r, _, _ := procIsHungAppWindow.Call(hwnd)
	return r != 0
}

var (
	enumWinMu            sync.Mutex
	findWinTargetPID     int
	findWinIncludeHidden bool
	findWinHost          uintptr
	findWinFallback      uintptr
	findWinCallback      = syscall.NewCallback(enumFindMainWindowProc)
	crashDlgCallback     = syscall.NewCallback(enumCloseCrashDialogsProc)
)

func enumFindMainWindowProc(hwnd uintptr, lparam uintptr) uintptr {
	if !findWinIncludeHidden {
		vis, _, _ := procIsWindowVisible.Call(hwnd)
		if vis == 0 {
			return 1
		}
	}
	var wpid uint32
	_, _, _ = procGetWindowThreadProcID.Call(hwnd, uintptr(unsafe.Pointer(&wpid)))
	if int(wpid) != findWinTargetPID {
		return 1
	}
	var clsBuf [64]uint16
	n, _, _ := procGetClassNameW.Call(hwnd, uintptr(unsafe.Pointer(&clsBuf[0])), uintptr(len(clsBuf)))
	cls := ""
	if n > 0 {
		cls = syscall.UTF16ToString(clsBuf[:n])
	}
	if cls == "NroClient250_HostClass" {
		findWinHost = hwnd
		return 0
	}
	if findWinIncludeHidden {
		return 1
	}
	lowCls := strings.ToLower(cls)
	if strings.Contains(lowCls, "uac") || strings.Contains(lowCls, "ime") || strings.Contains(lowCls, "tooltip") {
		return 1
	}
	if findWinFallback == 0 {
		var r rect
		if ok, _, _ := procGetWindowRect.Call(hwnd, uintptr(unsafe.Pointer(&r))); ok != 0 {
			if (r.Right-r.Left) >= 100 && (r.Bottom-r.Top) >= 80 {
				findWinFallback = hwnd
			}
		}
	}
	return 1
}

func findMainWindowByPIDWithOpts(pid int, includeHidden bool) uintptr {
	if pid <= 0 {
		return 0
	}
	enumWinMu.Lock()
	defer enumWinMu.Unlock()
	findWinTargetPID = pid
	findWinIncludeHidden = includeHidden
	findWinHost = 0
	findWinFallback = 0
	_, _, _ = procEnumWindows.Call(findWinCallback, 0)
	if findWinHost != 0 {
		return findWinHost
	}
	return findWinFallback
}

// FindMainWindowByPID tìm đúng cửa sổ game chính đang hiển thị (dùng callback singleton không rò rỉ slot Win32 khi chạy 24/7).
func FindMainWindowByPID(pid int) uintptr {
	return findMainWindowByPIDWithOpts(pid, false)
}

// FindAnyMainWindowByPID tìm cửa sổ NroClient250_HostClass kể cả khi đang bị ẩn hoặc thu nhỏ.
func FindAnyMainWindowByPID(pid int) uintptr {
	if h := findMainWindowByPIDWithOpts(pid, false); h != 0 {
		return h
	}
	return findMainWindowByPIDWithOpts(pid, true)
}

// IsWindowValid kiểm tra HWND còn tồn tại trong hệ điều hành không.
func IsWindowValid(hwnd uintptr) bool {
	if hwnd == 0 {
		return false
	}
	r, _, _ := procIsWindow.Call(hwnd)
	return r != 0
}

// SetWindowTitle đổi tiêu đề cửa sổ game.
func SetWindowTitle(hwnd uintptr, title string) {
	if hwnd == 0 {
		return
	}
	p, err := syscall.UTF16PtrFromString(title)
	if err != nil {
		return
	}
	_, _, _ = procSetWindowTextW.Call(hwnd, uintptr(unsafe.Pointer(p)))
}

func raiseWindowNoActivate(hwnd uintptr) {
	if !IsWindowValid(hwnd) {
		return
	}
	if iconic, _, _ := procIsIconic.Call(hwnd); iconic != 0 {
		_, _, _ = procShowWindow.Call(hwnd, swRestore)
	} else if vis, _, _ := procIsWindowVisible.Call(hwnd); vis == 0 {
		_, _, _ = procShowWindow.Call(hwnd, swShowNoActivate)
	}
	flags := uintptr(swpNoMove | swpNoSize | swpNoActivate | swpShowWindow)
	_, _, _ = procSetWindowPos.Call(hwnd, hwndTopMost, 0, 0, 0, 0, flags)
	_, _, _ = procSetWindowPos.Call(hwnd, hwndNoTopMost, 0, 0, 0, 0, flags)
}

// IsWindowVisible kiểm tra cửa sổ đang hiển thị (chưa bị SW_HIDE).
func IsWindowVisible(hwnd uintptr) bool {
	if !IsWindowValid(hwnd) {
		return false
	}
	vis, _, _ := procIsWindowVisible.Call(hwnd)
	return vis != 0
}

// HideWindow ẩn hẳn cửa sổ khỏi màn hình lẫn thanh Taskbar Windows (SW_HIDE) nhưng vẫn giữ tiến trình sống ngầm.
func HideWindow(hwnd uintptr) {
	if !IsWindowValid(hwnd) {
		return
	}
	_, _, _ = procShowWindow.Call(hwnd, swHide)
}

// ShowAndRaiseWindow khôi phục cửa sổ nếu đang ẩn/thu nhỏ và đưa lên trên bảng QLTK mà không giật focus gõ phím.
func ShowAndRaiseWindow(hwnd uintptr) {
	raiseWindowNoActivate(hwnd)
}

// FocusWindow khôi phục và đưa cửa sổ game lên trên cùng (vượt Foreground Lock khi gọi từ tiến trình nền).
func FocusWindow(hwnd uintptr) {
	if !IsWindowValid(hwnd) {
		return
	}
	if iconic, _, _ := procIsIconic.Call(hwnd); iconic != 0 {
		_, _, _ = procShowWindow.Call(hwnd, swRestore)
	} else if vis, _, _ := procIsWindowVisible.Call(hwnd); vis == 0 {
		_, _, _ = procShowWindow.Call(hwnd, swShow)
	}
	raiseWindowNoActivate(hwnd)

	fg, _, _ := procGetForegroundWindow.Call()
	if fg != 0 && fg != hwnd {
		var fgPid uint32
		fgTid, _, _ := procGetWindowThreadProcID.Call(fg, uintptr(unsafe.Pointer(&fgPid)))
		curTid, _, _ := procGetCurrentThreadId.Call()
		if fgTid != 0 && curTid != 0 && fgTid != curTid {
			_, _, _ = procAttachThreadInput.Call(curTid, fgTid, 1)
			_, _, _ = procSetForegroundWindow.Call(hwnd)
			_, _, _ = procAttachThreadInput.Call(curTid, fgTid, 0)
			return
		}
	}
	_, _, _ = procSetForegroundWindow.Call(hwnd)
}

// ArrangeGrid tự xếp lưới tất cả cửa sổ game vừa khít WorkArea màn hình.
func ArrangeGrid(hwnds []uintptr, targetW, targetH int) {
	ArrangeGridWithOptions(hwnds, targetW, targetH, false)
}

// ArrangeGridWithOptions xếp lưới các cửa sổ theo đúng thứ tự; khi bringToFront=true sẽ khôi phục tab thu nhỏ/ẩn và đẩy lên trên QLTK.
func ArrangeGridWithOptions(hwnds []uintptr, targetW, targetH int, bringToFront bool) {
	valid := make([]uintptr, 0, len(hwnds))
	for _, h := range hwnds {
		if !IsWindowValid(h) {
			continue
		}
		if bringToFront {
			if iconic, _, _ := procIsIconic.Call(h); iconic != 0 {
				_, _, _ = procShowWindow.Call(h, swRestore)
			} else if vis, _, _ := procIsWindowVisible.Call(h); vis == 0 {
				_, _, _ = procShowWindow.Call(h, swShowNoActivate)
			}
			valid = append(valid, h)
			continue
		}
		vis, _, _ := procIsWindowVisible.Call(h)
		iconic, _, _ := procIsIconic.Call(h)
		if vis != 0 && iconic == 0 {
			valid = append(valid, h)
		}
	}
	if len(valid) == 0 {
		return
	}
	// Giữ nguyên thứ tự caller truyền vào (tab mở trước đứng trước, tab mở sau nối tiếp ở sau — KHÔNG sort theo HWND ngẫu nhiên!)

	var wa rect
	_, _, _ = procSystemParametersInfoW.Call(spiGetWorkArea, 0, uintptr(unsafe.Pointer(&wa)), 0)
	areaW := int(wa.Right - wa.Left)
	if areaW <= 0 {
		areaW = 1920
	}
	areaH := int(wa.Bottom - wa.Top)
	if areaH <= 0 {
		areaH = 1032
	}

	x := int(wa.Left)
	y := int(wa.Top)
	rowMaxH := 0

	for _, h := range valid {
		w := targetW
		ht := targetH
		var r rect
		if ok, _, _ := procGetWindowRect.Call(h, uintptr(unsafe.Pointer(&r))); ok != 0 {
			rw := int(r.Right - r.Left)
			rh := int(r.Bottom - r.Top)
			if rw > 100 && rh > 80 && rw <= areaW && rh <= areaH {
				w = rw
				ht = rh
			}
		}
		if w > areaW {
			w = areaW
		}
		if ht > areaH {
			ht = areaH
		}
		if x > int(wa.Left) && x+w > int(wa.Right) {
			x = int(wa.Left)
			y += rowMaxH
			rowMaxH = 0
		}
		if int(wa.Top) < int(wa.Bottom) && y+ht > int(wa.Bottom) {
			y = int(wa.Top)
		}
		_, _, _ = procMoveWindow.Call(h, uintptr(x), uintptr(y), uintptr(w), uintptr(ht), 1)
		if bringToFront {
			raiseWindowNoActivate(h)
		}
		x += w
		if ht > rowMaxH {
			rowMaxH = ht
		}
	}
}

func enumCloseCrashDialogsProc(hwnd uintptr, lparam uintptr) uintptr {
	vis, _, _ := procIsWindowVisible.Call(hwnd)
	if vis == 0 {
		return 1
	}
	var buf [256]uint16
	n, _, _ := procGetWindowTextW.Call(hwnd, uintptr(unsafe.Pointer(&buf[0])), uintptr(len(buf)))
	if n == 0 {
		return 1
	}
	title := strings.ToLower(syscall.UTF16ToString(buf[:n]))
	if strings.Contains(title, "fatal error") {
		_, _, _ = procPostMessageW.Call(hwnd, wmClose, 0, 0)
		return 1
	}
	if strings.Contains(title, "nroclient250.exe") {
		var clsBuf [64]uint16
		cn, _, _ := procGetClassNameW.Call(hwnd, uintptr(unsafe.Pointer(&clsBuf[0])), uintptr(len(clsBuf)))
		cls := ""
		if cn > 0 {
			cls = syscall.UTF16ToString(clsBuf[:cn])
		}
		if cls == "#32770" || strings.Contains(title, "application error") || strings.Contains(title, "stopped working") {
			_, _, _ = procPostMessageW.Call(hwnd, wmClose, 0, 0)
		}
	}
	return 1
}

// CloseCrashDialogs đóng popup crash hệ điều hành (#32770 / Application Error) nếu tiến trình game lỗi.
func CloseCrashDialogs() {
	enumWinMu.Lock()
	defer enumWinMu.Unlock()
	_, _, _ = procEnumWindows.Call(crashDlgCallback, 0)
}

func boolFlagStr(v bool) string {
	if v {
		return "1"
	}
	return "0"
}

func sanitizeFile(s string) string {
	var b strings.Builder
	for _, r := range s {
		if (r >= 'a' && r <= 'z') || (r >= 'A' && r <= 'Z') || (r >= '0' && r <= '9') || r == '_' || r == '-' {
			b.WriteRune(r)
		} else {
			b.WriteByte('_')
		}
	}
	return b.String()
}
