use std::collections::HashMap;

use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::SessionState;
use crate::text::fold_vi;
use crate::world::graph::{EdgeKind, MapGraph, PortalSide, RouteEdge};
use crate::world::pathfind;
use crate::world::shared::{compute_bounded_step_y, is_air_map, is_offline_map, SharedWorld};

/// Per-session navigation controller mirroring upgraded `MapRouter.cs`:
/// - Tile-grid BFS + bounded hops (<= 96px ground, <= 64px air drop, <= 48px near portal/RP)
/// - Progress-based stall detection + adaptive hard timeout (wide maps never false-timeout)
/// - RESET_POINT settle (350ms) + 3-mode portal probing + zone resync
/// - Zero 30s penalty on DropCoord (Tháp Karin 46->47) or sole outgoing edges
#[derive(Default)]
pub struct Navigator {
    pub target_map: Option<u16>,
    pub route: Vec<RouteEdge>,
    pub step_idx: usize,
    pub step_started_ms: i64,
    pub last_move_ms: i64,
    pub last_change_req_ms: i64,
    pub last_npc_ms: i64,
    pub step_stalls: u8,
    pub replan_count: u8,
    pub portal_probe_mode: u8,
    pub zone_resync_count: u8,
    pub last_zone_resync_ms: i64,
    pub rp_probed: bool,
    pub last_progress_ms: i64,
    pub last_progress_x: i16,
    pub last_progress_y: i16,
    pub drop_nudge_dir: i8,
    pub same_map_travel_id: Option<u16>,
    pub same_map_travel_since_ms: i64,
    pub was_cancelled: bool,
    pub last_active_tick_ms: i64,
    pub penalties: HashMap<(u16, u16), i64>,
    pub reset: crate::world::xmap_reset::XmapResetState,
}

impl Navigator {
    pub fn is_busy(&self) -> bool {
        self.target_map.is_some()
    }

    pub fn get_stuck_travel_sec(&self, cur_map: u16, now_ms: i64) -> i32 {
        if self.is_busy() && self.same_map_travel_id == Some(cur_map) && self.same_map_travel_since_ms > 0 {
            ((now_ms - self.same_map_travel_since_ms).max(0) / 1000) as i32
        } else {
            0
        }
    }

    pub fn current_step_to_map(&self) -> Option<u16> {
        self.route.get(self.step_idx).map(|e| e.to_map)
    }

    pub fn goto(&mut self, goal: u16, cur_map: u16) {
        if cur_map == goal {
            self.cancel();
            return;
        }
        if self.target_map == Some(goal) && !self.route.is_empty() {
            return;
        }
        self.target_map = Some(goal);
        self.route.clear();
        self.step_idx = 0;
        self.step_started_ms = 0;
        self.step_stalls = 0;
        self.replan_count = 0;
        self.portal_probe_mode = 0;
        self.zone_resync_count = 0;
        self.rp_probed = false;
        self.last_progress_ms = 0;
        self.last_change_req_ms = 0;
        self.drop_nudge_dir = 0;
    }

    pub fn cancel(&mut self) {
        self.target_map = None;
        self.route.clear();
        self.step_idx = 0;
        self.step_started_ms = 0;
        self.step_stalls = 0;
        self.replan_count = 0;
        self.portal_probe_mode = 0;
        self.zone_resync_count = 0;
        self.rp_probed = false;
        self.last_progress_ms = 0;
        self.drop_nudge_dir = 0;
        self.was_cancelled = true;
    }

    pub fn on_map_loaded(&mut self, map_id: u16, now_ms: i64) {
        self.reset.on_map_loaded();
        self.last_change_req_ms = 0;
        self.step_stalls = 0;
        self.portal_probe_mode = 0;
        self.zone_resync_count = 0;
        self.rp_probed = false;
        self.last_progress_ms = now_ms;
        self.drop_nudge_dir = 0;
        self.same_map_travel_id = Some(map_id);
        self.same_map_travel_since_ms = if self.is_busy() { now_ms } else { 0 };
        if self.target_map == Some(map_id) {
            self.same_map_travel_since_ms = 0;
            self.cancel();
            return;
        }
        if let Some(edge) = self.route.get(self.step_idx) {
            if edge.to_map == map_id {
                self.step_idx += 1;
                self.step_started_ms = now_ms;
                return;
            }
        }
        self.route.clear();
        self.step_idx = 0;
        self.step_started_ms = now_ms;
    }

