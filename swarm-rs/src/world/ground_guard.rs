//! Anti-underground floor physics & recovery guard for `nro-swarm` + `nro-client`.
//! Prevents characters from clipping under `T_TOP` floor crusts on sloped/cliff maps (e.g. Map 19/27/37/38/59)
//! and immediately climbs back up to valid surface `T_TOP` if server `RESET_POINT`/knockback puts `cy` underground.

use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::SessionState;
use crate::world::pathfind::{T_BOTTOM, T_DIE, T_SOLIDGROUND};
use crate::world::shared::{is_air_map, MapGrid, TILE_SIZE, T_TOP};

/// True underground solid dirt/abyss tiles only (excludes `T_LEFT | T_RIGHT` hill/slope side edges).
const BURIED_SOLID_MASK: i32 = T_SOLIDGROUND | T_BOTTOM | T_DIE;
const RECOVER_CLIMB_STEP_PX: i16 = 48;

fn tile_at_grid(grid: &MapGrid, types: &[i32], gx: i32, gy: i32) -> i32 {
    if gx < 0 || gy < 0 || gx >= grid.tmw as i32 || gy >= grid.tmh as i32 {
        return 0;
    }
    types.get((gy as usize) * (grid.tmw as usize) + (gx as usize)).copied().unwrap_or(0)
}

fn is_walkable_top_cell(grid: &MapGrid, types: &[i32], gx: i32, gy: i32) -> bool {
    if gy <= 0 || gy >= grid.tmh as i32 {
        return false;
    }
    let here = tile_at_grid(grid, types, gx, gy);
    if (here & T_TOP) == 0 {
        return false;
    }
    let above = tile_at_grid(grid, types, gx, gy - 1);
    (above & BURIED_SOLID_MASK) == 0
}

/// Top-down highest valid walkable `T_TOP` surface floor pixel Y in column `x`.
pub fn highest_surface_y(grid: &MapGrid, types: &[i32], x: i16) -> Option<i16> {
    if grid.tmw == 0 || grid.tmh < 2 || types.len() < (grid.tmw as usize) * (grid.tmh as usize) {
        return None;
    }
    let gx = ((x as i32) / (TILE_SIZE as i32)).clamp(0, grid.tmw as i32 - 1);
    for gy in 1..(grid.tmh as i32) {
        if is_walkable_top_cell(grid, types, gx, gy) {
            return Some((gy as i16) * TILE_SIZE);
        }
    }
    None
}

/// Bottom-most valid walkable `T_TOP` surface floor pixel Y in column `x`.
pub fn lowest_walkable_floor_y(grid: &MapGrid, types: &[i32], x: i16) -> Option<i16> {
    if grid.tmw == 0 || grid.tmh < 2 || types.len() < (grid.tmw as usize) * (grid.tmh as usize) {
        return None;
    }
    let gx = ((x as i32) / (TILE_SIZE as i32)).clamp(0, grid.tmw as i32 - 1);
    for gy in (1..(grid.tmh as i32)).rev() {
        if is_walkable_top_cell(grid, types, gx, gy) {
            return Some((gy as i16) * TILE_SIZE);
        }
    }
    None
}

/// Find nearest valid walkable `T_TOP` floor pixel Y at column `x` relative to `ref_y`.
/// Unlike downward-only scans, if `ref_y` is already below all valid floors in `x`, returns the
/// lowest valid floor ABOVE `ref_y` instead of sinking into the bottom abyss.
pub fn find_walkable_floor_y(grid: &MapGrid, types: &[i32], x: i16, ref_y: i16) -> Option<i16> {
    if grid.tmw == 0 || grid.tmh < 2 || types.len() < (grid.tmw as usize) * (grid.tmh as usize) {
        return None;
    }
    let gx = ((x as i32) / (TILE_SIZE as i32)).clamp(0, grid.tmw as i32 - 1);
    let mut best_below: Option<i16> = None;
    let mut best_above: Option<i16> = None;
    for gy in 1..(grid.tmh as i32) {
        if !is_walkable_top_cell(grid, types, gx, gy) {
            continue;
        }
        let fy = (gy as i16) * TILE_SIZE;
        if fy >= ref_y - 4 {
            if best_below.is_none() {
                best_below = Some(fy);
            }
        } else {
            best_above = Some(fy);
        }
    }
    best_below.or(best_above)
}

/// Find nearest safe `(x, floor_y)` when column `x` itself has no walkable surface (solid cliff column).
pub fn find_nearest_safe_surface(grid: &MapGrid, types: &[i32], x: i16, ref_y: i16) -> Option<(i16, i16)> {
    let max_w = (grid.pxw() - TILE_SIZE).max(TILE_SIZE);
    let cx = x.clamp(TILE_SIZE, max_w);
    if let Some(fy) = find_walkable_floor_y(grid, types, cx, ref_y) {
        return Some((cx, fy));
    }
    let gx = ((cx as i32) / (TILE_SIZE as i32)).clamp(0, (grid.tmw as i32 - 1).max(0));
    for dx in 1i32..=8 {
        for nx_g in [gx - dx, gx + dx] {
            if nx_g < 0 || nx_g >= grid.tmw as i32 {
                continue;
            }
            let nx = ((nx_g as i16) * TILE_SIZE + 12).clamp(TILE_SIZE, max_w);
            if let Some(fy) = find_walkable_floor_y(grid, types, nx, ref_y) {
                return Some((nx, fy));
            }
        }
    }
    None
}

