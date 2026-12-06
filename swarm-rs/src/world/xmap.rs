use std::collections::HashMap;

use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::SessionState;
use crate::text::fold_vi;
use crate::world::graph::{EdgeKind, MapGraph, PortalSide, RouteEdge};
use crate::world::shared::{compute_safe_step_y, is_air_map, is_offline_map, SharedWorld};

/// Per-session navigation controller mirroring `MapRouter.cs`.
#[derive(Default)]
pub struct Navigator {
    pub target_map: Option<u16>,
    pub route: Vec<RouteEdge>,
    pub step_idx: usize,
    pub step_started_ms: i64,
    pub last_move_ms: i64,
    pub last_change_req_ms: i64,
    pub last_npc_ms: i64,
    pub penalties: HashMap<(u16, u16), i64>,
}

impl Navigator {
    pub fn is_busy(&self) -> bool {
        self.target_map.is_some()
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
        self.last_change_req_ms = 0;
    }

    pub fn cancel(&mut self) {
        self.target_map = None;
        self.route.clear();
        self.step_idx = 0;
        self.step_started_ms = 0;
    }

    pub fn on_map_loaded(&mut self, map_id: u16, now_ms: i64) {
        self.last_change_req_ms = 0;
        if self.target_map == Some(map_id) {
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
            if edge.from_map == cur_map {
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
            self.cancel();
            return out;
        }
        if st.is_loading_map || st.is_die || now_ms - st.map_entered_ms < 900 {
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
            } else {
                self.cancel();
                return out;
            }
        }

        let edge = match self.route.get(self.step_idx).cloned() {
            Some(e) => e,
            None => return out,
        };

        if self.step_started_ms > 0 && now_ms - self.step_started_ms >= 6500 {
            self.penalties.insert((edge.from_map, edge.to_map), now_ms + 30_000);
            self.route.clear();
            self.step_idx = 0;
            self.step_started_ms = now_ms;
            return out;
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
        let max_valid_x = (map_w - 10).max(10);
        let is_left_edge = !wp.is_enter && wp.max_x <= 60;
        let is_right_edge = !wp.is_enter && map_w > 120 && wp.min_x >= map_w - 60;
        let tx = if is_left_edge {
            (wp.max_x - 4).clamp(10, wp.max_x.min(max_valid_x))
        } else if is_right_edge {
            (wp.min_x + 4).clamp(wp.min_x, max_valid_x)
        } else {
            ((wp.min_x + wp.max_x) / 2).clamp(10, max_valid_x)
        };
        let floor_y = st
            .map_grid
            .as_ref()
            .map(|g| g.find_floor_y(&st.tile_types, tx, wp.max_y))
            .unwrap_or(wp.max_y);
        let ty = if !wp.is_enter && (floor_y - wp.max_y).abs() <= 36 {
            floor_y.clamp(wp.min_y, wp.max_y)
        } else {
            wp.max_y
        };

        // Always land on ground first if spawned in the air (e.g. cy=0 pod drop),
        // unless the target portal itself is overhead (e.g. Rừng Karin 47 -> Tháp Karin 46).
        if st.cy <= 24 && ty > 48 && !is_air_map(st.map_id) {
            let fy_here = st.map_grid.as_ref().map(|g| g.find_floor_y(&st.tile_types, st.cx, ty)).unwrap_or(ty);
            move_toward(st, st.cx, fy_here, 240, true, now_ms, &mut self.last_move_ms, out);
            return;
        }

        // Keep step size bounded (<= 48px near edge portals) so server anti-teleport never rejects entry.
        let step_px = if (st.cx - tx).abs() <= 140 { 48 } else { 120 };
        let before_pkts = out.len();
        let arrived = move_toward(st, tx, ty, step_px, true, now_ms, &mut self.last_move_ms, out);
        let moved_now = out.len() > before_pkts;
        let inside = is_inside_wp(st.cx, st.cy, &wp, st.map_id);
        if (arrived || inside) && now_ms - self.last_change_req_ms >= 1300 {
            self.last_change_req_ms = now_ms;
            if !moved_now {
                out.push(tx::char_move(false, st.cx, Some(st.cy)));
                st.cx_send = st.cx;
                st.cy_send = st.cy;
            }
            let use_offline = wp.is_offline
                || is_offline_map(edge.to_map)
                || st.is_training_map();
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
        let map_w = st.map_grid.as_ref().map(|g| g.pxw()).unwrap_or(600);
        let map_h = st.map_grid.as_ref().map(|g| g.pxh()).unwrap_or(600);
        let tx = if edge.target_x > 0 { edge.target_x.clamp(24, (map_w - 24).max(24)) } else { map_w / 2 };
        let ty = if is_air_map(st.map_id) && map_h > 48 { map_h - 24 } else { edge.target_y.max(24) };

        let arrived = move_toward(st, tx, ty, 180, true, now_ms, &mut self.last_move_ms, out);
        if (arrived || (is_air_map(st.map_id) && st.cy >= map_h - 48)) && now_ms - self.last_change_req_ms >= 1300 {
            self.last_change_req_ms = now_ms;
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
            if now_ms - self.last_npc_ms < 600 {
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
            let arrived = move_toward(st, npc.x, npc.y, 180, false, now_ms, &mut self.last_move_ms, out);
            if arrived && now_ms - self.last_npc_ms >= 1100 {
                self.last_npc_ms = now_ms;
                st.last_opened_npc_id = edge.npc_id;
                out.push(tx::open_menu(edge.npc_id));
            }
        }
    }
}

fn is_inside_wp(cx: i16, cy: i16, wp: &crate::state::Waypoint, map_id: u16) -> bool {
    if (map_id == 47 || is_air_map(map_id)) && cy <= wp.min_y + wp.max_y && cx > wp.min_x && cx < wp.max_x {
        return true;
    }
    cx >= wp.min_x && cx <= wp.max_x && cy >= wp.min_y && cy <= wp.max_y
}

/// Bounded movement step mirroring `GameOps.MoveToward` + `ComputeSafeStepY` (Vực maima cliff clear).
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
    let dx = dst_x - st.cx;
    let dy = dst_y - st.cy;
    let dist = dx.abs() + dy.abs();
    if dist <= if exact { 4 } else { 36 } {
        return true;
    }
    if now_ms - *last_move_ms < 140 {
        return false;
    }
    *last_move_ms = now_ms;

    let step = max_step.max(36);
    let (nx, raw_ny, is_final) = if dx.abs() <= step && dy.abs() <= step {
        (dst_x, dst_y, true)
    } else {
        let ratio = (step as f32) / ((dx.abs().max(dy.abs())).max(1) as f32);
        (
            st.cx + ((dx as f32) * ratio) as i16,
            st.cy + ((dy as f32) * ratio) as i16,
            false,
        )
    };

    let surface_y = st
        .map_grid
        .as_ref()
        .map(|g| g.find_floor_y(&st.tile_types, nx, raw_ny))
        .unwrap_or(raw_ny);
    let ny = if is_final && exact {
        raw_ny
    } else {
        compute_safe_step_y(raw_ny, surface_y, is_final && exact, is_air_map(st.map_id))
    };

    st.cdir = if nx >= st.cx { 1 } else { -1 };
    let y_changed = ny != st.cy;
    st.cx = nx;
    st.cy = ny;
    st.cx_send = nx;
    st.cy_send = ny;
    let on_air = st
        .map_grid
        .as_ref()
        .map(|g| g.tile_type_at_pixel(&st.tile_types, nx, ny) == 0)
        .unwrap_or(false);
    out.push(tx::char_move(on_air, nx, if y_changed { Some(ny) } else { None }));
    is_final
}