    pub fn penalize_current_edge(&mut self, cur_map: u16, now_ms: i64, dur_ms: i64) {
        if let Some(edge) = self.route.get(self.step_idx) {
            if edge.from_map == cur_map && edge.kind != EdgeKind::DropCoord {
                self.penalties.insert((edge.from_map, edge.to_map), now_ms + dur_ms);
            }
        }
        self.route.clear();
        self.step_idx = 0;
        self.step_started_ms = now_ms;
    }

    pub fn tick(
        &mut self,
        st: &mut SessionState,
        graph: &MapGraph,
        world: &SharedWorld,
        now_ms: i64,
    ) -> Vec<Packet> {
        let mut out = Vec::new();
        let goal = match self.target_map {
            Some(g) => g,
            None => return out,
        };
        if st.map_id == goal {
            self.same_map_travel_since_ms = 0;
            self.cancel();
            return out;
        }
        let stale_after_cancel = self.was_cancelled && self.last_active_tick_ms > 0 && now_ms - self.last_active_tick_ms >= 15_000;
        self.was_cancelled = false;
        self.last_active_tick_ms = now_ms;
        if self.same_map_travel_id != Some(st.map_id) || self.same_map_travel_since_ms == 0 || stale_after_cancel {
            self.same_map_travel_id = Some(st.map_id);
            self.same_map_travel_since_ms = now_ms;
        }
        if st.is_loading_map || st.is_die || now_ms - st.map_entered_ms < crate::world::nav_fast::map_load_settle_ms(st, now_ms) {
            return out;
        }
        if st.last_reset_point_ms > 0 && now_ms - st.last_reset_point_ms < 350 {
            return out;
        }

        let need_plan = self.route.is_empty()
            || self.step_idx >= self.route.len()
            || self.route[self.step_idx].from_map != st.map_id;
        if need_plan {
            if let Some(p) = graph.find_path(st.map_id, goal, st.gender, &self.penalties, now_ms) {
                self.route = p;
                self.step_idx = 0;
                self.step_started_ms = now_ms;
                self.step_stalls = 0;
                self.last_progress_ms = now_ms;
                self.last_progress_x = st.cx;
                self.last_progress_y = st.cy;
            } else {
                self.cancel();
                return out;
            }
        }

        let edge = match self.route.get(self.step_idx).cloned() {
            Some(e) => e,
            None => return out,
        };

        if self.last_progress_ms == 0 {
            self.last_progress_ms = now_ms;
            self.last_progress_x = st.cx;
            self.last_progress_y = st.cy;
        } else if (st.cx - self.last_progress_x).abs() + (st.cy - self.last_progress_y).abs() >= 24 {
            self.last_progress_x = st.cx;
            self.last_progress_y = st.cy;
            self.last_progress_ms = now_ms;
        }

        let sole_exit = edge.kind == EdgeKind::DropCoord || graph.outgoing_count(edge.from_map, st.gender) <= 1;

        if st.reset_point_count >= 10 && edge.kind == EdgeKind::Portal {
            st.reset_point_count = 0;
            self.rp_probed = false;
            self.portal_probe_mode = (self.portal_probe_mode + 1) % 4;
            if !sole_exit {
                self.penalties.insert((edge.from_map, edge.to_map), now_ms + 30_000);
                self.route.clear();
                self.step_idx = 0;
                self.replan_count = self.replan_count.saturating_add(1);
                if self.replan_count > 3 {
                    self.cancel();
                }
            }
            return out;
        }
        if st.reset_point_count >= 4 && edge.kind == EdgeKind::Portal && !self.rp_probed {
            self.rp_probed = true;
            self.portal_probe_mode = (self.portal_probe_mode + 1) % 4;
        }

        let map_w = st.map_grid.as_ref().map(|g| g.pxw() as i64).unwrap_or(1200);
        let hard_timeout_ms = ((map_w / 100) * 320 + 8_000).clamp(16_000, 26_000);
        let no_progress = self.last_progress_ms > 0 && now_ms - self.last_progress_ms >= 5_500;
        let hard_timeout = self.step_started_ms > 0 && now_ms - self.step_started_ms >= hard_timeout_ms;

        if no_progress || hard_timeout {
            self.step_stalls = self.step_stalls.saturating_add(1);
            self.step_started_ms = now_ms;
            self.last_progress_ms = now_ms;
            self.last_change_req_ms = 0;

            if edge.kind == EdgeKind::DropCoord {
                // Tháp Karin (46->47) / Thần Điện (45->46): NEVER penalize 30s; pull horizontally toward drop column (tx=100).
                self.drop_nudge_dir = if self.drop_nudge_dir >= 0 { -1 } else { 1 };
                let aim_x = if edge.target_x > 0 { edge.target_x } else { 100 };
                let map_h = st.map_grid.as_ref().map(|g| g.pxh()).unwrap_or(600);
                let nudge_x = if (st.cx - aim_x).abs() > 72 {
                    aim_x
                } else {
                    (aim_x + (self.drop_nudge_dir as i16) * 28).clamp(24, (map_w as i16 - 24).max(24))
                };
                let safe_y = (st.cy - 24).clamp(24, (map_h - 60).max(24));
                teleport_to_capped(st, nudge_x, safe_y, false, 64, &mut out);
                return out;
            }

            if self.step_stalls == 1 && edge.kind == EdgeKind::Portal {
                self.portal_probe_mode = (self.portal_probe_mode + 1) % 4;
                let away_x = if st.cx > 140 { st.cx - 84 } else { st.cx + 84 };
                teleport_to_capped(st, away_x, st.cy, true, 84, &mut out);
                return out;
            }
            if self.step_stalls >= 2 {
                self.portal_probe_mode = (self.portal_probe_mode + 1) % 4;
                if edge.kind == EdgeKind::Portal
                    && !is_offline_map(st.map_id)
                    && self.zone_resync_count < 1
                    && now_ms - self.last_zone_resync_ms >= 15_000
                {
                    self.last_zone_resync_ms = now_ms;
                    self.zone_resync_count += 1;
                    self.step_stalls = 0;
                    let alt = if st.zone_id == 0 { 1 } else { 0 };
                    out.push(tx::request_change_zone(alt));
                    return out;
                }
                if !sole_exit {
                    self.penalties.insert((edge.from_map, edge.to_map), now_ms + 30_000);
                    self.route.clear();
                    self.step_idx = 0;
                    self.replan_count = self.replan_count.saturating_add(1);
                    if self.replan_count > 3 {
                        self.cancel();
                    }
                } else {
                    self.step_stalls = 0;
                }
                return out;
            }
        }

        match edge.kind {
            EdgeKind::Portal => self.step_portal(st, &edge, world, now_ms, &mut out),
            EdgeKind::DropCoord => self.step_drop(st, &edge, now_ms, &mut out),
            EdgeKind::NpcMenu => self.step_npc(st, &edge, now_ms, &mut out),
        }
        out
    }

