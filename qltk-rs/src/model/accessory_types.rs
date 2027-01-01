//! Deduplicated accessory discovery catalog & global auto-equip config shared across all QLTK accounts
//! (Tab 1 + Win DT Stations 1–5) plus timed-disguise drop flags.

use serde::{Deserialize, Serialize};

use super::null_default;

/// Built-in recommended trash drop IDs (33 core trash items + Hộp quà Cađíc 1755/1756).
pub const PRESET_TRASH_DROP_IDS: &[i32] = &[
    1, 4, 7, 10, 12, 18, 19, 20, 22, 25, 28, 31, 41, 42, 43, 44, 45, 46, 47, 48, 57, 58,
    211, 212, 220, 221, 222, 223, 224, 225, 226, 931, 1460, 1755, 1756,
];

/// Wire DTO emitted by `nro-swarm` / `nro-client` inside `TelemetryPayload::accessories`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct AccessoryTelemetryItem {
    #[serde(default, deserialize_with = "null_default")]
    pub template_id: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub name: String,
    #[serde(default, deserialize_with = "null_default")]
    pub item_type: i8,
    #[serde(default, deserialize_with = "null_default")]
    pub category: String,
    #[serde(default, deserialize_with = "null_default")]
    pub has_expiry: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub equipped: bool,
}

/// Persisted metadata cache so checked accessories retain their Vietnamese name/category across restarts.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct KnownAccessoryMeta {
    #[serde(default, deserialize_with = "null_default")]
    pub template_id: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub name: String,
    #[serde(default, deserialize_with = "null_default")]
    pub item_type: i8,
    #[serde(default, deserialize_with = "null_default")]
    pub category: String,
    #[serde(default, deserialize_with = "null_default")]
    pub has_expiry: bool,
}

/// Global QLTK accessory config flattened into `AppSettings` (`data/settings.json`).
/// Any account in QLTK owning any selected `template_id` will auto-equip it.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct AccessoryGlobalConfig {
    #[serde(default, deserialize_with = "null_default")]
    pub auto_equip_accessories: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty", deserialize_with = "null_default")]
    pub equip_accessory_ids: Vec<i32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty", deserialize_with = "null_default")]
    pub known_accessories: Vec<KnownAccessoryMeta>,
}

impl AccessoryGlobalConfig {
    pub fn normalize(&mut self) {
        self.equip_accessory_ids.retain(|&id| id > 0);
        // Preserve user selection order while deduplicating.
        let mut seen = std::collections::HashSet::new();
        self.equip_accessory_ids.retain(|id| seen.insert(*id));
        self.known_accessories.retain(|k| k.template_id > 0);
        let mut seen_meta = std::collections::HashSet::new();
        self.known_accessories.retain(|k| seen_meta.insert(k.template_id));
        if self.known_accessories.len() > 256 {
            self.known_accessories.truncate(256);
        }
    }
}

/// Per-profile wire fields flattened into `FarmProfile` (exact 1-to-1 match with `swarm-rs/src/bot/profile.rs`).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProfileAccessoryFields {
    #[serde(default, deserialize_with = "null_default")]
    pub auto_equip_accessories: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty", deserialize_with = "null_default")]
    pub equip_accessory_ids: Vec<i32>,
    #[serde(default, deserialize_with = "null_default")]
    pub auto_drop_timed_disguise: bool,
}

/// Extra Stage 5 & drop flags flattened into `WinDtConfig` (`data/windt_config.json`) without bloating `windt_types.rs`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct WinDtDropExtraFields {
    #[serde(default, deserialize_with = "null_default")]
    pub auto_drop_timed_disguise: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub stage5_auto_drop_timed_disguise: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub stage5_borrow_all_idle: bool,
}

/// Deduplicated accessory row shown in the QLTK UI (1 unique `template_id` = 1 checkbox tile).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct AccessoryCatalogEntry {
    pub template_id: i32,
    pub name: String,
    pub item_type: i8,
    pub category: String,
    pub has_expiry: bool,
    pub owner_count: usize,
    pub equipped_count: usize,
    pub selected: bool,
}

/// Snapshot attached to `BootstrapPayload` & `LiveSnapshot`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AccessoryPanelSnapshot {
    pub enabled: bool,
    pub selected_ids: Vec<i32>,
    pub online_accounts: usize,
    pub items: Vec<AccessoryCatalogEntry>,
}

/// Request payload for `POST /api/SaveAccessoryConfig`.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct SaveAccessoryConfigReq {
    #[serde(default, deserialize_with = "null_default")]
    pub enabled: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub selected_ids: Vec<i32>,
}

/// Friendly fallback metadata for common accessories before any account carrying them logs in.
pub fn builtin_accessory_hint(tid: i32) -> Option<(&'static str, i8, &'static str)> {
    match tid {
        2099 => Some(("Cải Trang công chúa quỷ", 5, "Cải trang")),
        1988 => Some(("Yêu quái núi lãng lãng", 11, "Đeo lưng")),
        2060 => Some(("Ván Bay Trung Thu 2026", 23, "Ván bay")),
        1945 => Some(("Pet ngựa KPI", 18, "Pet")),
        1299 => Some(("Fan cứng", 36, "Danh hiệu")),
        1654 => Some(("Pet Cerberus", 18, "Pet")),
        _ => None,
    }
}
