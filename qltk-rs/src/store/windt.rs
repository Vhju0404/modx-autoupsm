//! Isolated storage for Zone 3 — Tab "🏆 Setup Tới Win DT".
//! Files: `data/windt_accounts.json`, `data/windt_config.json`. ZERO sharing with Tab 1 `accounts.json`!

use std::collections::HashSet;

use crate::model::{now_unix_ms, Account, WinDtConfig};
use super::{read_json, write_json_atomic, Store};

/// SSOT reconciler:
/// 1) When `cfg.auto_advance_stage` is ON, automatically promotes completed accounts (`done = true`
///    or already meeting their current stage goal) to the next unfinished stage up to `auto_advance_max_stage`.
/// 2) Re-opens accounts marked `done = true` from a lower milestone when recorded progress is below goal.
/// Returns `(reopened_count, promoted_count)`.
pub fn reconcile_windt_accounts_with_config(accs: &mut [Account], cfg: &WinDtConfig) -> (usize, usize) {
    let mut reopened = 0usize;
    let mut promoted = 0usize;
    for a in accs.iter_mut() {
        if cfg.auto_advance_stage && cfg.try_advance_account_stage(a, true).is_some() {
            promoted += 1;
            continue;
        }
        if a.done
            && (a.reached_task > 0 || a.reached_power > 0)
            && !cfg.is_account_goal_met(a)
        {
            a.done = false;
            a.done_reason.clear();
            a.dhvt_last_finished_slot.clear();
            a.dhvt_registered_slot.clear();
            reopened += 1;
        } else if !a.done
            && cfg.effective_stage_for_account(Some(a)) == "nv21_trung_uy"
            && cfg.is_account_goal_met(a)
        {
            a.done = true;
            a.done_reason = format!(
                "Đạt mốc Win DT · Trung Úy Trắng (NV #{}.{})",
                a.reached_task, a.reached_task_index
            );
            reopened += 1;
        }
    }
    (reopened, promoted)
}

impl Store {
    pub(crate) fn load_windt_locked(&self, g: &mut super::StoreData) {
        let mut accs =
            read_json::<Vec<Account>>(&self.data_dir.join("windt_accounts.json")).unwrap_or_default();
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
        let cfg = read_json::<WinDtConfig>(&self.data_dir.join("windt_config.json"))
            .unwrap_or_default()
            .normalized();
        let (reopened, promoted) = reconcile_windt_accounts_with_config(&mut accs, &cfg);
        g.windt_accounts = accs;
        g.windt_config = cfg;
        if reopened > 0 || promoted > 0 {
            let _ = self.persist_windt_accounts_locked(&g.windt_accounts);
        }
    }

    pub fn reconcile_windt_done_flags(&self, cfg: &WinDtConfig) -> Result<(usize, usize), String> {
        let mut g = self.inner.write().unwrap_or_else(|e| e.into_inner());
        let (reopened, promoted) = reconcile_windt_accounts_with_config(&mut g.windt_accounts, cfg);
        if reopened > 0 || promoted > 0 {
            self.persist_windt_accounts_locked(&g.windt_accounts)?;
        }
        Ok((reopened, promoted))
    }

    fn persist_windt_accounts_locked(&self, accounts: &[Account]) -> Result<(), String> {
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
        write_json_atomic(&self.data_dir.join("windt_accounts.json"), &out)
    }

    pub fn get_windt_config(&self) -> WinDtConfig {
        self.inner.read().unwrap_or_else(|e| e.into_inner()).windt_config.clone()
    }

    pub fn save_windt_config(&self, cfg: WinDtConfig) -> Result<WinDtConfig, String> {
        let norm = cfg.normalized();
        let mut g = self.inner.write().unwrap_or_else(|e| e.into_inner());
        g.windt_config = norm.clone();
        write_json_atomic(&self.data_dir.join("windt_config.json"), &g.windt_config)?;
        Ok(norm)
    }

    pub fn get_windt_accounts(&self) -> Vec<Account> {
        self.inner.read().unwrap_or_else(|e| e.into_inner()).windt_accounts.clone()
    }

    pub fn get_windt_account_by_id(&self, id: &str) -> Option<Account> {
        self.inner
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .windt_accounts
            .iter()
            .find(|a| a.id == id)
            .cloned()
    }

    pub fn save_windt_accounts(&self, list: Vec<Account>) -> Result<(), String> {
        let mut g = self.inner.write().unwrap_or_else(|e| e.into_inner());
        g.windt_accounts = list;
        self.persist_windt_accounts_locked(&g.windt_accounts)
    }

