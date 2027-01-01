pub mod clan_join_types;
pub mod clan_types;
pub mod skill_types;
pub mod stats_types;
pub mod types;
pub mod windt_dto;
pub mod windt_stage5_cfg;
pub mod windt_types;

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
    T: Default + Deserialize<'de>,
    D: Deserializer<'de>,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

pub fn now_unix_ms() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}
