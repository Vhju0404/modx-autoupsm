use serde::{Deserialize, Serialize};
use super::null_default;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ClanTarget {
    #[serde(default, deserialize_with = "null_default")]
    pub id: String,
    #[serde(default, deserialize_with = "null_default")]
    pub mode: String,
    #[serde(default, deserialize_with = "null_default")]
    pub server_id: String,
    #[serde(default, deserialize_with = "null_default")]
    pub clan_id: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub clan_name: String,
    #[serde(default, skip_serializing_if = "String::is_empty", deserialize_with = "null_default")]
    pub leader_account_id: String,
    #[serde(default, skip_serializing_if = "String::is_empty", deserialize_with = "null_default")]
    pub leader_username: String,
    #[serde(default, skip_serializing_if = "String::is_empty", deserialize_with = "null_default")]
    pub leader_char_name: String,
    #[serde(default, deserialize_with = "null_default")]
    pub curr_member: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub max_member: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub quota: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub assigned_count: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub joined_count: i32,
    #[serde(default, skip_serializing_if = "Vec::is_empty", deserialize_with = "null_default")]
    pub joined_account_ids: Vec<String>,
    #[serde(default, deserialize_with = "null_default")]
    pub status: String,
    #[serde(default, skip_serializing_if = "String::is_empty", deserialize_with = "null_default")]
    pub error_msg: String,
    #[serde(default, deserialize_with = "null_default")]
    pub updated_at: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ClanPipelineConfig {
    #[serde(default, deserialize_with = "null_default")]
    pub enabled: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub clones_per_clan: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub max_inflight_per_clan: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub join_stagger_sec: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub leader_headless: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub leader_accept_all: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub manual_wait_accept: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub leader_accept_timeout_sec: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub auto_create_mode: String,
    #[serde(default, deserialize_with = "null_default")]
    pub auto_create_target_count: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub auto_create_name_prefix: String,
    #[serde(default, deserialize_with = "null_default")]
    pub auto_create_gold_need: i64,
    #[serde(default, deserialize_with = "null_default")]
    pub gold_mule_spot_map: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub gold_mule_zone_id: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub daily_level: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub daily_do_mob: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub daily_do_gold: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub daily_do_kill: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub daily_do_thief: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GoldMuleRow {
    pub account_id: String,
    pub username: String,
    pub server_id: String,
    pub server_name: String,
    pub char_name: String,
    pub gold: i64,
    pub running: bool,
    pub connected: bool,
    pub fsm_state: String,
    pub status_text: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ClanTargetRow {
    pub clan: ClanTarget,
    pub server_name: String,
    pub leader_running: bool,
    pub leader_connected: bool,
    pub leader_fsm_state: String,
    pub leader_status: String,
    pub assigned_clones: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ClanPipelineSummary {
    pub enabled: bool,
    pub total_clans: usize,
    pub ready_clans: usize,
    pub accepting_clans: usize,
    pub done_clans: usize,
    pub error_clans: usize,
    pub total_quota: i32,
    pub total_assigned: i32,
    pub total_joined: i32,
    pub clones_ready_pool: usize,
    pub auto_create_mode: String,
    pub auto_created_clans: usize,
    pub gold_mules_total: usize,
    pub gold_mules_running: usize,
}
