//! Isolated data models for Zone 2 — Tab "Tự Tham Gia Bang".
//! Stored ONLY in `data/clan_join_leaders.json`, `data/clan_join_members.json`, `data/clan_join_config.json`.
//! ZERO sharing with Tab 1 `accounts.json` or `clans.json`!

use serde::{Deserialize, Serialize};
use super::null_default;

fn is_false(v: &bool) -> bool { !*v }

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ClanJoinConfig {
    #[serde(default, deserialize_with = "null_default")]
    pub leave_old_clan: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub leader_accept_all: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub max_concurrent_members: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub default_quota: i32,
}

impl ClanJoinConfig {
    pub fn normalized(mut self) -> Self {
        if self.max_concurrent_members <= 0 {
            self.max_concurrent_members = 5;
        }
        self.max_concurrent_members = self.max_concurrent_members.clamp(1, 30);
        if self.default_quota <= 0 {
            self.default_quota = 9;
        }
        self.default_quota = self.default_quota.clamp(1, 50);
        self
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ClanJoinLeader {
    #[serde(default, deserialize_with = "null_default")]
    pub id: String,
    #[serde(default, deserialize_with = "null_default")]
    pub username: String,
    #[serde(default, skip_serializing_if = "String::is_empty", deserialize_with = "null_default")]
    pub password: String,
    #[serde(default, skip_serializing_if = "String::is_empty", deserialize_with = "null_default")]
    pub password_enc: String,
    #[serde(default, skip_serializing_if = "is_false", deserialize_with = "null_default")]
    pub is_guest_user: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub server_id: String,
    #[serde(default, deserialize_with = "null_default")]
    pub proxy_id: String,
    #[serde(default, skip_serializing_if = "String::is_empty", deserialize_with = "null_default")]
    pub custom_proxy: String,
    #[serde(default, deserialize_with = "null_default")]
    pub quota: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub clan_id: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub clan_name: String,
    #[serde(default, deserialize_with = "null_default")]
    pub char_name: String,
    #[serde(default, deserialize_with = "null_default")]
    pub curr_member: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub max_member: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub joined_count: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub status: String, // "idle" | "probing" | "accepting" | "done" | "error"
    #[serde(default, deserialize_with = "null_default")]
    pub error_msg: String,
    #[serde(default, deserialize_with = "null_default")]
    pub updated_at: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ClanJoinMember {
    #[serde(default, deserialize_with = "null_default")]
    pub id: String,
    #[serde(default, deserialize_with = "null_default")]
    pub username: String,
    #[serde(default, skip_serializing_if = "String::is_empty", deserialize_with = "null_default")]
    pub password: String,
    #[serde(default, skip_serializing_if = "String::is_empty", deserialize_with = "null_default")]
    pub password_enc: String,
    #[serde(default, skip_serializing_if = "is_false", deserialize_with = "null_default")]
    pub is_guest_user: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub server_id: String,
    #[serde(default, deserialize_with = "null_default")]
    pub proxy_id: String,
    #[serde(default, skip_serializing_if = "String::is_empty", deserialize_with = "null_default")]
    pub custom_proxy: String,
    #[serde(default, skip_serializing_if = "String::is_empty", deserialize_with = "null_default")]
    pub preferred_leader_id: String,
    #[serde(default, deserialize_with = "null_default")]
    pub target_clan_id: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub target_clan_name: String,
    #[serde(default, deserialize_with = "null_default")]
    pub char_name: String,
    #[serde(default, deserialize_with = "null_default")]
    pub old_clan_name: String,
    #[serde(default, deserialize_with = "null_default")]
    pub status: String, // "pending" | "running" | "leaving" | "applying" | "joined" | "skipped" | "error"
    #[serde(default, deserialize_with = "null_default")]
    pub status_msg: String,
    #[serde(default, deserialize_with = "null_default")]
    pub updated_at: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ClanJoinLeaderRow {
    pub leader: ClanJoinLeader,
    pub server_name: String,
    pub running: bool,
    pub connected: bool,
    pub inflight_count: usize,
    pub live_status: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ClanJoinMemberRow {
    pub member: ClanJoinMember,
    pub server_name: String,
    pub running: bool,
    pub connected: bool,
    pub live_status: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ClanJoinSummary {
    pub running: bool,
    pub total_leaders: usize,
    pub active_leaders: usize,
    pub done_leaders: usize,
    pub total_members: usize,
    pub pending_members: usize,
    pub inflight_members: usize,
    pub joined_members: usize,
    pub skipped_members: usize,
    pub error_members: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ClanJoinSnapshot {
    pub running: bool,
    pub config: ClanJoinConfig,
    pub leaders: Vec<ClanJoinLeaderRow>,
    pub members: Vec<ClanJoinMemberRow>,
    pub summary: ClanJoinSummary,
}
