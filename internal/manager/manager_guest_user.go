package manager

import (
	"fmt"
	"strings"

	"hteam/modx-autoskh/internal/launcher"
	"hteam/modx-autoskh/internal/protocol"
)

// tryCommitPendingRegOnHello xử lý trường hợp client nhận User mới từ -101 rồi reconnect Hub trước khi kịp xử lý event user_registered.
func (m *Manager) tryCommitPendingRegOnHello(accountID, username string) bool {
	u := strings.TrimSpace(username)
	if u == "" || !strings.HasPrefix(strings.ToLower(u), "user") {
		return false
	}
	acc, ok := m.store.GetAccountByID(accountID)
	if !ok || !acc.PendingReg {
		return false
	}
	updated, changed, err := m.store.CommitRegisteredUser(accountID, u)
	if err != nil {
		m.addLog("ERROR", acc.Username, fmt.Sprintf("Lưu acc User %s thất bại: %v", u, err))
		return false
	}
	if changed {
		m.addLog("LOOT", updated.Username, fmt.Sprintf("✅ Đã tạo & lưu acc User mới (%s) qua hello", updated.Username))
	}
	_ = m.hub.SendTo(accountID, protocol.ServerCmd{
		Cmd:  "user_registered_ack",
		Data: map[string]string{"username": updated.Username},
	})
	return true
}

// handleUserRegisteredEvent xử lý sự kiện client báo đã nhận tên User... thật từ gói -101.
func (m *Manager) handleUserRegisteredEvent(accountID, realUser string) {
	u := strings.TrimSpace(realUser)
	if u == "" {
		return
	}
	prevAcc, ok := m.store.GetAccountByID(accountID)
	if !ok {
		return
	}
	updated, changed, err := m.store.CommitRegisteredUser(accountID, u)
	if err != nil {
		m.addLog("ERROR", prevAcc.Username, fmt.Sprintf("Lỗi lưu acc User %s: %v", u, err))
		return
	}

	_ = m.hub.SendTo(accountID, protocol.ServerCmd{
		Cmd:  "user_registered_ack",
		Data: map[string]string{"username": updated.Username},
	})

	if changed {
		m.mu.Lock()
		rt := m.getOrCreateRuntimeLocked(accountID)
		hwnd := rt.HWND
		isHeadless := rt.Headless
		appendAccHistoryLocked(rt, fmt.Sprintf("[AUTO-REG] Server cấp User: %s", updated.Username))
		m.mu.Unlock()

		if !isHeadless && hwnd != 0 {
			cfg := m.store.GetSettings()
			sv, _ := m.store.GetServerByID(updated.ServerID)
			launcher.SetWindowTitle(hwnd, m.windowTitleForAccount(updated, sv, cfg.PrivacyMode))
		}
		m.addLog("LOOT", updated.Username, fmt.Sprintf("⚡ Đã nhận & lưu User mới: %s (%s)", updated.Username, updated.ServerID))
		m.notifyUI()
	}
}
