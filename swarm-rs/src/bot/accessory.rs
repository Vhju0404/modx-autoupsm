//! Ground-truth accessory discovery, selective auto-equip, and timed-disguise filtering.
//! Protocol matches NRO v250 `Item.cs:isTypeBody()` & `Panel.cs:3076,8300,9110`:
//! - `isTypeBody()` (`type 0..=5, 11, 23, 32, 35`) -> `tx::get_item(4, bag_idx)` (`BAG_BODY = 4`)
//! - Non-body equippable accessories (`type 17, 18, 24, 36, 38`) -> `tx::use_item(0, 1, bag_idx, -1)`
//! - Expiry options from `NRitem0`: `OPT[93]` (HSD ngày), `OPT[252]` (HSD giờ), `OPT[264]` (HSD).

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};

use crate::bot::potential::{effective_str_require, get_gear_score};
use crate::bot::profile::FarmProfile;
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::{ItemSlot, SessionState};
use crate::world::shared::SharedWorld;

/// Cooldown before retrying an accessory equip packet if server hasn't moved it to body yet.
const EQUIP_RETRY_COOLDOWN_MS: i64 = 8_000;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct AccessoryTelemetryDto {
    pub template_id: i32,
    pub name: String,
    pub item_type: i8,
    pub category: String,
    pub has_expiry: bool,
    pub equipped: bool,
}

#[derive(Default)]
pub struct AccessoryEquipState {
    tried_at: HashMap<i32, i64>,
}

/// True when the item carries an actual expiration option (`NRitem0`: 93=ngày, 252=giờ, 264=HSD).
/// Note: `OPT[231]` ("Hạn sử dụng hoặc vĩnh viễn") is only a box preview label and is NOT counted.
pub fn item_has_expiry(slot: &ItemSlot) -> bool {
    slot.options.iter().any(|o| matches!(o.id, 93 | 252 | 264))
}

/// True for equippable accessories (outside core gear slots `0..=4`: áo/quần/găng/giày/rada).
pub fn is_accessory_item(template_id: i16, item_type: i8) -> bool {
    match item_type {
        5 => true, // Cải trang
        11 => template_id != 78 && !(353..=359).contains(&template_id), // Đeo lưng (trừ Đứa bé & NR Namek)
        17 => true, // Đai lưng
        18 => true, // Pet đi theo
        23 | 24 => true, // Ván bay / Thú cưỡi / Thú cưỡi VIP
        32 => true, // Giáp tập luyện
        35 => true, // Sách tuyệt kỹ
        36 => true, // Danh hiệu
        38 => true, // Bóng mờ / Hiệu ứng chân
        _ => false,
    }
}

pub fn accessory_category_label(item_type: i8) -> &'static str {
    match item_type {
        5 => "Cải trang",
        11 => "Đeo lưng",
        17 => "Đai lưng",
        18 => "Pet",
        23 | 24 => "Ván bay",
        32 => "Giáp TL",
        35 => "Sách TK",
        36 => "Danh hiệu",
        38 => "Bóng mờ",
        _ => "Phụ kiện",
    }
}

/// Exact 1-to-1 mirror of `Item.cs:isTypeBody()` (RVA `0x3CA4C0`).
pub fn is_type_body_equip(item_type: i8) -> bool {
    (0..=5).contains(&item_type) || matches!(item_type, 11 | 23 | 32 | 35)
}

/// Exact 1-to-1 mirror of `Panel.cs:3076,8300,9110` (`2000 -> BAG_BODY(4)`, `2001 -> useItem(0,1,idx,-1)`).
pub fn build_equip_accessory_packet(item_type: i8, bag_index_ui: i8) -> Packet {
    if is_type_body_equip(item_type) {
        tx::get_item(4, bag_index_ui)
    } else {
        tx::use_item(0, 1, bag_index_ui, -1)
    }
}

