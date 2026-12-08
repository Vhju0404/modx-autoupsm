package store

import (
	"crypto/aes"
	"crypto/cipher"
	"crypto/rand"
	"encoding/base64"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"os"
	"path/filepath"
	"strings"
	"sync"

	"hteam/modx-autoskh/internal/model"
)

// Store quản lý toàn bộ dữ liệu bền vững dạng JSON atomic trong thư mục data/.
type Store struct {
	mu      sync.RWMutex
	dataDir string
	aead    cipher.AEAD

	Accounts    []model.Account          `json:"-"`
	Profiles    []model.FarmProfile      `json:"-"`
	Proxies     []model.ProxyItem        `json:"-"`
	Servers     []model.ServerConfig     `json:"-"`
	Settings    model.AppSettings        `json:"-"`
	LootHistory []model.LootHistoryEntry `json:"-"`
	Clans       []model.ClanTarget       `json:"-"`
	ClanConfig  model.ClanPipelineConfig `json:"-"`
}

// New mở hoặc khởi tạo thư mục data/ với cấu hình mặc định chuẩn NRO chính.
func New(dataDir string) (*Store, error) {
	if err := os.MkdirAll(filepath.Join(dataDir, "runtime"), 0o755); err != nil {
		return nil, err
	}
	aead, err := loadOrCreateKey(filepath.Join(dataDir, ".vault.key"))
	if err != nil {
		return nil, err
	}

	s := &Store{
		dataDir: dataDir,
		aead:    aead,
	}
	if err := s.LoadAll(); err != nil {
		return nil, err
	}
	return s, nil
}

func (s *Store) DataDir() string {
	return s.dataDir
}

func (s *Store) RuntimeDir() string {
	return filepath.Join(s.dataDir, "runtime")
}

func loadOrCreateKey(path string) (cipher.AEAD, error) {
	var rawKey []byte
	if b, err := os.ReadFile(path); err == nil && len(b) == 32 {
		rawKey = b
	} else {
		rawKey = make([]byte, 32)
		if _, err := io.ReadFull(rand.Reader, rawKey); err != nil {
			return nil, err
		}
		if err := atomicWriteFile(path, rawKey); err != nil {
			return nil, err
		}
	}
	block, err := aes.NewCipher(rawKey)
	if err != nil {
		return nil, err
	}
	return cipher.NewGCM(block)
}

func (s *Store) encrypt(plain string) (string, error) {
	if plain == "" {
		return "", nil
	}
	nonce := make([]byte, s.aead.NonceSize())
	if _, err := io.ReadFull(rand.Reader, nonce); err != nil {
		return "", err
	}
	ct := s.aead.Seal(nonce, nonce, []byte(plain), nil)
	return base64.StdEncoding.EncodeToString(ct), nil
}

func (s *Store) decrypt(enc string) (string, error) {
	if enc == "" {
		return "", nil
	}
	raw, err := base64.StdEncoding.DecodeString(enc)
	if err != nil {
		return "", err
	}
	ns := s.aead.NonceSize()
	if len(raw) < ns {
		return "", errors.New("ciphertext quá ngắn")
	}
	pt, err := s.aead.Open(nil, raw[:ns], raw[ns:], nil)
	if err != nil {
		return "", err
	}
	return string(pt), nil
}

