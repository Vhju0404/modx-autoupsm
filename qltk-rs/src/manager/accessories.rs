//! Live deduplicated accessory discovery pool + global auto-equip broadcaster across all QLTK accounts.
//! Any accessory seen on ANY running account (Tab 1 or Win DT Stations 1–5) is deduplicated by `template_id`
//! into 1 unique tile; checking any tile applies it live to EVERY account in QLTK that owns that accessory.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::model::{
    builtin_accessory_hint, AccessoryCatalogEntry, AccessoryGlobalConfig, AccessoryPanelSnapshot,
    AccessoryTelemetryItem, FarmProfile, KnownAccessoryMeta,
};

use super::Manager;

impl Manager {
    /// Record latest accessories reported by an online account (Tab 1 or Win DT) and learn new names.
    pub fn record_account_accessories(&self, account_id: &str, items: Vec<AccessoryTelemetryItem>) {
        let mut newly_seen: Vec<KnownAccessoryMeta> = Vec::new();
        {
            let mut pool = self
                .live_accessories
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if items.is_empty() {
                pool.remove(account_id);
                return;
            }
            for it in &items {
                if it.template_id > 0 && !it.name.trim().is_empty() {
                    newly_seen.push(KnownAccessoryMeta {
                        template_id: it.template_id,
                        name: it.name.clone(),
                        item_type: it.item_type,
                        category: it.category.clone(),
                        has_expiry: it.has_expiry,
                    });
                }
            }
            pool.insert(account_id.to_string(), items);
        }

        if newly_seen.is_empty() {
            return;
        }
        // Persist newly discovered names into AppSettings cache only when genuinely new/updated.
        let mut cfg = self.store.get_settings();
        let mut changed = false;
        for meta in newly_seen {
            if let Some(ex) = cfg
                .accessories
                .known_accessories
                .iter_mut()
                .find(|k| k.template_id == meta.template_id)
            {
                if ex.name != meta.name
                    || ex.category != meta.category
                    || ex.item_type != meta.item_type
                {
                    *ex = meta;
                    changed = true;
                }
            } else if cfg.accessories.known_accessories.len() < 256 {
                cfg.accessories.known_accessories.push(meta);
                changed = true;
            }
        }
        if changed {
            cfg.accessories.normalize();
            let _ = self.store.save_settings(cfg);
        }
    }

    pub fn clear_account_accessories(&self, account_id: &str) {
        let mut pool = self
            .live_accessories
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        pool.remove(account_id);
    }

    /// Inject the global QLTK accessory preferences into any `FarmProfile` before launch or live push.
    pub fn apply_global_accessories(&self, prof: &mut FarmProfile) {
        let cfg = self.store.get_settings().accessories;
        prof.accessories.auto_equip_accessories = cfg.auto_equip_accessories;
        prof.accessories.equip_accessory_ids = cfg.equip_accessory_ids;
    }

    /// Build the deduplicated UI snapshot: N running accounts with the same accessory -> 1 single tile.
    /// Automatically prunes stopped/offline accounts so `online_accounts` is ALWAYS exact!
    pub fn get_accessory_panel_snapshot(&self) -> AccessoryPanelSnapshot {
        let cfg = self.store.get_settings().accessories;
        let mut alive_ids: HashSet<String> = HashSet::new();
        {
            let st = self.state.lock().unwrap_or_else(|e| e.into_inner());
            for (id, rt) in &st.runtimes {
                if rt.running {
                    alive_ids.insert(id.clone());
                }
            }
        }
        {
            let wdt = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            for (id, rt) in &wdt.runtimes {
                if rt.running {
                    alive_ids.insert(id.clone());
                }
            }
        }
        let mut pool = self
            .live_accessories
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        pool.retain(|id, _| alive_ids.contains(id));
        build_dedup_accessory_snapshot(&cfg, &pool)
    }

