//! 0ms Predictive Respawn Pre-Positioning ("nhảy đón quái hồi sinh" — ported 1-to-1 from `Mod PC v2.0.5`).
//! When all valid alive mobs on the map are cleared (and no loot/Xmap/shop/survival chore is active),
//! moves onto the `(x_first, y_first)` anchor of the earliest-dead mob (`mob_dead_at_ms`) so the
//! character is already in melee/skill range at `T=0ms` when `cmd = -13` respawn arrives.

use crate::bot::combat_helper::{
    compute_combat_stand_y, compute_flying_stand_x, instant_blink_to, is_fly_mob_type,
    is_mob_alive_for_combat, should_skip_super_mob, AIR_GLIDE_STEP_PX,
};
use crate::bot::profile::FarmProfile;
use crate::bot::quest::QuestEngine;
use crate::proto::codec::Packet;
use crate::state::{MobState, SessionState};
use crate::world::shared::SharedWorld;
use crate::world::xmap::move_toward;

const PREPOS_TOLERANCE_PX: i16 = 18;
const PREPOS_BLINK_GATE_MS: i64 = 140;

/// Select the next dead valid mob most likely to respawn first:
/// prefers smallest `dead_at_ms > 0` (tie-break: closest Manhattan distance),
/// falling back to the closest dead valid mob if no death timestamps have been observed yet.
pub fn select_next_respawning_mob<'a>(
    st: &'a SessionState,
    quest: &QuestEngine,
    world: &SharedWorld,
    forced_mob_tpl: Option<i16>,
) -> Option<&'a MobState> {
    let filter = forced_mob_tpl.is_none()
        && (!quest.preferred_mob_ids.is_empty() || !quest.preferred_mob_keyword.is_empty());

    let mut earliest: Option<(i64, i32, &'a MobState)> = None;
    let mut fallback: Option<(i32, &'a MobState)> = None;

    for m in &st.mobs {
        if m.template_id == 0 || is_mob_alive_for_combat(m) {
            continue;
        }
        if let Some(ft) = forced_mob_tpl {
            if m.template_id != ft {
                continue;
            }
        }
        if filter && !quest.matches_preferred_mob(m, world) {
            continue;
        }
        if should_skip_super_mob(m.level_boss, st.hp_max) {
            continue;
        }
        let ax = if m.x_first > 0 { m.x_first } else { m.x };
        let ay = if m.y_first > 0 { m.y_first } else { m.y };
        let dist = (st.cx - ax).abs() as i32 + (st.cy - ay).abs() as i32;

        if let Some(&dead_ms) = st.mob_dead_at_ms.get(&m.mob_id) {
            if dead_ms > 0 {
                if earliest
                    .map(|(bt, bd, _)| dead_ms < bt || (dead_ms == bt && dist < bd))
                    .unwrap_or(true)
                {
                    earliest = Some((dead_ms, dist, m));
                }
                continue;
            }
        }
        if fallback.map(|(bd, _)| dist < bd).unwrap_or(true) {
            fallback = Some((dist, m));
        }
    }

    earliest.map(|(_, _, m)| m).or_else(|| fallback.map(|(_, m)| m))
}

/// Move onto the spawn anchor of the next respawning mob when the map is momentarily cleared.
/// Preserves TĐLT ground stand-still (`0` extra teleports when `tdlt_active && !tele_to_mob_tdlt && !is_fly`).
#[allow(clippy::too_many_arguments)]
pub fn tick_respawn_preposition(
    st: &mut SessionState,
    prof: &FarmProfile,
    quest: &QuestEngine,
    world: &SharedWorld,
    now_ms: i64,
    forced_mob_tpl: Option<i16>,
    tdlt_active: bool,
    tdlt_blink_avail: bool,
    last_move_ms: &mut i64,
    out: &mut Vec<Packet>,
) -> Option<String> {
    let next_mob = select_next_respawning_mob(st, quest, world, forced_mob_tpl)?.clone();
    let is_fly = is_fly_mob_type(world.mob_type(next_mob.template_id));

    // Preserve TĐLT stand-still mode on ground mobs (0 char_move packets when tele_to_mob_tdlt=false).
    if tdlt_active && !prof.tele_to_mob_tdlt && !is_fly {
        return None;
    }

    let ax = if next_mob.x_first > 0 { next_mob.x_first } else { next_mob.x };
    let ay = if next_mob.y_first > 0 { next_mob.y_first } else { next_mob.y };
    let map_w = st.map_grid.as_ref().map(|g| g.pxw()).unwrap_or(2000);
    let max_w = if map_w > 48 { map_w - 24 } else { 2000 };

    let stand_x = if is_fly {
        compute_flying_stand_x(st.cx, ax, map_w, false)
    } else {
        ax.clamp(24, max_w)
    };
    let floor_y = st
        .map_grid
        .as_ref()
        .map(|g| g.find_floor_y(&st.tile_types, stand_x, ay))
        .unwrap_or(ay);
    let stand_y = compute_combat_stand_y(ay, floor_y, is_fly);
    let snap_floor = !is_fly && stand_y == floor_y;

    if (st.cx - stand_x).abs() <= PREPOS_TOLERANCE_PX && (st.cy - stand_y).abs() <= PREPOS_TOLERANCE_PX {
        return None;
    }

    if tdlt_blink_avail {
        if *last_move_ms > 0 && now_ms - *last_move_ms < PREPOS_BLINK_GATE_MS {
            return None;
        }
        if instant_blink_to(st, stand_x, stand_y, snap_floor, now_ms, out) {
            *last_move_ms = now_ms;
        }
    } else if is_fly {
        let cur_air = st
            .map_grid
            .as_ref()
            .map(|g| g.tile_type_at_pixel(&st.tile_types, st.cx, st.cy) == 0)
            .unwrap_or(false);
        let gfy = st
            .map_grid
            .as_ref()
            .map(|g| g.find_floor_y(&st.tile_types, stand_x, st.cy))
            .unwrap_or(st.cy);
        if !cur_air && (st.cx - stand_x).abs() > 48 && gfy <= st.cy + 48 {
            move_toward(st, stand_x, gfy, 72, false, now_ms, last_move_ms, out);
        } else {
            move_toward(st, stand_x, stand_y, AIR_GLIDE_STEP_PX, true, now_ms, last_move_ms, out);
        }
    } else {
        move_toward(st, stand_x, stand_y, 96, false, now_ms, last_move_ms, out);
    }

    Some(format!("Đón {} hồi sinh...", world.mob_name(next_mob.template_id)))
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;
    use super::*;
    use crate::world::shared::{MobTemplateMeta, SharedWorld};

    fn mk_world() -> Arc<SharedWorld> {
        let w = SharedWorld::load(Path::new("nonexistent"));
        if let Ok(mut m) = w.meta.write() {
            m.mobs.insert(3, MobTemplateMeta { id: 3, mob_type: 1, hp: 500, name: "Khủng long".into() });
            m.mobs.insert(10, MobTemplateMeta { id: 10, mob_type: 4, hp: 1000, name: "Thằn lằn mẹ".into() });
        }
        w
    }

    fn dead_mob(id: u8, tpl: i16, x: i16, y: i16) -> MobState {
        MobState {
            mob_id: id,
            template_id: tpl,
            hp: 0,
            max_hp: 500,
            x,
            y,
            x_first: x,
            y_first: y,
            status: 0,
            level_boss: 0,
            is_boss: false,
            is_die: true,
        }
    }

    #[test]
    fn picks_earliest_dead_mob_even_when_newer_dead_mob_is_closer() {
        let w = mk_world();
        let mut st = SessionState::default();
        st.cx = 200;
        st.cy = 336;
        st.mobs = vec![dead_mob(1, 3, 220, 336), dead_mob(2, 3, 520, 336)];
        st.mob_dead_at_ms.insert(1, 8_500); // died later, closer
        st.mob_dead_at_ms.insert(2, 5_000); // died earlier -> respawns first!

        let quest = QuestEngine::default();
        let picked = select_next_respawning_mob(&st, &quest, &w, None).expect("earliest dead");
        assert_eq!(picked.mob_id, 2);
    }

    #[test]
    fn respects_strict_quest_filter_and_tdlt_stand_still_and_stops_at_spawn() {
        let w = mk_world();
        let mut st = SessionState::default();
        st.cx = 200;
        st.cy = 336;
        st.mobs = vec![dead_mob(1, 3, 450, 336)];
        st.mob_dead_at_ms.insert(1, 4_000);

        let mut quest = QuestEngine::default();
        quest.preferred_mob_ids = &[10]; // only wants Thằn lằn mẹ, NOT Khủng long (3)
        assert!(select_next_respawning_mob(&st, &quest, &w, None).is_none());

        // Clear quest filter: TĐLT stand-still (tele_to_mob_tdlt=false) MUST NOT move on ground mob
        quest.preferred_mob_ids = &[];
        let mut prof = FarmProfile::default();
        prof.tele_to_mob_tdlt = false;
        let mut last_mv = 0i64;
        let mut out = Vec::new();
        assert!(tick_respawn_preposition(&mut st, &prof, &quest, &w, 6_000, None, true, true, &mut last_mv, &mut out).is_none());
        assert!(out.is_empty());

        // With tele_to_mob_tdlt=true (or without TĐLT): blinks directly to (450, 336) and stops emitting once arrived
        prof.tele_to_mob_tdlt = true;
        let msg = tick_respawn_preposition(&mut st, &prof, &quest, &w, 6_000, None, true, true, &mut last_mv, &mut out);
        assert!(msg.is_some());
        assert_eq!((st.cx, st.cy), (450, 336));
        assert_eq!(out.len(), 1);

        // Already standing within 18px -> 0 extra packets!
        out.clear();
        assert!(tick_respawn_preposition(&mut st, &prof, &quest, &w, 6_500, None, true, true, &mut last_mv, &mut out).is_none());
        assert!(out.is_empty());
    }
}