    fn step_portal(
        &mut self,
        st: &mut SessionState,
        edge: &RouteEdge,
        world: &SharedWorld,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) {
        let dst_name_fold = fold_vi(&world.map_name(edge.to_map));
        let map_w = st.map_grid.as_ref().map(|g| g.pxw()).unwrap_or(1200);

        let mut chosen = None;
        for wp in &st.waypoints {
            if !dst_name_fold.is_empty() && fold_vi(&wp.name).contains(&dst_name_fold) {
                chosen = Some(wp.clone());
                break;
            }
        }
        if chosen.is_none() {
            chosen = match edge.side {
                PortalSide::Left => st.waypoints.iter().min_by_key(|w| w.min_x).cloned(),
                PortalSide::Right => st.waypoints.iter().max_by_key(|w| w.max_x).cloned(),
                PortalSide::Center | PortalSide::Auto => {
                    st.waypoints.iter().find(|w| w.is_enter).or_else(|| st.waypoints.first()).cloned()
                }
            };
        }

        let Some(wp) = chosen else { return };
        let prelim_x = compute_portal_target(
            wp.min_x,
            wp.min_y,
            wp.max_x,
            wp.max_y,
            wp.is_enter,
            wp.is_offline,
            map_w,
            wp.max_y,
            self.portal_probe_mode,
        )
        .0;
        let floor_y = st
            .map_grid
            .as_ref()
            .map(|g| g.find_floor_y(&st.tile_types, prelim_x, wp.max_y))
            .unwrap_or(wp.max_y);
        let (tx, ty) = compute_portal_target(
            wp.min_x,
            wp.min_y,
            wp.max_x,
            wp.max_y,
            wp.is_enter,
            wp.is_offline,
            map_w,
            floor_y,
            self.portal_probe_mode,
        );

        // Land smoothly if spawned high in air on a ground map (pod drop), unless target is overhead (47->46).
        if st.cy <= 24 && ty > 48 && !is_air_map(st.map_id) {
            if now_ms - self.last_move_ms >= 150 {
                self.last_move_ms = now_ms;
                let fy_here = st
                    .map_grid
                    .as_ref()
                    .map(|g| g.find_floor_y(&st.tile_types, st.cx, ty))
                    .unwrap_or(ty);
                teleport_to_capped(st, st.cx, fy_here, false, 96, out);
            }
            return;
        }

        if now_ms - self.last_change_req_ms < 1050 {
            return;
        }

        let inside_before = is_inside_wp(st.cx, st.cy, &wp, st.map_id);
        let aligned = inside_before && (self.portal_probe_mode == 0 || ((st.cx - tx).abs() <= 6 && (st.cy - ty).abs() <= 12));
        if !aligned {
            if now_ms - self.last_move_ms < 155 {
                return;
            }
            self.last_move_ms = now_ms;
            let near_portal = (st.cx - tx).abs() <= 140 && (st.cy - ty).abs() <= 140;
            let hop_cap = if st.reset_point_count >= 2 || near_portal { 48 } else { 96 };
            let moved_done = crate::world::nav_fast::fast_nav_move_to(st, tx, ty, false, hop_cap, now_ms, out);
            if !moved_done {
                return;
            }
        } else {
            let on_air = st
                .map_grid
                .as_ref()
                .map(|g| g.tile_type_at_pixel(&st.tile_types, st.cx, st.cy) == 0)
                .unwrap_or(false);
            out.push(tx::char_move(on_air, st.cx, Some(st.cy)));
            st.cx_send = st.cx;
            st.cy_send = st.cy;
        }

        if is_inside_wp(st.cx, st.cy, &wp, st.map_id) {
            self.last_change_req_ms = now_ms;
            let use_offline = wp.is_offline || is_offline_map(edge.to_map) || st.is_training_map();
            if use_offline {
                out.push(tx::get_map_offline());
            } else {
                out.push(tx::request_change_map());
            }
        }
    }

