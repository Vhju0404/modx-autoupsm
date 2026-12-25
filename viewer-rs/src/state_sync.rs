//! Bridges live `ViewerModel` snapshots from `nro-swarm.exe` directly into the
//! 1-to-1 Pure Rust NRO v250 `nro-render::RenderPipeline` (`GameState` + `SharedWorld` + `RmsStore`),
//! with smooth motion/attack animation derivation, on-demand `cmd=11`/`cmd=-67` sprite fetching,
//! and interactive NPC menu / bot HUD overlays.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use nro_engine::{mFont, AssetCatalog, RmsStore, FONT_CENTER, FONT_LEFT};
use nro_modkit::{EcoMode, EcoRender, HudPainter};
use nro_render::{ActiveToggleBadges, HudStatusInfo, RenderPipeline, SelfAnimState};
use nro_state::{
    GameState, ItemMapState, MapGrid, MobState, NpcState, OtherCharState, SessionPhase, Waypoint,
};
use nro_world::{ItemTemplateMeta, MobTemplateMeta, NpcTemplateMeta, SharedWorld};

use crate::wire::{ViewerModel, ViewerWire};

pub struct ViewerRenderer {
    pub pipeline: RenderPipeline,
    pub state: GameState,
    pub world: Arc<SharedWorld>,
    pub catalog: AssetCatalog,
    pub rms: RmsStore,
    pub eco: EcoRender,
    pub zoom: i32,
    pub menu_rects: Vec<(i32, i32, i32, i32, usize)>,
    prev_cx: i16,
    prev_cy: i16,
    last_move_ms: i64,
    last_attack_seen_ms: i64,
    last_map_seq: u64,
    last_rms_refresh: Instant,
    last_asset_req: Instant,
    pending_icons: Vec<i32>,
}

pub fn now_unix_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn auto_zoom_for_size(width: i32, height: i32, explicit_zoom: Option<i32>) -> i32 {
    if let Some(z) = explicit_zoom {
        return z.clamp(1, 4);
    }
    if width < 720 || height < 480 {
        1
    } else {
        2
    }
}

pub fn build_rms_store(rms_dir: Option<&Path>, assets_dir: &Path) -> RmsStore {
    let primary = rms_dir
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| {
            assets_dir
                .parent()
                .map(|p| p.join("rms_cache"))
                .unwrap_or_else(|| PathBuf::from("rms_cache"))
        });
    let mut store = RmsStore::in_dir(&primary);
    // Also read-only seed from exe-adjacent `rms_cache`, `%LOCALAPPDATA%\nro-client-rs\rms`, and official DragonBoy250.
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_rms) = exe.parent().map(|p| p.join("rms_cache")) {
            if exe_rms.is_dir() && exe_rms != primary {
                store = store.with_seed_dir(exe_rms);
            }
        }
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
        let nro_rs_rms = local.join("nro-client-rs").join("rms");
        if nro_rs_rms.is_dir() && nro_rs_rms != primary {
            store = store.with_seed_dir(nro_rs_rms);
        }
    }
    if let Some(profile) = std::env::var_os("USERPROFILE").map(PathBuf::from) {
        let team = profile.join("AppData").join("LocalLow").join("Team");
        for sub in ["DragonBoy250", "Dragonboy250", "Dragonboy231"] {
            let cand = team.join(sub);
            if cand.is_dir() {
                store = store.with_seed_dir(cand);
            }
        }
    }
    store
}

impl ViewerRenderer {
    pub fn new(
        width: i32,
        height: i32,
        zoom: i32,
        assets_dir: &Path,
        rms_dir: Option<&Path>,
        initial_eco: &str,
    ) -> Self {
        let z = zoom.clamp(1, 4);
        let catalog = AssetCatalog::from_root(assets_dir, z);
        let world = SharedWorld::load(assets_dir);
        let rms = build_rms_store(rms_dir, assets_dir);

        let mut pipeline = RenderPipeline::new(width.max(240), height.max(160), z);
        pipeline.attach_rms(rms.clone());
        pipeline.show_mod_hud = true;

        let eco_mode = EcoRender::parse(initial_eco, EcoMode::Full);
        let eco = EcoRender::new(eco_mode);

        Self {
            pipeline,
            state: GameState::new(),
            world,
            catalog,
            rms,
            eco,
            zoom: z,
            menu_rects: Vec::new(),
            prev_cx: 0,
            prev_cy: 0,
            last_move_ms: 0,
            last_attack_seen_ms: 0,
            last_map_seq: u64::MAX,
            last_rms_refresh: Instant::now(),
            last_asset_req: Instant::now(),
            pending_icons: Vec::new(),
        }
    }

