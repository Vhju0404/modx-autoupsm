package store

import (
	"bufio"
	"crypto/rand"
	"encoding/hex"
	"fmt"
	"os"
	"path/filepath"
	"strings"

	"hteam/modx-autoskh/internal/model"
)

func genBackupAccountID() string {
	var b [4]byte
	_, _ = rand.Read(b[:])
	return fmt.Sprintf("acc_rec_%d_%s", model.NowUnixMs(), hex.EncodeToString(b[:]))
}

func loadCommittedUserSetLocked(dataDir string) map[string]bool {
	committed := make(map[string]bool)
	p := filepath.Join(dataDir, "registered_users.txt")
	f, err := os.Open(p)
	if err != nil {
		return committed
	}
	defer f.Close()
	sc := bufio.NewScanner(f)
	for sc.Scan() {
		line := strings.TrimSpace(sc.Text())
		if line == "" {
			continue
		}
		parts := strings.SplitN(line, "||", 2)
		user := strings.ToLower(strings.TrimSpace(parts[0]))
		sv := ""
		if len(parts) > 1 {
			sv = strings.ToLower(strings.TrimSpace(parts[1]))
		}
		if user != "" {
			committed[user+"||"+sv] = true
		}
	}
	return committed
}

// RecoverBackupRegisteredUsers đọc reg_backup/registered_users.txt (do client C#/Rust ghi ngay khi server cấp -101)
// để khôi phục acc User... bị thất lạc khi app crash/tắt đột ngột trước khi kịp ghi accounts.json.
func (s *Store) RecoverBackupRegisteredUsers(extraBackupFiles ...string) (int, error) {
	baseDir := filepath.Dir(s.dataDir)
	candidates := []string{
		filepath.Join(baseDir, "game", "reg_backup", "registered_users.txt"),
		filepath.Join(baseDir, "reg_backup", "registered_users.txt"),
	}
	candidates = append(candidates, extraBackupFiles...)

	type backupRec struct {
		user     string
		serverID string
	}
	var records []backupRec
	seenFilePair := make(map[string]bool)
	for _, fp := range candidates {
		if strings.TrimSpace(fp) == "" {
			continue
		}
		f, err := os.Open(fp)
		if err != nil {
			continue
		}
		sc := bufio.NewScanner(f)
		for sc.Scan() {
			line := strings.TrimSpace(sc.Text())
			if line == "" {
				continue
			}
			parts := strings.SplitN(line, "||", 2)
			user := strings.TrimSpace(parts[0])
			sv := ""
			if len(parts) > 1 {
				sv = strings.TrimSpace(parts[1])
			}
			if user == "" || strings.HasPrefix(user, "AUTO_REG_") {
				continue
			}
			k := strings.ToLower(user) + "||" + strings.ToLower(sv)
			if !seenFilePair[k] {
				seenFilePair[k] = true
				records = append(records, backupRec{user: user, serverID: sv})
			}
		}
		_ = f.Close()
	}
	if len(records) == 0 {
		return 0, nil
	}

	s.mu.Lock()
	defer s.mu.Unlock()

	committed := loadCommittedUserSetLocked(s.dataDir)
	existingByPair := make(map[string]bool, len(s.Accounts))
	for _, a := range s.Accounts {
		k := strings.ToLower(strings.TrimSpace(a.Username)) + "||" + strings.ToLower(strings.TrimSpace(a.ServerID))
		existingByPair[k] = true
	}

	defSv := ""
	if len(s.Servers) > 0 {
		defSv = s.Servers[0].ID
	}
	defProf := ""
	if len(s.Profiles) > 0 {
		defProf = s.Profiles[0].ID
	}

	prevAccounts := make([]model.Account, len(s.Accounts))
	copy(prevAccounts, s.Accounts)
	var newlyCommitted []backupRec

	recovered := 0
	for _, rec := range records {
		svID := rec.serverID
		if svID == "" {
			svID = defSv
		}
		k := strings.ToLower(rec.user) + "||" + strings.ToLower(svID)
		if existingByPair[k] || committed[k] {
			continue
		}
		existingByPair[k] = true
		committed[k] = true

		// Nếu có slot AUTO_REG đang PendingReg trên cùng server -> gắn thẳng tên thật vào slot đó.
		matchedPending := -1
		for i := range s.Accounts {
			a := s.Accounts[i]
			if a.PendingReg && strings.HasPrefix(a.Username, "AUTO_REG_") &&
				(a.ServerID == svID || (svID == "" && a.ServerID != "")) {
				matchedPending = i
				break
			}
		}
		if matchedPending >= 0 {
			s.Accounts[matchedPending].Username = rec.user
			s.Accounts[matchedPending].Password = ""
			s.Accounts[matchedPending].PasswordEnc = ""
			s.Accounts[matchedPending].IsGuestUser = true
			s.Accounts[matchedPending].PendingReg = false
			if s.Accounts[matchedPending].Note == AutoRegPlaceholderNote {
				s.Accounts[matchedPending].Note = "Khôi phục từ reg_backup"
			}
		} else {
			s.Accounts = append(s.Accounts, model.Account{
				ID:              genBackupAccountID(),
				Username:        rec.user,
				IsGuestUser:     true,
				ServerID:        svID,
				ProfileID:       defProf,
				ProxyID:         "auto",
				MapID:           -1,
				ZoneMode:        "profile",
				ZoneID:          -1,
				PreferredGender: -1,
				AccountRole:     "clone",
				Note:            "Khôi phục từ reg_backup",
				CreatedAt:       model.NowUnixMs(),
			})
		}
		newlyCommitted = append(newlyCommitted, backupRec{user: rec.user, serverID: svID})
		recovered++
	}
	if recovered == 0 {
		return 0, nil
	}
	if err := s.persistAccountsLocked(); err != nil {
		s.Accounts = prevAccounts
		return 0, err
	}
	for _, c := range newlyCommitted {
		s.appendRegisteredUserLogLocked(c.user, c.serverID)
	}
	return recovered, nil
}