    fn step_drop(
        &mut self,
        st: &mut SessionState,
        edge: &RouteEdge,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) {
        // Right after beating Thần Mèo Karin on Map 46, cTypePk may stay non-zero briefly; wait up to 2.2s.
        if is_air_map(st.map_id) && st.type_pk != 0 && self.step_started_ms > 0 && now_ms - self.step_started_ms < 2200 {
            return;
        }
        if now_ms - self.last_change_req_ms < 950 {
            return;
        }
        let map_w = st.map_grid.as_ref().map(|g| g.pxw()).unwrap_or(600);
        let map_h = st.map_grid.as_ref().map(|g| g.pxh()).unwrap_or(600);
        let base_x = if edge.target_x > 0 { edge.target_x } else { map_w / 2 };
        let tx = (base_x + (self.drop_nudge_dir as i16) * 28).clamp(24, (map_w - 24).max(24));
        let ty = if is_air_map(st.map_id) && map_h > 48 {
            map_h - 24
        } else {
            edge.target_y.max(24)
        };

        let air = is_air_map(st.map_id);
        let at_drop = is_at_drop_threshold(st.cx, st.cy, tx, ty, map_h, air);
        if !at_drop {
            if now_ms - self.last_move_ms < 140 {
                return;
            }
            self.last_move_ms = now_ms;
            let drop_hop = if st.reset_point_count >= 3 { 30 } else if st.reset_point_count >= 1 { 48 } else { 64 };
            let step_y = if air && (st.cx - tx).abs() > 36 && st.cy < ty - 48 { st.cy } else { ty };
            let arrived = teleport_to_capped(st, tx, step_y, false, drop_hop, out);
            if !arrived && !is_at_drop_threshold(st.cx, st.cy, tx, ty, map_h, air) {
                return;
            }
        } else {
            out.push(tx::char_move(true, st.cx, Some(st.cy)));
            st.cx_send = st.cx;
            st.cy_send = st.cy;
        }

        if is_at_drop_threshold(st.cx, st.cy, tx, ty, map_h, air) {
            self.last_change_req_ms = now_ms;
            // Anti-rollback 3-packet anchor (x,y)->(x,y+1)->(x,y) before -23 on 46->47 drop
            let anchor_y = (st.cy + 1).min((map_h - 1).max(24));
            if anchor_y != st.cy {
                out.push(tx::char_move(true, st.cx, Some(anchor_y)));
                out.push(tx::char_move(true, st.cx, Some(st.cy)));
            }
            out.push(tx::request_change_map());
        }
    }

