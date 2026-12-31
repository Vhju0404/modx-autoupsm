//! 2-tier automatic Xmap stuck reset + manual QLTK Reset Xmap recovery.
//! Kept in its own module so `xmap.rs` stays under the 800-line ceiling.

use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::SessionState;
use crate::world::shared::is_offline_map;
use crate::world::xmap::{teleport_to_capped, Navigator};

pub const SOFT_RESET_STUCK_SEC: i32 = 28;
pub const SOFT_RESET_COOLDOWN_MS: i64 = 22_000;
pub const HARD_RESTART_STUCK_SEC: i32 = 65;

#[derive(Default, Debug, Clone)]
pub struct XmapResetState {
    pub reset_count: u8,
    pub last_reset_ms: i64,
}

impl XmapResetState {
    pub fn on_map_loaded(&mut self) {
        self.reset_count = 0;
        self.last_reset_ms = 0;
    }
}

/// Tier 1 soft reset: clears stale route, edge penalties, stuck menu/RP counters,
/// and applies either an alternate-zone resync (attempt 1) or a safe mid-map nudge (attempt 2+).
pub fn try_soft_reset(
    nav: &mut Navigator,
    st: &mut SessionState,
    now_ms: i64,
    out: &mut Vec<Packet>,
) -> Option<String> {
    if !nav.is_busy() || st.is_loading_map || st.is_die || st.captcha.is_some() {
        return None;
    }
    if nav.reset.last_reset_ms > 0 && now_ms - nav.reset.last_reset_ms < SOFT_RESET_COOLDOWN_MS {
        return None;
    }
    let stuck_sec = nav.get_stuck_travel_sec(st.map_id, now_ms);
    let stalled = stuck_sec >= SOFT_RESET_STUCK_SEC || nav.replan_count >= 3 || nav.step_stalls >= 3;
    if !stalled {
        return None;
    }
    let dst = nav.target_map.unwrap_or(st.map_id);
    nav.route.clear();
    nav.penalties.clear();
    nav.step_idx = 0;
    nav.step_stalls = 0;
    nav.replan_count = 0;
    nav.rp_probed = false;
    nav.last_change_req_ms = 0;
    nav.last_progress_ms = now_ms;
    nav.step_started_ms = now_ms;
    nav.portal_probe_mode = (nav.portal_probe_mode + 1) % 4;
    st.menu = None;
    st.reset_point_count = 0;

    nav.reset.reset_count = nav.reset.reset_count.saturating_add(1);
    nav.reset.last_reset_ms = now_ms;

    if nav.reset.reset_count == 1 && !is_offline_map(st.map_id) && !matches!(st.map_id, 53..=62) {
        let alt = if st.zone_id == 0 { 1 } else { 0 };
        out.push(tx::request_change_zone(alt));
        return Some(format!(
            "Reset Xmap tự động (cấp 1) tại M{} -> M{}: xóa route + đổi sang K{}",
            st.map_id, dst, alt
        ));
    }

    let map_w = st.map_grid.as_ref().map(|g| g.pxw()).unwrap_or(1200);
    let mid_x = (map_w / 2).clamp(120, (map_w - 120).max(120));
    let safe_y = st
        .map_grid
        .as_ref()
        .map(|g| g.find_floor_y(&st.tile_types, mid_x, st.cy))
        .unwrap_or(st.cy);
    teleport_to_capped(st, mid_x, safe_y, true, 96, out);
    Some(format!(
        "Reset Xmap tự động (cấp {}) tại M{} -> M{}: xóa route/phạt + nhích gỡ kẹt",
        nav.reset.reset_count, st.map_id, dst
    ))
}

/// Tier 2 hard restart trigger: fires only after >= 2 soft resets still leave Xmap stuck >= 65s.
pub fn should_hard_restart(nav: &Navigator, st: &SessionState, now_ms: i64) -> bool {
    nav.is_busy()
        && !st.is_training_map()
        && st.captcha.is_none()
        && nav.reset.reset_count >= 2
        && nav.get_stuck_travel_sec(st.map_id, now_ms) >= HARD_RESTART_STUCK_SEC
}

/// Manual QLTK `reset_xmap` hot command: wipe all Xmap state + penalties + stuck map flags immediately.
pub fn manual_hard_reset(nav: &mut Navigator, st: &mut SessionState, now_ms: i64) {
    nav.cancel();
    nav.penalties.clear();
    nav.same_map_travel_id = None;
    nav.same_map_travel_since_ms = 0;
    nav.last_change_req_ms = 0;
    nav.last_progress_ms = now_ms;
    nav.reset.on_map_loaded();
    st.menu = None;
    st.is_loading_map = false;
    st.reset_point_count = 0;
}