// LoadAll nạp dữ liệu từ đĩa, tự seed mặc định nếu chưa có file.
func (s *Store) LoadAll() error {
	s.mu.Lock()
	defer s.mu.Unlock()

	if err := readJSON(filepath.Join(s.dataDir, "servers.json"), &s.Servers); err != nil || len(s.Servers) == 0 {
		s.Servers = DefaultOfficialServers()
		_ = writeJSONAtomic(filepath.Join(s.dataDir, "servers.json"), s.Servers)
	} else if s.syncOfficialServersLocked() {
		_ = writeJSONAtomic(filepath.Join(s.dataDir, "servers.json"), s.Servers)
	}

	if err := readJSON(filepath.Join(s.dataDir, "profiles.json"), &s.Profiles); err != nil || len(s.Profiles) == 0 {
		s.Profiles = DefaultFarmProfiles()
		_ = writeJSONAtomic(filepath.Join(s.dataDir, "profiles.json"), s.Profiles)
	} else {
		dirtyProf := false
		for i := range s.Profiles {
			if s.Profiles[i].MilestoneMode == "" {
				s.Profiles[i].MilestoneMode = "moc_1_karin"
				s.Profiles[i].TargetPower = 340000
				s.Profiles[i].TargetTaskID = 10
				s.Profiles[i].DoMainQuest = true
				s.Profiles[i].DynamicPowerMap = true
				s.Profiles[i].OnMilestoneDone = "stop_rotate"
				dirtyProf = true
			}
			if s.Profiles[i].AttackSkillMode == "" {
				s.Profiles[i].AttackSkillMode = "auto_all"
				if len(s.Profiles[i].AttackSkillSlots) == 0 {
					s.Profiles[i].AttackSkillSlots = []int{1}
				}
				dirtyProf = true
			}
			if s.Profiles[i].CharmDuration == "" {
				s.Profiles[i].CharmDuration = "1h"
				dirtyProf = true
			}
			// Đồng bộ tự mua TDLT theo mốc ngay sau NV 20 Phi Long cho các Profile Mốc mặc định cũ
			if (s.Profiles[i].ID == "prof_moc1_karin" || s.Profiles[i].ID == "prof_moc2_clan" || s.Profiles[i].ID == "prof_moc3_1m5" || s.Profiles[i].ID == "prof_vps_headless") && !s.Profiles[i].AutoBuyTDLT && s.Profiles[i].TDLTMinMinutes == 0 {
				s.Profiles[i].AutoBuyTDLT = true
				s.Profiles[i].TDLTItemID = 521
				if s.Profiles[i].ID == "prof_moc3_1m5" {
					s.Profiles[i].TDLTMinMinutes = 120
				} else {
					s.Profiles[i].TDLTMinMinutes = 60
				}
				s.Profiles[i].MinGemKeep = 0
				dirtyProf = true
			}
		}
		if dirtyProf {
			_ = writeJSONAtomic(filepath.Join(s.dataDir, "profiles.json"), s.Profiles)
		}
	}

	if err := readJSON(filepath.Join(s.dataDir, "settings.json"), &s.Settings); err != nil || s.Settings.SocketPort == 0 {
		s.Settings = DefaultAppSettings()
		_ = writeJSONAtomic(filepath.Join(s.dataDir, "settings.json"), s.Settings)
	} else {
		dirty := false
		if s.Settings.UIPort <= 0 {
			s.Settings.UIPort = 20279
			if s.Settings.MaxTabRamMB == 0 {
				s.Settings.MaxTabRamMB = 380
			}
			dirty = true
		}
		if s.Settings.ScheduleWindows == nil {
			s.Settings.ScheduleWindows = DefaultScheduleWindows()
			dirty = true
		}
		exePath := strings.TrimSpace(s.Settings.GameExePath)
		if exePath == "" {
			s.Settings.GameExePath = `game\NroClient250.exe`
			dirty = true
		} else if !strings.EqualFold(filepath.Base(exePath), "NroClient250.exe") {
			if _, statErr := os.Stat(exePath); statErr != nil {
				s.Settings.GameExePath = `game\NroClient250.exe`
				dirty = true
			}
		}
		if dirty {
			_ = writeJSONAtomic(filepath.Join(s.dataDir, "settings.json"), s.Settings)
		}
	}

	_ = readJSON(filepath.Join(s.dataDir, "proxies.json"), &s.Proxies)
	if s.Proxies == nil {
		s.Proxies = []model.ProxyItem{}
	}

	var diskAccounts []model.Account
	_ = readJSON(filepath.Join(s.dataDir, "accounts.json"), &diskAccounts)
	s.Accounts = make([]model.Account, 0, len(diskAccounts))
	for _, a := range diskAccounts {
		if a.PasswordEnc != "" {
			if pw, err := s.decrypt(a.PasswordEnc); err == nil {
				a.Password = pw
			}
		}
		s.Accounts = append(s.Accounts, a)
	}

	_ = readJSON(filepath.Join(s.dataDir, "loot_history.json"), &s.LootHistory)
	if s.LootHistory == nil {
		s.LootHistory = []model.LootHistoryEntry{}
	}
	s.loadClanDataLocked()
	s.pruneOrphanDataLocked()
	return nil
}

// pruneOrphanDataLocked dọn sạch file runtime/profile_*.json và lịch sử loot mồ côi của các acc đã xóa.
func (s *Store) pruneOrphanDataLocked() {
	validIDs := make(map[string]bool, len(s.Accounts))
	for _, a := range s.Accounts {
		validIDs[a.ID] = true
	}

	// Dọn loot_history của các acc không còn trong accounts.json
	if len(s.LootHistory) > 0 {
		keptHist := make([]model.LootHistoryEntry, 0, len(s.LootHistory))
		for _, h := range s.LootHistory {
			if h.AccountID == "" || validIDs[h.AccountID] {
				keptHist = append(keptHist, h)
			}
		}
		if len(keptHist) != len(s.LootHistory) {
			s.LootHistory = keptHist
			_ = writeJSONAtomic(filepath.Join(s.dataDir, "loot_history.json"), s.LootHistory)
		}
	}

	// Dọn data/runtime/profile_<deletedID>.json
	entries, err := os.ReadDir(s.RuntimeDir())
	if err == nil {
		for _, e := range entries {
			if e.IsDir() {
				continue
			}
			name := e.Name()
			if len(name) > len("profile_.json") && name[:8] == "profile_" && name[len(name)-5:] == ".json" {
				id := name[8 : len(name)-5]
				if !validIDs[id] {
					_ = os.Remove(filepath.Join(s.RuntimeDir(), name))
				}
			}
		}
	}
}

func (s *Store) GetAccounts() []model.Account {
	s.mu.RLock()
	defer s.mu.RUnlock()
	out := make([]model.Account, len(s.Accounts))
	copy(out, s.Accounts)
	return out
}

