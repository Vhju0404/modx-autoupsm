use std::collections::{HashMap, HashSet};
use crate::model::{now_unix_ms, ClanPipelineConfig, ClanTarget};
use super::{write_json_atomic, Store};

pub fn default_clan_pipeline_config() -> ClanPipelineConfig {
    ClanPipelineConfig {
        enabled: false,
        clones_per_clan: 3,
        max_inflight_per_clan: 2,
        join_stagger_sec: 2,
        leader_headless: true,
        leader_accept_all: false,
        manual_wait_accept: false,
        leader_accept_timeout_sec: 90,
        auto_create_mode: "off".into(),
        auto_create_target_count: 0,
        auto_create_name_prefix: String::new(),
        auto_create_gold_need: 10_000,
        gold_mule_spot_map: -1,
        gold_mule_zone_id: -1,
        daily_level: 0,
        daily_do_mob: true,
        daily_do_gold: false,
        daily_do_kill: true,
        daily_do_thief: false,
    }
}

pub fn normalize_clan_config(mut cfg: ClanPipelineConfig) -> ClanPipelineConfig {
    if cfg.clones_per_clan < 1 {
        cfg.clones_per_clan = 3;
    } else if cfg.clones_per_clan > 20 {
        cfg.clones_per_clan = 20;
    }
    if cfg.max_inflight_per_clan < 1 {
        cfg.max_inflight_per_clan = 2;
    } else if cfg.max_inflight_per_clan > 20 {
        cfg.max_inflight_per_clan = 20;
    }
    cfg.join_stagger_sec = cfg.join_stagger_sec.clamp(0, 30);
    if cfg.leader_accept_timeout_sec < 20 {
        cfg.leader_accept_timeout_sec = 90;
    } else if cfg.leader_accept_timeout_sec > 600 {
        cfg.leader_accept_timeout_sec = 600;
    }
    if !matches!(cfg.auto_create_mode.as_str(), "gold_mule" | "daily_quest") {
        cfg.auto_create_mode = "off".into();
    }
    if cfg.auto_create_target_count < 0 {
        cfg.auto_create_target_count = 0;
    }
    if cfg.auto_create_gold_need <= 0 {
        cfg.auto_create_gold_need = 10_000;
    }
    if cfg.gold_mule_spot_map == 0 {
        cfg.gold_mule_spot_map = -1;
    }
    if cfg.gold_mule_zone_id < -1 {
        cfg.gold_mule_zone_id = -1;
    }
    if !(0..=2).contains(&cfg.daily_level) {
        cfg.daily_level = 0;
    }
    if !cfg.daily_do_mob && !cfg.daily_do_gold && !cfg.daily_do_kill && !cfg.daily_do_thief {
        cfg.daily_do_mob = true;
    }
    cfg
}

impl Store {
    pub fn get_clans(&self) -> Vec<ClanTarget> {
        self.inner.read().unwrap().clans.clone()
    }

    pub fn get_clan_by_id(&self, id: &str) -> Option<ClanTarget> {
        self.inner.read().unwrap().clans.iter().find(|c| c.id == id).cloned()
    }

    pub fn save_clans(&self, list: Vec<ClanTarget>) -> Result<(), String> {
        let mut g = self.inner.write().unwrap();
        g.clans = list;
        write_json_atomic(&self.data_dir.join("clans.json"), &g.clans)
    }

    pub fn get_clan_config(&self) -> ClanPipelineConfig {
        normalize_clan_config(self.inner.read().unwrap().clan_config.clone())
    }

    pub fn save_clan_config(&self, cfg: ClanPipelineConfig) -> Result<(), String> {
        let cfg = normalize_clan_config(cfg);
        let mut g = self.inner.write().unwrap();
        g.clan_config = cfg;
        write_json_atomic(&self.data_dir.join("clan_config.json"), &g.clan_config)
    }

    pub fn mutate_clan<F>(&self, id: &str, mut f: F) -> Result<(Option<ClanTarget>, bool), String>
    where
        F: FnMut(&mut ClanTarget) -> bool,
    {
        let mut g = self.inner.write().unwrap();
        let mut found = None;
        let mut dirty = false;
        for c in g.clans.iter_mut() {
            if c.id == id {
                if f(c) {
                    c.updated_at = now_unix_ms();
                    dirty = true;
                }
                found = Some(c.clone());
                break;
            }
        }
        if dirty {
            write_json_atomic(&self.data_dir.join("clans.json"), &g.clans)?;
        }
        Ok((found, dirty))
    }

