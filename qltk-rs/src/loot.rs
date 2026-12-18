use std::collections::HashMap;
use serde::Serialize;
use crate::model::{AccountRow, LootItem};

pub const SLOT_ORDER: [&str; 5] = ["Áo", "Quần", "Găng", "Giày", "Rada"];

#[derive(Debug, Clone, Serialize)]
pub struct SetMeta {
    pub name: &'static str,
    pub short_name: &'static str,
    pub planet: &'static str,
    pub aliases: &'static [&'static str],
}

pub const ALL_SKH_SETS: &[SetMeta] = &[
    SetMeta { name: "Songoku", short_name: "SGK", planet: "TĐ", aliases: &["songoku", "sôngôku", "son goku", "sgk"] },
    SetMeta { name: "Kirin", short_name: "Kirin", planet: "TĐ", aliases: &["kirin"] },
    SetMeta { name: "Thiên Xin Hăng", short_name: "TXH", planet: "TĐ", aliases: &["thên xin hăng", "thiên xin hăng", "thien xin hang", "then xin hang", "txh"] },
    SetMeta { name: "Thần Vũ Trụ Kaio", short_name: "Kaio", planet: "TĐ", aliases: &["thần vũ trụ kaio", "than vu tru kaio", "vũ trụ kaio", "vu tru kaio", "kaio"] },
    SetMeta { name: "Ốc Tiêu", short_name: "Ốc Tiêu", planet: "NM", aliases: &["ốc tiêu", "oc tieu"] },
    SetMeta { name: "Pikkoro Daimao", short_name: "Daimao", planet: "NM", aliases: &["daimao", "pikkoro daimao", "picolo daimao"] },
    SetMeta { name: "Picolo", short_name: "Picolo", planet: "NM", aliases: &["picolo", "pikkoro"] },
    SetMeta { name: "Nail Chiến Binh Namếc", short_name: "Nail", planet: "NM", aliases: &["nail chiến binh", "nail chien binh", "chiến binh namếc", "chien binh namec", "nail"] },
    SetMeta { name: "Kakarot", short_name: "Kakarot", planet: "XD", aliases: &["kakarot", "ca ca rot"] },
    SetMeta { name: "Cadic M", short_name: "Cadic M", planet: "XD", aliases: &["cađic m", "cadic m", "ca đíc m", "ca dic m", "cađíc m"] },
    SetMeta { name: "Cadic", short_name: "Cadic", planet: "XD", aliases: &["ca đíc", "cađic", "cadic", "ca dic"] },
    SetMeta { name: "Nappa", short_name: "Nappa", planet: "XD", aliases: &["nappa"] },
    SetMeta { name: "Gohan", short_name: "Gohan", planet: "ALL", aliases: &["gohan"] },
    SetMeta { name: "Thần Hủy Diệt Champa", short_name: "Champa", planet: "ALL", aliases: &["thần hủy diệt champa", "than huy diet champa", "hủy diệt champa", "huy diet champa", "champa"] },
];

#[derive(Debug, Clone, Default, Serialize)]
pub struct SetProgress {
    pub set_name: String,
    pub short_name: String,
    pub planet: String,
    pub counts: [usize; 5],
    pub code: String,
    pub slots: HashMap<String, usize>,
    pub slot_owners: HashMap<String, Vec<String>>,
    pub have_slots: usize,
    pub missing_slots: Vec<String>,
    pub total_items: usize,
    pub complete_sets: usize,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct AccountLootSummary {
    pub account_id: String,
    pub username: String,
    pub server_name: String,
    pub planet: String,
    pub skh_count: usize,
    pub star_count: usize,
    pub items: Vec<LootItem>,
    pub sets: Vec<SetProgress>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct LootReport {
    pub global_sets: Vec<SetProgress>,
    pub accounts: Vec<AccountLootSummary>,
    pub total_skh: usize,
    pub total_stars: usize,
    pub total_complete_sets: usize,
}

pub fn normalize_set_name(raw: &str) -> String {
    let mut s = raw.trim().to_lowercase();
    if s.is_empty() {
        return String::new();
    }
    if let Some(rest) = s.strip_prefix("set ") {
        s = rest.to_string();
    }
    for meta in ALL_SKH_SETS {
        for &alias in meta.aliases {
            if s.contains(alias) {
                return meta.name.to_string();
            }
        }
    }
    raw.trim().to_string()
}

pub fn slot_from_type(item_type: i32, item_name: &str) -> &'static str {
    match item_type {
        0 => return "Áo",
        1 => return "Quần",
        2 => return "Găng",
        3 => return "Giày",
        4 => return "Rada",
        _ => {}
    }
    let low = item_name.to_lowercase();
    if low.contains("áo") || low.contains("ao ") {
        "Áo"
    } else if low.contains("quần") || low.contains("quan ") {
        "Quần"
    } else if low.contains("găng") || low.contains("gang ") {
        "Găng"
    } else if low.contains("giày") || low.contains("giay ") {
        "Giày"
    } else if low.contains("rada") || low.contains("nhẫn") || low.contains("ra đa") {
        "Rada"
    } else {
        "Khác"
    }
}

pub fn planet_of_set(set_name: &str) -> &'static str {
    for m in ALL_SKH_SETS {
        if m.name.eq_ignore_ascii_case(set_name) {
            return m.planet;
        }
    }
    "?"
}

pub fn short_name_of_set(set_name: &str) -> String {
    for m in ALL_SKH_SETS {
        if m.name.eq_ignore_ascii_case(set_name) {
            return m.short_name.to_string();
        }
    }
    set_name.to_string()
}