    /// Save global accessory config (`enabled`, `selected_ids`) and hot-push to ALL running accounts.
    pub fn save_and_push_accessory_config(
        &self,
        enabled: bool,
        selected_ids: Vec<i32>,
    ) -> Result<AccessoryPanelSnapshot, String> {
        let mut settings = self.store.get_settings();
        settings.accessories.auto_equip_accessories = enabled;
        settings.accessories.equip_accessory_ids = selected_ids;
        settings.accessories.normalize();
        // Ensure every selected ID has a cached metadata entry if live pool currently knows it.
        {
            let pool = self
                .live_accessories
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            for items in pool.values() {
                for it in items {
                    if settings.accessories.equip_accessory_ids.contains(&it.template_id)
                        && !settings
                            .accessories
                            .known_accessories
                            .iter()
                            .any(|k| k.template_id == it.template_id)
                    {
                        settings.accessories.known_accessories.push(KnownAccessoryMeta {
                            template_id: it.template_id,
                            name: it.name.clone(),
                            item_type: it.item_type,
                            category: it.category.clone(),
                            has_expiry: it.has_expiry,
                        });
                    }
                }
            }
        }
        settings.accessories.normalize();
        self.store.save_settings(settings)?;

        // Broadcast updated FarmProfile to ALL running Tab 1 accounts AND Win DT accounts!
        for p in self.store.get_profiles() {
            self.push_profile_update(&p);
        }
        self.push_windt_config_update();
        Ok(self.get_accessory_panel_snapshot())
    }
}

