//go:build windows

package launcher

import (
	"encoding/json"
	"strings"
	"testing"

	"hteam/modx-autoskh/internal/model"
)

// TestEnumWindowsCallbacksExceed2000Limit chứng minh gọi FindMainWindowByPID & CloseCrashDialogs
// trên 2.500 lần liên tiếp KHÔNG bao giờ chạm trần 2.000 callback của Go runtime trên Windows.
func TestEnumWindowsCallbacksExceed2000Limit(t *testing.T) {
	for i := 0; i < 2500; i++ {
		_ = FindMainWindowByPID(99999999)
	}
	for i := 0; i < 100; i++ {
		CloseCrashDialogs()
	}
}

func TestWindowHelpersZeroAndInvalidSafety(t *testing.T) {
	if IsWindowValid(0) || IsWindowValid(0xDEADBEEF) {
		t.Fatal("invalid HWND should return false")
	}
	if h := FindAnyMainWindowByPID(0); h != 0 {
		t.Fatalf("expected 0 for pid 0, got %v", h)
	}
	if h := FindAnyMainWindowByPID(99999999); h != 0 {
		t.Fatalf("expected 0 for nonexistent pid, got %v", h)
	}
	ShowAndRaiseWindow(0)
	FocusWindow(0)
	ArrangeGridWithOptions([]uintptr{0, 0xDEADBEEF}, 380, 240, true)
}

func TestFormatProxyURIAndLaunchPayload(t *testing.T) {
	if got := FormatProxyURI("home", "http"); got != "" {
		t.Fatalf("expected empty for home, got %q", got)
	}
	if got := FormatProxyURI("1.2.3.4:8080:u1:p:2", "socks5"); got != "socks5://u1:p:2@1.2.3.4:8080" {
		t.Fatalf("unexpected socks5 uri: %q", got)
	}
	if got := FormatProxyURI("1.2.3.4:3128", "http"); got != "http://1.2.3.4:3128" {
		t.Fatalf("unexpected http uri: %q", got)
	}

	raw, err := BuildLaunchPayload(LaunchSpec{
		Account: model.Account{ID: "acc1", Username: "u01", Password: "sec!9", MapID: -1, ZoneMode: "empty"},
		Server:  model.ServerConfig{Name: "SV1", Host: "dragon1.teamobi.com", Port: 14445},
		Profile: model.FarmProfile{TargetFPS: 15, GameSpeed: 2.0, BlackScreenVPS: true},
		ProxyStr: "1.2.3.4:8080:u:p", ProxyType: "http", SocketPort: 20278, Headless: true, PrivacyMode: true,
	}, `data\runtime\profile_acc1.json`, "MODX-SM | Acc #1 | SV1")
	if err != nil {
		t.Fatalf("BuildLaunchPayload err: %v", err)
	}
	var m map[string]interface{}
	if err := json.Unmarshal(raw, &m); err != nil {
		t.Fatalf("invalid json: %v", err)
	}
	if m["ecoMode"] != "blackout" || m["proxy"] != "http://u:p@1.2.3.4:8080" {
		t.Fatalf("unexpected payload fields: %s", string(raw))
	}
	if !strings.Contains(string(raw), `"upsmProtocol":"1"`) {
		t.Fatalf("missing upsmProtocol flag: %s", string(raw))
	}

	// Visible managed client defaults to ecoMode="lite" & fps=12 when unset
	visRaw, err := BuildLaunchPayload(LaunchSpec{
		Account: model.Account{ID: "acc2", Username: "u02", Password: "p2", MapID: -1, ZoneMode: "empty"},
		Server:  model.ServerConfig{Name: "SV7", Host: "dragon7.teamobi.com", Port: 14445},
		Profile: model.FarmProfile{TargetFPS: 0, GameSpeed: 2.0, BlackScreenVPS: false},
		ProxyStr: "home", ProxyType: "http", SocketPort: 20278, Headless: false,
	}, `data\runtime\profile_acc2.json`, "MODX-SM | u02 | SV7")
	if err != nil {
		t.Fatalf("visible BuildLaunchPayload err: %v", err)
	}
	var vm map[string]interface{}
	if err := json.Unmarshal(visRaw, &vm); err != nil {
		t.Fatalf("invalid visible json: %v", err)
	}
	if vm["ecoMode"] != "lite" || vm["fps"] != float64(12) {
		t.Fatalf("expected visible ecoMode=lite fps=12, got: %s", string(visRaw))
	}
}