    pub fn resize(&mut self, width: i32, height: i32) {
        self.pipeline.resize(width.max(240), height.max(160));
    }

    pub fn set_eco_mode(&mut self, mode: EcoMode) {
        self.eco.mode = mode;
    }

    pub fn toggle_mod_hud(&mut self) {
        self.pipeline.show_mod_hud = !self.pipeline.show_mod_hud;
    }

    /// Sync live `ViewerModel` -> `GameState` + `SharedWorld`, render via authentic `RenderPipeline`,
    /// paint interactive NPC menu bar if open, and request any missing mob/icon sprites from `swarm-rs`.
    pub fn sync_and_render(&mut self, model: &mut ViewerModel, wire: Option<&ViewerWire>) {
        let now_ms = now_unix_ms();
        self.menu_rects.clear();

        // Periodically reload newly persisted `NR_part`/`NR_image`/`MobMeta`/`Small` from shared `rms_cache`
        if self.last_rms_refresh.elapsed() >= Duration::from_millis(1200) {
            self.last_rms_refresh = Instant::now();
            self.refresh_rms_if_needed();
        }

        if let Some(eco_str) = model.eco_override.as_deref().filter(|s| !s.is_empty()) {
            self.eco.mode = EcoRender::parse(eco_str, self.eco.mode);
        }

        let Some(f) = model.frame.as_ref() else {
            self.render_waiting_screen(model.connected);
            return;
        };

        if model.eco_override.is_none() && !f.eco_mode.is_empty() {
            self.eco.mode = EcoRender::parse(&f.eco_mode, self.eco.mode);
        }

        // 1. Update SharedWorld static metadata (NPC parts, mob names, item icons)
        if let Ok(mut meta) = self.world.meta.write() {
            for n in &f.npcs {
                meta.npcs.insert(
                    n.id,
                    NpcTemplateMeta {
                        id: n.id,
                        name: n.name.clone(),
                        head: n.head,
                        body: n.body,
                        leg: n.leg,
                        menus: Vec::new(),
                    },
                );
            }
            for m in &f.mobs {
                meta.mobs.entry(m.tpl).or_insert_with(|| MobTemplateMeta {
                    id: m.tpl,
                    mob_type: if m.fly { 4 } else { 0 },
                    name: m.name.clone(),
                    hp: m.max_hp,
                });
            }
            for it in &f.items {
                if it.icon_id >= 0 {
                    meta.item_icons.insert(it.tpl, it.icon_id);
                }
                meta.items.entry(it.tpl).or_insert_with(|| ItemTemplateMeta {
                    id: it.tpl,
                    item_type: 0,
                    gender: 3,
                    name: it.name.clone(),
                    str_require: 0,
                });
            }
        }

        // 2. Sync MapGrid + tile_types + waypoints when map_seq changes
        if self.last_map_seq != model.last_map_seq && model.tmw > 0 && model.tmh > 0 && !model.tiles.is_empty() {
            self.last_map_seq = model.last_map_seq;
            let grid = Arc::new(MapGrid {
                tmw: model.tmw,
                tmh: model.tmh,
                maps: model.tiles.clone(),
            });
            self.state.world.map_grid = Some(grid);
            self.state.world.tile_types = if model.tile_types.len() == model.tiles.len() {
                model.tile_types.clone()
            } else {
                vec![0i32; model.tiles.len()]
            };
            self.state.world.waypoints = model
                .waypoints
                .iter()
                .map(|w| Waypoint {
                    min_x: w.min_x,
                    min_y: w.min_y,
                    max_x: w.max_x,
                    max_y: w.max_y,
                    is_enter: false,
                    is_offline: false,
                    name: w.name.clone(),
                })
                .collect();
            self.pipeline.effects.clear_transient();
        } else if self.state.world.map_grid.is_none() {
            if let Some(cached) = self.world.get_map_grid(f.map_id) {
                self.state.world.tile_types = vec![0i32; cached.maps.len()];
                self.state.world.map_grid = Some(cached);
            }
        }

        // 3. Sync CharState + WorldMapState
        self.state.phase = SessionPhase::InWorld;
        self.state.char.char_id = f.char_id;
        self.state.char.char_name = if f.char_name.is_empty() {
            model.username.clone()
        } else {
            f.char_name.clone()
        };
        self.state.char.gender = f.gender;
        self.state.char.head = f.head;
        self.state.char.body_part = f.body_part;
        self.state.char.leg_part = f.leg_part;
        self.state.char.bag_part = f.bag_id;
        let dx = f.cx as i32 - self.prev_cx as i32;
        let dy = f.cy as i32 - self.prev_cy as i32;
        if dx != 0 || dy != 0 {
            self.last_move_ms = now_ms;
            self.prev_cx = f.cx;
            self.prev_cy = f.cy;
        }
        self.state.char.cx = f.cx;
        self.state.char.cy = f.cy;
        self.state.char.cdir = if f.cdir < 0 { -1 } else { 1 };
        self.state.char.hp = f.hp;
        self.state.char.hp_max = f.hp_max.max(1);
        self.state.char.mp = f.mp;
        self.state.char.mp_max = f.mp_max.max(1);
        self.state.char.power = f.power;
        self.state.char.potential = f.potential;
        self.state.char.xu = f.gold;
        self.state.char.luong = f.gem;
        self.state.char.c_flag = f.c_flag;
        self.state.char.is_die = f.is_die;
        self.state.char.can_auto_play = f.has_tdlt_active;
        self.state.char.total_hits = f.total_hits;
        self.state.ui.task.task_id = f.task_id;
        self.state.ui.task.index = f.task_index;
        self.state.ui.task.name = f.task_title.clone();

        self.state.world.map_id = f.map_id;
        self.state.world.map_name = f.map_name.clone();
        self.state.world.zone_id = f.zone_id;
        self.state.world.tile_id = f.tile_id;
        self.state.world.bg_id = f.bg_id;

        self.state.world.mobs = f
            .mobs
            .iter()
            .map(|m| MobState {
                mob_id: m.id,
                template_id: m.tpl,
                hp: m.hp,
                max_hp: m.max_hp.max(1),
                x: m.x,
                y: m.y,
                x_first: m.x,
                y_first: m.y,
                status: m.status,
                level_boss: if m.is_boss { 1 } else { 0 },
                is_boss: m.is_boss,
                is_die: m.is_die,
            })
            .collect();

        self.state.world.npcs = f
            .npcs
            .iter()
            .map(|n| NpcState {
                template_id: n.id,
                status: n.status,
                x: n.x,
                y: n.y,
                avatar: -1,
            })
            .collect();

        self.state.world.others = f
            .others
            .iter()
            .map(|o| OtherCharState {
                char_id: o.id,
                clan_id: -1,
                name: o.name.clone(),
                gender: o.gender,
                head: o.head,
                body: o.body,
                leg: o.leg,
                bag: o.bag,
                c_dir: 1,
                type_pk: 0,
                c_flag: o.c_flag,
                hp: o.hp,
                max_hp: o.max_hp.max(1),
                x: o.x,
                y: o.y,
                is_die: o.is_die,
                is_invisible: false,
            })
            .collect();

        self.state.world.ground_items = f
            .items
            .iter()
            .map(|it| ItemMapState {
                item_map_id: it.id,
                template_id: it.tpl,
                x: it.x,
                y: it.y,
                player_id: -1,
            })
            .collect();

        // 4. Derive smooth walk/fly/attack animation + beams + floating damage popups
        let moving = now_ms - self.last_move_ms < 260;
        let floor_y = self
            .state
            .world
            .map_grid
            .as_deref()
            .map(|g| g.find_floor_y(&self.state.world.tile_types, f.cx, f.cy))
            .unwrap_or(f.cy);
        let on_air = floor_y > 0 && (f.cy + 14) < floor_y;
        let attacking = f.last_attack_ms > 0 && (f.now_ms - f.last_attack_ms).abs() < 320;
        if f.last_attack_ms > 0 && f.last_attack_ms != self.last_attack_seen_ms {
            self.last_attack_seen_ms = f.last_attack_ms;
            if let Some(tid) = f.target_mob_id {
                if let Some(tm) = f.mobs.iter().find(|m| m.id == tid) {
                    let beam_col = match f.gender {
                        1 => 0x0034_D399,
                        2 => 0x00FB_923C,
                        _ => 0x0038_BDF8,
                    };
                    self.pipeline.effects.push_beam(
                        f.cx as i32,
                        (f.cy as i32) - 18,
                        tm.x as i32,
                        (tm.y as i32) - 16,
                        beam_col,
                        220,
                        now_ms,
                    );
                }
            }
        }
        self.pipeline.self_anim = SelfAnimState {
            is_moving: moving,
            on_air,
            is_flying: on_air && (dy < 0 || moving),
            is_falling: on_air && dy > 2,
            is_jumping: false,
            vx: dx,
            vy: dy,
            attacking_until_ms: if attacking { now_ms + 240 } else { 0 },
            cast_skill_id: None,
            cast_started_ms: if attacking { f.last_attack_ms } else { 0 },
        };
        self.pipeline.target_mob_id = f.target_mob_id;

        for ev in model.pending_dmg.drain(..) {
            if ev.is_kill {
                self.pipeline
                    .effects
                    .push_popup(ev.x, ev.y, format!("-{} K.O!", ev.delta), 0x00FA_CC15, 950, now_ms);
            } else {
                self.pipeline
                    .effects
                    .push_damage_popup(ev.x, ev.y, ev.delta, false, now_ms);
            }
        }

        // 5. Render full authentic NRO v250 frame via `nro-render::RenderPipeline`!
        let status_line = if f.status_text.is_empty() {
            format!("{} · {} hit/p", f.fsm_state, f.hits_per_min)
        } else {
            format!("[{}] {}", f.fsm_state, f.status_text)
        };
        let hud_info = HudStatusInfo {
            lease_owner: f.fsm_state.clone(),
            fps: self.pipeline.current_fps(),
            paused: f.paused,
            toggles: ActiveToggleBadges {
                ak: f.hits_per_min > 0,
                ts: !f.paused,
                tdlt: f.has_tdlt_active,
            },
            status_text: status_line,
        };
        self.pipeline.render(
            &self.state,
            &self.world,
            Some(&self.catalog),
            &self.eco,
            &hud_info,
            now_ms,
        );

        // 6. Optional interactive NPC popup / menu overlay
        if f.popup_text.is_some() || !f.menu_options.is_empty() {
            self.paint_menu_overlay(f.popup_text.as_deref(), &f.menu_options);
        }

        // 7. Drain any missing Mob/Icon sprite requests and forward to `swarm-rs`!
        if let Some(w) = wire {
            if self.last_asset_req.elapsed() >= Duration::from_millis(600) {
                let req_mobs = self.pipeline.entities.mobs.drain_requests(now_ms, 6);
                let req_icons = self.pipeline.small_images.drain_download_requests(now_ms, 8);
                if !req_mobs.is_empty() || !req_icons.is_empty() {
                    self.last_asset_req = Instant::now();
                    for &iid in &req_icons {
                        if !self.pending_icons.contains(&iid) && self.pending_icons.len() < 128 {
                            self.pending_icons.push(iid);
                        }
                    }
                    w.send_req_assets(&req_mobs, &req_icons);
                }
            }
        }
    }