pub fn normalize_items(items: &[LootItem]) -> Vec<LootItem> {
    items
        .iter()
        .cloned()
        .map(|mut it| {
            it.slot = slot_from_type(it.item_type, &it.name).to_string();
            if it.is_skh || !it.set_name.is_empty() {
                it.is_skh = true;
                it.set_name = normalize_set_name(&it.set_name);
            }
            it
        })
        .collect()
}

fn ensure_set_entry<'a>(m: &'a mut HashMap<String, SetProgress>, set_name: &str) -> &'a mut SetProgress {
    if !m.contains_key(set_name) {
        let mut slots = HashMap::new();
        for &sl in &SLOT_ORDER {
            slots.insert(sl.to_string(), 0);
        }
        m.insert(
            set_name.to_string(),
            SetProgress {
                set_name: set_name.to_string(),
                short_name: short_name_of_set(set_name),
                planet: planet_of_set(set_name).to_string(),
                slots,
                slot_owners: HashMap::new(),
                ..Default::default()
            },
        );
    }
    m.get_mut(set_name).unwrap()
}

fn add_to_set_map(m: &mut HashMap<String, SetProgress>, set_name: &str, slot: &str, owner: &str) {
    let sp = ensure_set_entry(m, set_name);
    sp.total_items += 1;
    if SLOT_ORDER.contains(&slot) {
        *sp.slots.entry(slot.to_string()).or_insert(0) += 1;
        let owners = sp.slot_owners.entry(slot.to_string()).or_default();
        if !owners.iter().any(|u| u == owner) {
            owners.push(owner.to_string());
        }
    }
}

fn canonical_set_order(set_name: &str) -> usize {
    ALL_SKH_SETS
        .iter()
        .position(|m| m.name.eq_ignore_ascii_case(set_name))
        .unwrap_or(999)
}

fn finalize_set_list(m: HashMap<String, SetProgress>, float_non_empty: bool) -> Vec<SetProgress> {
    let mut out: Vec<SetProgress> = m
        .into_values()
        .map(|mut sp| {
            let mut have = 0usize;
            let mut min_slot = usize::MAX;
            let mut missing = Vec::new();
            let mut counts = [0usize; 5];
            for (idx, &slot) in SLOT_ORDER.iter().enumerate() {
                let cnt = *sp.slots.get(slot).unwrap_or(&0);
                sp.slots.insert(slot.to_string(), cnt);
                counts[idx] = cnt;
                if cnt > 0 {
                    have += 1;
                } else {
                    missing.push(slot.to_string());
                }
                if cnt < min_slot {
                    min_slot = cnt;
                }
            }
            if min_slot == usize::MAX {
                min_slot = 0;
            }
            sp.counts = counts;
            sp.code = format!("{}-{}-{}-{}-{}", counts[0], counts[1], counts[2], counts[3], counts[4]);
            sp.have_slots = have;
            sp.missing_slots = missing;
            sp.complete_sets = min_slot;
            sp
        })
        .collect();
    out.sort_by(|a, b| {
        if float_non_empty {
            let ord = b.have_slots.cmp(&a.have_slots).then(b.total_items.cmp(&a.total_items));
            if ord != std::cmp::Ordering::Equal {
                return ord;
            }
        }
        canonical_set_order(&a.set_name)
            .cmp(&canonical_set_order(&b.set_name))
            .then(a.set_name.cmp(&b.set_name))
    });
    out
}

pub fn build_report(rows: &[AccountRow]) -> LootReport {
    let mut global_by_set: HashMap<String, SetProgress> = HashMap::new();
    for meta in ALL_SKH_SETS {
        ensure_set_entry(&mut global_by_set, meta.name);
    }

    let mut acc_summaries = Vec::with_capacity(rows.len());
    let mut total_skh = 0usize;
    let mut total_stars = 0usize;

    for r in rows {
        let items = normalize_items(&r.runtime.loot);
        let mut acc_by_set: HashMap<String, SetProgress> = HashMap::new();
        if !r.runtime.planet.is_empty() {
            for meta in ALL_SKH_SETS {
                if meta.planet == r.runtime.planet || meta.planet == "ALL" {
                    ensure_set_entry(&mut acc_by_set, meta.name);
                }
            }
        }
        let mut acc_skh = 0usize;
        let mut acc_star = 0usize;
        for it in &items {
            if it.is_skh && !it.set_name.is_empty() {
                acc_skh += 1;
                total_skh += 1;
                add_to_set_map(&mut acc_by_set, &it.set_name, &it.slot, &r.account.username);
                add_to_set_map(&mut global_by_set, &it.set_name, &it.slot, &r.account.username);
            } else if it.stars > 0 {
                acc_star += 1;
                total_stars += 1;
            }
        }
        acc_summaries.push(AccountLootSummary {
            account_id: r.account.id.clone(),
            username: r.account.username.clone(),
            server_name: r.server_name.clone(),
            planet: r.runtime.planet.clone(),
            skh_count: acc_skh,
            star_count: acc_star,
            items,
            sets: finalize_set_list(acc_by_set, false),
        });
    }

    let global_sets = finalize_set_list(global_by_set, true);
    let total_complete_sets = global_sets.iter().map(|s| s.complete_sets).sum();
    acc_summaries.sort_by(|a, b| {
        b.skh_count
            .cmp(&a.skh_count)
            .then(b.star_count.cmp(&a.star_count))
            .then(a.username.cmp(&b.username))
    });

    LootReport {
        global_sets,
        accounts: acc_summaries,
        total_skh,
        total_stars,
        total_complete_sets,
    }
}
