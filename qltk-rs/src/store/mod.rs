pub mod clan;
pub mod clan_join;
pub mod defaults;
pub mod guest_user;
pub mod layout;
pub mod presets;
pub mod skill_learn;
pub mod windt;

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

use aes_gcm::aead::Aead;
use aes_gcm::{Aes256Gcm, KeyInit, Nonce};
use base64::Engine;
use rand::RngCore;
use serde::de::DeserializeOwned;
use serde::Serialize;

use crate::model::{
    Account, AppSettings, ClanJoinConfig, ClanJoinLeader, ClanJoinMember, ClanPipelineConfig,
    ClanTarget, FarmProfile, LootHistoryEntry, ProxyItem, ServerConfig, SkillToolConfig,
    WinDtConfig,
};
use self::clan::{default_clan_pipeline_config, normalize_clan_config};
use self::defaults::{
    default_app_settings, default_farm_profiles, default_official_servers,
    default_schedule_windows, migrate_loaded_profile, normalize_profile, normalize_settings,
    sync_official_servers,
};

pub struct StoreData {
    pub accounts: Vec<Account>,
    pub profiles: Vec<FarmProfile>,
    pub proxies: Vec<ProxyItem>,
    pub servers: Vec<ServerConfig>,
    pub settings: AppSettings,
    pub loot_history: Vec<LootHistoryEntry>,
    pub clans: Vec<ClanTarget>,
    pub clan_config: ClanPipelineConfig,
    pub cj_leaders: Vec<ClanJoinLeader>,
    pub cj_members: Vec<ClanJoinMember>,
    pub cj_config: ClanJoinConfig,
    pub windt_accounts: Vec<Account>,
    pub windt_config: WinDtConfig,
    pub skill_accounts: Vec<Account>,
    pub skill_config: SkillToolConfig,
}

pub struct Store {
    pub(crate) data_dir: PathBuf,
    cipher: Aes256Gcm,
    pub(crate) inner: RwLock<StoreData>,
}