func (s *Store) GetAccountByID(id string) (model.Account, bool) {
	s.mu.RLock()
	defer s.mu.RUnlock()
	for _, a := range s.Accounts {
		if a.ID == id {
			return a, true
		}
	}
	return model.Account{}, false
}

func (s *Store) SaveAccounts(list []model.Account) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.Accounts = make([]model.Account, len(list))
	copy(s.Accounts, list)
	return s.persistAccountsLocked()
}

func (s *Store) UpdateAccount(acc model.Account) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	for i := range s.Accounts {
		if s.Accounts[i].ID == acc.ID {
			if acc.Password == "" && !acc.IsGuestUser {
				acc.Password = s.Accounts[i].Password
			}
			s.Accounts[i] = acc
			return s.persistAccountsLocked()
		}
	}
	s.Accounts = append(s.Accounts, acc)
	return s.persistAccountsLocked()
}

func (s *Store) DeleteAccounts(ids []string) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	del := make(map[string]bool, len(ids))
	for _, id := range ids {
		del[id] = true
		_ = os.Remove(filepath.Join(s.RuntimeDir(), fmt.Sprintf("profile_%s.json", id)))
	}
	kept := make([]model.Account, 0, len(s.Accounts))
	releaseByClan := make(map[string][]string)
	for _, a := range s.Accounts {
		if !del[a.ID] {
			kept = append(kept, a)
		} else if a.AssignedClanKey != "" {
			releaseByClan[a.AssignedClanKey] = append(releaseByClan[a.AssignedClanKey], a.ID)
		}
	}
	s.Accounts = kept

	if len(releaseByClan) > 0 && len(s.Clans) > 0 {
		clanDirty := false
		for i := range s.Clans {
			c := &s.Clans[i]
			relIDs, ok := releaseByClan[c.ID]
			if !ok {
				continue
			}
			joinedSet := make(map[string]bool, len(c.JoinedAccountIDs))
			for _, jid := range c.JoinedAccountIDs {
				joinedSet[jid] = true
			}
			for _, aid := range relIDs {
				if !joinedSet[aid] && c.AssignedCount > c.JoinedCount && c.AssignedCount > 0 {
					c.AssignedCount--
					clanDirty = true
				}
			}
			if c.Status == "accepting" && c.AssignedCount <= c.JoinedCount {
				c.Status = "ready"
				clanDirty = true
			}
		}
		if clanDirty {
			_ = writeJSONAtomic(filepath.Join(s.dataDir, "clans.json"), s.Clans)
		}
	}

	// Dọn luôn lịch sử loot của các acc vừa xóa để Kho SKH & tổng quan đồng bộ 100%
	if len(s.LootHistory) > 0 {
		keptHist := make([]model.LootHistoryEntry, 0, len(s.LootHistory))
		for _, h := range s.LootHistory {
			if !del[h.AccountID] {
				keptHist = append(keptHist, h)
			}
		}
		if len(keptHist) != len(s.LootHistory) {
			s.LootHistory = keptHist
			_ = writeJSONAtomic(filepath.Join(s.dataDir, "loot_history.json"), s.LootHistory)
		}
	}

	return s.persistAccountsLocked()
}

func (s *Store) DeleteLootHistoryByAccounts(ids []string) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	if len(ids) == 0 || len(s.LootHistory) == 0 {
		return nil
	}
	del := make(map[string]bool, len(ids))
	for _, id := range ids {
		del[id] = true
	}
	kept := make([]model.LootHistoryEntry, 0, len(s.LootHistory))
	for _, h := range s.LootHistory {
		if !del[h.AccountID] {
			kept = append(kept, h)
		}
	}
	if len(kept) == len(s.LootHistory) {
		return nil
	}
	s.LootHistory = kept
	return writeJSONAtomic(filepath.Join(s.dataDir, "loot_history.json"), s.LootHistory)
}

func (s *Store) MarkAccountDone(id string, done bool, reason string) error {
	return s.MarkAccountMilestoneDone(id, done, reason, 0, 0)
}

// ResetAccountsDoneBatch mở khóa lại trạng thái Done cho hàng loạt acc chỉ trong 1 lần ghi atomic (tối ưu tới 10.000 acc).
func (s *Store) ResetAccountsDoneBatch(ids []string) error {
	if len(ids) == 0 {
		return nil
	}
	target := make(map[string]bool, len(ids))
	for _, id := range ids {
		if id != "" {
			target[id] = true
		}
	}
	s.mu.Lock()
	defer s.mu.Unlock()
	changed := false
	for i := range s.Accounts {
		if target[s.Accounts[i].ID] && (s.Accounts[i].Done || s.Accounts[i].DoneReason != "") {
			s.Accounts[i].Done = false
			s.Accounts[i].DoneReason = ""
			changed = true
		}
	}
	if !changed {
		return nil
	}
	return s.persistAccountsLocked()
}

