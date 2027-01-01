use std::collections::HashMap;
use serde::{Deserialize, Serialize};
use super::null_default;

fn is_zero_i32(v: &i32) -> bool { *v == 0 }
fn is_zero_i64(v: &i64) -> bool { *v == 0 }
fn is_zero_usize(v: &usize) -> bool { *v == 0 }
fn is_false(v: &bool) -> bool { !*v }
fn default_true() -> bool { true }
fn default_neg_one() -> i32 { -1 }
fn default_maint_exit_min() -> i32 { 5 }
fn default_maint_relogin_min() -> i32 { 30 }

fn null_default_true<'de, D>(deserializer: D) -> Result<bool, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(<Option<bool> as serde::Deserialize>::deserialize(deserializer)?.unwrap_or(true))
}

fn null_default_maint_exit<'de, D>(deserializer: D) -> Result<i32, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(<Option<i32> as serde::Deserialize>::deserialize(deserializer)?.unwrap_or(5))
}

fn null_default_maint_relogin<'de, D>(deserializer: D) -> Result<i32, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(<Option<i32> as serde::Deserialize>::deserialize(deserializer)?.unwrap_or(30))
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ServerConfig {
    #[serde(default, deserialize_with = "null_default")]
    pub id: String,
    #[serde(default, deserialize_with = "null_default")]
    pub name: String,
    #[serde(default, deserialize_with = "null_default")]
    pub host: String,
    #[serde(default, deserialize_with = "null_default")]
    pub port: i32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Account {
    #[serde(default, deserialize_with = "null_default")]
    pub id: String,
    #[serde(default, deserialize_with = "null_default")]
    pub tag: String,
    #[serde(default, deserialize_with = "null_default")]
    pub username: String,
    #[serde(default, skip_serializing_if = "String::is_empty", deserialize_with = "null_default")]
    pub password: String,
    #[serde(default, skip_serializing_if = "String::is_empty", deserialize_with = "null_default")]
    pub password_enc: String,
    #[serde(default, deserialize_with = "null_default")]
    pub server_id: String,
    #[serde(default, deserialize_with = "null_default")]
    pub profile_id: String,
    #[serde(default, deserialize_with = "null_default")]
    pub map_id: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub zone_mode: String,
    #[serde(default, deserialize_with = "null_default")]
    pub zone_id: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub coord_x: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub coord_y: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub preferred_gender: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub proxy_id: String,
    #[serde(default, skip_serializing_if = "String::is_empty", deserialize_with = "null_default")]
    pub custom_proxy: String,
    #[serde(default, skip_serializing_if = "String::is_empty", deserialize_with = "null_default")]
    pub title_name: String,
    #[serde(default, skip_serializing_if = "is_zero_i64", deserialize_with = "null_default")]
    pub title_expiry_ms: i64,
    #[serde(default, skip_serializing_if = "is_zero_i64", deserialize_with = "null_default")]
    pub reached_power: i64,
    #[serde(default, skip_serializing_if = "is_zero_i32", deserialize_with = "null_default")]
    pub reached_task: i32,
    #[serde(default, skip_serializing_if = "is_zero_i32", deserialize_with = "null_default")]
    pub reached_task_index: i32,
    #[serde(default, skip_serializing_if = "is_false", deserialize_with = "null_default")]
    pub is_guest_user: bool,
    #[serde(default, skip_serializing_if = "is_false", deserialize_with = "null_default")]
    pub pending_reg: bool,
    #[serde(default, skip_serializing_if = "is_zero_i32", deserialize_with = "null_default")]
    pub target_task_override: i32,
    #[serde(default, skip_serializing_if = "is_zero_i64", deserialize_with = "null_default")]
    pub target_power_override: i64,
    #[serde(default, skip_serializing_if = "String::is_empty", deserialize_with = "null_default")]
    pub windt_stage_override: String,
    #[serde(default, skip_serializing_if = "String::is_empty", deserialize_with = "null_default")]
    pub last_char_name: String,
    #[serde(default, skip_serializing_if = "String::is_empty", deserialize_with = "null_default")]
    pub last_planet: String,
    #[serde(default, skip_serializing_if = "is_zero_i32", deserialize_with = "null_default")]
    pub last_clan_id: i32,
    #[serde(default, skip_serializing_if = "String::is_empty", deserialize_with = "null_default")]
    pub last_clan_name: String,
    #[serde(default, skip_serializing_if = "String::is_empty", deserialize_with = "null_default")]
    pub account_role: String,
    #[serde(default, skip_serializing_if = "String::is_empty", deserialize_with = "null_default")]
    pub assigned_clan_key: String,
    #[serde(default, skip_serializing_if = "String::is_empty", deserialize_with = "null_default")]
    pub assigned_clan_name: String,
    #[serde(default, skip_serializing_if = "is_zero_i32", deserialize_with = "null_default")]
    pub assigned_clan_id: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub done: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub done_reason: String,
    #[serde(default, deserialize_with = "null_default")]
    pub note: String,
    #[serde(default, skip_serializing_if = "HashMap::is_empty", deserialize_with = "null_default")]
    pub charm_expiries: HashMap<String, i64>,
    #[serde(default, skip_serializing_if = "is_zero_i64", deserialize_with = "null_default")]
    pub skill_learn_ready_at: i64,
    #[serde(default, skip_serializing_if = "String::is_empty", deserialize_with = "null_default")]
    pub skill_learn_label: String,
    #[serde(default, skip_serializing_if = "is_zero_i32", deserialize_with = "null_default")]
    pub skill_learn_master_map: i32,
    #[serde(default, skip_serializing_if = "is_zero_i32", deserialize_with = "null_default")]
    pub skill_learn_master_npc: i32,
    #[serde(default, skip_serializing_if = "String::is_empty", deserialize_with = "null_default")]
    pub dhvt_role: String,
    #[serde(default, skip_serializing_if = "String::is_empty", deserialize_with = "null_default")]
    pub dhvt_registered_slot: String,
    #[serde(default, skip_serializing_if = "String::is_empty", deserialize_with = "null_default")]
    pub dhvt_last_finished_slot: String,
    #[serde(default, skip_serializing_if = "HashMap::is_empty", deserialize_with = "null_default")]
    pub dhvt_champion_days: HashMap<String, String>,
    #[serde(default, skip_serializing_if = "is_zero_i32", deserialize_with = "null_default")]
    pub dhvt_wins: i32,
    #[serde(default, skip_serializing_if = "is_zero_i32", deserialize_with = "null_default")]
    pub dhvt_losses: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub created_at: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillLearnRule {
    #[serde(default, deserialize_with = "null_default")]
    pub skill_id: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub target_level: i32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClanFarmSpot {
    #[serde(default, deserialize_with = "null_default")]
    pub clan_name: String,
    #[serde(default, deserialize_with = "null_default")]
    pub map_id: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub zone_id: i32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FarmProfile {
    #[serde(default, deserialize_with = "null_default")]
    pub id: String,
    #[serde(default, deserialize_with = "null_default")]
    pub name: String,
    #[serde(default, deserialize_with = "null_default")]
    pub description: String,
    #[serde(default, deserialize_with = "null_default")]
    pub farm_mode: String,

    #[serde(default, deserialize_with = "null_default")]
    pub milestone_mode: String,
    #[serde(default, deserialize_with = "null_default")]
    pub target_power: i64,
    #[serde(default, deserialize_with = "null_default")]
    pub target_task_id: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub do_main_quest: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub dynamic_power_map: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub on_milestone_done: String,
    #[serde(default, deserialize_with = "null_default")]
    pub preferred_gender: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub char_name_prefix: String,
    #[serde(default, deserialize_with = "null_default")]
    pub auto_equip_gear: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub auto_harvest_pea: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub auto_upgrade_punch_lv2: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub auto_upgrade_pea_lv2: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub pea_upgrade_target_level: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub auto_join_clan: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub target_clan_name: String,
    #[serde(default, skip_serializing_if = "is_zero_i32", deserialize_with = "null_default")]
    pub max_clones_per_clan: i32,
    #[serde(default, skip_serializing_if = "String::is_empty", deserialize_with = "null_default")]
    pub profile_clan_mode: String,
    #[serde(default, deserialize_with = "null_default")]
    pub auto_daily_quest: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub auto_claim_bo_mong_gems: bool,
    #[serde(default, skip_serializing_if = "is_zero_i32", deserialize_with = "null_default")]
    pub daily_level: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub daily_do_mob: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub daily_do_gold: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub daily_do_kill: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub daily_do_thief: bool,
    #[serde(default, skip_serializing_if = "is_zero_i64", deserialize_with = "null_default")]
    pub daily_gold_target: i64,
    #[serde(default, skip_serializing_if = "String::is_empty", deserialize_with = "null_default")]
    pub challenge_quest_mode: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty", deserialize_with = "null_default")]
    pub challenge_helper_accounts: Vec<String>,

    #[serde(default, deserialize_with = "null_default")]
    pub farm_map_id: i32,
    #[serde(default, skip_serializing_if = "is_zero_i32", deserialize_with = "null_default")]
    pub post_quest_map_id: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub farm_zone_id: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub group_farm_enabled: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub group_by_clan: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty", deserialize_with = "null_default")]
    pub clan_farm_spots: Vec<ClanFarmSpot>,
    #[serde(default, deserialize_with = "null_default")]
    pub group_quest_mode: String,
    #[serde(default, deserialize_with = "null_default")]
    pub group_farm_target_power_enabled: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub group_farm_target_power: i64,
    #[serde(default, deserialize_with = "null_default")]
    pub auto_satellite: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub satellite_item_id: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub satellite_target_count: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub default_map_td: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub default_map_nm: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub default_map_xd: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub zone_strategy: String,
    #[serde(default, deserialize_with = "null_default")]
    pub fixed_zone_id: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub max_players_zone: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub no_exp_switch_sec: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub no_exp_restart_sec: i32,

    #[serde(default, deserialize_with = "null_default")]
    pub auto_buy_tdlt: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub tdlt_item_id: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub tdlt_min_minutes: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub auto_buy_lucky: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub lucky_grass_qty: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub auto_buy_ticket: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub auto_buy_goldbar: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub auto_get_title: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub pet_wiggle: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub min_gem_keep: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub auto_buy_charm: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub charm_duration: String,
    #[serde(default, deserialize_with = "null_default")]
    pub charm_ids: Vec<i32>,
    #[serde(default, deserialize_with = "null_default")]
    pub auto_bean_hp: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub auto_bean_mp: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub auto_purple_grape: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub auto_ask_clan_bean: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub auto_donate_clan_bean: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub auto_flag_type: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub auto_up_potential: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub potential_mode: String,
    #[serde(default, deserialize_with = "null_default")]
    pub target_hp: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub target_ki: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub target_sd: i32,

    #[serde(default, deserialize_with = "null_default")]
    pub keep_all_skh: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub keep_skh_sets: Vec<String>,
    #[serde(default, deserialize_with = "null_default")]
    pub min_keep_stars: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub auto_store_house: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub on_box_full: String,
    #[serde(default, deserialize_with = "null_default")]
    pub auto_sell_trash: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub auto_shop_gear_enabled: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty", deserialize_with = "null_default")]
    pub auto_shop_gear_milestones: Vec<i64>,
    #[serde(default, deserialize_with = "null_default")]
    pub auto_shop_gear_min_power: i64,
    #[serde(default, deserialize_with = "null_default")]
    pub auto_shop_gear_max_power: i64,
    #[serde(default, skip_serializing_if = "Vec::is_empty", deserialize_with = "null_default")]
    pub auto_shop_gear_slot_order: Vec<i32>,
    #[serde(default, deserialize_with = "null_default")]
    pub auto_drop_items: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub drop_speed_ms: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub pick_all: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub pick_item_ids: Vec<i32>,
    #[serde(default, deserialize_with = "null_default")]
    pub sell_item_ids: Vec<i32>,
    #[serde(default, deserialize_with = "null_default")]
    pub drop_item_ids: Vec<i32>,

    #[serde(default, deserialize_with = "null_default")]
    pub game_speed: f64,
    #[serde(default, deserialize_with = "null_default")]
    pub char_speed: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub target_fps: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub black_screen_vps: bool,
    #[serde(default = "default_true", deserialize_with = "null_default_true")]
    pub show_mob_graphics: bool,
    #[serde(default = "default_true", deserialize_with = "null_default_true")]
    pub show_char_graphics: bool,
    #[serde(default = "default_true", deserialize_with = "null_default_true")]
    pub fast_attack_no_anim: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub attack_skill_mode: String,
    #[serde(default, deserialize_with = "null_default")]
    pub attack_skill_slots: Vec<i32>,
    #[serde(default, deserialize_with = "null_default")]
    pub attack_skill_ids: Vec<i32>,
    #[serde(default, deserialize_with = "null_default")]
    pub auto_use_punch_book: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub auto_use_blast_book: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub auto_skill3: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub skill3_hp_ki_pct: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub nm_heal_team: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub nm_heal_team_pct: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub auto_learn_skills: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub learn_skill_mode: String,
    #[serde(default, deserialize_with = "null_default")]
    pub learn_skill_plan: Vec<SkillLearnRule>,
    #[serde(default, deserialize_with = "null_default")]
    pub tele_to_mob_tdlt: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub freeze_mobs: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub horizontal_inventory: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub headless_mode: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty", deserialize_with = "null_default")]
    pub dhvt_tournament_types: Vec<u8>,
    #[serde(default, skip_serializing_if = "String::is_empty", deserialize_with = "null_default")]
    pub dhvt_wait_mode: String,
    #[serde(default, deserialize_with = "null_default")]
    pub dhvt_wake_before_min: u8,
    #[serde(default, skip_serializing_if = "Vec::is_empty", deserialize_with = "null_default")]
    pub dhvt_support_skills: Vec<i8>,
    #[serde(default, skip_serializing_if = "String::is_empty", deserialize_with = "null_default")]
    pub dhvt_role: String,
    #[serde(default, skip_serializing_if = "String::is_empty", deserialize_with = "null_default")]
    pub dhvt_registered_slot: String,
    #[serde(default, skip_serializing_if = "HashMap::is_empty", deserialize_with = "null_default")]
    pub dhvt_champion_days: HashMap<String, String>,
    #[serde(default = "default_true")]
    pub stage2_use_stage1: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub stage2_farm_map_id: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub stage2_farm_zone_id: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub stage2_target_hp: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub stage2_target_ki: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub stage2_target_sd: i32,
    #[serde(default = "default_neg_one")]
    pub stage4_up25_map_id: i32,
    #[serde(default = "default_neg_one")]
    pub stage4_up25_zone_id: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub stage4_up25_hp: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub stage4_up25_ki: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub stage4_up25_sd: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub stage4_zone27: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub stage4_min_party: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub stage4_wait_party_sec: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub stage4_allow_gems: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub stop_on_zero_stamina: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProxyItem {
    #[serde(default, deserialize_with = "null_default")]
    pub id: String,
    #[serde(default, deserialize_with = "null_default")]
    pub raw: String,
    #[serde(default, deserialize_with = "null_default")]
    pub r#type: String,
    #[serde(default, deserialize_with = "null_default")]
    pub host: String,
    #[serde(default, deserialize_with = "null_default")]
    pub port: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub username: String,
    #[serde(default, deserialize_with = "null_default")]
    pub password: String,
    #[serde(default, deserialize_with = "null_default")]
    pub status: String,
    #[serde(default, deserialize_with = "null_default")]
    pub ping_ms: i64,
    #[serde(default, deserialize_with = "null_default")]
    pub last_check_at: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LootItem {
    #[serde(default, deserialize_with = "null_default")]
    pub template_id: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub name: String,
    #[serde(default, rename = "type", deserialize_with = "null_default")]
    pub item_type: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub slot: String,
    #[serde(default, deserialize_with = "null_default")]
    pub is_skh: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub set_name: String,
    #[serde(default, deserialize_with = "null_default")]
    pub stars: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub location: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty", deserialize_with = "null_default")]
    pub options: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LootHistoryEntry {
    #[serde(default, deserialize_with = "null_default")]
    pub id: String,
    #[serde(default, deserialize_with = "null_default")]
    pub account_id: String,
    #[serde(default, deserialize_with = "null_default")]
    pub username: String,
    #[serde(default, deserialize_with = "null_default")]
    pub server_name: String,
    #[serde(default)]
    pub item: LootItem,
    #[serde(default, deserialize_with = "null_default")]
    pub found_at: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AccountRuntime {
    pub account_id: String,
    pub running: bool,
    pub connected: bool,
    pub paused: bool,
    pub pid: u32,
    pub hwnd: usize,
    pub char_name: String,
    pub planet: String,
    pub gender: i32,
    pub map_id: i32,
    pub map_name: String,
    pub zone_id: i32,
    pub zone_players: i32,
    pub zone_max: i32,
    pub cx: i32,
    pub cy: i32,
    pub in_private_map: bool,
    pub ticket_remain: String,
    pub last_exp_sec: i32,
    pub hits_per_min: i32,
    pub total_hits: i64,
    #[serde(skip_serializing_if = "is_zero_i64")]
    pub pick_tx: i64,
    #[serde(skip_serializing_if = "is_zero_i64")]
    pub pick_ok: i64,
    #[serde(skip_serializing_if = "is_zero_i32")]
    pub reset_point_count: i32,
    #[serde(skip_serializing_if = "is_zero_i64")]
    pub mob_blacklist_count: i64,
    pub target_mob: String,
    pub active_skill: String,
    pub hp: i64,
    pub hp_max: i64,
    pub mp: i64,
    pub mp_max: i64,
    pub power: i64,
    pub potential: i64,
    pub hp_goc: i32,
    pub mp_goc: i32,
    pub sd_goc: i32,
    pub stamina: i32,
    pub max_stamina: i32,
    #[serde(skip_serializing_if = "is_zero_i32")]
    pub magic_tree_level: i32,
    pub task_id: i32,
    pub task_index: i32,
    pub task_title: String,
    pub milestone_mode: String,
    pub target_power: i64,
    pub progress_pct: i32,
    pub power_per_min: i64,
    pub has_clan: bool,
    #[serde(skip_serializing_if = "is_zero_i32")]
    pub clan_id: i32,
    pub clan_name: String,
    #[serde(skip_serializing_if = "is_zero_i32")]
    pub clan_curr: i32,
    #[serde(skip_serializing_if = "is_zero_i32")]
    pub clan_max: i32,
    #[serde(skip_serializing_if = "is_zero_i32")]
    pub clan_role: i32,
    pub gold: i64,
    pub gem: i32,
    pub gem_lock: i32,
    pub tdlt_minutes: i32,
    pub has_tdlt_active: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub charm_summary: String,
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    pub charm_expiries: HashMap<String, i64>,
    #[serde(skip_serializing_if = "is_zero_i64")]
    pub skill_learn_ready_at: i64,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub skill_learn_label: String,
    #[serde(skip_serializing_if = "is_zero_i32")]
    pub skill_learn_master_map: i32,
    #[serde(skip_serializing_if = "is_zero_i32")]
    pub skill_learn_master_npc: i32,
    pub c_flag: i32,
    pub has_lucky_grass: bool,
    pub is_new_member: bool,
    pub mam_remain: String,
    pub luck_percent: i32,
    pub luck_detail: String,
    pub title_name: String,
    pub title_remain: String,
    pub title_expiry_ms: i64,
    pub bag_used: i32,
    pub bag_max: i32,
    pub box_used: i32,
    pub box_max: i32,
    #[serde(skip_serializing_if = "is_zero_i32")]
    pub sat_bag_count: i32,
    #[serde(skip_serializing_if = "is_zero_i32")]
    pub sat_map_count: i32,
    pub fsm_state: String,
    pub status_text: String,
    pub active_proxy: String,
    pub black_screen: bool,
    pub headless: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub sleeping: bool,
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub next_wake_at: i64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub next_wake_slot: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub dhvt_in_ring: bool,
    #[serde(default, skip_serializing_if = "is_zero_i32")]
    pub dhvt_wins: i32,
    #[serde(default, skip_serializing_if = "is_zero_i32")]
    pub dhvt_losses: i32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub dhvt_registered_slot: String,
    pub loot: Vec<LootItem>,
    pub skh_count: i32,
    pub star_count: i32,
    pub started_at: i64,
    pub launch_seq: u64,
    pub last_heartbeat: i64,
    pub restart_count: i32,
    pub ram_mb: i32,
    #[serde(skip_serializing_if = "is_zero_i32")]
    pub ram_kb: i32,
    #[serde(skip_serializing_if = "is_zero_i32")]
    pub swarm_total_kb: i32,
    pub last_error: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub recent_events: Vec<String>,
    #[serde(default)]
    pub train_stats: super::TrainStats,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TimeWindow {
    #[serde(default, deserialize_with = "null_default")]
    pub start: String,
    #[serde(default, deserialize_with = "null_default")]
    pub end: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AccountRow {
    pub account: Account,
    pub runtime: AccountRuntime,
    pub server_name: String,
    pub profile_name: String,
    pub proxy_label: String,
    pub proxy_status: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AppSettings {
    #[serde(default, deserialize_with = "null_default")]
    pub socket_port: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub ui_port: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub game_exe_path: String,
    #[serde(default, deserialize_with = "null_default")]
    pub max_tabs: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub window_width: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub window_height: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub auto_arrange_grid: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub login_delay_min_ms: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub login_delay_max_ms: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub max_acc_per_proxy: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub auto_rotate_proxy: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub startup_timeout_sec: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub max_restarts_10min: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub max_tab_ram_mb: i32,

    #[serde(default, deserialize_with = "null_default")]
    pub schedule_enabled: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub schedule_windows: Vec<TimeWindow>,

    #[serde(default, deserialize_with = "null_default")]
    pub maintenance_enabled: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub maintenance_start: String,
    #[serde(default, deserialize_with = "null_default")]
    pub maintenance_end: String,
    #[serde(default = "default_maint_exit_min", deserialize_with = "null_default_maint_exit")]
    pub maint_exit_before_min: i32,
    #[serde(default = "default_maint_relogin_min", deserialize_with = "null_default_maint_relogin")]
    pub maint_relogin_after_min: i32,
    #[serde(default = "default_true", deserialize_with = "null_default_true")]
    pub maint_auto_probe_relogin: bool,
    #[serde(default = "default_true", deserialize_with = "null_default_true")]
    pub maint_login_on_maint: bool,
    #[serde(default = "default_true", deserialize_with = "null_default_true")]
    pub maint_notify_telegram: bool,

    #[serde(default, deserialize_with = "null_default")]
    pub telegram_enabled: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub telegram_bot_token: String,
    #[serde(default, deserialize_with = "null_default")]
    pub telegram_chat_id: String,
    #[serde(default, deserialize_with = "null_default")]
    pub notify_on_milestone: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub notify_on_skh: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub notify_on_full_set: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub notify_on_box_full: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub notify_on_low_gem: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub notify_on_proxy_die: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub privacy_mode: bool,

    #[serde(default, deserialize_with = "null_default")]
    pub captcha_auto_solve: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub captcha_url: String,
    #[serde(default, deserialize_with = "null_default")]
    pub captcha_api_key: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LogEntry {
    pub time: String,
    pub level: String,
    pub account: String,
    pub message: String,
    pub timestamp: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DashboardSummary {
    pub auto_running: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub auto_run_mode: String,
    pub in_maintenance: bool,
    pub outside_schedule: bool,
    pub maint_reason: String,
    #[serde(skip_serializing_if = "is_zero_i64")]
    pub maint_notice_at_ms: i64,
    #[serde(skip_serializing_if = "is_zero_i64")]
    pub maint_relogin_at_ms: i64,
    #[serde(skip_serializing_if = "is_zero_i32")]
    pub maint_countdown_secs: i32,
    #[serde(skip_serializing_if = "is_zero_usize")]
    pub maint_queued_count: usize,
    pub ui_port: i32,
    #[serde(skip_serializing_if = "is_false")]
    pub sync_locked: bool,
    pub privacy_mode: bool,
    pub total_accounts: usize,
    pub running_tabs: usize,
    #[serde(skip_serializing_if = "is_zero_usize")]
    pub swarm_active: usize,
    #[serde(skip_serializing_if = "is_zero_i32")]
    pub swarm_ram_kb: i32,
    pub max_tabs: i32,
    pub done_accounts: usize,
    pub warning_accounts: usize,
    pub moc1_count: usize,
    pub moc2_count: usize,
    pub moc3_count: usize,
    pub avg_progress_pct: i32,
    pub total_power_rate: i64,
    pub total_skh_items: usize,
    pub total_star_items: usize,
    pub complete_sets: usize,
    pub live_proxies: usize,
    pub total_proxies: usize,
    pub server_timestamp: i64,
}
