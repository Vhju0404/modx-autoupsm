package manager

import (
	"context"
	"crypto/sha256"
	"encoding/hex"
	"fmt"
	"hteam/modx-autoskh/internal/captcha"
	"hteam/modx-autoskh/internal/protocol"
	"strings"
	"sync"
	"time"
)

const (
	captchaMinGapSameImg = 3500 * time.Millisecond
	captchaMinGapNewImg  = 350 * time.Millisecond
)

var solveCaptchaFn = captcha.SolveBase64

type captchaGateState struct {
	mu          sync.Mutex
	inFlight    map[string]bool
	pending     map[string]protocol.CaptchaPayload
	lastAt      map[string]time.Time
	lastReqID   map[string]string
	lastImgHash map[string]string
	lastWarn    map[string]time.Time
}

func newCaptchaGateState() *captchaGateState {
	return &captchaGateState{
		inFlight:    make(map[string]bool),
		pending:     make(map[string]protocol.CaptchaPayload),
		lastAt:      make(map[string]time.Time),
		lastReqID:   make(map[string]string),
		lastImgHash: make(map[string]string),
		lastWarn:    make(map[string]time.Time),
	}
}

var globalCaptchaGate = newCaptchaGateState()

func hashCaptchaB64(b64 string) string {
	sum := sha256.Sum256([]byte(b64))
	return hex.EncodeToString(sum[:8])
}

func (m *Manager) handleCaptcha(accountID string, req protocol.CaptchaPayload) {
	acc, hasAcc := m.store.GetAccountByID(accountID)
	if !hasAcc {
		return
	}
	uname := acc.Username
	cfg := m.store.GetSettings()

	if !cfg.CaptchaAutoSolve {
		return
	}

	apiKey := strings.TrimSpace(cfg.CaptchaAPIKey)
	apiURL := captcha.EffectiveURL(cfg.CaptchaURL)
	if apiKey == "" && strings.EqualFold(apiURL, captcha.DefaultAPIURL) {
		globalCaptchaGate.mu.Lock()
		shouldWarn := time.Since(globalCaptchaGate.lastWarn[accountID]) >= 15*time.Second
		if shouldWarn {
			globalCaptchaGate.lastWarn[accountID] = time.Now()
		}
		globalCaptchaGate.mu.Unlock()
		if shouldWarn {
			m.addLog("WARN", uname, "Gặp Captcha nhưng chưa nhập API Key Captcha ở tab Cài Đặt!")
		}
		_ = m.hub.SendTo(accountID, protocol.ServerCmd{
			Cmd:  "captcha_answer",
			Data: map[string]string{"request_id": req.RequestID, "error": "Chưa nhập API Key Captcha"},
		})
		return
	}

	imgHash := hashCaptchaB64(req.ImageB64)
	var waitBeforeSolve time.Duration

	globalCaptchaGate.mu.Lock()
	// Bỏ qua đúng gói trùng request_id
	if req.RequestID != "" && globalCaptchaGate.lastReqID[accountID] == req.RequestID {
		globalCaptchaGate.mu.Unlock()
		return
	}
	// Nếu đang có lượt giải cho acc này: nếu cùng ảnh đang giải -> chỉ cập nhật request_id mới nhất (không vứt đáp án / giải lặp 4 lần); ảnh khác -> lưu pending latest-wins!
	if globalCaptchaGate.inFlight[accountID] {
		if imgHash == globalCaptchaGate.lastImgHash[accountID] {
			if req.RequestID != "" {
				globalCaptchaGate.lastReqID[accountID] = req.RequestID
			}
		} else {
			globalCaptchaGate.pending[accountID] = req
		}
		globalCaptchaGate.mu.Unlock()
		return
	}
	elapsed := time.Since(globalCaptchaGate.lastAt[accountID])
	sameImg := imgHash == globalCaptchaGate.lastImgHash[accountID]
	if sameImg && elapsed < captchaMinGapSameImg {
		globalCaptchaGate.mu.Unlock()
		return
	}
	if !sameImg && elapsed < captchaMinGapNewImg {
		waitBeforeSolve = captchaMinGapNewImg - elapsed
	}
	globalCaptchaGate.inFlight[accountID] = true
	globalCaptchaGate.lastAt[accountID] = time.Now()
	globalCaptchaGate.lastReqID[accountID] = req.RequestID
	globalCaptchaGate.lastImgHash[accountID] = imgHash
	delete(globalCaptchaGate.pending, accountID)
	globalCaptchaGate.mu.Unlock()

	go m.runCaptchaWorker(accountID, uname, apiURL, apiKey, req, waitBeforeSolve)
}

