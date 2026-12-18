//! Pure Rust 32-bit BGRX software 2D NRO Game Renderer.
//! Renders real NRO `.cpx` map tiles, parallax backgrounds, portals, NPCs, ground items,
//! mobs (with HP bars, target lock reticle, floating damage numbers), character + attack beam,
//! and collects GDI `TextLabel` overlays for crisp Unicode Vietnamese rendering.

use std::time::Instant;

use crate::assets::AssetCache;
pub use crate::fb::FrameBuffer;
use crate::wire::{fmt_num, ViewerFramePayload, ViewerModel};

#[derive(Debug, Clone)]
pub struct TextLabel {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub text: String,
    /// `0x00RRGGBB`
    pub color: u32,
    pub center: bool,
    pub bold: bool,
}

#[derive(Debug, Clone, Default)]
pub struct CameraState {
    pub cam_x: i32,
    pub cam_y: i32,
    pub menu_rects: Vec<(i32, i32, i32, i32, usize)>,
}

pub fn render_viewer(
    fb: &mut FrameBuffer,
    model: &ViewerModel,
    assets: &mut AssetCache,
    cam: &mut CameraState,
) -> Vec<TextLabel> {
    let mut labels = Vec::with_capacity(64);
    cam.menu_rects.clear();
    let w = fb.w as i32;
    let h = fb.h as i32;

    let Some(f) = model.frame.as_ref() else {
        fb.fill_vgradient(0x0010_1828, 0x000A_0F1A);
        let msg = if model.connected {
            "Đã kết nối QLTK Hub — Đang chờ gói bản đồ từ nro-swarm..."
        } else {
            "Đang kết nối tới QLTK Hub (Full Rust Live Viewer)..."
        };
        labels.push(TextLabel {
            x: 12,
            y: h / 2 - 14,
            w: w - 24,
            h: 28,
            text: msg.to_string(),
            color: 0x0093_C5FD,
            center: true,
            bold: true,
        });
        return labels;
    };

    let eco = model
        .eco_override
        .as_deref()
        .filter(|s| !s.is_empty())
        .unwrap_or(f.eco_mode.as_str());

    // Ultra-light Blackout eco mode
    if eco.eq_ignore_ascii_case("blackout") {
        fb.clear(0x0006_0911);
        draw_hud(fb, f, &model.username, eco, &mut labels);
        return labels;
    }

    let world_w = (model.tmw as i32 * 24).max(w);
    let world_h = (model.tmh as i32 * 24).max(h);
    let target_cam_x = (f.cx as i32 - w / 2).clamp(0, (world_w - w).max(0));
    let target_cam_y = (f.cy as i32 - h * 58 / 100).clamp(0, (world_h - h).max(0));
    cam.cam_x = target_cam_x;
    cam.cam_y = target_cam_y;

    let is_grid_eco = eco.eq_ignore_ascii_case("grid");
    if is_grid_eco {
        fb.clear(0x000F_172A);
        // Subtle 24px grid lines
        let gx0 = -(cam.cam_x % 24);
        let mut gx = gx0;
        while gx < w {
            fb.fill_rect(gx, 0, 1, h, 0x001B_273D);
            gx += 24;
        }
        let gy0 = -(cam.cam_y % 24);
        let mut gy = gy0;
        while gy < h {
            fb.fill_rect(0, gy, w, 1, 0x001B_273D);
            gy += 24;
        }
    } else {
        // 1. Sky gradient + real NRO parallax background layers
        let layers = assets.get_bg_layers(f.bg_id);
        let (sky_top, sky_bot) = if let Some(first) = layers.first() {
            let t = rgba_u32_to_rgb(first.top_color, 0x003A_88B8);
            let b = rgba_u32_to_rgb(first.bottom_color, 0x007A_C9E8);
            (t, b)
        } else {
            (0x0022_5E87, 0x006A_BBD6)
        };
        fb.fill_vgradient(sky_top, sky_bot);

        for (idx, layer) in layers.iter().enumerate() {
            if layer.w == 0 || layer.h == 0 {
                continue;
            }
            let parallax = match idx {
                0 => 6,
                1 => 4,
                2 => 3,
                _ => 2,
            };
            let lw = layer.w as i32;
            let lh = layer.h as i32;
            let scroll_x = -((cam.cam_x / parallax).rem_euclid(lw));
            let base_y = (h - lh - (3usize.saturating_sub(idx) as i32 * 26)).max(0);
            let mut x = scroll_x;
            while x < w {
                fb.blit_rgba(layer, x, base_y, false);
                x += lw;
            }
        }
    }

    // 2. Map Tiles (real NRO 24x24 .cpx tiles in normal mode, sleek ground blocks in grid mode)
    if model.tmw > 0 && model.tmh > 0 && model.tiles.len() >= (model.tmw as usize * model.tmh as usize) {
        let tmw = model.tmw as i32;
        let tmh = model.tmh as i32;
        let c0 = (cam.cam_x / 24).max(0);
        let c1 = ((cam.cam_x + w) / 24 + 1).min(tmw);
        let r0 = (cam.cam_y / 24).max(0);
        let r1 = ((cam.cam_y + h) / 24 + 1).min(tmh);
        if is_grid_eco {
            for r in r0..r1 {
                let sy = r * 24 - cam.cam_y;
                for c in c0..c1 {
                    let tv = model.tiles[(r * tmw + c) as usize];
                    if tv != 0 {
                        let sx = c * 24 - cam.cam_x;
                        fb.fill_rect(sx + 1, sy + 1, 22, 22, 0x001E_3A5F);
                        fb.draw_rect_outline(sx, sy, 24, 24, 0x0038_BDF8);
                    }
                }
            }
        } else {
            let tileset = assets.get_tileset(f.tile_id);
            for r in r0..r1 {
                let sy = r * 24 - cam.cam_y;
                for c in c0..c1 {
                    let tv = model.tiles[(r * tmw + c) as usize];
                    if tv == 0 {
                        continue;
                    }
                    let sx = c * 24 - cam.cam_x;
                    if let Some(img) = tileset.get(&tv) {
                        fb.blit_rgba(img, sx, sy, false);
                    } else {
                        // Graceful synthesized earth/grass fallback if a tile asset is missing
                        let is_top = r > 0 && model.tiles[((r - 1) * tmw + c) as usize] == 0;
                        fb.fill_rect(sx, sy, 24, 24, 0x0078_4D2A);
                        if is_top {
                            fb.fill_rect(sx, sy, 24, 5, 0x003B_A54B);
                        }
                    }
                }
            }
        }
    }

    // 3. Waypoints / Portals
    for wp in &model.waypoints {
        let sx = ((wp.min_x as i32 + wp.max_x as i32) / 2) - cam.cam_x;
        let sy = wp.max_y as i32 - cam.cam_y;
        if sx < -40 || sx > w + 40 {
            continue;
        }
        fb.blend_rect(sx - 10, sy - 44, 20, 44, 0x0038_BDF8, 120);
        fb.draw_rect_outline(sx - 10, sy - 44, 20, 44, 0x007D_D3FC);
        if !wp.name.is_empty() {
            labels.push(TextLabel {
                x: sx - 52,
                y: sy - 58,
                w: 104,
                h: 14,
                text: wp.name.clone(),
                color: 0x007D_D3FC,
                center: true,
                bold: false,
            });
        }
    }

    // 4. NPCs
    for npc in &f.npcs {
        let sx = npc.x as i32 - cam.cam_x;
        let sy = npc.y as i32 - cam.cam_y;
        if sx < -40 || sx > w + 40 || sy < -40 || sy > h + 40 {
            continue;
        }
        fb.fill_circle(sx, sy - 2, 10, 0x0000_0000, 95);
        fb.fill_rect(sx - 8, sy - 24, 16, 20, 0x00D9_7706);
        fb.draw_rect_outline(sx - 8, sy - 24, 16, 20, 0x00FD_E68A);
        fb.fill_circle(sx, sy - 30, 7, 0x00FD_BA74, 255);
        labels.push(TextLabel {
            x: sx - 55,
            y: sy - 50,
            w: 110,
            h: 14,
            text: npc.name.clone(),
            color: 0x00FE_F08A,
            center: true,
            bold: true,
        });
    }

    // 5. Ground Loot Items
    for it in &f.items {
        let sx = it.x as i32 - cam.cam_x;
        let sy = it.y as i32 - cam.cam_y;
        if sx < -20 || sx > w + 20 || sy < -20 || sy > h + 20 {
            continue;
        }
        fb.fill_circle(sx, sy - 6, 7, 0x00FA_CC15, 110);
        fb.fill_rect(sx - 4, sy - 10, 8, 8, 0x00FB_BF24);
        fb.draw_rect_outline(sx - 4, sy - 10, 8, 8, 0x00FF_FFFF);
        if !it.name.is_empty() {
            labels.push(TextLabel {
                x: sx - 45,
                y: sy - 24,
                w: 90,
                h: 13,
                text: it.name.clone(),
                color: 0x00FD_E047,
                center: true,
                bold: false,
            });
        }
    }

    // 6. Mobs
    let mut locked_mob_pos: Option<(i32, i32)> = None;
    for m in &f.mobs {
        let sx = m.x as i32 - cam.cam_x;
        let sy = m.y as i32 - cam.cam_y;
        if sx < -50 || sx > w + 50 || sy < -50 || sy > h + 50 {
            continue;
        }
        let alive = !m.is_die && m.status != 0 && m.status != 1 && m.hp > 0;
        let is_target = f.target_mob_id == Some(m.id);
        if is_target {
            locked_mob_pos = Some((sx, sy - 14));
        }

        if !alive {
            fb.fill_rect(sx - 9, sy - 5, 18, 5, 0x0047_5569);
            continue;
        }

        // Shadow
        fb.fill_circle(sx, sy - 1, 10, 0x0000_0000, 90);
        let body_col = if m.is_boss {
            0x00C0_26D3
        } else if m.fly {
            0x000E_A5E9
        } else {
            0x00EF_4444
        };
        let border_col = if is_target { 0x00FA_CC15 } else { 0x001E_293B };
        if m.fly {
            // Winged flying mob
            fb.fill_rect(sx - 15, sy - 22, 30, 6, 0x007D_D3FC);
            fb.fill_circle(sx, sy - 16, 10, body_col, 255);
        } else {
            fb.fill_rect(sx - 11, sy - 22, 22, 20, body_col);
            fb.draw_rect_outline(sx - 11, sy - 22, 22, 20, border_col);
            // Eyes
            fb.fill_rect(sx - 5, sy - 17, 3, 3, 0x00FF_FFFF);
            fb.fill_rect(sx + 2, sy - 17, 3, 3, 0x00FF_FFFF);
        }

        // Target reticle
        if is_target {
            fb.draw_rect_outline(sx - 15, sy - 28, 30, 30, 0x00FA_CC15);
        }

        // Live HP bar above mob
        let bw = if m.is_boss { 46 } else { 32 };
        let bx = sx - bw / 2;
        let by = sy - 33;
        fb.fill_rect(bx, by, bw, 5, 0x001E_293B);
        let pct = if m.max_hp > 0 {
            ((m.hp.max(0) as f64) / (m.max_hp as f64)).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let fill_w = ((bw - 2) as f64 * pct).round() as i32;
        let hp_col = if pct > 0.5 {
            0x0022_C55E
        } else if pct > 0.25 {
            0x00FA_CC15
        } else {
            0x00EF_4444
        };
        if fill_w > 0 {
            fb.fill_rect(bx + 1, by + 1, fill_w, 3, hp_col);
        }

        let mob_lbl = if m.is_boss {
            format!("★ {} ({})", m.name, fmt_num(m.hp))
        } else {
            format!("{} {}", m.name, fmt_num(m.hp))
        };
        labels.push(TextLabel {
            x: sx - 55,
            y: by - 14,
            w: 110,
            h: 13,
            text: mob_lbl,
            color: if is_target { 0x00FD_E047 } else { 0x00F8_FAFC },
            center: true,
            bold: m.is_boss || is_target,
        });
    }

    // 7. Other Players
    for o in &f.others {
        let sx = o.x as i32 - cam.cam_x;
        let sy = o.y as i32 - cam.cam_y;
        if sx < -40 || sx > w + 40 || sy < -40 || sy > h + 40 {
            continue;
        }
        let col = match o.gender {
            0 => 0x00FB_923C,
            1 => 0x004A_DE80,
            _ => 0x0060_A5FA,
        };
        fb.fill_rect(sx - 6, sy - 22, 12, 20, col);
        fb.draw_rect_outline(sx - 6, sy - 22, 12, 20, 0x000F_172A);
        if o.c_flag > 0 {
            let fcol = if o.c_flag == 8 { 0x0011_1827 } else { 0x00F4_3F5E };
            fb.fill_rect(sx + 7, sy - 26, 6, 8, fcol);
        }
        labels.push(TextLabel {
            x: sx - 48,
            y: sy - 38,
            w: 96,
            h: 13,
            text: o.name.clone(),
            color: 0x00CB_D5E1,
            center: true,
            bold: false,
        });
    }

    // 8. My Character + Attack Beam
    let my_sx = f.cx as i32 - cam.cam_x;
    let my_sy = f.cy as i32 - cam.cam_y;
    let attacking = f.last_attack_ms > 0 && (f.now_ms - f.last_attack_ms).abs() < 420;
    if attacking {
        if let Some((tx, ty)) = locked_mob_pos {
            let beam_col = match f.gender {
                0 => 0x0038_BDF8, // Kamehameha cyan
                1 => 0x00FD_E047, // Masenko gold
                _ => 0x00F4_72B6, // Antomic magenta
            };
            fb.draw_line(my_sx, my_sy - 16, tx, ty, beam_col, 5);
            fb.draw_line(my_sx, my_sy - 16, tx, ty, 0x00FF_FFFF, 2);
            fb.fill_circle(tx, ty, 11, beam_col, 150);
        }
    }

    // Character body & real NRO race head icon
    fb.fill_circle(my_sx, my_sy - 1, 10, 0x0000_0000, 110);
    let gi_col = if f.is_die {
        0x0064_748B
    } else {
        match f.gender {
            0 => 0x00F9_7316, // Trái Đất orange gi
            1 => 0x007E_22CE, // Namec purple gi
            _ => 0x0025_63EB, // Xayda Saiyan armor
        }
    };
    fb.fill_rect(my_sx - 8, my_sy - 20, 16, 18, gi_col);
    fb.draw_rect_outline(my_sx - 8, my_sy - 20, 16, 18, 0x00FF_FFFF);
    let head_idx = (f.gender.clamp(0, 2)) as usize;
    if let Some(head) = assets.heads[head_idx].as_ref() {
        let hx = my_sx - (head.w as i32) / 2;
        let hy = my_sy - 20 - (head.h as i32) + 4;
        fb.blit_rgba(head, hx, hy, f.cdir < 0);
    } else {
        fb.fill_circle(my_sx, my_sy - 26, 7, 0x00FD_BA74, 255);
    }

    // Character Name + Flag badge
    let name_display = if f.char_name.is_empty() {
        model.username.clone()
    } else {
        f.char_name.clone()
    };
    let flag_tag = if f.c_flag == 8 {
        " [Cờ Đen]"
    } else if f.c_flag > 0 {
        " [Cờ]"
    } else {
        ""
    };
    labels.push(TextLabel {
        x: my_sx - 75,
        y: my_sy - 54,
        w: 150,
        h: 14,
        text: format!("{}{}", name_display, flag_tag),
        color: 0x004A_DE80,
        center: true,
        bold: true,
    });

    // 9. Floating Damage Popups
    let now = Instant::now();
    for d in &model.dmg_floats {
        let age_ms = now.duration_since(d.created_at).as_millis() as i32;
        let lift = (age_ms * 26) / 950;
        let sx = d.x as i32 - cam.cam_x;
        let sy = d.y as i32 - cam.cam_y - lift;
        labels.push(TextLabel {
            x: sx - 40,
            y: sy,
            w: 80,
            h: 15,
            text: d.text.clone(),
            color: d.color,
            center: true,
            bold: true,
        });
    }

    // 10. HUD Overlay + Menu Overlay
    draw_hud(fb, f, &model.username, eco, &mut labels);
    draw_menu_overlay(fb, f, cam, &mut labels);

    labels
}

fn draw_hud(
    fb: &mut FrameBuffer,
    f: &ViewerFramePayload,
    username: &str,
    eco: &str,
    labels: &mut Vec<TextLabel>,
) {
    let w = fb.w as i32;
    let h = fb.h as i32;
    let hud_w = (w - 16).min(365).max(200);
    let hud_h = 96;
    fb.blend_rect(8, 6, hud_w, hud_h, 0x000B_1220, 200);
    fb.draw_rect_outline(8, 6, hud_w, hud_h, 0x0038_BDF8);

    // HP Bar
    let hp_pct = if f.hp_max > 0 {
        ((f.hp.max(0) as f64) / (f.hp_max as f64)).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let bar_w = (hud_w - 16) / 2 - 4;
    fb.fill_rect(14, 12, bar_w, 12, 0x0033_1418);
    fb.fill_rect(14, 12, (bar_w as f64 * hp_pct) as i32, 12, 0x00DC_2626);
    labels.push(TextLabel {
        x: 16,
        y: 11,
        w: bar_w - 4,
        h: 13,
        text: format!("HP {}/{}", fmt_num(f.hp), fmt_num(f.hp_max)),
        color: 0x00FF_FFFF,
        center: false,
        bold: true,
    });

    // MP Bar
    let mp_pct = if f.mp_max > 0 {
        ((f.mp.max(0) as f64) / (f.mp_max as f64)).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let mp_x = 14 + bar_w + 8;
    fb.fill_rect(mp_x, 12, bar_w, 12, 0x0012_253E);
    fb.fill_rect(mp_x, 12, (bar_w as f64 * mp_pct) as i32, 12, 0x0025_63EB);
    labels.push(TextLabel {
        x: mp_x + 2,
        y: 11,
        w: bar_w - 4,
        h: 13,
        text: format!("KI {}/{}", fmt_num(f.mp), fmt_num(f.mp_max)),
        color: 0x00FF_FFFF,
        center: false,
        bold: true,
    });

    let map_title = if f.map_name.is_empty() {
        format!("Map #{}", f.map_id)
    } else {
        f.map_name.clone()
    };
    labels.push(TextLabel {
        x: 14,
        y: 28,
        w: hud_w - 12,
        h: 14,
        text: format!(
            "{} [M{} K{}] ({},{}) · {}",
            map_title, f.map_id, f.zone_id, f.cx, f.cy, username
        ),
        color: 0x007D_D3FC,
        center: false,
        bold: true,
    });

    labels.push(TextLabel {
        x: 14,
        y: 44,
        w: hud_w - 12,
        h: 14,
        text: format!(
            "SM: {} | TN: {} | Vàng: {} | Đòn/p: {} ({})",
            fmt_num(f.power),
            fmt_num(f.potential),
            fmt_num(f.gold),
            f.hits_per_min,
            f.total_hits
        ),
        color: 0x00FE_F08A,
        center: false,
        bold: false,
    });

    let task_lbl = if f.task_title.is_empty() {
        format!("NV #{}.{}", f.task_id, f.task_index)
    } else {
        format!("NV #{}.{}: {}", f.task_id, f.task_index, f.task_title)
    };
    labels.push(TextLabel {
        x: 14,
        y: 60,
        w: hud_w - 12,
        h: 14,
        text: task_lbl,
        color: 0x00E2_E8F0,
        center: false,
        bold: false,
    });

    let state_tag = if f.paused { "TẠM DỪNG" } else { &f.fsm_state };
    let tdlt_tag = if f.has_tdlt_active {
        format!(" · TĐLT {}p", f.tdlt_minutes)
    } else {
        String::new()
    };
    labels.push(TextLabel {
        x: 14,
        y: 77,
        w: hud_w - 12,
        h: 14,
        text: format!("[{}]{} · {}", state_tag, tdlt_tag, f.status_text),
        color: if f.paused { 0x00FB_923C } else { 0x004A_DE80 },
        center: false,
        bold: true,
    });

    // Popup banner if any
    if let Some(pop) = f.popup_text.as_ref().filter(|s| !s.trim().is_empty()) {
        let pw = (w - 40).min(360);
        let px = (w - pw) / 2;
        fb.blend_rect(px, h - 52, pw, 22, 0x0078_350F, 220);
        fb.draw_rect_outline(px, h - 52, pw, 22, 0x00FB_BF24);
        labels.push(TextLabel {
            x: px + 6,
            y: h - 48,
            w: pw - 12,
            h: 15,
            text: pop.clone(),
            color: 0x00FE_F3C7,
            center: true,
            bold: true,
        });
    }

    // Bottom status/hotkey bar
    fb.blend_rect(0, h - 20, w, 20, 0x000B_1220, 210);
    labels.push(TextLabel {
        x: 8,
        y: h - 18,
        w: w - 16,
        h: 15,
        text: format!(
            "MOD X Full Rust Viewer [Eco: {}] · Click: Di chuyển/NPC · [P] Dừng/Chạy · [E] Ẩn/Hiện Map · [F] Cờ Đen",
            eco
        ),
        color: 0x0094_A3B8,
        center: false,
        bold: false,
    });
}

fn draw_menu_overlay(
    fb: &mut FrameBuffer,
    f: &ViewerFramePayload,
    cam: &mut CameraState,
    labels: &mut Vec<TextLabel>,
) {
    if f.menu_options.is_empty() {
        return;
    }
    let w = fb.w as i32;
    let h = fb.h as i32;
    let mw = 210.min(w - 24);
    let item_h = 22;
    let total_h = (f.menu_options.len() as i32 * item_h + 26).min(h - 120);
    let mx = w - mw - 12;
    let my = (h - total_h - 28).max(106);

    fb.blend_rect(mx, my, mw, total_h, 0x000F_172A, 225);
    fb.draw_rect_outline(mx, my, mw, total_h, 0x00FA_CC15);
    labels.push(TextLabel {
        x: mx + 6,
        y: my + 4,
        w: mw - 12,
        h: 14,
        text: format!("Menu NPC #{} (Bấm hoặc 1-9)", f.menu_npc_id),
        color: 0x00FD_E047,
        center: true,
        bold: true,
    });

    for (idx, opt) in f.menu_options.iter().enumerate() {
        let ry = my + 22 + idx as i32 * item_h;
        if ry + item_h > my + total_h {
            break;
        }
        fb.fill_rect(mx + 6, ry, mw - 12, item_h - 3, 0x001E_293B);
        fb.draw_rect_outline(mx + 6, ry, mw - 12, item_h - 3, 0x0047_5569);
        cam.menu_rects.push((mx + 6, ry, mw - 12, item_h - 3, idx));
        labels.push(TextLabel {
            x: mx + 10,
            y: ry + 2,
            w: mw - 20,
            h: 15,
            text: format!("{}. {}", idx + 1, opt),
            color: 0x00F8_FAFC,
            center: false,
            bold: false,
        });
    }
}

fn rgba_u32_to_rgb(c: u32, fallback: u32) -> u32 {
    if c == 0 {
        return fallback;
    }
    let r = c & 0xFF;
    let g = (c >> 8) & 0xFF;
    let b = (c >> 16) & 0xFF;
    (r << 16) | (g << 8) | b
}
