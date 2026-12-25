//! Smooth TĐLT single-hop portal navigation (ported from `auto-up-sm-pro/world/nav_move.rs`).
//! When TĐLT is active (`can_auto_play` or buff icon `4387`) and `reset_point_count < 2`,
//! moves directly to the portal in one clean packet with `300ms` map-load settle instead of jerky 96px hops.

use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::SessionState;
use crate::world::shared::is_air_map;
use crate::world::xmap::teleport_to_capped;

pub const TDLT_MAP_LOAD_SETTLE_MS: i64 = 300;
pub const NORMAL_MAP_LOAD_SETTLE_MS: i64 = 550;

pub fn is_tdlt_fast_nav_ready(st: &SessionState, now_ms: i64) -> bool {
    let tdlt_on = st.can_auto_play
        || (st.tdlt_item_time_sec > 0
            && st.tdlt_item_time_at_ms > 0
            && ((st.tdlt_item_time_sec as i64) * 1000) > (now_ms - st.tdlt_item_time_at_ms).max(0));
    tdlt_on
        && !is_air_map(st.map_id)
        && st.reset_point_count < 2
        && (st.last_reset_point_ms == 0 || now_ms - st.last_reset_point_ms >= 8_000)
}

pub fn map_load_settle_ms(st: &SessionState, now_ms: i64) -> i64 {
    if is_tdlt_fast_nav_ready(st, now_ms) {
        TDLT_MAP_LOAD_SETTLE_MS
    } else {
        NORMAL_MAP_LOAD_SETTLE_MS
    }
}

pub fn fast_nav_move_to(
    st: &mut SessionState,
    dst_x: i16,
    dst_y: i16,
    snap_floor: bool,
    max_hop_px: i16,
    now_ms: i64,
    out: &mut Vec<Packet>,
) -> bool {
    if !is_tdlt_fast_nav_ready(st, now_ms) {
        return teleport_to_capped(st, dst_x, dst_y, snap_floor, max_hop_px, out);
    }
    let max_w = st.map_grid.as_ref().map(|g| (g.pxw() - 2).max(20)).unwrap_or(2000);
    let max_h = st.map_grid.as_ref().map(|g| (g.pxh() - 2).max(20)).unwrap_or(1000);
    let tx = dst_x.clamp(2, max_w);
    let ty = if snap_floor {
        st.map_grid
            .as_ref()
            .map(|g| g.find_floor_y(&st.tile_types, tx, dst_y))
            .unwrap_or(dst_y)
            .clamp(2, max_h)
    } else {
        dst_y.clamp(2, max_h)
    };
    st.cdir = if tx >= st.cx { 1 } else { -1 };
    st.cx = tx;
    st.cy = ty;
    st.cx_send = tx;
    st.cy_send = ty;
    let on_air = st
        .map_grid
        .as_ref()
        .map(|g| g.tile_type_at_pixel(&st.tile_types, tx, ty) == 0)
        .unwrap_or(false);
    out.push(tx::char_move(on_air, tx, Some(ty)));
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fast_nav_single_hops_with_tdlt_and_falls_back_on_reset_point() {
        let mut st = SessionState::default();
        st.map_id = 1;
        st.cx = 40;
        st.cy = 300;
        st.can_auto_play = true;
        let mut out = Vec::new();
        assert_eq!(map_load_settle_ms(&st, 5_000), TDLT_MAP_LOAD_SETTLE_MS);
        assert!(fast_nav_move_to(&mut st, 1180, 300, false, 96, 5_000, &mut out));
        assert_eq!(st.cx, 1180);
        assert_eq!(out.len(), 1);

        // After 2 RESET_POINTs -> automatically falls back to capped 96px BFS walk
        st.cx = 40;
        st.reset_point_count = 2;
        out.clear();
        assert_eq!(map_load_settle_ms(&st, 5_000), NORMAL_MAP_LOAD_SETTLE_MS);
        assert!(!fast_nav_move_to(&mut st, 1180, 300, false, 96, 5_000, &mut out));
        assert_eq!(st.cx, 136);
    }
}