    pub fn mutate_clan_by_leader<F>(&self, leader_acc_id: &str, mut f: F) -> Result<(Option<ClanTarget>, bool), String>
    where
        F: FnMut(&mut ClanTarget) -> bool,
    {
        if leader_acc_id.is_empty() {
            return Ok((None, false));
        }
        let mut g = self.inner.write().unwrap();
        let mut found = None;
        let mut dirty = false;
        for c in g.clans.iter_mut() {
            if c.leader_account_id == leader_acc_id {
                if f(c) {
                    c.updated_at = now_unix_ms();
                    dirty = true;
                }
                found = Some(c.clone());
                break;
            }
        }
        if dirty {
            write_json_atomic(&self.data_dir.join("clans.json"), &g.clans)?;
        }
        Ok((found, dirty))
    }

    pub fn mutate_clans<F>(&self, mut f: F) -> Result<(), String>
    where
        F: FnMut(&mut [ClanTarget]) -> bool,
    {
        let mut g = self.inner.write().unwrap();
        if !f(&mut g.clans) {
            return Ok(());
        }
        write_json_atomic(&self.data_dir.join("clans.json"), &g.clans)
    }

    pub fn append_clan(&self, ct: ClanTarget) -> Result<(), String> {
        let mut g = self.inner.write().unwrap();
        for existing in g.clans.iter_mut() {
            if (ct.clan_id > 0 && existing.clan_id == ct.clan_id && existing.server_id == ct.server_id)
                || (!ct.leader_account_id.is_empty() && existing.leader_account_id == ct.leader_account_id)
            {
                *existing = ct;
                return write_json_atomic(&self.data_dir.join("clans.json"), &g.clans);
            }
        }
        g.clans.push(ct);
        write_json_atomic(&self.data_dir.join("clans.json"), &g.clans)
    }

    pub fn delete_clans(&self, ids: &[String]) -> Result<Vec<String>, String> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let del: HashSet<&str> = ids.iter().map(|s| s.as_str()).collect();
        let mut g = self.inner.write().unwrap();
        let mut kept = Vec::with_capacity(g.clans.len());
        let mut leader_ids = Vec::new();
        for c in g.clans.drain(..) {
            if del.contains(c.id.as_str()) {
                if c.mode == "leader_acc" && !c.leader_account_id.is_empty() {
                    leader_ids.push(c.leader_account_id);
                }
            } else {
                kept.push(c);
            }
        }
        g.clans = kept;
        let mut acc_dirty = false;
        for a in g.accounts.iter_mut() {
            if del.contains(a.assigned_clan_key.as_str()) {
                a.assigned_clan_key.clear();
                a.assigned_clan_name.clear();
                a.assigned_clan_id = 0;
                acc_dirty = true;
            }
        }
        write_json_atomic(&self.data_dir.join("clans.json"), &g.clans)?;
        if acc_dirty {
            self.persist_accounts_locked(&g.accounts)?;
        }
        Ok(leader_ids)
    }

    pub fn release_clones_from_clans(&self, account_ids: &[String]) -> Result<(), String> {
        if account_ids.is_empty() {
            return Ok(());
        }
        let targets: HashSet<&str> = account_ids.iter().map(|s| s.as_str()).collect();
        let mut g = self.inner.write().unwrap();
        let mut release_by_clan: HashMap<String, Vec<String>> = HashMap::new();
        let mut acc_dirty = false;
        for a in g.accounts.iter_mut() {
            if !targets.contains(a.id.as_str()) || a.assigned_clan_key.is_empty() {
                continue;
            }
            release_by_clan.entry(a.assigned_clan_key.clone()).or_default().push(a.id.clone());
            a.assigned_clan_key.clear();
            a.assigned_clan_name.clear();
            a.assigned_clan_id = 0;
            acc_dirty = true;
        }
        if release_by_clan.is_empty() {
            return Ok(());
        }
        let mut clan_dirty = false;
        for c in g.clans.iter_mut() {
            let Some(rel_ids) = release_by_clan.get(&c.id) else { continue };
            let joined: HashSet<&str> = c.joined_account_ids.iter().map(|s| s.as_str()).collect();
            for aid in rel_ids {
                if !joined.contains(aid.as_str()) && c.assigned_count > c.joined_count && c.assigned_count > 0 {
                    c.assigned_count -= 1;
                    clan_dirty = true;
                }
            }
            if c.status == "accepting" && c.assigned_count <= c.joined_count {
                c.status = "ready".into();
                clan_dirty = true;
            }
        }
        if clan_dirty {
            write_json_atomic(&self.data_dir.join("clans.json"), &g.clans)?;
        }
        if acc_dirty {
            self.persist_accounts_locked(&g.accounts)?;
        }
        Ok(())
    }
}