    fn refresh_rms_if_needed(&mut self) {
        if !self.pipeline.entities.parts.is_loaded() {
            let _ = self.pipeline.entities.parts.load_from_rms(&self.rms);
        }
        if self.pipeline.small_images.regions.is_empty() {
            if let Some(nr_image) = self.rms.load("NR_image") {
                let _ = self.pipeline.small_images.read_atlas_table(&nr_image);
            }
        }
        // Let MobSpriteStore retry disk lookup for any newly-downloaded `cmd=11` mob sprites
        self.pipeline.entities.mobs.attach_rms(self.rms.clone());
        // Hot-load any newly-downloaded `cmd=-67` small icons from shared `rms_cache` without restarting viewer
        if !self.pending_icons.is_empty() {
            let z = self.zoom.clamp(1, 4);
            let mut still_pending = Vec::with_capacity(self.pending_icons.len());
            for iid in self.pending_icons.drain(..) {
                let key = format!("{}Small{}", z, iid);
                if let Some(bytes) = self.rms.load(&key) {
                    self.pipeline.small_images.accept_server_image(iid, &bytes, z);
                } else {
                    still_pending.push(iid);
                }
            }
            self.pending_icons = still_pending;
        }
    }

    fn draw_ui_text(&mut self, x: i32, y: i32, align: i32, text: &str, rgb: u32) {
        if text.is_empty() {
            return;
        }
        let mut font = mFont::from_id(3);
        font.color1 = rgb;
        font.color2 = rgb;
        font.draw_string_bd(
            &mut self.pipeline.gfx,
            text,
            x,
            y,
            align,
            0x000A_0F1A,
            Some(&self.catalog),
            &mut self.pipeline.ttf_cache,
        );
    }

