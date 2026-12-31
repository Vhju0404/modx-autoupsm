//! Isolated storage for Zone 4 — Standalone Tab "📚 Auto Học Skill".
//! Files: `data/skill_accounts.json`, `data/skill_config.json`. ZERO mixing with Tab 1 or Win DT!

use std::collections::HashSet;

use crate::model::{now_unix_ms, Account, SkillToolConfig};
use super::{read_json, write_json_atomic, Store};

impl Store {
    pub(crate) fn load_skill_tool_locked(&self, g: &mut super::StoreData) {
        let mut accs =
            read_json::<Vec<Account>>(&self.data_dir.join("skill_accounts.json")).unwrap_or_default();
        for a in accs.iter_mut() {
            if !a.password_enc.is_empty() {
                if let Ok(pt) = self.decrypt(&a.password_enc) {
                    a.password = pt;
                }
            }
            if !a.is_guest_user && a.password.is_empty() && crate::account_parser::looks_like_guest_username(&a.username) {
                a.is_guest_user = true;
            }
        }
        let cfg = read_json::<SkillToolConfig>(&self.data_dir.join("skill_config.json"))
            .unwrap_or_default()
            .normalized();
        g.skill_accounts = accs;
        g.skill_config = cfg;
    }

    fn persist_skill_accounts_locked(&self, accounts: &[Account]) -> Result<(), String> {
        let mut out = Vec::with_capacity(accounts.len());
        for a in accounts {
            let mut c = a.clone();
            if !c.password.is_empty() {
                c.password_enc = self.encrypt(&c.password)?;
                c.password.clear();
            } else if c.is_guest_user {
                c.password_enc.clear();
            }
            out.push(c);
        }
        write_json_atomic(&self.data_dir.join("skill_accounts.json"), &out)
    }

    pub fn get_skill_config(&self) -> SkillToolConfig {
        self.inner.read().unwrap_or_else(|e| e.into_inner()).skill_config.clone()
    }

    pub fn save_skill_config(&self, cfg: SkillToolConfig) -> Result<SkillToolConfig, String> {
        let norm = cfg.normalized();
        let mut g = self.inner.write().unwrap_or_else(|e| e.into_inner());
        g.skill_config = norm.clone();
        write_json_atomic(&self.data_dir.join("skill_config.json"), &g.skill_config)?;
        Ok(norm)
    }

    pub fn get_skill_accounts(&self) -> Vec<Account> {
        self.inner.read().unwrap_or_else(|e| e.into_inner()).skill_accounts.clone()
    }

    pub fn get_skill_account_by_id(&self, id: &str) -> Option<Account> {
        self.inner
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .skill_accounts
            .iter()
            .find(|a| a.id == id)
            .cloned()
    }

    pub fn save_skill_accounts(&self, list: Vec<Account>) -> Result<(), String> {
        let mut g = self.inner.write().unwrap_or_else(|e| e.into_inner());
        g.skill_accounts = list;
        self.persist_skill_accounts_locked(&g.skill_accounts)
    }

    pub fn mutate_skill_accounts<F>(&self, mut f: F) -> Result<bool, String>
    where
        F: FnMut(&mut Vec<Account>) -> bool,
    {
        let mut g = self.inner.write().unwrap_or_else(|e| e.into_inner());
        if !f(&mut g.skill_accounts) {
            return Ok(false);
        }
        self.persist_skill_accounts_locked(&g.skill_accounts)?;
        Ok(true)
    }

    pub fn delete_skill_accounts(&self, ids: &[String]) -> Result<(), String> {
        let set: HashSet<&str> = ids.iter().map(|s| s.as_str()).collect();
        self.mutate_skill_accounts(|list| {
            let before = list.len();
            list.retain(|a| !set.contains(a.id.as_str()));
            list.len() != before
        })
        .map(|_| ())
    }

    pub fn reset_skill_done_batch(&self, ids: &[String]) -> Result<(), String> {
        let set: HashSet<&str> = ids.iter().map(|s| s.as_str()).collect();
        self.mutate_skill_accounts(|list| {
            let mut dirty = false;
            for a in list.iter_mut() {
                if set.contains(a.id.as_str()) {
                    a.done = false;
                    a.done_reason.clear();
                    a.skill_learn_ready_at = 0;
                    a.skill_learn_label.clear();
                    dirty = true;
                }
            }
            dirty
        })
        .map(|_| ())
    }

    /// Copy accounts from Tab 1 or Win DT into `data/skill_accounts.json` (deduplicated by `username@server_id`).
    pub fn import_accounts_into_skill_tool<F>(&self, sources: &[Account], mut gen_id: F) -> Result<(usize, usize), String>
    where
        F: FnMut() -> String,
    {
        let mut g = self.inner.write().unwrap_or_else(|e| e.into_inner());
        let mut seen: HashSet<String> = g
            .skill_accounts
            .iter()
            .map(|a| format!("{}@{}", a.username.to_lowercase(), a.server_id))
            .collect();
        let (mut added, mut skipped) = (0usize, 0usize);
        for src in sources {
            let key = format!("{}@{}", src.username.to_lowercase(), src.server_id);
            if !seen.insert(key) {
                skipped += 1;
                continue;
            }
            g.skill_accounts.push(Account {
                id: gen_id(),
                tag: if src.tag.is_empty() { "Học Skill".into() } else { src.tag.clone() },
                username: src.username.clone(),
                password: src.password.clone(),
                password_enc: String::new(),
                server_id: src.server_id.clone(),
                profile_id: "skill_tool_profile".into(),
                map_id: -1,
                zone_mode: "profile".into(),
                zone_id: -1,
                preferred_gender: src.preferred_gender,
                proxy_id: src.proxy_id.clone(),
                custom_proxy: src.custom_proxy.clone(),
                reached_power: src.reached_power,
                reached_task: src.reached_task,
                is_guest_user: src.is_guest_user,
                last_char_name: src.last_char_name.clone(),
                last_planet: src.last_planet.clone(),
                skill_learn_ready_at: src.skill_learn_ready_at,
                skill_learn_label: src.skill_learn_label.clone(),
                skill_learn_master_map: src.skill_learn_master_map,
                skill_learn_master_npc: src.skill_learn_master_npc,
                created_at: now_unix_ms(),
                ..Default::default()
            });
            added += 1;
        }
        if added > 0 {
            self.persist_skill_accounts_locked(&g.skill_accounts)?;
        }
        Ok((added, skipped))
    }
}
