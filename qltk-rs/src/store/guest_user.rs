use std::fs::OpenOptions;
use std::io::Write;
use crate::model::Account;
use super::Store;

pub const AUTO_REG_PLACEHOLDER_NOTE: &str = "Tự tạo acc User (-101)";

impl Store {
    pub fn commit_registered_user(&self, account_id: &str, real_user: &str) -> Result<(Option<Account>, bool), String> {
        let clean = real_user.trim();
        if account_id.is_empty() || clean.is_empty() {
            return Ok((None, false));
        }
        let mut g = self.inner.write().unwrap();
        let Some(idx) = g.accounts.iter().position(|a| a.id == account_id) else {
            return Ok((None, false));
        };
        let acc = &mut g.accounts[idx];
        let changed = acc.pending_reg
            || !acc.username.eq_ignore_ascii_case(clean)
            || !acc.is_guest_user
            || !acc.password.is_empty()
            || acc.note == AUTO_REG_PLACEHOLDER_NOTE;
        if !changed {
            return Ok((Some(acc.clone()), false));
        }
        acc.username = clean.to_string();
        acc.password.clear();
        acc.password_enc.clear();
        acc.is_guest_user = true;
        acc.pending_reg = false;
        if acc.note == AUTO_REG_PLACEHOLDER_NOTE {
            acc.note.clear();
        }
        let sv_id = acc.server_id.clone();
        let updated = acc.clone();
        self.persist_accounts_locked(&g.accounts)?;
        self.append_registered_user_log(clean, &sv_id);
        Ok((Some(updated), true))
    }

    fn append_registered_user_log(&self, real_user: &str, server_id: &str) {
        let path = self.data_dir.join("registered_users.txt");
        if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(f, "{}||{}", real_user.trim(), server_id.trim());
        }
    }

    pub fn update_account_char_meta(&self, account_id: &str, char_name: &str, planet: &str) -> Result<(), String> {
        let cn = char_name.trim();
        let pl = planet.trim();
        if account_id.is_empty() || (cn.is_empty() && pl.is_empty()) {
            return Ok(());
        }
        let mut g = self.inner.write().unwrap();
        let mut dirty = false;
        for a in g.accounts.iter_mut() {
            if a.id == account_id {
                if !cn.is_empty() && a.last_char_name != cn {
                    a.last_char_name = cn.to_string();
                    dirty = true;
                }
                if !pl.is_empty() && a.last_planet != pl {
                    a.last_planet = pl.to_string();
                    dirty = true;
                }
                break;
            }
        }
        if dirty {
            self.persist_accounts_locked(&g.accounts)?;
        }
        Ok(())
    }

    pub fn assign_clone_to_clan(
        &self,
        clone_id: &str,
        clan_key: &str,
        clan_name: &str,
        clan_id: i32,
    ) -> Result<(), String> {
        if clone_id.is_empty() {
            return Ok(());
        }
        let mut g = self.inner.write().unwrap();
        let mut dirty = false;
        for a in g.accounts.iter_mut() {
            if a.id == clone_id {
                if a.assigned_clan_key != clan_key
                    || a.assigned_clan_name != clan_name
                    || a.assigned_clan_id != clan_id
                {
                    a.assigned_clan_key = clan_key.to_string();
                    a.assigned_clan_name = clan_name.to_string();
                    a.assigned_clan_id = clan_id;
                    dirty = true;
                }
                break;
            }
        }
        if dirty {
            self.persist_accounts_locked(&g.accounts)?;
        }
        Ok(())
    }
}