    fn step_npc(
        &mut self,
        st: &mut SessionState,
        edge: &RouteEdge,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) {
        if let Some(menu) = st.menu.clone() {
            if now_ms - self.last_npc_ms < 450 {
                return;
            }
            self.last_npc_ms = now_ms;
            let mut pick: Option<i8> = None;
            for (idx, opt) in menu.options.iter().enumerate() {
                let fo = fold_vi(opt);
                if edge.menu_hints.iter().any(|h| fo.contains(h)) {
                    pick = Some(idx as i8);
                    break;
                }
            }
            if pick.is_none() && edge.fallback_idx >= 0 && (edge.fallback_idx as usize) < menu.options.len() {
                pick = Some(edge.fallback_idx);
            }
            if let Some(sel) = pick {
                st.menu = None;
                out.push(if menu.use_cmd22 {
                    tx::menu(menu.npc_id as i8, sel, 0)
                } else {
                    tx::confirm_menu(menu.npc_id, sel)
                });
            }
            return;
        }
        if let Some(npc) = st.npcs.iter().find(|n| n.template_id as i16 == edge.npc_id).cloned() {
            if (st.cx - npc.x).abs() > 60 || (st.cy - npc.y).abs() > 60 {
                if now_ms - self.last_move_ms >= 140 {
                    self.last_move_ms = now_ms;
                    teleport_to(st, npc.x, npc.y, true, out);
                }
                return;
            }
            if now_ms - self.last_npc_ms >= 950 {
                self.last_npc_ms = now_ms;
                st.last_opened_npc_id = edge.npc_id;
                out.push(tx::open_menu(edge.npc_id));
            }
        }
    }
}

/// Anti-RESET_POINT bounded movement: tile-grid BFS + bounded hop (<= 96px, <= 48px after RESET_POINT).
pub fn teleport_to(
    st: &mut SessionState,
    dst_x: i16,
    dst_y: i16,
    snap_floor: bool,
    out: &mut Vec<Packet>,
) -> bool {
    let cap = if st.reset_point_count >= 2 { 48 } else { 96 };
    teleport_to_capped(st, dst_x, dst_y, snap_floor, cap, out)
}

