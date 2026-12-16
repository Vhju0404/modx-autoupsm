use crate::bot::profile::FarmProfile;
use crate::bot::survival::SurvivalEngine;

pub fn sync_zone_bounce_state(
    surv: &mut SurvivalEngine,
    map_id: u16,
    zone_mode: &str,
    group_farm_enabled: bool,
    now_ms: i64,
    zone_bounce_pinned: &mut bool,
    blacklisted_zones_map: &mut u16,
    blacklisted_zones: &mut Vec<i8>,
) {
    *zone_bounce_pinned = group_farm_enabled || zone_mode == "fixed";
    *blacklisted_zones_map = map_id;
    blacklisted_zones.clear();
    for z in 0..30i8 {
        if surv.is_zone_blacklisted(map_id, z, now_ms) {
            blacklisted_zones.push(z);
        }
    }
}

pub fn pick_safe_bounce_zone(
    prof: &FarmProfile,
    zone_bounce_pinned: bool,
    blacklisted_zones_map: u16,
    blacklisted_zones: &[i8],
    map_id: u16,
    cur_zone_id: i8,
    zone_len: usize,
) -> Option<i8> {
    if zone_bounce_pinned || prof.group_farm_enabled || prof.zone_strategy == "fixed" {
        return None;
    }
    let cur_z = cur_zone_id.max(0);
    if zone_len == 1 {
        return None;
    }
    let z_cnt = if zone_len == 0 { 10 } else { zone_len.clamp(2, 30) as i8 };
    let bl_same_map = blacklisted_zones_map == map_id;
    for step in 1..z_cnt {
        let cand = (cur_z + step) % z_cnt;
        if !(bl_same_map && blacklisted_zones.contains(&cand)) {
            return Some(cand);
        }
    }
    None
}