func (s *Store) MarkAccountMilestoneDone(id string, done bool, reason string, power int64, taskID int) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	for i := range s.Accounts {
		if s.Accounts[i].ID == id {
			s.Accounts[i].Done = done
			s.Accounts[i].DoneReason = reason
			if done {
				if power > 0 {
					s.Accounts[i].ReachedPower = power
				}
				if taskID > 0 {
					s.Accounts[i].ReachedTask = taskID
				}
			}
			return s.persistAccountsLocked()
		}
	}
	return nil
}

// UpdateAccountTitleInfo lưu tên & mốc hết hạn danh hiệu xuống accounts.json để nhớ xuyên các lần mở lại game.
func (s *Store) UpdateAccountTitleInfo(id string, titleName string, expiryMs int64) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	for i := range s.Accounts {
		if s.Accounts[i].ID == id {
			if s.Accounts[i].TitleName == titleName && s.Accounts[i].TitleExpiryMs == expiryMs {
				return nil
			}
			s.Accounts[i].TitleName = titleName
			s.Accounts[i].TitleExpiryMs = expiryMs
			return s.persistAccountsLocked()
		}
	}
	return nil
}

func (s *Store) persistAccountsLocked() error {
	disk := make([]model.Account, 0, len(s.Accounts))
	for _, a := range s.Accounts {
		enc, err := s.encrypt(a.Password)
		if err != nil {
			return err
		}
		copyAcc := a
		copyAcc.Password = ""
		copyAcc.PasswordEnc = enc
		disk = append(disk, copyAcc)
	}
	return writeJSONAtomic(filepath.Join(s.dataDir, "accounts.json"), disk)
}

func (s *Store) GetProfiles() []model.FarmProfile {
	s.mu.RLock()
	defer s.mu.RUnlock()
	out := make([]model.FarmProfile, len(s.Profiles))
	copy(out, s.Profiles)
	return out
}

func (s *Store) GetProfileByID(id string) (model.FarmProfile, bool) {
	s.mu.RLock()
	defer s.mu.RUnlock()
	for _, p := range s.Profiles {
		if p.ID == id {
			return p, true
		}
	}
	if len(s.Profiles) > 0 {
		return s.Profiles[0], true
	}
	return model.FarmProfile{}, false
}

func (s *Store) SaveProfile(p model.FarmProfile) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	if p.CharmDuration == "" {
		p.CharmDuration = "1h"
	}
	if p.AttackSkillMode == "" {
		p.AttackSkillMode = "auto_all"
	}
	if len(p.AttackSkillSlots) == 0 {
		p.AttackSkillSlots = []int{1}
	}
	for i := range s.Profiles {
		if s.Profiles[i].ID == p.ID {
			s.Profiles[i] = p
			return writeJSONAtomic(filepath.Join(s.dataDir, "profiles.json"), s.Profiles)
		}
	}
	s.Profiles = append(s.Profiles, p)
	return writeJSONAtomic(filepath.Join(s.dataDir, "profiles.json"), s.Profiles)
}

func (s *Store) DeleteProfile(id string) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	if len(s.Profiles) <= 1 {
		return errors.New("cần giữ lại ít nhất 1 Profile")
	}
	kept := make([]model.FarmProfile, 0, len(s.Profiles))
	for _, p := range s.Profiles {
		if p.ID != id {
			kept = append(kept, p)
		}
	}
	s.Profiles = kept
	if err := writeJSONAtomic(filepath.Join(s.dataDir, "profiles.json"), s.Profiles); err != nil {
		return err
	}
	// Chuyển các tài khoản đang trỏ vào Profile vừa xóa sang Profile mặc định đầu tiên
	if len(s.Profiles) > 0 {
		fallbackID := s.Profiles[0].ID
		changed := false
		for i := range s.Accounts {
			if s.Accounts[i].ProfileID == id {
				s.Accounts[i].ProfileID = fallbackID
				changed = true
			}
		}
		if changed {
			_ = s.persistAccountsLocked()
		}
	}
	return nil
}

func (s *Store) GetProxies() []model.ProxyItem {
	s.mu.RLock()
	defer s.mu.RUnlock()
	out := make([]model.ProxyItem, len(s.Proxies))
	copy(out, s.Proxies)
	return out
}

func (s *Store) SaveProxies(list []model.ProxyItem) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.Proxies = make([]model.ProxyItem, len(list))
	copy(s.Proxies, list)
	return writeJSONAtomic(filepath.Join(s.dataDir, "proxies.json"), s.Proxies)
}

func (s *Store) GetServers() []model.ServerConfig {
	s.mu.RLock()
	defer s.mu.RUnlock()
	out := make([]model.ServerConfig, len(s.Servers))
	copy(out, s.Servers)
	return out
}

func (s *Store) GetServerByID(id string) (model.ServerConfig, bool) {
	s.mu.RLock()
	defer s.mu.RUnlock()
	for _, sv := range s.Servers {
		if sv.ID == id {
			return sv, true
		}
	}
	if len(s.Servers) > 0 {
		return s.Servers[0], true
	}
	return model.ServerConfig{}, false
}

func (s *Store) SaveServers(list []model.ServerConfig) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.Servers = make([]model.ServerConfig, len(list))
	copy(s.Servers, list)
	return writeJSONAtomic(filepath.Join(s.dataDir, "servers.json"), s.Servers)
}

