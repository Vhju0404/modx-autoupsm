//! Shared & disk-persisted Village Shop gold-gear price cache (`cmd = -44`).
//! Prevents accounts from walking back to Bunma/Dende/Appule on every restart when
//! they already wear gear in `[eff_min..eff_max]` or lack gold for the cheapest upgrade.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{OnceLock, RwLock};

use serde::{Deserialize, Serialize};

use crate::bot::potential::{effective_str_require, get_gear_score};
use crate::bot::profile::FarmProfile;
use crate::bot::shop_gear::{resolve_effective_gear_power_bounds, ShopGearCandidate};
use crate::state::SessionState;
use crate::world::shared::SharedWorld;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CachedShopGearItem {
    pub template_id: i16,
    pub gender: i8,
    pub slot_type: i8,
    pub str_require: i64,
    pub buy_coin: i32,
    pub score: i32,
}

#[derive(Default)]
struct CacheInner {
    items: HashMap<(i8, i8, i16), CachedShopGearItem>,
    disk_path: Option<PathBuf>,
    dirty: bool,
}

static SHOP_CACHE: OnceLock<RwLock<CacheInner>> = OnceLock::new();

fn cache() -> &'static RwLock<CacheInner> {
    SHOP_CACHE.get_or_init(|| RwLock::new(CacheInner::default()))
}

/// Initialize optional disk persistence path (`data/shop_gear_cache.json`). Safe to call once on startup.
pub fn init_disk_cache(path: &Path) {
    let loaded: Vec<CachedShopGearItem> = std::fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    if let Ok(mut g) = cache().write() {
        g.disk_path = Some(path.to_path_buf());
        for it in loaded {
            if it.buy_coin > 0 && (0..=4).contains(&it.slot_type) {
                g.items.insert((it.gender, it.slot_type, it.template_id), it);
            }
        }
    }
}

