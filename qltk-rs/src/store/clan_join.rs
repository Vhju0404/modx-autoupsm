//! Isolated storage for Zone 2 — Tab "Tự Tham Gia Bang".
//! Files: `data/clan_join_leaders.json`, `data/clan_join_members.json`, `data/clan_join_config.json`.

use std::collections::HashSet;

use crate::model::{ClanJoinConfig, ClanJoinLeader, ClanJoinMember};
use super::{read_json, write_json_atomic, Store};

impl Store {
    pub(crate) fn load_clan_join_locked(&self, g: &mut super::StoreData) {
        let mut leaders =
            read_json::<Vec<ClanJoinLeader>>(&self.data_dir.join("clan_join_leaders.json")).unwrap_or_default();
        for l in leaders.iter_mut() {
            if !l.password_enc.is_empty() {
                if let Ok(pt) = self.decrypt(&l.password_enc) {
                    l.password = pt;
                }
            }
            if !l.is_guest_user && l.password.is_empty() && crate::account_parser::looks_like_guest_username(&l.username) {
                l.is_guest_user = true;
            }
        }
        let mut members =
            read_json::<Vec<ClanJoinMember>>(&self.data_dir.join("clan_join_members.json")).unwrap_or_default();
        for m in members.iter_mut() {
            if !m.password_enc.is_empty() {
                if let Ok(pt) = self.decrypt(&m.password_enc) {
                    m.password = pt;
                }
            }
            if !m.is_guest_user && m.password.is_empty() && crate::account_parser::looks_like_guest_username(&m.username) {
                m.is_guest_user = true;
            }
        }
        let cfg = read_json::<ClanJoinConfig>(&self.data_dir.join("clan_join_config.json"))
            .unwrap_or_default()
            .normalized();
        g.cj_leaders = leaders;
        g.cj_members = members;
        g.cj_config = cfg;
    }

    fn persist_cj_leaders_locked(&self, list: &[ClanJoinLeader]) -> Result<(), String> {
        let mut out = Vec::with_capacity(list.len());
        for l in list {
            let mut c = l.clone();
            if !c.password.is_empty() {
                c.password_enc = self.encrypt(&c.password)?;
                c.password.clear();
            } else if c.is_guest_user {
                c.password_enc.clear();
            }
            out.push(c);
        }
        write_json_atomic(&self.data_dir.join("clan_join_leaders.json"), &out)
    }

    fn persist_cj_members_locked(&self, list: &[ClanJoinMember]) -> Result<(), String> {
        let mut out = Vec::with_capacity(list.len());
        for m in list {
            let mut c = m.clone();
            if !c.password.is_empty() {
                c.password_enc = self.encrypt(&c.password)?;
                c.password.clear();
            } else if c.is_guest_user {
                c.password_enc.clear();
            }
            out.push(c);
        }
        write_json_atomic(&self.data_dir.join("clan_join_members.json"), &out)
    }

    pub fn get_cj_config(&self) -> ClanJoinConfig {
        self.inner.read().unwrap_or_else(|e| e.into_inner()).cj_config.clone()
    }

    pub fn save_cj_config(&self, cfg: ClanJoinConfig) -> Result<ClanJoinConfig, String> {
        let norm = cfg.normalized();
        let mut g = self.inner.write().unwrap_or_else(|e| e.into_inner());
        g.cj_config = norm.clone();
        write_json_atomic(&self.data_dir.join("clan_join_config.json"), &g.cj_config)?;
        Ok(norm)
    }

    pub fn get_cj_leaders(&self) -> Vec<ClanJoinLeader> {
        self.inner.read().unwrap_or_else(|e| e.into_inner()).cj_leaders.clone()
    }

    pub fn get_cj_leader_by_id(&self, id: &str) -> Option<ClanJoinLeader> {
        self.inner
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .cj_leaders
            .iter()
            .find(|l| l.id == id)
            .cloned()
    }

    pub fn save_cj_leaders(&self, list: Vec<ClanJoinLeader>) -> Result<(), String> {
        let mut g = self.inner.write().unwrap_or_else(|e| e.into_inner());
        g.cj_leaders = list;
        self.persist_cj_leaders_locked(&g.cj_leaders)
    }

    pub fn mutate_cj_leaders<F>(&self, mut f: F) -> Result<bool, String>
    where
        F: FnMut(&mut Vec<ClanJoinLeader>) -> bool,
    {
        let mut g = self.inner.write().unwrap_or_else(|e| e.into_inner());
        if !f(&mut g.cj_leaders) {
            return Ok(false);
        }
        self.persist_cj_leaders_locked(&g.cj_leaders)?;
        Ok(true)
    }

    pub fn delete_cj_leaders(&self, ids: &[String]) -> Result<(), String> {
        let set: HashSet<&str> = ids.iter().map(|s| s.as_str()).collect();
        self.mutate_cj_leaders(|list| {
            let before = list.len();
            list.retain(|l| !set.contains(l.id.as_str()));
            list.len() != before
        })
        .map(|_| ())
    }

    pub fn get_cj_members(&self) -> Vec<ClanJoinMember> {
        self.inner.read().unwrap_or_else(|e| e.into_inner()).cj_members.clone()
    }

    pub fn get_cj_member_by_id(&self, id: &str) -> Option<ClanJoinMember> {
        self.inner
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .cj_members
            .iter()
            .find(|m| m.id == id)
            .cloned()
    }

    pub fn save_cj_members(&self, list: Vec<ClanJoinMember>) -> Result<(), String> {
        let mut g = self.inner.write().unwrap_or_else(|e| e.into_inner());
        g.cj_members = list;
        self.persist_cj_members_locked(&g.cj_members)
    }

    pub fn mutate_cj_members<F>(&self, mut f: F) -> Result<bool, String>
    where
        F: FnMut(&mut Vec<ClanJoinMember>) -> bool,
    {
        let mut g = self.inner.write().unwrap_or_else(|e| e.into_inner());
        if !f(&mut g.cj_members) {
            return Ok(false);
        }
        self.persist_cj_members_locked(&g.cj_members)?;
        Ok(true)
    }

    pub fn delete_cj_members(&self, ids: &[String]) -> Result<(), String> {
        let set: HashSet<&str> = ids.iter().map(|s| s.as_str()).collect();
        self.mutate_cj_members(|list| {
            let before = list.len();
            list.retain(|m| !set.contains(m.id.as_str()));
            list.len() != before
        })
        .map(|_| ())
    }
}
