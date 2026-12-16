package store

import (
	"fmt"
	"os"
	"path/filepath"
	"strings"

	"hteam/modx-autoskh/internal/model"
)

const AutoRegPlaceholderNote = "Tự tạo acc User (-101)"

// CommitRegisteredUser cập nhật nguyên tử tài khoản User... vừa được server NRO cấp qua -101,
// xóa cờ PendingReg + ghi chú tạm, lưu atomic xuống accounts.json và nối backup data/registered_users.txt.
func (s *Store) CommitRegisteredUser(accountID, realUser string) (model.Account, bool, error) {
	clean := strings.TrimSpace(realUser)
	if accountID == "" || clean == "" {
		return model.Account{}, false, nil
	}
	s.mu.Lock()
	defer s.mu.Unlock()

	idx := -1
	for i := range s.Accounts {
		if s.Accounts[i].ID == accountID {
			idx = i
			break
		}
	}
	if idx < 0 {
		return model.Account{}, false, nil
	}

	acc := s.Accounts[idx]
	changed := acc.PendingReg || !strings.EqualFold(acc.Username, clean) || !acc.IsGuestUser || acc.Password != "" || acc.Note == AutoRegPlaceholderNote
	if !changed {
		return acc, false, nil
	}

	acc.Username = clean
	acc.Password = ""
	acc.PasswordEnc = ""
	acc.IsGuestUser = true
	acc.PendingReg = false
	if acc.Note == AutoRegPlaceholderNote {
		acc.Note = ""
	}
	s.Accounts[idx] = acc
	if err := s.persistAccountsLocked(); err != nil {
		return acc, false, err
	}
	s.appendRegisteredUserLogLocked(clean, acc.ServerID)
	return acc, true, nil
}

func (s *Store) appendRegisteredUserLogLocked(realUser, serverID string) {
	path := filepath.Join(s.dataDir, "registered_users.txt")
	f, err := os.OpenFile(path, os.O_CREATE|os.O_APPEND|os.O_WRONLY, 0o600)
	if err != nil {
		return
	}
	defer f.Close()
	_, _ = fmt.Fprintf(f, "%s||%s\n", strings.TrimSpace(realUser), strings.TrimSpace(serverID))
}

// UpdateAccountCharMeta lưu lại tên nhân vật & hành tinh gần nhất để xuất file User chuẩn ngay cả khi acc đang nghỉ.
func (s *Store) UpdateAccountCharMeta(accountID, charName, planet string) error {
	cn := strings.TrimSpace(charName)
	pl := strings.TrimSpace(planet)
	if accountID == "" || (cn == "" && pl == "") {
		return nil
	}
	s.mu.Lock()
	defer s.mu.Unlock()
	for i := range s.Accounts {
		if s.Accounts[i].ID != accountID {
			continue
		}
		dirty := false
		if cn != "" && s.Accounts[i].LastCharName != cn {
			s.Accounts[i].LastCharName = cn
			dirty = true
		}
		if pl != "" && s.Accounts[i].LastPlanet != pl {
			s.Accounts[i].LastPlanet = pl
			dirty = true
		}
		if !dirty {
			return nil
		}
		return s.persistAccountsLocked()
	}
	return nil
}

// MutateAccounts cập nhật danh sách tài khoản nguyên tử dưới s.mu.Lock(),
// triệt tiêu hoàn toàn race mất acc User (-101) khi CommitRegisteredUser chạy song song với bulk/import/assign.
func (s *Store) MutateAccounts(fn func([]model.Account) ([]model.Account, bool)) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	next, dirty := fn(s.Accounts)
	if !dirty {
		return nil
	}
	s.Accounts = next
	return s.persistAccountsLocked()
}

// AssignCloneToClan gắn (hoặc gỡ) 1 clone vào ClanTarget đích một cách nguyên tử.
func (s *Store) AssignCloneToClan(cloneID, clanKey, clanName string, clanID int) error {
	if cloneID == "" {
		return nil
	}
	s.mu.Lock()
	defer s.mu.Unlock()
	for i := range s.Accounts {
		if s.Accounts[i].ID != cloneID {
			continue
		}
		if s.Accounts[i].AssignedClanKey == clanKey && s.Accounts[i].AssignedClanName == clanName && s.Accounts[i].AssignedClanID == clanID {
			return nil
		}
		s.Accounts[i].AssignedClanKey = clanKey
		s.Accounts[i].AssignedClanName = clanName
		s.Accounts[i].AssignedClanID = clanID
		return s.persistAccountsLocked()
	}
	return nil
}