/// Collect deduplicated accessories currently worn (`st.body`) or carried (`st.bag`) by this account.
pub fn collect_account_accessories(st: &SessionState, world: &SharedWorld) -> Vec<AccessoryTelemetryDto> {
    let Ok(meta) = world.meta.read() else {
        return Vec::new();
    };
    let mut map: BTreeMap<i32, AccessoryTelemetryDto> = BTreeMap::new();
    for (is_body, slots) in [(true, &st.body), (false, &st.bag)] {
        for it in slots.iter().flatten() {
            let Some(tpl) = meta.items.get(&it.template_id) else {
                continue;
            };
            if !is_accessory_item(it.template_id, tpl.item_type) {
                continue;
            }
            let tid = it.template_id as i32;
            let exp = item_has_expiry(it);
            map.entry(tid)
                .and_modify(|e| {
                    if is_body {
                        e.equipped = true;
                    }
                    if !exp {
                        e.has_expiry = false;
                    }
                })
                .or_insert_with(|| AccessoryTelemetryDto {
                    template_id: tid,
                    name: tpl.name.clone(),
                    item_type: tpl.item_type,
                    category: accessory_category_label(tpl.item_type).to_string(),
                    has_expiry: exp,
                    equipped: is_body,
                });
        }
    }
    map.into_values().collect()
}

/// True when the user explicitly selected at least one accessory of `slot_group` in `equip_accessory_ids`
/// AND this character either wears it or holds a wearable copy in bag.
/// Used to prevent generic `auto_equip_gear` from overwriting the user's chosen disguise/mount.
pub fn is_slot_claimed_by_accessory_pref(
    st: &SessionState,
    world: &SharedWorld,
    prof: &FarmProfile,
    slot_type: i8,
) -> bool {
    if !prof.auto_equip_accessories || prof.equip_accessory_ids.is_empty() {
        return false;
    }
    let Ok(meta) = world.meta.read() else {
        return false;
    };
    let matches_group = |tp: i8| -> bool {
        if slot_type == 23 || slot_type == 24 {
            tp == 23 || tp == 24
        } else {
            tp == slot_type
        }
    };
    for it in st.body.iter().flatten() {
        let tid = it.template_id as i32;
        if prof.equip_accessory_ids.contains(&tid) {
            if let Some(tpl) = meta.items.get(&it.template_id) {
                if matches_group(tpl.item_type) {
                    return true;
                }
            }
        }
    }
    for it in st.bag.iter().flatten() {
        let tid = it.template_id as i32;
        if prof.equip_accessory_ids.contains(&tid) {
            if let Some(tpl) = meta.items.get(&it.template_id) {
                if matches_group(tpl.item_type)
                    && (tpl.gender == 3 || tpl.gender == st.gender)
                    && effective_str_require(&it.options, tpl.str_require as i64) <= st.power
                {
                    return true;
                }
            }
        }
    }
    false
}

/// True when a bag item is a timed disguise (`type == 5` + expiry option) that should be dropped.
/// Permanent disguises (`!has_expiry`) and disguises explicitly chosen in `equip_accessory_ids` are NEVER dropped.
pub fn should_drop_timed_disguise(prof: &FarmProfile, item_type: i8, slot: &ItemSlot) -> bool {
    if !prof.auto_drop_timed_disguise || item_type != 5 || !item_has_expiry(slot) {
        return false;
    }
    let tid = slot.template_id as i32;
    if prof.auto_equip_accessories && prof.equip_accessory_ids.contains(&tid) {
        return false;
    }
    true
}

impl AccessoryEquipState {
    pub fn reset(&mut self) {
        self.tried_at.clear();
    }