    fn render_waiting_screen(&mut self, connected: bool) {
        self.pipeline.gfx.reset();
        let (vw, vh) = self.pipeline.gfx.viewport();
        self.pipeline.gfx.frame.clear(0x000F_172A);
        if vw < 360 {
            let (l1, l2) = if connected {
                ("Đã kết nối QLTK Hub", "Đang chờ dữ liệu bản đồ...")
            } else {
                ("Đang kết nối QLTK Hub", "Full Rust NRO v250 Viewer")
            };
            self.draw_ui_text(vw / 2, vh / 2 - 14, FONT_CENTER, l1, 0x0093_C5FD);
            self.draw_ui_text(vw / 2, vh / 2 + 2, FONT_CENTER, l2, 0x0064_748B);
        } else {
            let msg = if connected {
                "Đã kết nối QLTK Hub — Đang chờ dữ liệu bản đồ từ nro-swarm..."
            } else {
                "Đang kết nối tới QLTK Hub (Full Rust NRO v250 Viewer)..."
            };
            self.draw_ui_text(vw / 2, vh / 2 - 8, FONT_CENTER, msg, 0x0093_C5FD);
        }
    }

    fn paint_menu_overlay(&mut self, popup: Option<&str>, options: &[String]) {
        self.pipeline.gfx.reset();
        let (vw, vh) = self.pipeline.gfx.viewport();
        let z = self.pipeline.gfx.zoom_level.max(1);

        if let Some(txt) = popup.filter(|s| !s.trim().is_empty()) {
            let bw = (vw - 24).min(360).max(160);
            let bx = (vw - bw) / 2;
            let by = (vh - if options.is_empty() { 48 } else { 88 }).max(38);
            self.pipeline.gfx.fill_rect_rgba(bx, by, bw, 32, 0x000B_1220, 225);
            self.pipeline.gfx.set_color(0x00F5_9E0B);
            self.pipeline.gfx.draw_rect(bx, by, bw, 32);
            let short: String = txt.replace('\n', " ").chars().take(68).collect();
            self.draw_ui_text(bx + 8, by + 9, FONT_LEFT, &short, 0x00FE_F3C7);
        }

        if !options.is_empty() {
            let count = options.len().min(6);
            let pad = 6;
            let btn_w = ((vw - pad * (count as i32 + 1)) / count as i32).clamp(52, 118);
            let btn_h = 26;
            let total_w = btn_w * count as i32 + pad * (count as i32 - 1);
            let start_x = (vw - total_w) / 2;
            let by = vh - btn_h - 10;
            for (idx, opt) in options.iter().take(count).enumerate() {
                let bx = start_x + idx as i32 * (btn_w + pad);
                self.pipeline.gfx.fill_rect_rgba(bx, by, btn_w, btn_h, 0x001E_3A8A, 235);
                self.pipeline.gfx.set_color(0x0060_A5FA);
                self.pipeline.gfx.draw_rect(bx, by, btn_w, btn_h);
                let label: String = opt.chars().take(16).collect();
                self.draw_ui_text(bx + btn_w / 2, by + 7, FONT_CENTER, &label, 0x00FF_FFFF);
                // Store hit rect in physical window pixels (for Win32 WM_LBUTTONDOWN)
                self.menu_rects
                    .push((bx * z, by * z, (bx + btn_w) * z, (by + btn_h) * z, idx));
            }
        }
    }

