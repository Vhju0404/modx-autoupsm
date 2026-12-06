//go:build windows

package launcher

import (
	"bytes"
	"context"
	"net"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"syscall"
	"testing"
	"time"

	"hteam/modx-autoskh/internal/model"
	"hteam/modx-autoskh/internal/protocol"
	"hteam/modx-autoskh/internal/store"
)

// TestRealClientStdinLaunchAndGoHubHandshake chứng minh tiến trình thật game\NroClient250.exe
// nhận JSON qua --stdin-launch, tự nối TCP NDJSON vào Go Hub, gửi chữ ký FNV-1a khớp 1-1
// với store.ComputeSessionSig và thoát sạch khi nhận lệnh exit.
func TestRealClientStdinLaunchAndGoHubHandshake(t *testing.T) {
	exePath, err := filepath.Abs(filepath.Join("..", "..", "game", "NroClient250.exe"))
	if err != nil {
		t.Fatalf("resolve exe path: %v", err)
	}
	if _, err := os.Stat(exePath); err != nil {
		t.Skipf("game\\NroClient250.exe chưa build (%v) — bỏ qua test E2E cross-process", err)
	}

	probeLn, err := net.Listen("tcp", "127.0.0.1:0")
	if err != nil {
		t.Fatalf("alloc ephemeral port: %v", err)
	}
	port := probeLn.Addr().(*net.TCPAddr).Port
	_ = probeLn.Close()

	helloCh := make(chan string, 1)
	const testAccID = "acc_e2e_v250"
	expectedSig := store.ComputeSessionSig(testAccID)

	var hub *protocol.Hub
	hub = protocol.NewHub(port, protocol.Handlers{
		ValidateHello: func(accountID, username string, pid int, sig string) bool {
			return accountID == testAccID && strings.EqualFold(sig, expectedSig)
		},
		OnHello: func(accountID, username string, pid int, sig string) {
			_ = hub.SendTo(accountID, protocol.ServerCmd{
				Cmd:  "session_sync",
				Data: map[string]string{"ack": store.ComputeServerAck(accountID)},
			})
			_ = hub.SendTo(accountID, protocol.ServerCmd{Cmd: "exit"})
			select {
			case helloCh <- sig:
			default:
			}
		},
	})

	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()
	if err := hub.Start(ctx); err != nil {
		t.Fatalf("hub.Start: %v", err)
	}
	defer hub.Close()

	tmpDir := t.TempDir()
	payload, err := BuildLaunchPayload(LaunchSpec{
		Account:    model.Account{ID: testAccID, Username: "u_e2e", Password: "", MapID: -1, ZoneMode: "empty"},
		Server:     model.ServerConfig{Name: "SV1", Host: "127.0.0.1", Port: 1},
		Profile:    model.FarmProfile{TargetFPS: 30, GameSpeed: 1.0, BlackScreenVPS: true, HeadlessMode: true},
		ProxyStr:   "home",
		SocketPort: port,
		Headless:   true,
	}, filepath.Join(tmpDir, "profile_e2e.json"), "E2E")
	if err != nil {
		t.Fatalf("BuildLaunchPayload: %v", err)
	}

	cmd := exec.Command(exePath, "--size", "320x200", "--frames", "120", "--hidden", "--empty", "--stdin-launch")
	cmd.Dir = filepath.Dir(exePath)
	cmd.Env = append(os.Environ(), "NRO250_DATA_DIR="+tmpDir)
	cmd.Stdin = bytes.NewReader(append(payload, '\n'))
	cmd.SysProcAttr = &syscall.SysProcAttr{HideWindow: true}
	if err := cmd.Start(); err != nil {
		t.Fatalf("start NroClient250.exe: %v", err)
	}

	doneCh := make(chan error, 1)
	go func() { doneCh <- cmd.Wait() }()

	select {
	case gotSig := <-helloCh:
		if !strings.EqualFold(gotSig, expectedSig) {
			t.Fatalf("sig mismatch: got=%s want=%s", gotSig, expectedSig)
		}
	case <-time.After(10 * time.Second):
		_ = cmd.Process.Kill()
		t.Fatal("timeout waiting for real NroClient250.exe hello on Go Hub")
	}

	select {
	case waitErr := <-doneCh:
		if waitErr != nil {
			t.Fatalf("NroClient250.exe exited with error after exit cmd: %v", waitErr)
		}
	case <-time.After(6 * time.Second):
		_ = cmd.Process.Kill()
		t.Fatal("NroClient250.exe did not exit cleanly after receiving Go Hub exit cmd")
	}
}