impl Store {
    pub fn new(data_dir: PathBuf) -> Result<Self, String> {
        fs::create_dir_all(data_dir.join("runtime"))
            .map_err(|e| format!("tạo thư mục data/runtime lỗi: {}", e))?;
        let cipher = load_or_create_key(&data_dir.join(".vault.key"))?;
        let st = Self {
            data_dir,
            cipher,
            inner: RwLock::new(StoreData {
                accounts: Vec::new(),
                profiles: Vec::new(),
                proxies: Vec::new(),
                servers: Vec::new(),
                settings: default_app_settings(),
                loot_history: Vec::new(),
                clans: Vec::new(),
                clan_config: default_clan_pipeline_config(),
                cj_leaders: Vec::new(),
                cj_members: Vec::new(),
                cj_config: ClanJoinConfig::default().normalized(),
                windt_accounts: Vec::new(),
                windt_config: WinDtConfig::default().normalized(),
                skill_accounts: Vec::new(),
                skill_config: SkillToolConfig::default().normalized(),
            }),
        };
        st.load_all()?;
        Ok(st)
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn runtime_dir(&self) -> PathBuf {
        self.data_dir.join("runtime")
    }

    pub fn encrypt(&self, plain: &str) -> Result<String, String> {
        if plain.is_empty() {
            return Ok(String::new());
        }
        let mut nonce_bytes = [0u8; 12];
        rand::thread_rng().fill_bytes(&mut nonce_bytes);
        let nonce = Nonce::from_slice(&nonce_bytes);
        let ct = self
            .cipher
            .encrypt(nonce, plain.as_bytes())
            .map_err(|e| format!("AES-GCM encrypt lỗi: {}", e))?;
        let mut combined = Vec::with_capacity(12 + ct.len());
        combined.extend_from_slice(&nonce_bytes);
        combined.extend_from_slice(&ct);
        Ok(base64::engine::general_purpose::STANDARD.encode(combined))
    }

    pub fn decrypt(&self, enc: &str) -> Result<String, String> {
        if enc.is_empty() {
            return Ok(String::new());
        }
        let raw = base64::engine::general_purpose::STANDARD
            .decode(enc)
            .map_err(|e| format!("base64 decode lỗi: {}", e))?;
        if raw.len() < 12 {
            return Err("ciphertext quá ngắn".into());
        }
        let nonce = Nonce::from_slice(&raw[..12]);
        let pt = self
            .cipher
            .decrypt(nonce, &raw[12..])
            .map_err(|e| format!("AES-GCM decrypt lỗi: {}", e))?;
        String::from_utf8(pt).map_err(|e| format!("UTF-8 lỗi: {}", e))
    }

    pub fn load_all(&self) -> Result<(), String> {
        let mut g = self.inner.write().unwrap();

        match read_json::<Vec<ServerConfig>>(&self.data_dir.join("servers.json")) {
            Ok(mut svs) if !svs.is_empty() => {
                if sync_official_servers(&mut svs) {
                    let _ = write_json_atomic(&self.data_dir.join("servers.json"), &svs);
                }
                g.servers = svs;
            }
            _ => {
                g.servers = default_official_servers();
                let _ = write_json_atomic(&self.data_dir.join("servers.json"), &g.servers);
            }
        }

        match read_json::<Vec<FarmProfile>>(&self.data_dir.join("profiles.json")) {
            Ok(mut profs) if !profs.is_empty() => {
                let mut dirty = false;
                for p in profs.iter_mut() {
                    if migrate_loaded_profile(p) {
                        dirty = true;
                    }
                }
                if dirty {
                    let _ = write_json_atomic(&self.data_dir.join("profiles.json"), &profs);
                }
                g.profiles = profs;
            }
            _ => {
                g.profiles = default_farm_profiles();
                let _ = write_json_atomic(&self.data_dir.join("profiles.json"), &g.profiles);
            }
        }

        match read_json::<AppSettings>(&self.data_dir.join("settings.json")) {
            Ok(mut cfg) if cfg.socket_port != 0 => {
                let mut dirty = false;
                if cfg.ui_port <= 0 {
                    cfg.ui_port = 20279;
                    if cfg.max_tab_ram_mb == 0 {
                        cfg.max_tab_ram_mb = 380;
                    }
                    dirty = true;
                }
                if cfg.schedule_windows.is_empty() && !cfg.schedule_enabled {
                    cfg.schedule_windows = default_schedule_windows();
                    dirty = true;
                }
                if cfg.game_exe_path.trim().is_empty() {
                    cfg.game_exe_path = r"game\nro-swarm.exe".into();
                    dirty = true;
                }
                normalize_settings(&mut cfg);
                if dirty {
                    let _ = write_json_atomic(&self.data_dir.join("settings.json"), &cfg);
                }
                g.settings = cfg;
            }
            _ => {
                g.settings = default_app_settings();
                let _ = write_json_atomic(&self.data_dir.join("settings.json"), &g.settings);
            }
        }

        g.proxies = read_json::<Vec<ProxyItem>>(&self.data_dir.join("proxies.json")).unwrap_or_default();
        g.loot_history = read_json::<Vec<LootHistoryEntry>>(&self.data_dir.join("loot_history.json")).unwrap_or_default();

        let mut accs = read_json::<Vec<Account>>(&self.data_dir.join("accounts.json")).unwrap_or_default();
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
        g.accounts = accs;

        g.clans = read_json::<Vec<ClanTarget>>(&self.data_dir.join("clans.json")).unwrap_or_default();
        g.clan_config = match read_json::<ClanPipelineConfig>(&self.data_dir.join("clan_config.json")) {
            Ok(c) if c.clones_per_clan > 0 => normalize_clan_config(c),
            _ => default_clan_pipeline_config(),
        };

        self.load_clan_join_locked(&mut g);
        self.load_windt_locked(&mut g);
        self.load_skill_tool_locked(&mut g);

        self.prune_orphan_data_locked(&mut g);
        Ok(())
    }

    fn prune_orphan_data_locked(&self, g: &mut StoreData) {
        let valid: HashSet<String> = g.accounts.iter().map(|a| a.id.clone()).collect();
        let before = g.loot_history.len();
        g.loot_history.retain(|h| h.account_id.is_empty() || valid.contains(&h.account_id));
        if g.loot_history.len() != before {
            let _ = write_json_atomic(&self.data_dir.join("loot_history.json"), &g.loot_history);
        }
        let rt_dir = self.runtime_dir();
        if let Ok(entries) = fs::read_dir(&rt_dir) {
            for ent in entries.flatten() {
                if let Some(name) = ent.file_name().to_str() {
                    if let Some(rest) = name.strip_prefix("profile_").and_then(|s| s.strip_suffix(".json")) {
                        if !valid.contains(rest) {
                            let _ = fs::remove_file(ent.path());
                        }
                    }
                }
            }
        }
    }

    pub(crate) fn persist_accounts_locked(&self, accounts: &[Account]) -> Result<(), String> {
        let mut to_save = Vec::with_capacity(accounts.len());
        for a in accounts {
            let mut copy = a.clone();
            if !copy.password.is_empty() {
                copy.password_enc = self.encrypt(&copy.password)?;
                copy.password.clear();
            } else if copy.is_guest_user {
                copy.password_enc.clear();
            }
            to_save.push(copy);
        }
        write_json_atomic(&self.data_dir.join("accounts.json"), &to_save)
    }

    // --- Accounts ---
    pub fn get_accounts(&self) -> Vec<Account> {
        self.inner.read().unwrap().accounts.clone()
    }

    pub fn get_account_by_id(&self, id: &str) -> Option<Account> {
        self.inner.read().unwrap().accounts.iter().find(|a| a.id == id).cloned()
    }

    pub fn save_accounts(&self, list: Vec<Account>) -> Result<(), String> {
        let mut g = self.inner.write().unwrap();
        g.accounts = list;
        self.persist_accounts_locked(&g.accounts)
    }

    pub fn mutate_accounts<F>(&self, mut f: F) -> Result<bool, String>
    where
        F: FnMut(&mut Vec<Account>) -> bool,
    {
        let mut g = self.inner.write().unwrap();
        if !f(&mut g.accounts) {
            return Ok(false);
        }
        self.persist_accounts_locked(&g.accounts)?;
        Ok(true)
    }

    pub fn update_account(&self, mut acc: Account) -> Result<(), String> {
        let mut g = self.inner.write().unwrap();
        if let Some(existing) = g.accounts.iter_mut().find(|a| a.id == acc.id) {
            if acc.password.is_empty() && !acc.is_guest_user {
                acc.password = existing.password.clone();
                acc.password_enc = existing.password_enc.clone();
            }
            *existing = acc;
        } else {
            g.accounts.push(acc);
        }
        self.persist_accounts_locked(&g.accounts)
    }

    pub fn delete_accounts(&self, ids: &[String]) -> Result<(), String> {
        if ids.is_empty() {
            return Ok(());
        }
        let _ = self.release_clones_from_clans(ids);
        let del: HashSet<&str> = ids.iter().map(|s| s.as_str()).collect();
        let mut g = self.inner.write().unwrap();
        g.accounts.retain(|a| !del.contains(a.id.as_str()));
        self.persist_accounts_locked(&g.accounts)?;

        let rt_dir = self.runtime_dir();
        for id in ids {
            let safe: String = id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect();
            let _ = fs::remove_file(rt_dir.join(format!("profile_{}.json", safe)));
        }

        let before = g.loot_history.len();
        g.loot_history.retain(|h| !del.contains(h.account_id.as_str()));
        if g.loot_history.len() != before {
            let _ = write_json_atomic(&self.data_dir.join("loot_history.json"), &g.loot_history);
        }
        Ok(())
    }

    pub fn persist_account_progress_if_higher(&self, account_id: &str, power: i64, task_id: i32) {
        if account_id.is_empty() || (power <= 0 && task_id <= 0) {
            return;
        }
        let _ = self.mutate_accounts(|accs| {
            for a in accs.iter_mut() {
                if a.id == account_id {
                    let mut dirty = false;
                    if task_id > a.reached_task {
                        a.reached_task = task_id;
                        dirty = true;
                    }
                    if power > a.reached_power && (dirty || power - a.reached_power >= 250_000) {
                        a.reached_power = power;
                        dirty = true;
                    }
                    return dirty;
                }
            }
            false
        });
    }

    pub fn mark_account_milestone_done(&self, account_id: &str, reason: &str, power: i64, task_id: i32) -> Result<(), String> {
        self.mutate_accounts(|accs| {
            for a in accs.iter_mut() {
                if a.id == account_id {
                    a.done = true;
                    a.done_reason = reason.to_string();
                    if power > a.reached_power {
                        a.reached_power = power;
                    }
                    if task_id > a.reached_task {
                        a.reached_task = task_id;
                    }
                    return true;
                }
            }
            false
        })
        .map(|_| ())
    }

    pub fn update_account_title_info(&self, account_id: &str, title_name: &str, expiry_ms: i64) -> Result<(), String> {
        if account_id.is_empty() || (title_name.is_empty() && expiry_ms <= 0) {
            return Ok(());
        }
        self.mutate_accounts(|accs| {
            for a in accs.iter_mut() {
                if a.id == account_id {
                    let mut dirty = false;
                    if !title_name.is_empty() && a.title_name != title_name {
                        a.title_name = title_name.to_string();
                        dirty = true;
                    }
                    if expiry_ms > 0 && (a.title_expiry_ms - expiry_ms).abs() >= 60_000 {
                        a.title_expiry_ms = expiry_ms;
                        dirty = true;
                    }
                    return dirty;
                }
            }
            false
        })
        .map(|_| ())
    }

    pub fn reset_accounts_done_batch(&self, ids: &[String]) -> Result<(), String> {
        let set: HashSet<&str> = ids.iter().map(|s| s.as_str()).collect();
        self.mutate_accounts(|accs| {
            let mut dirty = false;
            for a in accs.iter_mut() {
                if set.contains(a.id.as_str()) && (a.done || !a.done_reason.is_empty()) {
                    a.done = false;
                    a.done_reason.clear();
                    dirty = true;
                }
            }
            dirty
        })
        .map(|_| ())
    }

    // --- Profiles ---
    pub fn get_profiles(&self) -> Vec<FarmProfile> {
        self.inner.read().unwrap().profiles.clone()
    }

    pub fn get_profile_by_id(&self, id: &str) -> Option<FarmProfile> {
        let g = self.inner.read().unwrap();
        g.profiles
            .iter()
            .find(|p| p.id == id)
            .or_else(|| g.profiles.first())
            .cloned()
    }

    pub fn save_profile(&self, mut prof: FarmProfile) -> Result<FarmProfile, String> {
        normalize_profile(&mut prof);
        let mut g = self.inner.write().unwrap();
        if let Some(existing) = g.profiles.iter_mut().find(|p| p.id == prof.id) {
            *existing = prof.clone();
        } else {
            g.profiles.push(prof.clone());
        }
        write_json_atomic(&self.data_dir.join("profiles.json"), &g.profiles)?;
        Ok(prof)
    }

    pub fn delete_profile(&self, id: &str) -> Result<Option<FarmProfile>, String> {
        let mut g = self.inner.write().unwrap();
        if g.profiles.len() <= 1 {
            return Err("cần giữ lại ít nhất 1 Profile".into());
        }
        g.profiles.retain(|p| p.id != id);
        let fallback = g.profiles.first().cloned();
        if let Some(ref fb) = fallback {
            let mut acc_dirty = false;
            for a in g.accounts.iter_mut() {
                if a.profile_id == id {
                    a.profile_id = fb.id.clone();
                    acc_dirty = true;
                }
            }
            if acc_dirty {
                self.persist_accounts_locked(&g.accounts)?;
            }
        }
        write_json_atomic(&self.data_dir.join("profiles.json"), &g.profiles)?;
        Ok(fallback)
    }

    // --- Proxies ---
    pub fn get_proxies(&self) -> Vec<ProxyItem> {
        self.inner.read().unwrap().proxies.clone()
    }

    pub fn save_proxies(&self, list: Vec<ProxyItem>) -> Result<(), String> {
        let mut g = self.inner.write().unwrap();
        g.proxies = list;
        write_json_atomic(&self.data_dir.join("proxies.json"), &g.proxies)
    }

    // --- Servers ---
    pub fn get_servers(&self) -> Vec<ServerConfig> {
        self.inner.read().unwrap().servers.clone()
    }

    pub fn get_server_by_id(&self, id: &str) -> Option<ServerConfig> {
        let g = self.inner.read().unwrap();
        g.servers
            .iter()
            .find(|s| s.id == id)
            .or_else(|| g.servers.first())
            .cloned()
    }

    pub fn save_servers(&self, list: Vec<ServerConfig>) -> Result<(), String> {
        let mut g = self.inner.write().unwrap();
        g.servers = list;
        write_json_atomic(&self.data_dir.join("servers.json"), &g.servers)
    }

    // --- Settings ---
    pub fn get_settings(&self) -> AppSettings {
        self.inner.read().unwrap().settings.clone()
    }

    pub fn save_settings(&self, mut cfg: AppSettings) -> Result<(), String> {
        normalize_settings(&mut cfg);
        let mut g = self.inner.write().unwrap();
        g.settings = cfg;
        write_json_atomic(&self.data_dir.join("settings.json"), &g.settings)
    }

    // --- Loot History ---
    pub fn get_loot_history(&self) -> Vec<LootHistoryEntry> {
        self.inner.read().unwrap().loot_history.clone()
    }

    pub fn append_loot_history(&self, entry: LootHistoryEntry) -> Result<(), String> {
        let mut g = self.inner.write().unwrap();
        g.loot_history.insert(0, entry);
        if g.loot_history.len() > 1000 {
            g.loot_history.truncate(1000);
        }
        write_json_atomic(&self.data_dir.join("loot_history.json"), &g.loot_history)
    }
}

fn load_or_create_key(path: &Path) -> Result<Aes256Gcm, String> {
    let raw_key = match fs::read(path) {
        Ok(b) if b.len() == 32 => b,
        _ => {
            let mut key = vec![0u8; 32];
            rand::thread_rng().fill_bytes(&mut key);
            atomic_write_bytes(path, &key)?;
            key
        }
    };
    Aes256Gcm::new_from_slice(&raw_key).map_err(|e| format!("khởi tạo AES-256-GCM lỗi: {}", e))
}

pub(crate) fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T, String> {
    let raw = fs::read(path).map_err(|e| format!("đọc {:?} lỗi: {}", path, e))?;
    let slice = raw.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&raw);
    serde_json::from_slice(slice).map_err(|e| format!("parse {:?} lỗi: {}", path, e))
}

pub(crate) fn write_json_atomic<T: Serialize>(path: &Path, val: &T) -> Result<(), String> {
    let data = serde_json::to_vec_pretty(val).map_err(|e| format!("marshal JSON lỗi: {}", e))?;
    atomic_write_bytes(path, &data)
}

pub(crate) fn atomic_write_bytes(path: &Path, data: &[u8]) -> Result<(), String> {
    let mut tmp = path.as_os_str().to_os_string();
    tmp.push(".tmp");
    let tmp_path = PathBuf::from(tmp);
    fs::write(&tmp_path, data).map_err(|e| format!("ghi {:?} lỗi: {}", tmp_path, e))?;
    if fs::rename(&tmp_path, path).is_err() {
        let _ = fs::remove_file(path);
        fs::rename(&tmp_path, path).map_err(|e| format!("rename {:?} -> {:?} lỗi: {}", tmp_path, path, e))?;
    }
    Ok(())
}