/// Pure SSOT deduplicator: merges `live_pool` (per-account accessories) + `cfg.equip_accessory_ids`
/// into a single unique tile per `template_id`.
pub fn build_dedup_accessory_snapshot(
    cfg: &AccessoryGlobalConfig,
    live_pool: &HashMap<String, Vec<AccessoryTelemetryItem>>,
) -> AccessoryPanelSnapshot {
    let selected_set: HashSet<i32> = cfg.equip_accessory_ids.iter().copied().filter(|&x| x > 0).collect();
    let known_map: HashMap<i32, &KnownAccessoryMeta> = cfg
        .known_accessories
        .iter()
        .map(|k| (k.template_id, k))
        .collect();

    let mut dedup: BTreeMap<i32, AccessoryCatalogEntry> = BTreeMap::new();
    for items in live_pool.values() {
        // Dedup within the same account first so owner_count counts distinct accounts accurately.
        let mut seen_acc: HashSet<i32> = HashSet::new();
        for it in items {
            if it.template_id <= 0 || !seen_acc.insert(it.template_id) {
                continue;
            }
            let e = dedup.entry(it.template_id).or_insert_with(|| AccessoryCatalogEntry {
                template_id: it.template_id,
                name: it.name.clone(),
                item_type: it.item_type,
                category: if it.category.is_empty() {
                    "Phụ kiện".into()
                } else {
                    it.category.clone()
                },
                has_expiry: it.has_expiry,
                owner_count: 0,
                equipped_count: 0,
                selected: selected_set.contains(&it.template_id),
            });
            e.owner_count += 1;
            if it.equipped {
                e.equipped_count += 1;
            }
            if !it.has_expiry {
                e.has_expiry = false;
            }
            if e.name.is_empty() && !it.name.is_empty() {
                e.name = it.name.clone();
            }
        }
    }

    // Always include user-selected IDs (even when no online account currently holds them) so user can uncheck.
    for &tid in &cfg.equip_accessory_ids {
        if tid <= 0 || dedup.contains_key(&tid) {
            continue;
        }
        let (name, item_type, category, has_expiry) = if let Some(k) = known_map.get(&tid) {
            (
                if k.name.is_empty() { format!("Phụ kiện #{}", tid) } else { k.name.clone() },
                k.item_type,
                if k.category.is_empty() { "Phụ kiện".into() } else { k.category.clone() },
                k.has_expiry,
            )
        } else if let Some((bn, bt, bc)) = builtin_accessory_hint(tid) {
            (bn.to_string(), bt, bc.to_string(), false)
        } else {
            (format!("Phụ kiện #{}", tid), 0, "Phụ kiện".into(), false)
        };
        dedup.insert(
            tid,
            AccessoryCatalogEntry {
                template_id: tid,
                name,
                item_type,
                category,
                has_expiry,
                owner_count: 0,
                equipped_count: 0,
                selected: true,
            },
        );
    }

    let mut items: Vec<AccessoryCatalogEntry> = dedup.into_values().collect();
    items.sort_by(|a, b| {
        b.selected
            .cmp(&a.selected)
            .then_with(|| b.owner_count.cmp(&a.owner_count))
            .then_with(|| a.category.cmp(&b.category))
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.template_id.cmp(&b.template_id))
    });

    AccessoryPanelSnapshot {
        enabled: cfg.auto_equip_accessories,
        selected_ids: cfg.equip_accessory_ids.clone(),
        online_accounts: live_pool.len(),
        items,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dedups_identical_accessories_across_many_online_accounts_into_one_tile() {
        let mut cfg = AccessoryGlobalConfig {
            auto_equip_accessories: true,
            equip_accessory_ids: vec![1945, 2060, 1988, 2099],
            known_accessories: vec![],
        };
        cfg.normalize();

        let mut pool: HashMap<String, Vec<AccessoryTelemetryItem>> = HashMap::new();
        for idx in 1..=25 {
            pool.insert(
                format!("acc_{}", idx),
                vec![
                    AccessoryTelemetryItem {
                        template_id: 1945,
                        name: "Pet ngựa KPI".into(),
                        item_type: 18,
                        category: "Pet".into(),
                        has_expiry: true,
                        equipped: idx <= 10,
                    },
                    AccessoryTelemetryItem {
                        template_id: 2060,
                        name: "Ván Bay Trung Thu 2026".into(),
                        item_type: 23,
                        category: "Ván bay".into(),
                        has_expiry: true,
                        equipped: idx == 1,
                    },
                ],
            );
        }

        let snap = build_dedup_accessory_snapshot(&cfg, &pool);
        assert!(snap.enabled);
        assert_eq!(snap.online_accounts, 25);
        // 25 accounts carrying 1945 & 2060 + 2 offline selected (1988, 2099) => EXACTLY 4 unique tiles!
        assert_eq!(snap.items.len(), 4);
        let pet = snap.items.iter().find(|x| x.template_id == 1945).unwrap();
        assert_eq!(pet.owner_count, 25);
        assert_eq!(pet.equipped_count, 10);
        assert!(pet.selected);
        let wing = snap.items.iter().find(|x| x.template_id == 1988).unwrap();
        assert_eq!(wing.name, "Yêu quái núi lãng lãng");
        assert_eq!(wing.owner_count, 0);
        assert!(wing.selected);
    }

    #[test]
    fn accessory_panel_snapshot_prunes_stopped_accounts_immediately() {
        let dir = std::env::temp_dir().join(format!(
            "upsm_acc_prune_{}",
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        let _ = std::fs::create_dir_all(&dir);
        let store = std::sync::Arc::new(crate::store::Store::new(dir.clone()).unwrap());
        let mgr = Manager::new(dir.clone(), store, std::sync::Arc::new(|| {}));

        let sample = vec![AccessoryTelemetryItem {
            template_id: 1945,
            name: "Pet ngựa KPI".into(),
            item_type: 18,
            category: "Pet".into(),
            has_expiry: false,
            equipped: true,
        }];
        {
            let mut wdt = mgr.windt_state.lock().unwrap();
            let r1 = wdt.runtimes.entry("wdt_1".into()).or_default();
            r1.running = true;
            let r2 = wdt.runtimes.entry("wdt_2".into()).or_default();
            r2.running = true;
        }
        mgr.record_account_accessories("wdt_1", sample.clone());
        mgr.record_account_accessories("wdt_2", sample);
        assert_eq!(mgr.get_accessory_panel_snapshot().online_accounts, 2);

        // Stop wdt_2 -> online_accounts MUST drop from 2 to 1 immediately!
        mgr.windt_state.lock().unwrap().runtimes.get_mut("wdt_2").unwrap().running = false;
        let snap = mgr.get_accessory_panel_snapshot();
        assert_eq!(snap.online_accounts, 1);
        assert_eq!(snap.items[0].owner_count, 1);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