func (m *Manager) runCaptchaWorker(accountID, uname, apiURL, apiKey string, firstReq protocol.CaptchaPayload, initialWait time.Duration) {
	req := firstReq
	wait := initialWait

	for {
		if wait > 0 {
			timer := time.NewTimer(wait)
			select {
			case <-m.ctx.Done():
				timer.Stop()
				globalCaptchaGate.mu.Lock()
				delete(globalCaptchaGate.inFlight, accountID)
				delete(globalCaptchaGate.pending, accountID)
				globalCaptchaGate.mu.Unlock()
				return
			case <-timer.C:
			}
			wait = 0
		}

		ctx, cancel := context.WithTimeout(m.ctx, 16*time.Second)
		ans, ms, err := solveCaptchaFn(ctx, apiURL, apiKey, req.ImageB64)
		cancel()

		// Kiểm tra xem trong lúc đang giải ảnh cũ đã có ảnh mới thay thế chưa
		globalCaptchaGate.mu.Lock()
		latestReqID := globalCaptchaGate.lastReqID[accountID]
		if latestReqID == "" {
			latestReqID = req.RequestID
		}
		nextReq, hasPending := globalCaptchaGate.pending[accountID]
		if hasPending {
			delete(globalCaptchaGate.pending, accountID)
			globalCaptchaGate.lastAt[accountID] = time.Now()
			globalCaptchaGate.lastReqID[accountID] = nextReq.RequestID
			globalCaptchaGate.lastImgHash[accountID] = hashCaptchaB64(nextReq.ImageB64)
		} else {
			delete(globalCaptchaGate.inFlight, accountID)
		}
		globalCaptchaGate.mu.Unlock()

		if err != nil {
			m.addLog("WARN", uname, fmt.Sprintf("Giải Captcha lỗi (%dms): %s", ms, err.Error()))
			_ = m.hub.SendTo(accountID, protocol.ServerCmd{
				Cmd:  "captcha_answer",
				Data: map[string]string{"request_id": latestReqID, "error": err.Error()},
			})
		} else if !hasPending {
			// Chỉ gửi đáp án khi không có ảnh mới hơn đang chờ thay thế (tránh bắn đáp án của ảnh cũ vào ảnh mới)
			m.mu.Lock()
			rt := m.getOrCreateRuntimeLocked(accountID)
			appendAccHistoryLocked(rt, fmt.Sprintf("[CAPTCHA] Đã giải %s (%dms)", ans, ms))
			m.mu.Unlock()
			m.addLog("INFO", uname, fmt.Sprintf("Đã giải Captcha: %s (%dms)", ans, ms))

			_ = m.hub.SendTo(accountID, protocol.ServerCmd{
				Cmd:  "captcha_answer",
				Data: map[string]string{"request_id": latestReqID, "answer": ans},
			})
			m.notifyUI()
		}

		if !hasPending {
			return
		}
		req = nextReq
		wait = 150 * time.Millisecond
	}
}

func clearCaptchaGateAccount(accountID string) {
	globalCaptchaGate.mu.Lock()
	delete(globalCaptchaGate.inFlight, accountID)
	delete(globalCaptchaGate.pending, accountID)
	delete(globalCaptchaGate.lastAt, accountID)
	delete(globalCaptchaGate.lastReqID, accountID)
	delete(globalCaptchaGate.lastImgHash, accountID)
	delete(globalCaptchaGate.lastWarn, accountID)
	globalCaptchaGate.mu.Unlock()
}

// CheckCaptchaKey kiểm tra sống/chết API Key Captcha trực tiếp từ QLTK.
func (m *Manager) CheckCaptchaKey(rawURL, apiKey string) captcha.CheckResult {
	ctx, cancel := context.WithTimeout(m.ctx, 10*time.Second)
	defer cancel()
	return captcha.CheckKey(ctx, rawURL, apiKey)
}