pub fn teleport_to_capped(
    st: &mut SessionState,
    dst_x: i16,
    dst_y: i16,
    snap_floor: bool,
    max_hop_px: i16,
    out: &mut Vec<Packet>,
) -> bool {
    let upper = if is_offline_map(st.map_id) { 240 } else { 120 };
    let max_safe_hop: i16 = max_hop_px.clamp(24, upper);
    let max_w = st.map_grid.as_ref().map(|g| (g.pxw() - 2).max(20)).unwrap_or(2000);
    let max_h = st.map_grid.as_ref().map(|g| (g.pxh() - 2).max(20)).unwrap_or(1000);
    let tx = dst_x.clamp(2, max_w);
    let air = is_air_map(st.map_id);
    let ty = if snap_floor && !air {
        st.map_grid
            .as_ref()
            .map(|g| g.find_floor_y(&st.tile_types, tx, dst_y))
            .unwrap_or(dst_y)
            .clamp(2, max_h)
    } else {
        dst_y.clamp(2, max_h)
    };

    let dx = tx - st.cx;
    let dy = ty - st.cy;
    let adx = dx.abs();
    let ady = dy.abs();

    if st.cy > max_h || st.cx > max_w {
        let nx = if st.cx > max_w { (st.cx - max_safe_hop).max(2) } else { st.cx };
        let ny = if st.cy > max_h { (st.cy - max_safe_hop).max(2) } else { st.cy };
        st.cdir = if nx >= st.cx { 1 } else { -1 };
        let y_changed = ny != st.cy;
        st.cx = nx;
        st.cy = ny;
        st.cx_send = nx;
        st.cy_send = ny;
        out.push(tx::char_move(true, nx, if y_changed { Some(ny) } else { None }));
        return false;
    }

    if !air {
        if let Some(grid) = st.map_grid.as_ref() {
            if let Some((bfs_x, bfs_y, bfs_reached)) =
                pathfind::find_next_hop(grid, &st.tile_types, st.cx, st.cy, tx, ty, max_safe_hop)
            {
                if !bfs_reached {
                    let nx = bfs_x
                        .clamp(st.cx.saturating_sub(max_safe_hop), st.cx.saturating_add(max_safe_hop))
                        .clamp(2, max_w);
                    let ny = bfs_y
                        .clamp(st.cy.saturating_sub(max_safe_hop), st.cy.saturating_add(max_safe_hop))
                        .clamp(2, max_h);
                    if (nx - st.cx).abs() > 2 || (ny - st.cy).abs() > 2 {
                        st.cdir = if nx >= st.cx { 1 } else { -1 };
                        let y_changed = ny != st.cy;
                        st.cx = nx;
                        st.cy = ny;
                        st.cx_send = nx;
                        st.cy_send = ny;
                        let on_air = grid.tile_type_at_pixel(&st.tile_types, nx, ny) == 0;
                        out.push(tx::char_move(on_air, nx, if y_changed { Some(ny) } else { None }));
                        return false;
                    }
                }
            } else if adx > max_safe_hop || ady > max_safe_hop {
                let cur_surface_y = grid.find_floor_y(&st.tile_types, st.cx, 24);
                if cur_surface_y > 0 && st.cy > cur_surface_y {
                    // Buried below ground surface: climb purely vertically FIRST before any horizontal step.
                    let ny = (st.cy - max_safe_hop).max(cur_surface_y).clamp(2, max_h);
                    let y_changed = ny != st.cy;
                    st.cy = ny;
                    st.cx_send = st.cx;
                    st.cy_send = ny;
                    out.push(tx::char_move(true, st.cx, if y_changed { Some(ny) } else { None }));
                    return false;
                }
                let nx = (st.cx + dx.clamp(-max_safe_hop, max_safe_hop)).clamp(2, max_w);
                let raw_ny = (st.cy + dy.clamp(-max_safe_hop, max_safe_hop)).clamp(2, max_h);
                let mid_x = (st.cx + nx) / 2;
                let surface_y = grid
                    .find_floor_y(&st.tile_types, nx, 24)
                    .min(grid.find_floor_y(&st.tile_types, mid_x, 24));
                let ny = compute_bounded_step_y(st.cy, raw_ny, surface_y, max_safe_hop, false, air).clamp(2, max_h);
                st.cdir = if nx >= st.cx { 1 } else { -1 };
                let y_changed = ny != st.cy;
                st.cx = nx;
                st.cy = ny;
                st.cx_send = nx;
                st.cy_send = ny;
                let on_air = grid.tile_type_at_pixel(&st.tile_types, nx, ny) == 0;
                out.push(tx::char_move(on_air, nx, if y_changed { Some(ny) } else { None }));
                return false;
            }
        } else if adx > max_safe_hop || ady > max_safe_hop {
            let nx = (st.cx + dx.clamp(-max_safe_hop, max_safe_hop)).clamp(2, max_w);
            let ny = (st.cy + dy.clamp(-max_safe_hop, max_safe_hop)).clamp(2, max_h);
            st.cdir = if nx >= st.cx { 1 } else { -1 };
            let y_changed = ny != st.cy;
            st.cx = nx;
            st.cy = ny;
            st.cx_send = nx;
            st.cy_send = ny;
            out.push(tx::char_move(false, nx, if y_changed { Some(ny) } else { None }));
            return false;
        }
    } else if adx > max_safe_hop || ady > max_safe_hop {
        let nx = (st.cx + dx.clamp(-max_safe_hop, max_safe_hop)).clamp(2, max_w);
        let ny = (st.cy + dy.clamp(-max_safe_hop, max_safe_hop)).clamp(2, max_h);
        st.cdir = if nx >= st.cx { 1 } else { -1 };
        let y_changed = ny != st.cy;
        st.cx = nx;
        st.cy = ny;
        st.cx_send = nx;
        st.cy_send = ny;
        out.push(tx::char_move(true, nx, if y_changed { Some(ny) } else { None }));
        return false;
    }

    let nx = tx.clamp(st.cx.saturating_sub(max_safe_hop), st.cx.saturating_add(max_safe_hop)).clamp(2, max_w);
    let ny = ty.clamp(st.cy.saturating_sub(max_safe_hop), st.cy.saturating_add(max_safe_hop)).clamp(2, max_h);
    let arrived = nx == tx && ny == ty;
    st.cdir = if nx >= st.cx { 1 } else { -1 };
    st.cx = nx;
    st.cy = ny;
    st.cx_send = nx;
    st.cy_send = ny;

    let on_air = air
        || st
            .map_grid
            .as_ref()
            .map(|g| g.tile_type_at_pixel(&st.tile_types, nx, ny) == 0)
            .unwrap_or(false);
    out.push(tx::char_move(on_air, nx, Some(ny)));
    arrived
}

