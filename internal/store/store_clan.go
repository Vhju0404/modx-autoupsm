package store

import (
	"path/filepath"

	"hteam/modx-autoskh/internal/model"
)

func DefaultClanPipelineConfig() model.ClanPipelineConfig {
	return model.ClanPipelineConfig{
		Enabled:                false,
		ClonesPerClan:          3,
		MaxInflightPerClan:     2,
		JoinStaggerSec:         2,
		LeaderHeadless:         true,
		LeaderAcceptAll:        false,
		ManualWaitAccept:       false,
		LeaderAcceptTimeoutSec: 90,
	}
}

func (s *Store) loadClanDataLocked() {
	if err := readJSON(filepath.Join(s.dataDir, "clans.json"), &s.Clans); err != nil || s.Clans == nil {
		s.Clans = []model.ClanTarget{}
	}
	if err := readJSON(filepath.Join(s.dataDir, "clan_config.json"), &s.ClanConfig); err != nil || s.ClanConfig.ClonesPerClan <= 0 {
		s.ClanConfig = DefaultClanPipelineConfig()
	} else {
		if s.ClanConfig.MaxInflightPerClan <= 0 {
			s.ClanConfig.MaxInflightPerClan = 2
		}
		if s.ClanConfig.JoinStaggerSec < 0 {
			s.ClanConfig.JoinStaggerSec = 2
		}
		if s.ClanConfig.LeaderAcceptTimeoutSec < 20 {
			s.ClanConfig.LeaderAcceptTimeoutSec = 90
		}
	}
}

func (s *Store) GetClans() []model.ClanTarget {
	s.mu.RLock()
	defer s.mu.RUnlock()
	out := make([]model.ClanTarget, len(s.Clans))
	copy(out, s.Clans)
	return out
}

func (s *Store) GetClanByID(id string) (model.ClanTarget, bool) {
	s.mu.RLock()
	defer s.mu.RUnlock()
	for _, c := range s.Clans {
		if c.ID == id {
			return c, true
		}
	}
	return model.ClanTarget{}, false
}

func (s *Store) SaveClans(list []model.ClanTarget) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.Clans = make([]model.ClanTarget, len(list))
	copy(s.Clans, list)
	return writeJSONAtomic(filepath.Join(s.dataDir, "clans.json"), s.Clans)
}

func (s *Store) GetClanConfig() model.ClanPipelineConfig {
	s.mu.RLock()
	defer s.mu.RUnlock()
	cfg := s.ClanConfig
	if cfg.ClonesPerClan <= 0 {
		cfg.ClonesPerClan = 3
	}
	if cfg.MaxInflightPerClan <= 0 {
		cfg.MaxInflightPerClan = 2
	}
	if cfg.JoinStaggerSec < 0 {
		cfg.JoinStaggerSec = 0
	}
	if cfg.LeaderAcceptTimeoutSec < 20 {
		cfg.LeaderAcceptTimeoutSec = 90
	}
	return cfg
}

func (s *Store) SaveClanConfig(cfg model.ClanPipelineConfig) error {
	if cfg.ClonesPerClan < 1 {
		cfg.ClonesPerClan = 1
	} else if cfg.ClonesPerClan > 20 {
		cfg.ClonesPerClan = 20
	}
	if cfg.MaxInflightPerClan < 1 {
		cfg.MaxInflightPerClan = 1
	} else if cfg.MaxInflightPerClan > 20 {
		cfg.MaxInflightPerClan = 20
	}
	if cfg.JoinStaggerSec < 0 {
		cfg.JoinStaggerSec = 0
	} else if cfg.JoinStaggerSec > 30 {
		cfg.JoinStaggerSec = 30
	}
	if cfg.LeaderAcceptTimeoutSec < 20 {
		cfg.LeaderAcceptTimeoutSec = 20
	} else if cfg.LeaderAcceptTimeoutSec > 600 {
		cfg.LeaderAcceptTimeoutSec = 600
	}
	s.mu.Lock()
	defer s.mu.Unlock()
	s.ClanConfig = cfg
	return writeJSONAtomic(filepath.Join(s.dataDir, "clan_config.json"), s.ClanConfig)
}

// MutateClan biến đổi nguyên tử 1 ClanTarget dưới Store.mu (chống lost-update).
func (s *Store) MutateClan(id string, fn func(*model.ClanTarget) bool) (model.ClanTarget, bool, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	for i := range s.Clans {
		if s.Clans[i].ID == id {
			if fn(&s.Clans[i]) {
				s.Clans[i].UpdatedAt = model.NowUnixMs()
				if err := writeJSONAtomic(filepath.Join(s.dataDir, "clans.json"), s.Clans); err != nil {
					return s.Clans[i], false, err
				}
				return s.Clans[i], true, nil
			}
			return s.Clans[i], false, nil
		}
	}
	return model.ClanTarget{}, false, nil
}