    /// Equip any user-selected accessory in `prof.equip_accessory_ids` that this character owns in bag
    /// and is not already wearing in `st.body`. Returns `true` if a packet was emitted this tick.
    pub fn tick_auto_equip(
        &mut self,
        st: &SessionState,
        world: &SharedWorld,
        prof: &FarmProfile,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) -> bool {
        if !prof.auto_equip_accessories || prof.equip_accessory_ids.is_empty() || st.is_die || st.hp <= 0 {
            return false;
        }
        let Ok(meta) = world.meta.read() else {
            return false;
        };
        for &target_tid in &prof.equip_accessory_ids {
            if target_tid <= 0 {
                continue;
            }
            let already_worn = st
                .body
                .iter()
                .flatten()
                .any(|b| b.template_id as i32 == target_tid);
            if already_worn {
                self.tried_at.remove(&target_tid);
                continue;
            }
            if let Some(&prev_ms) = self.tried_at.get(&target_tid) {
                if now_ms - prev_ms < EQUIP_RETRY_COOLDOWN_MS {
                    continue;
                }
            }
            // Pick best wearable copy in bag: prefer permanent over timed, then higher gear score.
            let mut best: Option<(&ItemSlot, i8, bool, i32)> = None;
            for it in st.bag.iter().flatten() {
                if it.template_id as i32 != target_tid {
                    continue;
                }
                let Some(tpl) = meta.items.get(&it.template_id) else {
                    continue;
                };
                if !is_accessory_item(it.template_id, tpl.item_type) {
                    continue;
                }
                if tpl.gender != 3 && tpl.gender != st.gender {
                    continue;
                }
                if effective_str_require(&it.options, tpl.str_require as i64) > st.power {
                    continue;
                }
                let is_perm = !item_has_expiry(it);
                let score = get_gear_score(it, world);
                let better = match best {
                    None => true,
                    Some((_, _, prev_perm, prev_score)) => {
                        (is_perm && !prev_perm) || (is_perm == prev_perm && score > prev_score)
                    }
                };
                if better {
                    best = Some((it, tpl.item_type, is_perm, score));
                }
            }
            if let Some((slot, item_type, _, _)) = best {
                self.tried_at.insert(target_tid, now_ms);
                out.push(build_equip_accessory_packet(item_type, slot.index_ui));
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::ItemOption;
    use crate::world::shared::ItemTemplateMeta;

    fn make_world() -> std::sync::Arc<SharedWorld> {
        let w = SharedWorld::load(std::path::Path::new("nonexistent"));
        if let Ok(mut m) = w.meta.write() {
            for (id, tp, name) in [
                (2099i16, 5i8, "Cải Trang công chúa quỷ"),
                (1988, 11, "Yêu quái núi lãng lãng"),
                (2060, 23, "Ván Bay Trung Thu 2026"),
                (1945, 18, "Pet ngựa KPI"),
                (1299, 36, "Fan cứng"),
                (1976, 38, "Hiệu ứng hoa Tết"),
                (78, 11, "Đứa bé"),
                (1755, 27, "Hộp quà Cađíc"),
            ] {
                m.items.insert(
                    id,
                    ItemTemplateMeta {
                        id,
                        item_type: tp,
                        gender: 3,
                        name: name.into(),
                        str_require: 0,
                    },
                );
            }
        }
        w
    }

    #[test]
    fn accessory_equip_uses_exact_nro_packet_per_type() {
        let w = make_world();
        let mut st = SessionState::default();
        st.hp = 1000;
        st.gender = 2;
        st.power = 26_000_000;
        st.bag = vec![
            Some(ItemSlot { index_ui: 0, template_id: 2099, quantity: 1, options: vec![ItemOption { id: 93, param: 30 }] }),
            Some(ItemSlot { index_ui: 1, template_id: 1988, quantity: 1, options: vec![ItemOption { id: 93, param: 30 }] }),
            Some(ItemSlot { index_ui: 2, template_id: 2060, quantity: 1, options: vec![ItemOption { id: 93, param: 30 }] }),
            Some(ItemSlot { index_ui: 3, template_id: 1945, quantity: 1, options: vec![ItemOption { id: 93, param: 30 }] }),
            Some(ItemSlot { index_ui: 4, template_id: 1299, quantity: 1, options: vec![] }),
        ];
        let mut prof = FarmProfile::default();
        prof.auto_equip_accessories = true;
        prof.equip_accessory_ids = vec![2099, 1988, 2060, 1945, 1299];

        let mut eq = AccessoryEquipState::default();
        let mut out = Vec::new();
        // 1. Disguise (type 5) -> get_item(4, 0) (cmd -40, type 4)
        assert!(eq.tick_auto_equip(&st, &w, &prof, 1000, &mut out));
        assert_eq!((out[0].cmd, out[0].data[0], out[0].data[1]), (-40, 4, 0));

        // 2. Back accessory (type 11) -> get_item(4, 1)
        out.clear();
        assert!(eq.tick_auto_equip(&st, &w, &prof, 2500, &mut out));
        assert_eq!((out[0].cmd, out[0].data[0], out[0].data[1]), (-40, 4, 1));

        // 3. Mount (type 23) -> get_item(4, 2)
        out.clear();
        assert!(eq.tick_auto_equip(&st, &w, &prof, 4000, &mut out));
        assert_eq!((out[0].cmd, out[0].data[0], out[0].data[1]), (-40, 4, 2));

        // 4. Pet (type 18, non-body) -> use_item(0, 1, 3, -1) (cmd -43)
        out.clear();
        assert!(eq.tick_auto_equip(&st, &w, &prof, 5500, &mut out));
        assert_eq!((out[0].cmd, out[0].data[0], out[0].data[1], out[0].data[2]), (-43, 0, 1, 3));

        // 5. Title (type 36, non-body) -> use_item(0, 1, 4, -1) (cmd -43)
        out.clear();
        assert!(eq.tick_auto_equip(&st, &w, &prof, 7000, &mut out));
        assert_eq!((out[0].cmd, out[0].data[0], out[0].data[1], out[0].data[2]), (-43, 0, 1, 4));
    }

    #[test]
    fn timed_disguise_drops_only_when_expiring_and_not_selected_accessory() {
        let mut prof = FarmProfile::default();
        prof.auto_drop_timed_disguise = true;
        prof.auto_equip_accessories = true;
        prof.equip_accessory_ids = vec![2099];

        let timed_unselected = ItemSlot {
            index_ui: 0,
            template_id: 1992,
            quantity: 1,
            options: vec![ItemOption { id: 93, param: 7 }],
        };
        let perm_disguise = ItemSlot {
            index_ui: 1,
            template_id: 1992,
            quantity: 1,
            options: vec![ItemOption { id: 50, param: 20 }],
        };
        let timed_selected = ItemSlot {
            index_ui: 2,
            template_id: 2099,
            quantity: 1,
            options: vec![ItemOption { id: 93, param: 30 }],
        };
        assert!(should_drop_timed_disguise(&prof, 5, &timed_unselected));
        assert!(!should_drop_timed_disguise(&prof, 5, &perm_disguise));
        assert!(!should_drop_timed_disguise(&prof, 5, &timed_selected));
        assert!(!should_drop_timed_disguise(&prof, 11, &timed_unselected));
    }

    #[test]
    fn collect_accessories_dedups_and_excludes_quest_items_and_boxes() {
        let w = make_world();
        let mut st = SessionState::default();
        st.body = vec![Some(ItemSlot {
            index_ui: 8,
            template_id: 1988,
            quantity: 1,
            options: vec![ItemOption { id: 93, param: 30 }],
        })];
        st.bag = vec![
            Some(ItemSlot { index_ui: 0, template_id: 1988, quantity: 1, options: vec![] }),
            Some(ItemSlot { index_ui: 1, template_id: 78, quantity: 1, options: vec![] }),
            Some(ItemSlot { index_ui: 2, template_id: 1755, quantity: 2, options: vec![] }),
            Some(ItemSlot { index_ui: 3, template_id: 1945, quantity: 1, options: vec![ItemOption { id: 93, param: 30 }] }),
        ];
        let list = collect_account_accessories(&st, &w);
        assert_eq!(list.len(), 2);
        let it1988 = list.iter().find(|x| x.template_id == 1988).unwrap();
        assert!(it1988.equipped);
        assert!(!it1988.has_expiry); // permanent copy in bag clears expiry flag
        assert!(list.iter().any(|x| x.template_id == 1945 && !x.equipped && x.has_expiry));
    }
}
