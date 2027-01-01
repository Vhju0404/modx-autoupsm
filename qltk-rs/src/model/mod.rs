pub mod accessory_types;
pub mod clan_join_types;
pub mod clan_types;
pub mod skill_types;
pub mod stats_types;
pub mod types;
pub mod windt_dto;
pub mod windt_stage5_cfg;
pub mod windt_types;

pub use accessory_types::*;
pub use clan_join_types::*;
pub use clan_types::*;
pub use skill_types::*;
pub use stats_types::*;
pub use types::*;
pub use windt_dto::*;
pub use windt_types::*;

use serde::{Deserialize, Deserializer};

pub fn null_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

pub fn default_true() -> bool { true }
pub fn default_neg_one() -> i32 { -1 }
pub fn default_maint_exit_min() -> i32 { 5 }
pub fn default_maint_relogin_min() -> i32 { 30 }

pub fn null_default_true<'de, D>(deserializer: D) -> Result<bool, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(<Option<bool> as Deserialize>::deserialize(deserializer)?.unwrap_or(true))
}

pub fn null_default_maint_exit<'de, D>(deserializer: D) -> Result<i32, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(<Option<i32> as Deserialize>::deserialize(deserializer)?.unwrap_or(5))
}

pub fn null_default_maint_relogin<'de, D>(deserializer: D) -> Result<i32, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(<Option<i32> as Deserialize>::deserialize(deserializer)?.unwrap_or(30))
}

pub fn now_unix_ms() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}