// MutateClanByLeader biến đổi nguyên tử ClanTarget theo LeaderAccountID dưới Store.mu.
func (s *Store) MutateClanByLeader(leaderAccID string, fn func(*model.ClanTarget) bool) (model.ClanTarget, bool, error) {
	if leaderAccID == "" {
		return model.ClanTarget{}, false, nil
	}
	s.mu.Lock()
	defer s.mu.Unlock()
	for i := range s.Clans {
		if s.Clans[i].LeaderAccountID == leaderAccID {
			if fn(&s.Clans[i]) {
				s.Clans[i].UpdatedAt = model.NowUnixMs()
				if err := writeJSONAtomic(filepath.Join(s.dataDir, "clans.json"), s.Clans); err != nil {
					return s.Clans[i], false, err
				}
				return s.Clans[i], true, nil
			}
			return s.Clans[i], false, nil
		}
	}
	return model.ClanTarget{}, false, nil
}

// MutateClans biến đổi nguyên tử toàn bộ danh sách Clans (tuyệt đối KHÔNG gọi m.mu bên trong fn!).
func (s *Store) MutateClans(fn func([]model.ClanTarget) bool) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	if !fn(s.Clans) {
		return nil
	}
	return writeJSONAtomic(filepath.Join(s.dataDir, "clans.json"), s.Clans)
}

// DeleteClans xóa danh sách ClanTarget, gỡ liên kết khỏi các clone, và trả về LeaderAccountIDs cần dọn.
func (s *Store) DeleteClans(ids []string) ([]string, error) {
	if len(ids) == 0 {
		return nil, nil
	}
	del := make(map[string]bool, len(ids))
	for _, id := range ids {
		del[id] = true
	}

	s.mu.Lock()
	defer s.mu.Unlock()

	kept := make([]model.ClanTarget, 0, len(s.Clans))
	var leaderAccIDs []string
	for _, c := range s.Clans {
		if del[c.ID] {
			if c.LeaderAccountID != "" {
				leaderAccIDs = append(leaderAccIDs, c.LeaderAccountID)
			}
			continue
		}
		kept = append(kept, c)
	}
	s.Clans = kept

	accDirty := false
	for i := range s.Accounts {
		if del[s.Accounts[i].AssignedClanKey] {
			s.Accounts[i].AssignedClanKey = ""
			s.Accounts[i].AssignedClanName = ""
			s.Accounts[i].AssignedClanID = 0
			accDirty = true
		}
	}
	if err := writeJSONAtomic(filepath.Join(s.dataDir, "clans.json"), s.Clans); err != nil {
		return leaderAccIDs, err
	}
	if accDirty {
		if err := s.persistAccountsLocked(); err != nil {
			return leaderAccIDs, err
		}
	}
	return leaderAccIDs, nil
}

// ReleaseClonesFromClans gỡ gắn bang & trả lại AssignedCount cho các clone bị xóa hoặc đổi server.
func (s *Store) ReleaseClonesFromClans(accountIDs []string) error {
	if len(accountIDs) == 0 {
		return nil
	}
	targets := make(map[string]bool, len(accountIDs))
	for _, id := range accountIDs {
		targets[id] = true
	}

	s.mu.Lock()
	defer s.mu.Unlock()

	releaseByClan := make(map[string][]string)
	accDirty := false
	for i := range s.Accounts {
		a := &s.Accounts[i]
		if !targets[a.ID] || a.AssignedClanKey == "" {
			continue
		}
		releaseByClan[a.AssignedClanKey] = append(releaseByClan[a.AssignedClanKey], a.ID)
		a.AssignedClanKey = ""
		a.AssignedClanName = ""
		a.AssignedClanID = 0
		accDirty = true
	}
	if len(releaseByClan) == 0 {
		return nil
	}

	clanDirty := false
	for i := range s.Clans {
		c := &s.Clans[i]
		relIDs, ok := releaseByClan[c.ID]
		if !ok || len(relIDs) == 0 {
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
		if err := writeJSONAtomic(filepath.Join(s.dataDir, "clans.json"), s.Clans); err != nil {
			return err
		}
	}
	if accDirty {
		return s.persistAccountsLocked()
	}
	return nil
}