func (s *Store) GetSettings() model.AppSettings {
	s.mu.RLock()
	defer s.mu.RUnlock()
	return s.Settings
}

func (s *Store) SaveSettings(cfg model.AppSettings) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	if cfg.SocketPort <= 0 {
		cfg.SocketPort = 20278
	}
	if cfg.UIPort <= 0 || cfg.UIPort > 65535 {
		cfg.UIPort = 20279
	}
	if cfg.MaxTabs <= 0 {
		cfg.MaxTabs = 5
	} else if cfg.MaxTabs > 2000 {
		cfg.MaxTabs = 2000
	}
	if cfg.MaxTabRamMB < 0 {
		cfg.MaxTabRamMB = 0
	}
	if cfg.WindowWidth <= 0 {
		cfg.WindowWidth = 380
	} else if cfg.WindowWidth < 160 {
		cfg.WindowWidth = 160
	} else if cfg.WindowWidth > 1280 {
		cfg.WindowWidth = 1280
	}
	if cfg.WindowHeight <= 0 {
		cfg.WindowHeight = 240
	} else if cfg.WindowHeight < 120 {
		cfg.WindowHeight = 120
	} else if cfg.WindowHeight > 768 {
		cfg.WindowHeight = 768
	}
	if cfg.ScheduleWindows == nil {
		cfg.ScheduleWindows = []model.TimeWindow{}
	}
	s.Settings = cfg
	return writeJSONAtomic(filepath.Join(s.dataDir, "settings.json"), s.Settings)
}

func (s *Store) AppendLootHistory(entry model.LootHistoryEntry) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.LootHistory = append([]model.LootHistoryEntry{entry}, s.LootHistory...)
	if len(s.LootHistory) > 1000 {
		s.LootHistory = s.LootHistory[:1000]
	}
	return writeJSONAtomic(filepath.Join(s.dataDir, "loot_history.json"), s.LootHistory)
}

func (s *Store) GetLootHistory() []model.LootHistoryEntry {
	s.mu.RLock()
	defer s.mu.RUnlock()
	out := make([]model.LootHistoryEntry, len(s.LootHistory))
	copy(out, s.LootHistory)
	return out
}

func readJSON(path string, target interface{}) error {
	b, err := os.ReadFile(path)
	if err != nil {
		return err
	}
	return json.Unmarshal(b, target)
}

func writeJSONAtomic(path string, v interface{}) error {
	b, err := json.MarshalIndent(v, "", "  ")
	if err != nil {
		return err
	}
	return atomicWriteFile(path, b)
}

func atomicWriteFile(path string, data []byte) error {
	tmp := path + ".tmp"
	if err := os.WriteFile(tmp, data, 0o600); err != nil {
		return err
	}
	if err := os.Rename(tmp, path); err != nil {
		// Windows fallback nếu đích đang được mở đọc
		_ = os.Remove(path)
		if err2 := os.Rename(tmp, path); err2 != nil {
			_ = os.Remove(tmp)
			return fmt.Errorf("atomic rename failed: %w", err2)
		}
	}
	return nil
}

// DefaultOfficialServers nạp sẵn toàn bộ cụm Server NRO chính Teamobi theo NRlink2 chuẩn gốc (có thể chỉnh tay trong tab Cài Đặt).
func DefaultOfficialServers() []model.ServerConfig {
	return []model.ServerConfig{
		{ID: "sv1", Name: "Vũ trụ 1", Host: "dragon1.teamobi.com", Port: 14445},
		{ID: "sv2", Name: "Vũ trụ 2", Host: "dragon2.teamobi.com", Port: 14445},
		{ID: "sv3", Name: "Vũ trụ 3", Host: "dragon3.teamobi.com", Port: 14445},
		{ID: "sv4", Name: "Vũ trụ 4", Host: "dragon4.teamobi.com", Port: 14445},
		{ID: "sv5", Name: "Vũ trụ 5", Host: "dragon5.teamobi.com", Port: 14445},
		{ID: "sv6", Name: "Vũ trụ 6", Host: "dragon6.teamobi.com", Port: 14445},
		{ID: "sv7", Name: "Vũ trụ 7", Host: "dragon7.teamobi.com", Port: 14445},
		{ID: "sv8", Name: "Vũ trụ 8", Host: "dragon10.teamobi.com", Port: 14446},
		{ID: "sv9", Name: "Vũ trụ 9", Host: "dragon10.teamobi.com", Port: 14447},
		{ID: "sv10", Name: "Vũ trụ 10", Host: "dragon10.teamobi.com", Port: 14445},
		{ID: "sv11", Name: "Vũ trụ 11", Host: "dragon11.teamobi.com", Port: 14445},
		{ID: "sv12", Name: "Vũ trụ 12", Host: "dragon12.teamobi.com", Port: 14445},
		{ID: "sv13", Name: "Vũ trụ 13", Host: "dragon13.teamobi.com", Port: 14446},
		{ID: "sv14", Name: "Vũ trụ 14", Host: "dragon14.teamobi.com", Port: 18001},
		{ID: "sv15", Name: "Vũ trụ 15", Host: "dragon15.teamobi.com", Port: 14445},
		{ID: "super1", Name: "Super 1", Host: "dragon11.teamobi.com", Port: 14446},
		{ID: "super2", Name: "Super 2", Host: "dragonsuper.teamobi.com", Port: 17001},
		{ID: "super3", Name: "Super 3", Host: "dragonsuper3.teamobi.com", Port: 17001},
		{ID: "vip2", Name: "VIP 2", Host: "dragon11.teamobi.com", Port: 18001},
		{ID: "u1", Name: "Universe 1", Host: "dragon.indonaga.com", Port: 14445},
		{ID: "naga", Name: "Naga", Host: "dragon.indonaga.com", Port: 14446},
	}
}

