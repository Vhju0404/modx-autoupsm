package manager

import (
	"context"
	"sync"
	"testing"
	"time"

	"hteam/modx-autoskh/internal/model"
	"hteam/modx-autoskh/internal/protocol"
	"hteam/modx-autoskh/internal/store"
)

func TestHandleCaptcha_LatestWinsNeverDropsSecondImage(t *testing.T) {
	dir := t.TempDir()
	st, err := store.New(dir)
	if err != nil {
		t.Fatalf("store.New: %v", err)
	}
	cfg := st.GetSettings()
	cfg.CaptchaAutoSolve = true
	cfg.CaptchaAPIKey = "test-key-35-chars-valid"
	cfg.SocketPort = 0
	if err := st.SaveSettings(cfg); err != nil {
		t.Fatalf("SaveSettings: %v", err)
	}
	acc := model.Account{
		ID:       "acc_cap_1",
		Username: "UserCapTest",
		ServerID: "sv7",
	}
	if err := st.SaveAccounts([]model.Account{acc}); err != nil {
		t.Fatalf("SaveAccounts: %v", err)
	}

	m := New(st, func() {})
	defer m.cancel()

	oldGate := globalCaptchaGate
	globalCaptchaGate = newCaptchaGateState()
	defer func() { globalCaptchaGate = oldGate }()

	var mu sync.Mutex
	var seenImages []string
	firstStarted := make(chan struct{}, 1)
	releaseFirst := make(chan struct{})
	secondDone := make(chan struct{}, 1)

	oldFn := solveCaptchaFn
	solveCaptchaFn = func(ctx context.Context, rawURL, apiKey, pngBase64 string) (string, int64, error) {
		mu.Lock()
		seenImages = append(seenImages, pngBase64)
		idx := len(seenImages)
		mu.Unlock()
		if idx == 1 {
			firstStarted <- struct{}{}
			<-releaseFirst
			return "111111", 50, nil
		}
		secondDone <- struct{}{}
		return "357913", 45, nil
	}
	defer func() { solveCaptchaFn = oldFn }()

	// Captcha #1 arrives -> starts solving in background
	m.handleCaptcha(acc.ID, protocol.CaptchaPayload{RequestID: "cap_1", ImageB64: "IMG_ONE_BASE64"})
	select {
	case <-firstStarted:
	case <-time.After(2 * time.Second):
		t.Fatal("first captcha solve did not start")
	}

	// Captcha #2 arrives 100ms later (e.g. zone change / refresh) while #1 is in-flight -> MUST be queued, NOT dropped!
	m.handleCaptcha(acc.ID, protocol.CaptchaPayload{RequestID: "cap_2", ImageB64: "IMG_TWO_BASE64"})
	close(releaseFirst)

	select {
	case <-secondDone:
	case <-time.After(3 * time.Second):
		t.Fatal("second captcha was dropped instead of solved!")
	}

	// Wait briefly for worker loop cleanup
	deadline := time.Now().Add(2 * time.Second)
	for time.Now().Before(deadline) {
		globalCaptchaGate.mu.Lock()
		busy := globalCaptchaGate.inFlight[acc.ID]
		globalCaptchaGate.mu.Unlock()
		if !busy {
			break
		}
		time.Sleep(15 * time.Millisecond)
	}

	mu.Lock()
	defer mu.Unlock()
	if len(seenImages) != 2 || seenImages[0] != "IMG_ONE_BASE64" || seenImages[1] != "IMG_TWO_BASE64" {
		t.Fatalf("expected [IMG_ONE_BASE64 IMG_TWO_BASE64], got %v", seenImages)
	}
}