/// Compatibility wrapper for quest/combat/survival callers: enforces bounded safe hops + BFS + 140ms pacing.
pub fn move_toward(
    st: &mut SessionState,
    dst_x: i16,
    dst_y: i16,
    max_step: i16,
    exact: bool,
    now_ms: i64,
    last_move_ms: &mut i64,
    out: &mut Vec<Packet>,
) -> bool {
    let dist = (dst_x - st.cx).abs() + (dst_y - st.cy).abs();
    if dist <= if exact { 4 } else { 36 } {
        return true;
    }
    if st.last_reset_point_ms > 0 && now_ms - st.last_reset_point_ms < 350 {
        return false;
    }
    let air = is_air_map(st.map_id);
    let cur_on_air = !air
        && st.map_grid.as_ref().map(|g| g.tile_type_at_pixel(&st.tile_types, st.cx, st.cy) == 0).unwrap_or(false);
    let dst_floor_y = st
        .map_grid
        .as_ref()
        .map(|g| g.find_floor_y(&st.tile_types, dst_x, dst_y))
        .unwrap_or(dst_y);
    let climbing_air = !air && ((cur_on_air && dst_y <= st.cy) || (dst_y < st.cy - 18 && dst_y < dst_floor_y - 18));
    let min_gap = if climbing_air { crate::bot::combat_helper::AIR_GLIDE_GAP_MS } else if st.reset_point_count >= 2 { 210 } else { 140 };
    if now_ms - *last_move_ms < min_gap {
        return false;
    }
    *last_move_ms = now_ms;
    let upper = if is_offline_map(st.map_id) { 240 } else { 96 };
    let base_cap = max_step.clamp(24, upper);
    let cap = if climbing_air {
        base_cap.min(30)
    } else if st.reset_point_count >= 2 {
        base_cap.min(48)
    } else {
        base_cap
    };
    let arrived = teleport_to_capped(st, dst_x, dst_y, false, cap, out);
    arrived || (!exact && (dst_x - st.cx).abs() + (dst_y - st.cy).abs() <= 36)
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
                // Ground-truth Waypoint.cs:110: offline/house doors land on exact floor/max_y (on_air = 0)
                if (floor_y - max_y).abs() <= 36 {
                    floor_y.clamp(min_y, max_y)
                } else {
                    max_y
                }
            } else if floor_inside {
                // Normal ground portal: stand on floor inside hitbox (on_air = 0)
                floor_y
            } else {
                // Overhead / air portal (e.g. Rừng Karin 47->46): aim vertical midpoint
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

fn is_inside_wp(cx: i16, cy: i16, wp: &crate::state::Waypoint, map_id: u16) -> bool {
    if (map_id == 47 || is_air_map(map_id)) && cy <= wp.min_y + wp.max_y && cx > wp.min_x && cx < wp.max_x {
        return true;
    }
    cx >= wp.min_x && cx <= wp.max_x && cy >= wp.min_y && cy <= wp.max_y
}