// syncOfficialServersLocked tự bổ sung các server NRO mới (sv15, super3, vip2...) và vá host/port cũ sai trên servers.json đã lưu,
// đồng thời giữ nguyên 100% các server tùy chỉnh do người dùng tự thêm hoặc tự sửa khác giá trị cũ.
func (s *Store) syncOfficialServersLocked() bool {
	defs := DefaultOfficialServers()
	legacyBroken := map[string]struct {
		host string
		port int
	}{
		"sv8":    {host: "dragon8.teamobi.com", port: 14445},
		"sv9":    {host: "dragon9.teamobi.com", port: 14445},
		"sv13":   {host: "dragon13.teamobi.com", port: 14445},
		"sv14":   {host: "dragon14.teamobi.com", port: 14445},
		"super1": {host: "super1.teamobi.com", port: 14445},
		"super2": {host: "super2.teamobi.com", port: 14445},
	}

	defByID := make(map[string]model.ServerConfig, len(defs))
	for _, d := range defs {
		defByID[d.ID] = d
	}

	dirty := false
	seenID := make(map[string]bool, len(s.Servers))
	for i := range s.Servers {
		seenID[s.Servers[i].ID] = true
		if leg, ok := legacyBroken[s.Servers[i].ID]; ok {
			if strings.EqualFold(s.Servers[i].Host, leg.host) && s.Servers[i].Port == leg.port {
				if d, okD := defByID[s.Servers[i].ID]; okD {
					s.Servers[i].Host = d.Host
					s.Servers[i].Port = d.Port
					dirty = true
				}
			}
		}
	}

	// Chèn các server chính thức còn thiếu (vd: Vũ trụ 15, Super 3, VIP 2, Universe 1, Naga) vào cuối theo đúng thứ tự chuẩn
	for _, d := range defs {
		if !seenID[d.ID] {
			s.Servers = append(s.Servers, d)
			seenID[d.ID] = true
			dirty = true
		}
	}
	return dirty
}