/// Escape right/left edge wall pockets inside Doanh Trại (`53..=62`) after repeated `RESET_POINT`.
pub fn escape_camp_portal_wall(st: &mut SessionState, send_resync: bool, out: &mut Vec<Packet>) {
    let map_w = st.map_grid.as_ref().map(|g| g.pxw()).unwrap_or(1680);
    let away_x = if st.cx > map_w / 2 {
        (st.cx - 96).max(48)
    } else {
        (st.cx + 96).min((map_w - 48).max(48))
    };
    teleport_to_capped(st, away_x, st.cy, false, 64, out);
    if send_resync {
        out.push(tx::finish_load_map());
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

/// Handle "chưa hoàn thành nhiệm vụ / không thể vào / chưa thể đến" map-lock server notice.
pub fn handle_locked_map_notice(
    nav: &mut Navigator,
    survival: &mut crate::bot::survival::SurvivalEngine,
    charm: &mut crate::bot::charm::CharmEngine,
    cur_map: u16,
    cur_task: i32,
    now_ms: i64,
) {
    if matches!(cur_map, 53..=62) {
        return;
    }
    let unlock = cur_task + 1;
    let goal = nav.target_map;
    if goal.map(|m| (42..=44).contains(&m)).unwrap_or(false) {
        charm.abort_on_locked_map(nav, now_ms);
    }
    if let Some(step_to) = nav.current_step_to_map() {
        if Some(step_to) != goal {
            nav.penalize_current_edge(cur_map, now_ms, 60_000);
            survival.mark_map_locked(step_to, unlock.max(crate::bot::daily_db::min_task_for_map(step_to)));
            if let Some(g) = goal {
                if !crate::bot::daily_db::is_map_accessible_for_task(g, cur_task) {
                    survival.mark_map_locked(g, unlock.max(crate::bot::daily_db::min_task_for_map(g)));
                    nav.cancel();
                }
            }
        } else {
            survival.mark_map_locked(step_to, unlock.max(crate::bot::daily_db::min_task_for_map(step_to)));
            nav.cancel();
        }
    } else if let Some(g) = goal {
        survival.mark_map_locked(g, unlock.max(crate::bot::daily_db::min_task_for_map(g)));
        nav.cancel();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_tier_soft_reset_then_hard_restart_and_map_loaded_clears() {
        let mut nav = Navigator::default();
        let mut st = SessionState::default();
        st.map_id = 47;
        st.zone_id = 0;
        st.cx = 80;
        st.cy = 336;
        nav.goto(46, 47);
        nav.same_map_travel_id = Some(47);
        nav.same_map_travel_since_ms = 1_000;
        nav.penalties.insert((47, 46), 99_000);

        let mut out = Vec::new();
        // Before 28s: no soft reset
        assert!(try_soft_reset(&mut nav, &mut st, 20_000, &mut out).is_none());
        // At 30s: tier 1 soft reset clears penalties & switches zone
        let m1 = try_soft_reset(&mut nav, &mut st, 31_000, &mut out).expect("tier 1 reset");
        assert!(m1.contains("cấp 1"));
        assert!(nav.penalties.is_empty());
        assert_eq!(nav.reset.reset_count, 1);
        assert!(out.iter().any(|p| p.cmd == 21));
        assert!(!should_hard_restart(&nav, &st, 70_000));

        // Cooldown respected
        out.clear();
        assert!(try_soft_reset(&mut nav, &mut st, 40_000, &mut out).is_none());

        // After cooldown (55s): tier 2 soft reset nudges away from wall
        let m2 = try_soft_reset(&mut nav, &mut st, 55_000, &mut out).expect("tier 2 reset");
        assert!(m2.contains("cấp 2"));
        assert_eq!(nav.reset.reset_count, 2);
        assert!(out.iter().any(|p| p.cmd == -7));

        // At 67s (>= 65s stuck after 2 soft resets): tier 2 triggers hard restart
        assert!(should_hard_restart(&nav, &st, 68_000));

        // Arriving on a new map clears reset counter
        nav.on_map_loaded(46, 69_000);
        assert_eq!(nav.reset.reset_count, 0);
        assert!(!should_hard_restart(&nav, &st, 69_000));
    }

    #[test]
    fn manual_reset_wipes_target_penalties_and_loading_flag() {
        let mut nav = Navigator::default();
        let mut st = SessionState::default();
        st.map_id = 5;
        st.is_loading_map = true;
        st.reset_point_count = 9;
        nav.goto(47, 5);
        nav.penalties.insert((5, 29), 99_000);
        nav.reset.reset_count = 2;

        manual_hard_reset(&mut nav, &mut st, 50_000);
        assert!(!nav.is_busy());
        assert!(nav.penalties.is_empty());
        assert_eq!(nav.reset.reset_count, 0);
        assert!(!st.is_loading_map);
        assert_eq!(st.reset_point_count, 0);
    }
}