    pub fn mutate_windt_accounts<F>(&self, mut f: F) -> Result<bool, String>
    where
        F: FnMut(&mut Vec<Account>) -> bool,
    {
        let mut g = self.inner.write().unwrap_or_else(|e| e.into_inner());
        if !f(&mut g.windt_accounts) {
            return Ok(false);
        }
        self.persist_windt_accounts_locked(&g.windt_accounts)?;
        Ok(true)
    }

    pub fn update_windt_account(&self, mut acc: Account) -> Result<(), String> {
        let mut g = self.inner.write().unwrap_or_else(|e| e.into_inner());
        if let Some(ex) = g.windt_accounts.iter_mut().find(|a| a.id == acc.id) {
            if acc.password.is_empty() && !acc.is_guest_user {
                acc.password = ex.password.clone();
                acc.password_enc = ex.password_enc.clone();
            }
            *ex = acc;
        } else {
            g.windt_accounts.push(acc);
        }
        self.persist_windt_accounts_locked(&g.windt_accounts)
    }

    pub fn delete_windt_accounts(&self, ids: &[String]) -> Result<(), String> {
        let set: HashSet<&str> = ids.iter().map(|s| s.as_str()).collect();
        self.mutate_windt_accounts(|list| {
            let before = list.len();
            list.retain(|a| !set.contains(a.id.as_str()));
            list.len() != before
        })
        .map(|_| ())
    }

    pub fn reset_windt_done_batch(&self, ids: &[String]) -> Result<(), String> {
        let set: HashSet<&str> = ids.iter().map(|s| s.as_str()).collect();
        self.mutate_windt_accounts(|list| {
            let mut dirty = false;
            for a in list.iter_mut() {
                if set.contains(a.id.as_str())
                    && (a.done
                        || !a.done_reason.is_empty()
                        || !a.dhvt_last_finished_slot.is_empty()
                        || !a.dhvt_registered_slot.is_empty())
                {
                    a.done = false;
                    a.done_reason.clear();
                    a.dhvt_last_finished_slot.clear();
                    a.dhvt_registered_slot.clear();
                    dirty = true;
                }
            }
            dirty
        })
        .map(|_| ())
    }

    /// Auto-feed an account that completed NV #16 (`task_id >= 17`) on Tab 1 into Zone 3 (`data/windt_accounts.json`).
    /// Deduplicates strictly by `(username.to_lowercase(), server_id)` so re-runs never create duplicates.
    pub fn feed_account_from_tab1(
        &self,
        src: &Account,
        reached_power: i64,
        reached_task: i32,
        new_id: String,
    ) -> Result<Option<Account>, String> {
        let mut g = self.inner.write().unwrap_or_else(|e| e.into_inner());
        let dup = g.windt_accounts.iter().any(|a| {
            a.username.eq_ignore_ascii_case(&src.username) && a.server_id == src.server_id
        });
        if dup {
            return Ok(None);
        }
        let cloned = Account {
            id: new_id,
            tag: if src.tag.is_empty() { "Auto-NV16".into() } else { src.tag.clone() },
            username: src.username.clone(),
            password: src.password.clone(),
            password_enc: String::new(),
            server_id: src.server_id.clone(),
            profile_id: "windt_profile".into(),
            map_id: -1,
            zone_mode: "profile".into(),
            zone_id: -1,
            preferred_gender: src.preferred_gender,
            proxy_id: src.proxy_id.clone(),
            custom_proxy: src.custom_proxy.clone(),
            reached_power: reached_power.max(src.reached_power),
            reached_task: reached_task.max(src.reached_task),
            is_guest_user: src.is_guest_user,
            last_char_name: src.last_char_name.clone(),
            last_planet: src.last_planet.clone(),
            last_clan_id: src.last_clan_id,
            last_clan_name: src.last_clan_name.clone(),
            done: false,
            done_reason: String::new(),
            note: "Tự nạp từ Tab 1 (Xong NV#16)".into(),
            charm_expiries: src.charm_expiries.clone(),
            skill_learn_ready_at: src.skill_learn_ready_at,
            skill_learn_label: src.skill_learn_label.clone(),
            skill_learn_master_map: src.skill_learn_master_map,
            skill_learn_master_npc: src.skill_learn_master_npc,
            created_at: now_unix_ms(),
            ..Default::default()
        };
        g.windt_accounts.push(cloned.clone());
        self.persist_windt_accounts_locked(&g.windt_accounts)?;
        Ok(Some(cloned))
    }
}