// DefaultFarmProfiles nạp sẵn 5 bộ Profile Cày Sức Mạnh & Nhiệm Vụ Acc Clone theo 3 Mốc chuẩn NRO chính.
func DefaultFarmProfiles() []model.FarmProfile {
	allSets := []string{
		"Songoku", "Kirin", "Thiên Xin Hăng", "Thần Vũ Trụ Kaio",
		"Ốc Tiêu", "Pikkoro Daimao", "Picolo", "Nail Chiến Binh Namếc",
		"Kakarot", "Cadic M", "Cadic", "Nappa",
		"Gohan", "Thần Hủy Diệt Champa",
	}
	defaultPick := []int{73, 74, 77, 78, 85, 190, 861}
	return []model.FarmProfile{
		{
			ID:               "prof_moc1_karin",
			Name:             "🥇 Mốc 1: Đến Nhiệm Vụ Thần Mèo là ngưng",
			Description:      "Tự tạo NV, làm chuỗi nhiệm vụ từ đầu tới đúng Nhiệm vụ Thần Mèo Karin là ngưng & tự xoay acc!",
			FarmMode:         "sp_normal",
			MilestoneMode:    "moc_1_karin",
			TargetPower:      0,
			TargetTaskID:     10,
			DoMainQuest:      true,
			DynamicPowerMap:  true,
			OnMilestoneDone:  "stop_rotate",
			PreferredGender:  -1,
			CharNamePrefix:   "",
			AutoEquipGear:    true,
			AutoHarvestPea:   true,
			DefaultMapTD:     1,
			DefaultMapNM:     8,
			DefaultMapXD:     15,
			ZoneStrategy:     "empty",
			MaxPlayersInZone: 3,
			NoExpSwitchSec:   35,
			NoExpRestartSec:  95,
			AutoBuyTDLT:      true,
			TDLTItemID:       521,
			TDLTMinMinutes:   60,
			AutoBuyGoldBar:   true,
			MinGemKeep:       0,
			AutoBeanHP:       30,
			AutoBeanMP:       20,
			AutoPurpleGrape:  10,
			AutoAskClanBean:  true,
			AutoUpPotential:  true,
			PotentialMode:    "default_400_sd",
			KeepAllSKH:       true,
			KeepSKHSets:      allSets,
			MinKeepStars:     3,
			AutoStoreHouse:   true,
			OnBoxFull:        "keep_farming",
			AutoSellTrash:    true,
			PickItemIDs:      defaultPick,
			GameSpeed:        2.0,
			CharSpeed:        7,
			TargetFPS:        15,
			ShowMobGraphics:  true,
			ShowCharGraphics: true,
			FastAttackNoAnim: true,
			AttackSkillMode:  "auto_all",
			AttackSkillSlots: []int{1},
			FreezeMobs:       true,
		},
		{
			ID:               "prof_moc2_clan",
			Name:             "🥈 Mốc 2: Đến Nhiệm Vụ Vào 1 Bang Hội là ngưng",
			Description:      "Chạy xuyên nhiệm vụ qua Thần Mèo, Tàu 77 & giao truyện tranh -> vừa tới nhiệm vụ Vào 1 bang hội là ngưng & tự xoay acc!",
			FarmMode:         "sp_normal",
			MilestoneMode:    "moc_2_clan",
			TargetPower:      0,
			TargetTaskID:     12,
			DoMainQuest:      true,
			DynamicPowerMap:  true,
			OnMilestoneDone:  "stop_rotate",
			PreferredGender:  -1,
			CharNamePrefix:   "",
			AutoEquipGear:    true,
			AutoHarvestPea:   true,
			AutoJoinClan:     false,
			TargetClanName:   "",
			DefaultMapTD:     2,
			DefaultMapNM:     9,
			DefaultMapXD:     16,
			ZoneStrategy:     "empty",
			MaxPlayersInZone: 3,
			NoExpSwitchSec:   35,
			NoExpRestartSec:  95,
			AutoBuyTDLT:      true,
			TDLTItemID:       521,
			TDLTMinMinutes:   60,
			MinGemKeep:       0,
			AutoBeanHP:       30,
			AutoBeanMP:       20,
			AutoPurpleGrape:  10,
			AutoAskClanBean:  true,
			AutoUpPotential:  true,
			PotentialMode:    "default_400_sd",
			KeepAllSKH:       true,
			KeepSKHSets:      allSets,
			MinKeepStars:     3,
			AutoStoreHouse:   true,
			OnBoxFull:        "keep_farming",
			AutoSellTrash:    true,
			PickItemIDs:      defaultPick,
			GameSpeed:        2.0,
			CharSpeed:        7,
			TargetFPS:        15,
			ShowMobGraphics:  true,
			ShowCharGraphics: true,
			FastAttackNoAnim: true,
			AttackSkillMode:  "auto_all",
			AttackSkillSlots: []int{1},
			FreezeMobs:       true,
		},
		{
			ID:               "prof_moc3_1m5",
			Name:             "🥉 Mốc 3: Train Quái Tới 1.500.000 SM là ngưng",
			Description:      "Chỉ tập trung train quái leo thang map theo cấp SM cho tới khi đạt đủ 1.500.000 SM là ngưng & tự xoay acc!",
			FarmMode:         "sp_normal",
			MilestoneMode:    "moc_3_1m5",
			TargetPower:      1500000,
			TargetTaskID:     0,
			DoMainQuest:      false,
			DynamicPowerMap:  true,
			OnMilestoneDone:  "stop_rotate",
			PreferredGender:  -1,
			CharNamePrefix:   "",
			AutoEquipGear:    true,
			AutoHarvestPea:   true,
			DefaultMapTD:     27,
			DefaultMapNM:     12,
			DefaultMapXD:     18,
			ZoneStrategy:     "empty",
			MaxPlayersInZone: 3,
			NoExpSwitchSec:   35,
			NoExpRestartSec:  95,
			AutoBuyTDLT:      true,
			TDLTItemID:       521,
			TDLTMinMinutes:   120,
			MinGemKeep:       0,
			AutoBeanHP:       30,
			AutoBeanMP:       20,
			AutoPurpleGrape:  10,
			AutoAskClanBean:  true,
			AutoUpPotential:  true,
			PotentialMode:    "default_400_sd",
			KeepAllSKH:       true,
			KeepSKHSets:      allSets,
			MinKeepStars:     3,
			AutoStoreHouse:   true,
			OnBoxFull:        "keep_farming",
			AutoSellTrash:    true,
			PickItemIDs:      defaultPick,
			GameSpeed:        2.0,
			CharSpeed:        7,
			TargetFPS:        15,
			ShowMobGraphics:  true,
			ShowCharGraphics: true,
			FastAttackNoAnim: true,
			AttackSkillMode:  "auto_all",
			AttackSkillSlots: []int{1},
			FreezeMobs:       true,
		},
		{
			ID:               "prof_moc3_tdlt",
			Name:             "⚡ Mốc 3 Siêu Tốc: 1.500.000 SM (TDLT + Bùa)",
			Description:      "Dành cho acc có sẵn ngọc: dùng TDLT (hết ngọc tự đánh thường) + leo thang map xóa anim vọt thẳng lên 1tr5 SM cực nhanh!",
			FarmMode:         "sp_tdlt",
			MilestoneMode:    "moc_3_1m5",
			TargetPower:      1500000,
			TargetTaskID:     0,
			DoMainQuest:      false,
			DynamicPowerMap:  true,
			OnMilestoneDone:  "stop_rotate",
			PreferredGender:  -1,
			CharNamePrefix:   "",
			AutoEquipGear:    true,
			AutoHarvestPea:   true,
			DefaultMapTD:     28,
			DefaultMapNM:     31,
			DefaultMapXD:     35,
			ZoneStrategy:     "empty",
			MaxPlayersInZone: 3,
			NoExpSwitchSec:   35,
			NoExpRestartSec:  95,
			AutoBuyTDLT:      true,
			TDLTItemID:       521,
			TDLTMinMinutes:   20,
			MinGemKeep:       2,
			AutoBeanHP:       30,
			AutoBeanMP:       20,
			AutoPurpleGrape:  10,
			AutoAskClanBean:  true,
			AutoUpPotential:  true,
			PotentialMode:    "max_sd",
			KeepAllSKH:       true,
			KeepSKHSets:      allSets,
			MinKeepStars:     3,
			AutoStoreHouse:   true,
			OnBoxFull:        "keep_farming",
			AutoSellTrash:    true,
			PickItemIDs:      defaultPick,
			GameSpeed:        2.2,
			CharSpeed:        7,
			TargetFPS:        15,
			ShowMobGraphics:  true,
			ShowCharGraphics: true,
			FastAttackNoAnim: true,
			AttackSkillMode:  "auto_all",
			AttackSkillSlots: []int{1},
			FreezeMobs:       true,
		},
		{
			ID:               "prof_vps_headless",
			Name:             "👻 VPS Treo Ngầm 0 Cửa Sổ — Mốc 1 (NV Thần Mèo)",
			Description:      "Tối ưu riêng cho VPS Win 2012 R2 (1-2GB RAM): Treo ngầm Headless (~15MB RAM/tab, ~0% CPU), cày dàn 50–200 clone tới NV Thần Mèo 24/7!",
			FarmMode:         "sp_normal",
			MilestoneMode:    "moc_1_karin",
			TargetPower:      0,
			TargetTaskID:     10,
			DoMainQuest:      true,
			DynamicPowerMap:  true,
			OnMilestoneDone:  "stop_rotate",
			PreferredGender:  -1,
			CharNamePrefix:   "",
			AutoEquipGear:    true,
			AutoHarvestPea:   true,
			DefaultMapTD:     1,
			DefaultMapNM:     8,
			DefaultMapXD:     15,
			ZoneStrategy:     "empty",
			MaxPlayersInZone: 3,
			NoExpSwitchSec:   35,
			NoExpRestartSec:  95,
			AutoBuyTDLT:      true,
			TDLTItemID:       521,
			TDLTMinMinutes:   60,
			MinGemKeep:       0,
			AutoBeanHP:       30,
			AutoBeanMP:       20,
			AutoPurpleGrape:  10,
			AutoAskClanBean:  true,
			AutoUpPotential:  true,
			PotentialMode:    "default_400_sd",
			KeepAllSKH:       true,
			KeepSKHSets:      allSets,
			MinKeepStars:     3,
			AutoStoreHouse:   true,
			OnBoxFull:        "keep_farming",
			AutoSellTrash:    true,
			PickItemIDs:      defaultPick,
			GameSpeed:        2.0,
			CharSpeed:        7,
			TargetFPS:        10,
			BlackScreenVPS:   true,
			ShowMobGraphics:  false,
			ShowCharGraphics: false,
			FastAttackNoAnim: true,
			AttackSkillMode:  "auto_all",
			AttackSkillSlots: []int{1},
			FreezeMobs:       true,
			HeadlessMode:     true,
		},
	}
}