/// True when `(x, y)` on a non-air map is trapped underground (inside solid earth/wall,
/// sunk below the lowest walkable `T_TOP` crust in column `x`, or fallen into the bottom border).
pub fn is_buried_underground(grid: &MapGrid, types: &[i32], map_id: u16, x: i16, y: i16) -> bool {
    if is_air_map(map_id) || grid.tmw == 0 || grid.tmh < 2 {
        return false;
    }
    if types.len() < (grid.tmw as usize) * (grid.tmh as usize) {
        return false;
    }
    let pxh = grid.pxh();
    if y >= pxh - 8 {
        return true;
    }
    let gx = ((x as i32) / (TILE_SIZE as i32)).clamp(0, grid.tmw as i32 - 1);
    let gy_body = (((y as i32) - 1).max(0) / (TILE_SIZE as i32)).clamp(0, grid.tmh as i32 - 1);
    if (tile_at_grid(grid, types, gx, gy_body) & BURIED_SOLID_MASK) != 0 {
        return true;
    }
    if let Some(lowest_floor) = lowest_walkable_floor_y(grid, types, x) {
        if y > lowest_floor + 18 {
            return true;
        }
    }
    false
}

/// Clamp a proposed movement target `(next_x, raw_y)` so horizontal steps/blinks/hover-nudges
/// never clip underneath a cliff or sink below the valid floor crust.
pub fn clamp_safe_move_y(
    grid: &MapGrid,
    types: &[i32],
    map_id: u16,
    cur_x: i16,
    cur_y: i16,
    next_x: i16,
    raw_y: i16,
) -> i16 {
    let max_h = (grid.pxh() - 2).max(TILE_SIZE);
    let mut y = raw_y.clamp(2, max_h);
    if is_air_map(map_id) || grid.tmw == 0 || grid.tmh < 2 {
        return y;
    }
    if types.len() < (grid.tmw as usize) * (grid.tmh as usize) {
        return y;
    }
    if is_buried_underground(grid, types, map_id, next_x, y) {
        if let Some(fy) = find_walkable_floor_y(grid, types, next_x, cur_y.min(y))
            .or_else(|| highest_surface_y(grid, types, next_x))
        {
            y = fy.clamp(2, max_h);
        }
    }
    if (next_x - cur_x).abs() >= 16 {
        let mid_x = ((cur_x as i32 + next_x as i32) / 2) as i16;
        if is_buried_underground(grid, types, map_id, mid_x, y) {
            if let Some(mid_fy) = highest_surface_y(grid, types, mid_x) {
                if mid_fy < y {
                    y = mid_fy.clamp(2, max_h);
                }
            }
        }
    }
    y
}