/// Record real gold-gear items decoded from village shop `cmd = -44` into the shared cache.
pub fn record_shop_candidates(char_gender: i8, candidates: &[ShopGearCandidate]) {
    if candidates.is_empty() {
        return;
    }
    let mut snapshot: Option<(PathBuf, Vec<CachedShopGearItem>)> = None;
    if let Ok(mut g) = cache().write() {
        let mut changed = false;
        for c in candidates {
            if c.buy_coin <= 0 || c.buy_gold > 0 || !(0..=4).contains(&c.slot_type) {
                continue;
            }
            let key_gender = if c.slot_type == 4 || c.gender == 3 { 3 } else { char_gender };
            let key = (key_gender, c.slot_type, c.template_id);
            let entry = CachedShopGearItem {
                template_id: c.template_id,
                gender: key_gender,
                slot_type: c.slot_type,
                str_require: c.str_require,
                buy_coin: c.buy_coin,
                score: c.score,
            };
            let prev = g.items.get(&key);
            let diff = prev
                .map(|p| p.buy_coin != entry.buy_coin || p.score != entry.score || p.str_require != entry.str_require)
                .unwrap_or(true);
            if diff {
                g.items.insert(key, entry);
                changed = true;
            }
        }
        if changed {
            g.dirty = true;
            if let Some(p) = g.disk_path.clone() {
                snapshot = Some((p, g.items.values().cloned().collect()));
                g.dirty = false;
            }
        }
    }
    if let Some((path, list)) = snapshot {
        if let Ok(json) = serde_json::to_string(&list) {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let tmp = path.with_extension("json.tmp");
            if std::fs::write(&tmp, json.as_bytes()).is_ok() {
                let _ = std::fs::rename(&tmp, &path);
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShopTripAdvice {
    /// Need to visit village shop (either unknown cache, affordable upgrade exists, or trash needs selling).
    Visit,
    /// All enabled gear slots already wear/own items meeting configured `[eff_min..eff_max]` (and beating cache).
    AlreadyEquipped,
    /// Cheapest cached upgrade costs `min_coin` gold, which exceeds `spendable_xu` (and no trash to sell).
    InsufficientGold(i32),
}

/// Pre-flight check BEFORE traveling to village shop:
/// 1) Inspects `st.body[0..5]` & `st.bag` against configured `[eff_min..eff_max]` power range.
/// 2) Consults real cached gold prices from `cmd = -44` (`shop_gear_cache.json`).
/// 3) Skips useless trips when already geared or gold < cheapest needed upgrade (unless bag has sellable trash).
pub fn advise_shop_trip(
    st: &SessionState,
    prof: &FarmProfile,
    world: &SharedWorld,
    hold_armor_off: bool,
    spendable_xu: i64,
    has_sellable_trash: bool,
) -> ShopTripAdvice {
    let (eff_min, eff_max) =
        resolve_effective_gear_power_bounds(prof.auto_shop_gear_min_power, prof.auto_shop_gear_max_power);
    let default_order: [i8; 5] = [2, 0, 1, 3, 4];
    let custom_order: Vec<i8> = prof
        .auto_shop_gear_slot_order
        .iter()
        .copied()
        .filter(|&s| (0..=4).contains(&s))
        .map(|s| s as i8)
        .collect();
    let order: &[i8] = if custom_order.is_empty() { &default_order } else { &custom_order };

    let mut owned_scores = [i32::MIN; 5];
    let mut owned_has = [false; 5];
    let mut owned_str_req = [0i64; 5];
    if let Ok(meta) = world.meta.read() {
        for it in st.body.iter().chain(st.bag.iter()).flatten() {
            let Some(tpl) = meta.items.get(&it.template_id) else { continue };
            if !(0..=4).contains(&tpl.item_type) { continue; }
            if tpl.item_type != 4 && tpl.gender != 3 && tpl.gender != st.gender { continue; }
            let req = effective_str_require(&it.options, tpl.str_require as i64);
            if req > st.power { continue; }
            let idx = tpl.item_type as usize;
            let sc = get_gear_score(it, world);
            if !owned_has[idx] || sc > owned_scores[idx] {
                owned_has[idx] = true;
                owned_scores[idx] = sc;
                owned_str_req[idx] = req;
            } else if req > owned_str_req[idx] {
                owned_str_req[idx] = req;
            }
        }
    }

    let cached_items: Vec<CachedShopGearItem> = cache()
        .read()
        .map(|g| {
            g.items
                .values()
                .filter(|c| c.slot_type == 4 || c.gender == 3 || c.gender == st.gender)
                .cloned()
                .collect()
        })
        .unwrap_or_default();

    // If cache has entries for this gender, evaluate real upgrades & exact cheapest gold price!
    if !cached_items.is_empty() {
        let mut any_upgrade_exists = false;
        let mut cheapest_upgrade_coin = i32::MAX;
        for &slot in order {
            if slot == 0 && hold_armor_off {
                continue;
            }
            let s_idx = slot as usize;
            for c in &cached_items {
                if c.slot_type != slot { continue; }
                if c.str_require > st.power { continue; }
                if eff_min > 0 && c.str_require < eff_min { continue; }
                if eff_max > 0 && c.str_require > eff_max { continue; }
                let is_upgrade = !owned_has[s_idx] || c.score > owned_scores[s_idx] + 2;
                if is_upgrade {
                    any_upgrade_exists = true;
                    if c.buy_coin < cheapest_upgrade_coin {
                        cheapest_upgrade_coin = c.buy_coin;
                    }
                }
            }
        }
        if !any_upgrade_exists {
            return if has_sellable_trash && st.free_bag_slots() <= 2 {
                ShopTripAdvice::Visit
            } else {
                ShopTripAdvice::AlreadyEquipped
            };
        }
        if (cheapest_upgrade_coin as i64) > spendable_xu && !has_sellable_trash {
            return ShopTripAdvice::InsufficientGold(cheapest_upgrade_coin);
        }
        return ShopTripAdvice::Visit;
    }

    // Cold cache (never opened village shop yet): still skip if EVERY enabled slot already wears gear >= eff_min!
    if eff_min > 0 {
        let all_slots_meet_min = order.iter().all(|&slot| {
            if slot == 0 && hold_armor_off {
                return true;
            }
            let s_idx = slot as usize;
            owned_has[s_idx] && owned_str_req[s_idx] >= eff_min
        });
        if all_slots_meet_min {
            return if has_sellable_trash && st.free_bag_slots() <= 2 {
                ShopTripAdvice::Visit
            } else {
                ShopTripAdvice::AlreadyEquipped
            };
        }
    }

    ShopTripAdvice::Visit
}

#[cfg(test)]
pub fn clear_cache_for_test() {
    if let Ok(mut g) = cache().write() {
        g.items.clear();
    }
}
