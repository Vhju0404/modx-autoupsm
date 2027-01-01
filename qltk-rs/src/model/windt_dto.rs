//! Snapshot & Squad DTOs for Zone 3 (`Setup Tới Win DT` Stations 2–5).
//! Split out of `windt_types.rs` to keep every model module compact and well under 700 lines.

use serde::{Deserialize, Serialize};

use super::{null_default, AccountRow, FarmProfile, WinDtConfig};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WinDtSummary {
    pub total: usize,
    pub running: usize,
    pub connected: usize,
    pub sleeping: usize,
    pub in_ring: usize,
    pub done: usize,
    pub error: usize,
    pub auto_fed: usize,
    pub auto_running: bool,
    pub auto_run_mode: String,
    #[serde(default)]
    pub auto_run_station: u8,
    pub max_tabs: i32,
    #[serde(default)]
    pub station2_count: usize,
    #[serde(default)]
    pub station3_count: usize,
    #[serde(default)]
    pub station4_count: usize,
    #[serde(default)]
    pub station5_count: usize,
    #[serde(default)]
    pub station2_running: usize,
    #[serde(default)]
    pub station3_running: usize,
    #[serde(default)]
    pub station4_running: usize,
    #[serde(default)]
    pub station5_running: usize,
    #[serde(default)]
    pub station4_done_count: usize,
    #[serde(default)]
    pub station5_borrowed_count: usize,
    #[serde(default)]
    pub station5_borrowed_running: usize,
    #[serde(default)]
    pub station5_yielded_count: usize,
}

fn is_zero_u8(v: &u8) -> bool { *v == 0 }
fn is_false_b(v: &bool) -> bool { !*v }

/// Per-account Stage 5 idle-borrow & native-station preemption status flattened into `AccountRuntime`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Stage5BorrowRuntime {
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    pub native_station: u8,
    #[serde(default, skip_serializing_if = "is_false_b")]
    pub s5_borrowed: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub s5_yield_reason: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WinDtDhvtScheduleInfo {
    pub tournament_names: String,
    pub hours_text: String,
    pub server_clock: String,
    pub phase: String,
    pub phase_label: String,
    pub next_event_label: String,
    pub countdown_sec: i64,
    pub wait_mode: String,
    pub wake_before_min: u8,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SharedDropSource {
    pub profile_name: String,
    pub auto_drop_items: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub auto_drop_timed_disguise: bool,
    pub drop_speed_ms: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub drop_item_ids: Vec<i32>,
}

/// SSOT selector: picks the canonical Tab 1 profile supplying shared auto-drop settings.
/// Priority: active drop with non-empty IDs -> any profile with non-empty IDs -> first profile.
pub fn pick_shared_drop_source<'a>(profiles: &'a [FarmProfile]) -> Option<&'a FarmProfile> {
    profiles
        .iter()
        .find(|p| p.auto_drop_items && !p.drop_item_ids.is_empty())
        .or_else(|| profiles.iter().find(|p| !p.drop_item_ids.is_empty()))
        .or_else(|| profiles.first())
}

pub fn resolve_shared_drop_source(profiles: &[FarmProfile]) -> SharedDropSource {
    match pick_shared_drop_source(profiles) {
        Some(src) => SharedDropSource {
            profile_name: src.name.clone(),
            auto_drop_items: src.auto_drop_items,
            auto_drop_timed_disguise: src.accessories.auto_drop_timed_disguise,
            drop_speed_ms: src.drop_speed_ms.clamp(300, 60_000),
            drop_item_ids: src.drop_item_ids.clone(),
        },
        None => SharedDropSource {
            profile_name: String::new(),
            auto_drop_items: false,
            auto_drop_timed_disguise: false,
            drop_speed_ms: 1000,
            drop_item_ids: Vec::new(),
        },
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WinDtStage4Squad {
    pub squad_key: String,
    pub server_id: String,
    pub server_name: String,
    pub clan_id: i32,
    pub clan_name: String,
    pub unknown_clan: bool,
    pub color_idx: u8,
    pub total: usize,
    pub need_report_dhvt: usize,
    pub need_25m_count: usize,
    pub ready_count: usize,
    pub running_count: usize,
    pub in_camp_count: usize,
    pub done_count: usize,
    pub zone_27: i32,
    pub camp_open: bool,
    pub account_ids: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WinDtStage5Squad {
    pub squad_key: String,
    pub server_id: String,
    pub server_name: String,
    pub clan_id: i32,
    pub clan_name: String,
    pub unknown_clan: bool,
    pub color_idx: u8,
    pub assigned_map_id: i32,
    pub assigned_zone_id: i32,
    pub has_custom_spot: bool,
    pub total: usize,
    pub running_count: usize,
    pub done_count: usize,
    #[serde(default)]
    pub borrowed_count: usize,
    #[serde(default)]
    pub yielded_count: usize,
    pub account_ids: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WinDtSnapshot {
    pub config: WinDtConfig,
    pub rows: Vec<AccountRow>,
    pub summary: WinDtSummary,
    pub shared_drop_source: SharedDropSource,
    pub dhvt_schedule: WinDtDhvtScheduleInfo,
    #[serde(default)]
    pub stage4_squads: Vec<WinDtStage4Squad>,
    #[serde(default)]
    pub stage5_squads: Vec<WinDtStage5Squad>,
}
