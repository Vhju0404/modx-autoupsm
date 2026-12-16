use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::SessionState;
use crate::world::shared::is_air_map;
use crate::world::xmap::move_toward;

/// Safe TeaMobi air/terrain glide pacing without TĐLT (`30px / 200ms = 150 px/s`).
pub const FLY_OVER_STEP_PX: i16 = 30;
pub const FLY_OVER_GAP_MS: i64 = 200;

/// Resolve a safe standing `y` for an NPC: TeaMobi places many NPCs sunken `+3px` inside the floor
/// (`y % 24 == 3`, e.g. Ông Paragus `339` on floor `336` or Bà Hạt Mít on Map 44).
/// Always normalize back onto the floor surface (`T_TOP`) so `char_move` never triggers `RESET_POINT`.
pub fn resolve_npc_stand_y(st: &SessionState, npc_x: i16, npc_y: i16) -> i16 {
    let clean_y = if npc_y > 24 && (npc_y % 24) == 3 {
        npc_y - 3
    } else {
        npc_y
    };
    if is_air_map(st.map_id) {
        return clean_y;
    }
    if let Some(grid) = st.map_grid.as_ref() {
        let fy = grid.find_floor_y(&st.tile_types, npc_x, clean_y);
        if fy > 0 && (fy - clean_y).abs() <= 48 {
            return fy;
        }
    }
    clean_y
}

/// Unified floor-snapped NPC approach used by quest/charm/shop/daily/buff/skill callers.
pub fn move_toward_npc(
    st: &mut SessionState,
    npc_x: i16,
    npc_y: i16,
    now_ms: i64,
    last_move_ms: &mut i64,
    out: &mut Vec<Packet>,
) -> bool {
    let stand_y = resolve_npc_stand_y(st, npc_x, npc_y);
    let dist = (npc_x - st.cx).abs() + (stand_y - st.cy).abs();
    if dist <= 44 {
        return true;
    }
    let hop = if st.can_auto_play && !crate::world::shared::is_offline_map(st.map_id) {
        96
    } else {
        48
    };
    move_toward(st, npc_x, stand_y, hop, false, now_ms, last_move_ms, out)
        || (npc_x - st.cx).abs() + (stand_y - st.cy).abs() <= 48
}

