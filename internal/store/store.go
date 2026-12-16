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
	"time"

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
	b, err := os.ReadFile(path)
	if err == nil {
		if len(b) != 32 {
			return nil, fmt.Errorf("vault key không hợp lệ (%d bytes)", len(b))
		}
		rawKey = b
	} else if errors.Is(err, os.ErrNotExist) {
		rawKey = make([]byte, 32)
		if _, rerr := io.ReadFull(rand.Reader, rawKey); rerr != nil {
			return nil, rerr
		}
		if werr := atomicWriteFile(path, rawKey); werr != nil {
			return nil, werr
		}
	} else {
		return nil, fmt.Errorf("không đọc được vault key: %w", err)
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
			if len(s.Profiles[i].AttackSkillIDs) == 0 {
				s.Profiles[i].AttackSkillIDs = []int{0, 2, 4, 17}
				dirtyProf = true
			}
			if s.Profiles[i].CharmDuration == "" {
				s.Profiles[i].CharmDuration = "1h"
				dirtyProf = true
			}
			if s.Profiles[i].Skill3HpKiPct <= 0 {
				s.Profiles[i].Skill3HpKiPct = 30
				s.Profiles[i].AutoSkill3 = true
				dirtyProf = true
			}
			if s.Profiles[i].GroupQuestMode != "farm_first_sync" {
				if s.Profiles[i].GroupQuestMode != "quest_first" {
					s.Profiles[i].GroupQuestMode = "quest_first"
					dirtyProf = true
				}
			}
			// Migration 1 lần cho Map/Khu Up + Vệ tinh + Tốc độ vứt đồ + Cho đậu bang (tránh zero-value 0 bị hiểu nhầm là Map 0 / Khu 0)
			if s.Profiles[i].SatelliteItemID == 0 && s.Profiles[i].DropSpeedMs == 0 {
				s.Profiles[i].FarmMapID = -1
				s.Profiles[i].FarmZoneID = -1
				s.Profiles[i].SatelliteItemID = 343
				s.Profiles[i].SatelliteTargetCount = 3
				s.Profiles[i].DropSpeedMs = 1000
				s.Profiles[i].AutoDonateClanBean = true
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
	if err := readJSON(filepath.Join(s.dataDir, "accounts.json"), &diskAccounts); err != nil && !errors.Is(err, os.ErrNotExist) {
		return fmt.Errorf("đọc accounts.json thất bại: %w", err)
	}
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

func cloneAccountCopy(a model.Account) model.Account {
	if a.CharmExpiries != nil {
		cp := make(map[string]int64, len(a.CharmExpiries))
		for k, v := range a.CharmExpiries {
			cp[k] = v
		}
		a.CharmExpiries = cp
	}
	return a
}

func (s *Store) GetAccounts() []model.Account {
	s.mu.RLock()
	defer s.mu.RUnlock()
	out := make([]model.Account, len(s.Accounts))
	for i, a := range s.Accounts {
		out[i] = cloneAccountCopy(a)
	}
	return out
}

func (s *Store) GetAccountByID(id string) (model.Account, bool) {
	s.mu.RLock()
	defer s.mu.RUnlock()
	for _, a := range s.Accounts {
		if a.ID == id {
			return cloneAccountCopy(a), true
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
			stored := s.Accounts[i]
			// Chống modal Edit cũ ghi đè ngược acc User (-101) vừa reg xong thành placeholder AUTO_REG_...
			if !stored.PendingReg && stored.IsGuestUser && strings.HasPrefix(strings.ToLower(stored.Username), "user") &&
				acc.PendingReg && strings.HasPrefix(strings.ToUpper(acc.Username), "AUTO_REG_") {
				acc.Username = stored.Username
				acc.Password = ""
				acc.PasswordEnc = ""
				acc.IsGuestUser = true
				acc.PendingReg = false
			}
			if acc.Password == "" && !acc.IsGuestUser {
				acc.Password = stored.Password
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

func (s *Store) FindProfileByID(id string) (model.FarmProfile, bool) {
	s.mu.RLock()
	defer s.mu.RUnlock()
	for _, p := range s.Profiles {
		if p.ID == id {
			return p, true
		}
	}
	return model.FarmProfile{}, false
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

func NormalizeProfile(p model.FarmProfile) model.FarmProfile {
	if p.CharmDuration == "" {
		p.CharmDuration = "1h"
	}
	if p.AttackSkillMode == "" {
		p.AttackSkillMode = "auto_all"
	}
	if len(p.AttackSkillSlots) == 0 {
		p.AttackSkillSlots = []int{1}
	}
	if p.Skill3HpKiPct < 10 || p.Skill3HpKiPct > 95 {
		p.Skill3HpKiPct = 30
	}
	if p.FarmMapID < -1 {
		p.FarmMapID = -1
	}
	if p.FarmZoneID < -1 {
		p.FarmZoneID = -1
	}
	if p.GroupQuestMode != "farm_first_sync" {
		p.GroupQuestMode = "quest_first"
	}
	if p.GroupFarmTargetPower < 0 {
		p.GroupFarmTargetPower = 0
	}
	if p.SatelliteItemID != 342 && p.SatelliteItemID != 343 && p.SatelliteItemID != 344 && p.SatelliteItemID != 345 {
		p.SatelliteItemID = 343
	}
	if p.SatelliteTargetCount < 1 || p.SatelliteTargetCount > 3 {
		p.SatelliteTargetCount = 3
	}
	if p.DropSpeedMs < 300 || p.DropSpeedMs > 60000 {
		p.DropSpeedMs = 1000
	}
	if p.GameSpeed < 1.0 {
		p.GameSpeed = 2.0
	} else if p.GameSpeed > 4.0 {
		p.GameSpeed = 4.0
	}
	if p.TargetFPS < 6 {
		p.TargetFPS = 12
	}
	if p.AutoShopGearMinPower < 0 {
		p.AutoShopGearMinPower = 0
	}
	if p.AutoShopGearMaxPower < 0 {
		p.AutoShopGearMaxPower = 0
	}
	if p.AutoShopGearMaxPower > 0 && p.AutoShopGearMinPower > p.AutoShopGearMaxPower {
		p.AutoShopGearMinPower, p.AutoShopGearMaxPower = p.AutoShopGearMaxPower, p.AutoShopGearMinPower
	}
	if len(p.AutoShopGearMilestones) > 0 {
		seenM := make(map[int64]bool, len(p.AutoShopGearMilestones))
		cleanM := make([]int64, 0, len(p.AutoShopGearMilestones))
		for _, v := range p.AutoShopGearMilestones {
			if v > 0 && !seenM[v] {
				seenM[v] = true
				cleanM = append(cleanM, v)
			}
		}
		for i := 0; i < len(cleanM); i++ {
			for j := i + 1; j < len(cleanM); j++ {
				if cleanM[j] < cleanM[i] {
					cleanM[i], cleanM[j] = cleanM[j], cleanM[i]
				}
			}
		}
		p.AutoShopGearMilestones = cleanM
	}
	if len(p.AutoShopGearSlotOrder) > 0 {
		seenS := make(map[int]bool, 5)
		cleanS := make([]int, 0, 5)
		for _, s := range p.AutoShopGearSlotOrder {
			if s >= 0 && s <= 4 && !seenS[s] {
				seenS[s] = true
				cleanS = append(cleanS, s)
			}
		}
		p.AutoShopGearSlotOrder = cleanS
	}
	if p.PickItemIDs == nil {
		p.PickItemIDs = []int{}
	}
	if p.SellItemIDs == nil {
		p.SellItemIDs = []int{}
	}
	if p.DropItemIDs == nil {
		p.DropItemIDs = []int{}
	}
	return p
}

func (s *Store) SaveProfile(p model.FarmProfile) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	p = NormalizeProfile(p)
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

// MutateProxies cập nhật danh sách proxy nguyên tử dưới s.mu.Lock(), tránh mất dữ liệu khi kiểm tra proxy dài.
func (s *Store) MutateProxies(fn func([]model.ProxyItem) ([]model.ProxyItem, bool)) ([]model.ProxyItem, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	cur := make([]model.ProxyItem, len(s.Proxies))
	copy(cur, s.Proxies)
	next, dirty := fn(cur)
	if !dirty {
		return cur, nil
	}
	s.Proxies = make([]model.ProxyItem, len(next))
	copy(s.Proxies, next)
	if err := writeJSONAtomic(filepath.Join(s.dataDir, "proxies.json"), s.Proxies); err != nil {
		return nil, err
	}
	out := make([]model.ProxyItem, len(s.Proxies))
	copy(out, s.Proxies)
	return out, nil
}

func (s *Store) GetServers() []model.ServerConfig {
	s.mu.RLock()
	defer s.mu.RUnlock()
	out := make([]model.ServerConfig, len(s.Servers))
	copy(out, s.Servers)
	return out
}

func (s *Store) FindServerByID(id string) (model.ServerConfig, bool) {
	s.mu.RLock()
	defer s.mu.RUnlock()
	for _, sv := range s.Servers {
		if sv.ID == id {
			return sv, true
		}
	}
	return model.ServerConfig{}, false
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
	dir := filepath.Dir(path)
	f, err := os.CreateTemp(dir, filepath.Base(path)+".*.tmp")
	if err != nil {
		return err
	}
	tmp := f.Name()
	if _, err := f.Write(data); err != nil {
		_ = f.Close()
		_ = os.Remove(tmp)
		return err
	}
	if err := f.Sync(); err != nil {
		_ = f.Close()
		_ = os.Remove(tmp)
		return err
	}
	if err := f.Close(); err != nil {
		_ = os.Remove(tmp)
		return err
	}
	_ = os.Chmod(tmp, 0o600)
	var lastErr error
	for attempt := 0; attempt < 5; attempt++ {
		if err := os.Rename(tmp, path); err == nil {
			return nil
		} else {
			lastErr = err
		}
		time.Sleep(time.Duration(15*(attempt+1)) * time.Millisecond)
	}
	_ = os.Remove(tmp)
	return fmt.Errorf("atomic rename failed: %w", lastErr)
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

// DefaultFarmProfiles nạp sẵn duy nhất 1 Profile mặc định ("cụt") đã tối ưu thực chiến (TĐLT + Bùa + Bang Bò Mộng + Up nhóm + Vệ tinh + Skill 3).
func DefaultFarmProfiles() []model.FarmProfile {
	allSets := []string{
		"Songoku", "Kirin", "Thiên Xin Hăng", "Thần Vũ Trụ Kaio",
		"Ốc Tiêu", "Pikkoro Daimao", "Picolo", "Nail Chiến Binh Namếc",
		"Kakarot", "Cadic M", "Cadic", "Nappa",
		"Gohan", "Thần Hủy Diệt Champa", "Thần Hủy Diệt Beerus",
	}
	defaultPick := []int{73, 74, 77, 78, 85, 190, 861}
	return []model.FarmProfile{
		{
			ID:                   "prof_moc2_clan",
			Name:                 "cụt",
			Description:          "cụt",
			FarmMode:             "sp_tdlt",
			MilestoneMode:        "custom",
			TargetPower:          0,
			TargetTaskID:         22,
			DoMainQuest:          true,
			DynamicPowerMap:      true,
			OnMilestoneDone:      "stop_rotate",
			PreferredGender:      -1,
			CharNamePrefix:       "",
			AutoEquipGear:        true,
			AutoHarvestPea:       true,
			AutoUpgradePunchLv2:  true,
			AutoUpgradePeaLv2:    true,
			AutoJoinClan:         true,
			TargetClanName:       "",
			MaxClonesPerClan:     9,
			ProfileClanMode:      "auto_create_daily",
			AutoDailyQuest:       true,
			DailyDoMob:           true,
			DailyDoKill:          true,
			FarmMapID:            38,
			FarmZoneID:           13,
			GroupFarmEnabled:     true,
			GroupByClan:          true,
			GroupQuestMode:       "quest_first",
			AutoSatellite:        true,
			SatelliteItemID:      343,
			SatelliteTargetCount: 3,
			DefaultMapTD:         2,
			DefaultMapNM:         9,
			DefaultMapXD:         16,
			ZoneStrategy:         "fixed",
			FixedZoneID:          13,
			MaxPlayersInZone:     1,
			NoExpSwitchSec:       35,
			NoExpRestartSec:      95,
			AutoBuyTDLT:          true,
			TDLTItemID:           521,
			TDLTMinMinutes:       60,
			MinGemKeep:           0,
			AutoBuyCharm:         true,
			CharmDuration:        "1h",
			CharmIDs:             []int{214, 218},
			AutoBeanHP:           30,
			AutoBeanMP:           20,
			AutoPurpleGrape:      10,
			AutoAskClanBean:      true,
			AutoDonateClanBean:   true,
			AutoFlagType:         8,
			AutoUpPotential:      true,
			PotentialMode:        "custom",
			TargetHP:             10000,
			TargetKI:             1000,
			TargetSD:             300,
			KeepAllSKH:           true,
			KeepSKHSets:          allSets,
			MinKeepStars:         3,
			AutoStoreHouse:       true,
			OnBoxFull:            "keep_farming",
			AutoSellTrash:        true,
			AutoDropItems:        false,
			DropSpeedMs:          1000,
			PickAll:              false,
			PickItemIDs:          defaultPick,
			DropItemIDs:          []int{},
			GameSpeed:            3.0,
			CharSpeed:            7,
			TargetFPS:            30,
			BlackScreenVPS:       false,
			ShowMobGraphics:      true,
			ShowCharGraphics:     true,
			FastAttackNoAnim:     true,
			AttackSkillMode:      "slots",
			AttackSkillSlots:     []int{1, 3},
			AttackSkillIDs:       []int{0, 2, 17, 4, 8},
			AutoSkill3:           true,
			Skill3HpKiPct:        30,
			NmHealTeam:           true,
			NmHealTeamPct:        55,
			AutoLearnSkills:      true,
			LearnSkillMode:       "excess_tn",
			LearnSkillPlan: []model.SkillLearnRule{
				{SkillID: 7, TargetLevel: 4},
				{SkillID: 8, TargetLevel: 4},
				{SkillID: 0, TargetLevel: 3},
				{SkillID: 2, TargetLevel: 3},
				{SkillID: 4, TargetLevel: 3},
			},
			TeleToMobTDLT:        false,
			FreezeMobs:           true,
			HorizontalInventory:  false,
			HeadlessMode:         false,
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