func DefaultScheduleWindows() []model.TimeWindow {
	return []model.TimeWindow{
		{Start: "04:30", End: "12:30"},
		{Start: "16:30", End: "00:30"},
	}
}

func DefaultAppSettings() model.AppSettings {
	return model.AppSettings{
		SocketPort:         20278,
		UIPort:             20279,
		GameExePath:        `game\NroClient250.exe`,
		MaxTabs:            5,
		WindowWidth:        380,
		WindowHeight:       240,
		AutoArrangeGrid:    true,
		LoginDelayMinMs:    2000,
		LoginDelayMaxMs:    4000,
		MaxAccPerProxy:     2,
		AutoRotateProxy:    true,
		StartupTimeoutSec:  45,
		MaxRestarts10Min:   5,
		MaxTabRamMB:        380,
		ScheduleEnabled:    false,
		ScheduleWindows:    DefaultScheduleWindows(),
		MaintenanceEnabled: false,
		MaintenanceStart:   "02:55",
		MaintenanceEnd:     "04:05",
		TelegramEnabled:    false,
		NotifyOnMilestone:  true,
		NotifyOnSKH:        true,
		NotifyOnFullSet:    true,
		NotifyOnBoxFull:    true,
		NotifyOnLowGem:     true,
		NotifyOnProxyDie:   true,
		CaptchaAutoSolve:   true,
	}
}