/// Global underground watchdog: if the character is currently buried below valid floor on a non-air map,
/// climb vertically in bounded `<= 96px` steps cleanly back onto valid `T_TOP` surface before other actions run.
pub fn try_recover_underground(
    st: &mut SessionState,
    now_ms: i64,
    last_recover_ms: &mut i64,
    out: &mut Vec<Packet>,
) -> Option<String> {
    if st.is_loading_map || st.hp <= 0 || is_air_map(st.map_id) {
        return None;
    }
    let grid = st.map_grid.as_ref()?;
    if !is_buried_underground(grid, &st.tile_types, st.map_id, st.cx, st.cy) {
        return None;
    }
    if st.last_reset_point_ms > 0 && now_ms - st.last_reset_point_ms < 2_500 {
        return None;
    }
    if now_ms - *last_recover_ms < 200 {
        return Some("Đang kéo nhân vật lên mặt đất...".into());
    }
    *last_recover_ms = now_ms;

    let max_w = (grid.pxw() - 2).max(TILE_SIZE);
    let max_h = (grid.pxh() - 2).max(TILE_SIZE);
    let (target_x, target_y) = find_nearest_safe_surface(grid, &st.tile_types, st.cx, st.cy)
        .unwrap_or((st.cx.clamp(2, max_w), (st.cy - RECOVER_CLIMB_STEP_PX).max(TILE_SIZE)));

    // Climb vertically in <=48px steps (TeaMobi anti-teleport vertical cap) before stepping sideways.
    let (nx, ny) = if st.cy > target_y {
        let step_y = (st.cy - RECOVER_CLIMB_STEP_PX).max(target_y).clamp(2, max_h);
        (st.cx.clamp(2, max_w), step_y)
    } else {
        let step_x = target_x.clamp(st.cx.saturating_sub(48), st.cx.saturating_add(48)).clamp(2, max_w);
        (step_x, target_y.clamp(2, max_h))
    };

    st.cdir = if nx >= st.cx { 1 } else { -1 };
    st.cx = nx;
    st.cy = ny;
    st.cx_send = nx;
    st.cy_send = ny;
    out.push(tx::char_move(true, nx, Some(ny)));
    Some(format!("Thoát kẹt lòng đất -> ({},{})", nx, ny))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a synthetic sloped cliff map (20x16 tiles = 480x384px):
    /// - Left valley (gx 0..9): floor T_TOP at gy=12 (y=288), solid earth gy=13..15
    /// - Right cliff (gx 10..19): higher floor T_TOP at gy=9 (y=216), solid earth gy=10..15
    fn make_cliff_map() -> (MapGrid, Vec<i32>) {
        let (tmw, tmh) = (20u16, 16u16);
        let mut types = vec![0i32; (tmw as usize) * (tmh as usize)];
        for gx in 0..tmw as usize {
            let floor_gy = if gx < 10 { 12 } else { 9 };
            types[floor_gy * (tmw as usize) + gx] = T_TOP;
            for gy in (floor_gy + 1)..(tmh as usize) {
                types[gy * (tmw as usize) + gx] = T_SOLIDGROUND;
            }
        }
        (MapGrid { tmw, tmh, maps: vec![0; (tmw as usize) * (tmh as usize)] }, types)
    }

    #[test]
    fn valley_to_cliff_step_never_clips_underground() {
        let (grid, types) = make_cliff_map();
        // Character standing in valley at (220, 288) steps sideways to cliff x=260 keeping raw_y=288:
        let safe_y = clamp_safe_move_y(&grid, &types, 19, 220, 288, 260, 288);
        assert_eq!(safe_y, 216, "must lift onto cliff surface (216), never clip into solid rock at 288!");
        assert!(!is_buried_underground(&grid, &types, 19, 260, safe_y));
    }

    #[test]
    fn underground_position_is_detected_and_climbs_back_to_surface() {
        let (grid, types) = make_cliff_map();
        let mut st = SessionState::default();
        st.map_id = 19;
        st.hp = 1000;
        st.cx = 260;
        st.cy = 360; // Buried 144px below cliff surface (216)
        st.map_grid = Some(std::sync::Arc::new(grid.clone()));
        st.tile_types = types.clone();
        assert!(is_buried_underground(&grid, &types, 19, st.cx, st.cy));

        let mut out = Vec::new();
        let mut last_ms = 0i64;
        // Tick 1: climbs vertically 48px (360 -> 312)
        assert!(try_recover_underground(&mut st, 1000, &mut last_ms, &mut out).is_some());
        assert_eq!(st.cx, 260);
        assert_eq!(st.cy, 312);
        // Tick 2: climbs 48px (312 -> 264)
        assert!(try_recover_underground(&mut st, 1250, &mut last_ms, &mut out).is_some());
        assert_eq!(st.cy, 264);
        // Tick 3: climbs remaining 48px onto exact surface 216
        assert!(try_recover_underground(&mut st, 1500, &mut last_ms, &mut out).is_some());
        assert_eq!(st.cy, 216);
        assert!(!is_buried_underground(&grid, &types, 19, st.cx, st.cy));
        // Tick 4: no longer buried -> returns None!
        assert!(try_recover_underground(&mut st, 1750, &mut last_ms, &mut out).is_none());
    }

    #[test]
    fn hill_edge_t_left_right_never_false_triggers_underground() {
        let (grid, mut types) = make_cliff_map();
        // Place T_LEFT / T_RIGHT wall-edge bit right above valley floor at gx=9, gy=11 (Map 37 slope edge)
        types[11 * (grid.tmw as usize) + 9] = crate::world::pathfind::T_LEFT | crate::world::pathfind::T_RIGHT;
        assert!(!is_buried_underground(&grid, &types, 37, 224, 288));
    }

    #[test]
    fn air_maps_and_multi_tier_platforms_are_not_falsely_flagged() {
        let (mut grid, mut types) = make_cliff_map();
        // Add an upper open ledge at gy=6 (y=144) in left valley above gy=12 (y=288)
        for gx in 2..6usize {
            types[6 * (grid.tmw as usize) + gx] = T_TOP;
        }
        // Standing on lower valley floor (y=288) below upper ledge (y=144) is VALID, NOT underground!
        assert!(!is_buried_underground(&grid, &types, 19, 80, 288));
        // Hovering in air between ledge and valley (y=200) is VALID, NOT underground!
        assert!(!is_buried_underground(&grid, &types, 19, 80, 200));
        // Sinking below lowest floor (y=320 > 288+12) IS underground!
        assert!(is_buried_underground(&grid, &types, 19, 80, 320));
        // Air maps (Map 45/46/48 Tháp Karin / Trạm tàu vũ trụ) NEVER trigger underground recovery
        grid.tmh = 16;
        assert!(!is_buried_underground(&grid, &types, 45, 80, 360));
        assert!(!is_buried_underground(&grid, &types, 46, 80, 360));
    }
}