/// Terrain-clearing `flyOver` escape for non-TĐLT combat/nav when ground steps trigger `RESET_POINT`:
/// 1) Ascend vertically to `min(cy, dst_y) - 72` (clamped `>= 36`) at `30px / 200ms`.
/// 2) Glide horizontally over cliffs/hills at `30px / 200ms`.
/// 3) Descend smoothly onto `(dst_x, dst_y)` once horizontally aligned (`|dx| <= 40`).
pub fn fly_over_step(
    st: &mut SessionState,
    dst_x: i16,
    dst_y: i16,
    top_y: &mut i16,
    now_ms: i64,
    last_move_ms: &mut i64,
    out: &mut Vec<Packet>,
) -> bool {
    if (dst_x - st.cx).abs() <= 24 && (dst_y - st.cy).abs() <= 24 {
        return true;
    }
    if st.last_reset_point_ms > 0 && now_ms - st.last_reset_point_ms < 350 {
        return false;
    }
    if now_ms - *last_move_ms < FLY_OVER_GAP_MS {
        return false;
    }
    *last_move_ms = now_ms;

    let max_w = st.map_grid.as_ref().map(|g| (g.pxw() - 2).max(24)).unwrap_or(2000);
    let max_h = st.map_grid.as_ref().map(|g| (g.pxh() - 2).max(24)).unwrap_or(1000);
    let tx = dst_x.clamp(2, max_w);
    let ty = dst_y.clamp(2, max_h);

    if *top_y <= 0 {
        *top_y = st.cy.min(ty).saturating_sub(72).clamp(36, max_h);
    }

    let (nx, ny) = if (st.cx - tx).abs() > 40 {
        if st.cy > *top_y + 12 {
            (st.cx, (st.cy - FLY_OVER_STEP_PX).max(*top_y))
        } else {
            let step_x = (tx - st.cx).clamp(-FLY_OVER_STEP_PX, FLY_OVER_STEP_PX);
            ((st.cx + step_x).clamp(2, max_w), st.cy)
        }
    } else {
        let step_x = (tx - st.cx).clamp(-FLY_OVER_STEP_PX, FLY_OVER_STEP_PX);
        let step_y = (ty - st.cy).clamp(-FLY_OVER_STEP_PX, FLY_OVER_STEP_PX);
        ((st.cx + step_x).clamp(2, max_w), (st.cy + step_y).clamp(2, max_h))
    };

    let y_changed = ny != st.cy;
    st.cdir = if nx >= st.cx { 1 } else { -1 };
    st.cx = nx;
    st.cy = ny;
    st.cx_send = nx;
    st.cy_send = ny;
    let on_air = is_air_map(st.map_id)
        || st
            .map_grid
            .as_ref()
            .map(|g| g.tile_type_at_pixel(&st.tile_types, nx, ny) == 0)
            .unwrap_or(true);
    out.push(tx::char_move(on_air, nx, if y_changed { Some(ny) } else { None }));
    (tx - st.cx).abs() <= 24 && (ty - st.cy).abs() <= 24
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApproachMode {
    Ground,
    FlyOver,
    Unreachable,
}

/// 2-stage terrain-escape state machine for non-TĐLT combat approach (Ground -> FlyOver -> Blacklist).
#[derive(Default)]
pub struct ApproachEscState {
    pub mob_id: Option<u8>,
    pub stage: u8,
    pub best_dist: i32,
    pub since_ms: i64,
    pub rp_seen: u32,
    pub top_y: i16,
}

impl ApproachEscState {
    pub fn reset(&mut self) {
        self.mob_id = None;
        self.stage = 0;
        self.best_dist = 0;
        self.since_ms = 0;
        self.rp_seen = 0;
        self.top_y = 0;
    }

    pub fn evaluate(&mut self, mob_id: u8, dist: i32, rp_count: u32, now_ms: i64) -> ApproachMode {
        if self.mob_id != Some(mob_id) {
            self.mob_id = Some(mob_id);
            self.stage = 0;
            self.best_dist = dist;
            self.since_ms = now_ms;
            self.rp_seen = rp_count;
            self.top_y = 0;
            return ApproachMode::Ground;
        }
        let pulled = rp_count > self.rp_seen;
        self.rp_seen = rp_count;
        if !pulled && dist < self.best_dist - 20 {
            self.best_dist = dist;
            self.since_ms = now_ms;
            return if self.stage == 0 { ApproachMode::Ground } else { ApproachMode::FlyOver };
        }
        let limit = if self.stage == 0 { 3_500 } else { 5_500 };
        if pulled || (self.since_ms > 0 && now_ms - self.since_ms >= limit) {
            if self.stage == 0 {
                self.stage = 1;
                self.since_ms = now_ms;
                self.best_dist = dist;
                self.top_y = 0;
                return ApproachMode::FlyOver;
            }
            self.reset();
            return ApproachMode::Unreachable;
        }
        if self.stage == 0 { ApproachMode::Ground } else { ApproachMode::FlyOver }
    }
}

pub fn compute_portal_target(
    min_x: i16,
    min_y: i16,
    max_x: i16,
    max_y: i16,
    is_enter: bool,
    is_offline: bool,
    map_w: i16,
    floor_y: i16,
    probe_mode: u8,
) -> (i16, i16) {
    let mut safe_lo_x = if max_x >= 10 { min_x.max(10) } else { min_x };
    let mut safe_hi_x = if map_w > 20 && min_x <= map_w - 10 {
        max_x.min(map_w - 10)
    } else {
        max_x
    };
    if safe_lo_x > safe_hi_x {
        safe_lo_x = min_x;
        safe_hi_x = max_x;
    }

    let is_left_edge = !is_enter && max_x <= 60;
    let is_right_edge = !is_enter && map_w > 120 && min_x >= map_w - 60;
    let tx = if is_left_edge {
        match probe_mode {
            1 => max_x.clamp(safe_lo_x, safe_hi_x),
            2 => ((min_x + max_x) / 2).clamp(safe_lo_x, safe_hi_x),
            _ => (max_x - 4).clamp(safe_lo_x, safe_hi_x),
        }
    } else if is_right_edge {
        match probe_mode {
            1 => min_x.clamp(safe_lo_x, safe_hi_x),
            2 => ((min_x + max_x) / 2).clamp(safe_lo_x, safe_hi_x),
            3 => (max_x - 4).clamp(safe_lo_x, safe_hi_x),
            _ => (min_x + 4).clamp(safe_lo_x, safe_hi_x),
        }
    } else {
        ((min_x + max_x) / 2).clamp(safe_lo_x, safe_hi_x)
    };

    let floor_inside = !is_enter && floor_y >= min_y && floor_y <= max_y;
    let eff_max_y = if floor_inside { floor_y } else { max_y };
    let mid_y = (min_y + eff_max_y) / 2;
    let ty = match probe_mode {
        0 => {
            if is_enter || is_offline {
                if (floor_y - max_y).abs() <= 36 {
                    floor_y.clamp(min_y, max_y)
                } else {
                    max_y
                }
            } else if floor_inside {
                floor_y
            } else {
                mid_y
            }
        }
        1 => {
            if is_enter || is_offline || floor_inside {
                mid_y
            } else if eff_max_y > min_y + 24 {
                (eff_max_y - 12).clamp(min_y, eff_max_y)
            } else {
                (eff_max_y - 2).clamp(min_y, eff_max_y)
            }
        }
        2 => {
            if eff_max_y > min_y + 4 {
                (min_y + 2).clamp(min_y, eff_max_y)
            } else {
                max_y
            }
        }
        _ => if floor_inside { floor_y } else { max_y },
    };
    (tx, ty)
}

pub fn is_at_drop_threshold(cx: i16, cy: i16, tx: i16, ty: i16, map_h: i16, is_air: bool) -> bool {
    (is_air && map_h > 48 && cy >= map_h - 48 && (cx - tx).abs() <= 96) || (cx == tx && cy == ty)
}

pub fn is_inside_wp(cx: i16, cy: i16, wp: &crate::state::Waypoint, map_id: u16) -> bool {
    if (map_id == 47 || is_air_map(map_id)) && cy <= wp.min_y + wp.max_y && cx > wp.min_x && cx < wp.max_x {
        return true;
    }
    cx >= wp.min_x && cx <= wp.max_x && cy >= wp.min_y && cy <= wp.max_y
}
