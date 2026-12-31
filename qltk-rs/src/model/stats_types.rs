use serde::{Deserialize, Serialize};

use super::null_default;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MobTypeStat {
    #[serde(default, deserialize_with = "null_default")]
    pub template_id: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub name: String,
    #[serde(default, deserialize_with = "null_default")]
    pub touches: i64,
    #[serde(default, deserialize_with = "null_default")]
    pub lasthits: i64,
    #[serde(default, deserialize_with = "null_default")]
    pub hits_per_mob: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TrainStats {
    #[serde(default, deserialize_with = "null_default")]
    pub start_time_ms: i64,
    #[serde(default, deserialize_with = "null_default")]
    pub elapsed_sec: i64,
    #[serde(default, deserialize_with = "null_default")]
    pub gained_power: i64,
    #[serde(default, deserialize_with = "null_default")]
    pub power_per_min: f64,
    #[serde(default, deserialize_with = "null_default")]
    pub power_per_hour: f64,
    #[serde(default, deserialize_with = "null_default")]
    pub gained_potential: i64,
    #[serde(default, deserialize_with = "null_default")]
    pub potential_per_hour: f64,
    #[serde(default, deserialize_with = "null_default")]
    pub gained_gold: i64,
    #[serde(default, deserialize_with = "null_default")]
    pub gold_per_hour: f64,
    #[serde(default, deserialize_with = "null_default")]
    pub total_hits: i64,
    #[serde(default, deserialize_with = "null_default")]
    pub hits_per_min: f64,
    #[serde(default, deserialize_with = "null_default")]
    pub mobs_killed: i64,
    #[serde(default, deserialize_with = "null_default")]
    pub mobs_per_min: f64,
    #[serde(default, deserialize_with = "null_default")]
    pub mobs_per_hour: f64,
    #[serde(default, deserialize_with = "null_default")]
    pub hit_accuracy_pct: f64,
    #[serde(default, deserialize_with = "null_default")]
    pub effective_cd_ms: i64,
    #[serde(default, deserialize_with = "null_default")]
    pub extra_margin_ms: i64,
    #[serde(default, deserialize_with = "null_default")]
    pub deaths: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub relogs: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub items_picked: i64,
    #[serde(default, deserialize_with = "null_default")]
    pub shots_sent: i64,
    #[serde(default, deserialize_with = "null_default")]
    pub shots_per_min: f64,
    #[serde(default, deserialize_with = "null_default")]
    pub mob_touches: i64,
    #[serde(default, deserialize_with = "null_default")]
    pub touches_per_min: f64,
    #[serde(default, deserialize_with = "null_default")]
    pub mob_lasthits: i64,
    #[serde(default, deserialize_with = "null_default")]
    pub lasthits_per_min: f64,
    #[serde(default, deserialize_with = "null_default")]
    pub pet_touches: i64,
    #[serde(default, deserialize_with = "null_default")]
    pub pet_touches_per_min: f64,
    #[serde(default, deserialize_with = "null_default")]
    pub pet_lasthits: i64,
    #[serde(default, deserialize_with = "null_default")]
    pub pet_lasthits_per_min: f64,
    #[serde(default, deserialize_with = "null_default")]
    pub hits_per_mob: f64,
    #[serde(default, deserialize_with = "null_default")]
    pub shots_per_mob: f64,
    #[serde(default, deserialize_with = "null_default")]
    pub one_shot_kills: i64,
    #[serde(default, deserialize_with = "null_default")]
    pub one_shot_pct: f64,
    #[serde(default, deserialize_with = "null_default")]
    pub hit_not_dead_pct: f64,
    #[serde(default, deserialize_with = "null_default")]
    pub miss_pct: f64,
    #[serde(default, deserialize_with = "null_default")]
    pub corpse_shot_pct: f64,
    #[serde(default, deserialize_with = "null_default")]
    pub unack_pct: f64,
    #[serde(default, deserialize_with = "null_default")]
    pub recent_5m_mobs_per_min: f64,
    #[serde(default, deserialize_with = "null_default")]
    pub recent_5m_shots_per_min: f64,
    #[serde(default, deserialize_with = "null_default")]
    pub recent_5m_ack_pct: f64,
    #[serde(default, deserialize_with = "null_default")]
    pub mob_breakdown: Vec<MobTypeStat>,
}