    pub fn screen_to_world(&self, px_x: i32, px_y: i32) -> (i32, i32) {
        let z = self.pipeline.gfx.zoom_level.max(1);
        let vx = px_x / z;
        let vy = px_y / z;
        (vx + self.pipeline.camera.cmx, vy + self.pipeline.camera.cmy)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire::{ViewerItem, ViewerMob, ViewerNpc, ViewerFramePayload};

    #[test]
    fn renders_all_four_eco_modes_via_nro_render_pipeline() {
        let assets = PathBuf::from("../game/assets");
        let tmp_rms = std::env::temp_dir().join(format!("viewer_rms_test_{}", std::process::id()));
        let mut vr = ViewerRenderer::new(480, 300, 1, &assets, Some(&tmp_rms), "full");
        let mut model = ViewerModel::default();
        model.connected = true;
        model.username = "test_acc".into();
        model.tmw = 24;
        model.tmh = 16;
        model.tiles = vec![1u8; 24 * 16];
        model.tile_types = vec![0i32; 24 * 16];
        model.last_map_seq = 1;
        model.frame = Some(ViewerFramePayload {
            map_id: 16,
            map_name: "Làng Plant".into(),
            zone_id: 0,
            tile_id: 1,
            bg_id: 0,
            tmw: 24,
            tmh: 16,
            map_seq: 1,
            char_id: 101,
            char_name: "goku".into(),
            gender: 2,
            head: 6,
            body_part: 16,
            leg_part: 17,
            bag_id: -1,
            cx: 200,
            cy: 240,
            cdir: 1,
            hp: 1200,
            hp_max: 1500,
            mp: 800,
            mp_max: 1000,
            power: 2_500_000,
            fsm_state: "FARM".into(),
            status_text: "Đánh Quỷ địa ngục".into(),
            mobs: vec![ViewerMob {
                id: 1, tpl: 1, name: "Khủng long".into(), x: 260, y: 240,
                hp: 400, max_hp: 500, status: 5, is_boss: false, is_die: false, fly: false,
            }],
            npcs: vec![ViewerNpc {
                id: 0, name: "Ông Gohan".into(), head: 64, body: 14, leg: 15, x: 140, y: 240, status: 0,
            }],
            items: vec![ViewerItem {
                id: 10, tpl: 190, icon_id: 930, name: "Vàng".into(), x: 220, y: 240,
            }],
            ..Default::default()
        });

        for mode in [EcoMode::Full, EcoMode::Lite, EcoMode::Grid, EcoMode::Blackout] {
            model.eco_override = Some(format!("{:?}", mode).to_lowercase());
            vr.sync_and_render(&mut model, None);
            assert_eq!(vr.pipeline.last_rendered_mode(), mode);
            assert_eq!(vr.pipeline.frame().w, 480);
            assert_eq!(vr.pipeline.frame().h, 300);
            assert!(vr.pipeline.frame().pixels.iter().any(|&px| (px & 0x00FF_FFFF) != 0));
        }
        let _ = std::fs::remove_dir_all(&tmp_rms);
    }
}
