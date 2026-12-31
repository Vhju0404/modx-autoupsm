//! In-world MOD X HUD overlay painter & visual coordinate/menu sync for `nro-client.exe`.

use std::cell::RefCell;

use cs_rt::{CsArr, CsObj, CsRef, CsStr, FromCsObj};
use nro_game::gen::{mResources, Char, ChatPopup, GameCanvas, GameScr, LoginScr, Menu, Mob, MsgDlg, PKFlag, ServerListScreen};
use nro_game::platform::{
    mFont, mGraphics, set_eco_mode, set_mask_credentials, GameConfig, GameViewport, SettingsStore,
};
use nro_swarm::bot::fsm::BotFsm;
use nro_swarm::bot::profile::FarmProfile;
use nro_swarm::proto::codec::Reader;
use nro_swarm::relay::RelaySyncFrame;
use nro_swarm::state::SessionState;

#[derive(Default, Clone)]
pub struct HudOverlayState {
    pub show: bool,
    pub stt_tag: String,
    pub is_windt: bool,
    pub line1: String,
    pub line2: String,
    pub line3: String,
}

thread_local! {
    static HUD_OVERLAY: RefCell<HudOverlayState> = const { RefCell::new(HudOverlayState {
        show: true,
        stt_tag: String::new(),
        is_windt: false,
        line1: String::new(),
        line2: String::new(),
        line3: String::new(),
    }) };
}

pub fn extract_stt_tag_from_title(title: &str) -> String {
    let digits: String = title.trim_start().chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        String::new()
    } else {
        format!("#{}", digits)
    }
}

pub fn set_hud_window_meta(title: &str) {
    let tag = extract_stt_tag_from_title(title);
    let is_windt = title.contains("WinDT");
    HUD_OVERLAY.with(|h| {
        let mut b = h.borrow_mut();
        b.stt_tag = tag;
        b.is_windt = is_windt;
    });
}

pub fn reset_hud_overlay() {
    HUD_OVERLAY.with(|h| {
        let mut b = h.borrow_mut();
        b.show = true;
        b.line1.clear();
        b.line2.clear();
        b.line3.clear();
    });
}

pub fn set_hud_overlay(show: bool, line1: String, line2: String, line3: String) {
    HUD_OVERLAY.with(|h| {
        let mut b = h.borrow_mut();
        b.show = show;
        if show {
            b.line1 = line1;
            b.line2 = line2;
            b.line3 = line3;
        }
    });
}

/// 5×7 bold bitmap glyphs for digits `0..=9` so the STT badge remains razor-sharp even when
/// a `480×320` logical canvas is downscaled to tiny `180×120` multi-tab windows.
pub(crate) fn digit_bitmap(ch: char) -> Option<[u8; 7]> {
    Some(match ch {
        '0' => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
        '1' => [0b00100, 0b01100, 0b10100, 0b00100, 0b00100, 0b00100, 0b11111],
        '2' => [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
        '3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        '6' => [0b01110, 0b10000, 0b11110, 0b10001, 0b10001, 0b10001, 0b01110],
        '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110],
        _ => return None,
    })
}

fn draw_stt_badge(g: &CsRef<mGraphics>, stt_tag: &str, is_windt: bool, lw: i32, box_x: i32, has_hud_box: bool) {
    let digits: Vec<char> = stt_tag.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return;
    }
    let cell = if !has_hud_box {
        if digits.len() <= 3 { 5 } else { 4 }
    } else if digits.len() <= 3 {
        4
    } else {
        3
    };
    let gw = 5 * cell;
    let gh = 7 * cell;
    let gap = cell;
    let pad_x = (cell * 2).max(6);
    let pad_y = cell.max(4);
    let text_w = (digits.len() as i32) * gw + ((digits.len() as i32 - 1).max(0)) * gap;
    let pill_w = text_w + pad_x * 2;
    let pill_h = gh + pad_y * 2;
    let pill_x = if has_hud_box {
        let gap_left = 152i32.min((box_x - pill_w - 4).max(4));
        let gap_w = (box_x - 4 - gap_left).max(pill_w);
        (gap_left + (gap_w - pill_w) / 2).clamp(4, (lw - pill_w - 4).max(4))
    } else {
        ((lw - pill_w) / 2).max(4)
    };
    let pill_y = if has_hud_box { 3i32 } else { 6i32 };

    // Up Zin (Tab 1) = Xanh dương/lá nổi bật · Up Win (Win DT) = Vàng gold
    let (bg_col, bd_col, fg_col) = if is_windt {
        (0x1C1507, 0xF59E0B, 0xFDE047)
    } else {
        (0x071626, 0x38BDF8, 0x4ADE80)
    };

    mGraphics::reset(g);
    mGraphics::fillRect_color(g, pill_x, pill_y, pill_w, pill_h, bg_col, 245);
    mGraphics::setColor(g, bd_col);
    mGraphics::drawRect(g, pill_x, pill_y, pill_w, pill_h);
    mGraphics::drawRect(g, pill_x + 1, pill_y + 1, (pill_w - 2).max(1), (pill_h - 2).max(1));

    let start_x = pill_x + pad_x;
    let start_y = pill_y + pad_y;
    for (di, &ch) in digits.iter().enumerate() {
        let Some(rows) = digit_bitmap(ch) else { continue };
        let ox = start_x + (di as i32) * (gw + gap);
        // Subtle 2px drop-shadow for crisp contrast
        mGraphics::setColor(g, 0x000000);
        for (ry, &bits) in rows.iter().enumerate() {
            for cx in 0..5 {
                if (bits & (1 << (4 - cx))) != 0 {
                    mGraphics::fillRect(g, ox + cx * cell + 2, start_y + (ry as i32) * cell + 2, cell, cell);
                }
            }
        }
        // High-contrast foreground digits (Green/Cyan for Up Zin · Gold for Win DT)
        mGraphics::setColor(g, fg_col);
        for (ry, &bits) in rows.iter().enumerate() {
            for cx in 0..5 {
                if (bits & (1 << (4 - cx))) != 0 {
                    mGraphics::fillRect(g, ox + cx * cell, start_y + (ry as i32) * cell, cell, cell);
                }
            }
        }
    }
}

pub fn paint_upsm_hud_overlay(g: CsRef<mGraphics>) {
    HUD_OVERLAY.with(|h| {
        let b = h.borrow();
        let lw = GameViewport::get_LogicalWidth();
        let box_w = 186i32.min((lw - 118).max(120));
        let box_x = (lw - box_w - 6).max(4);
        let box_y = 4i32;
        let box_h = 38i32;
        let has_hud_box = b.show && !b.line1.is_empty();

        // Crisp giant block-pixel STT badge (1, 12, 199...) drawn BOTH on Login/Loading screen AND in-world
        if !b.stt_tag.is_empty() {
            draw_stt_badge(&g, &b.stt_tag, b.is_windt, lw, box_x, has_hud_box);
        }

        if !has_hud_box {
            mGraphics::reset(&g);
            return;
        }
        mGraphics::reset(&g);
        mGraphics::fillRect_color(&g, box_x, box_y, box_w, box_h, if b.is_windt { 0x161106 } else { 0x090F1E }, 225);
        mGraphics::setColor(&g, if b.is_windt { 0xF59E0B } else { 0x38BDF8 });
        mGraphics::drawRect(&g, box_x, box_y, box_w, box_h);

        mGraphics::setClip(&g, box_x + 3, box_y + 2, box_w - 6, box_h - 4);
        let f_yel = mFont::get_tahoma_7b_yellowSmall();
        let f_wht = mFont::get_tahoma_7_whiteSmall();
        let f_st = mFont::get_tahoma_7_white();
        if !f_yel.is_null() {
            mFont::drawString(&f_yel, g.clone(), CsStr::from(b.line1.as_str()), box_x + 4, box_y + 2, 0);
        }
        if !f_wht.is_null() {
            mFont::drawString(&f_wht, g.clone(), CsStr::from(b.line2.as_str()), box_x + 4, box_y + 14, 0);
        }
        if !f_st.is_null() && !b.line3.is_empty() {
            mFont::drawString(&f_st, g.clone(), CsStr::from(b.line3.as_str()), box_x + 4, box_y + 25, 0);
        }
        mGraphics::reset(&g);
    });
}

pub fn dismiss_obstructing_popups() {
    let cur = GameCanvas::get_currentScreen();
    if cur.is_null() || !GameScr::is_instance(&cur) {
        return;
    }
    let srv_pop = ChatPopup::get_serverChatPopUp();
    if !srv_pop.is_null() {
        ChatPopup::perform(&srv_pop, 1001, CsObj::Null);
    }
    let ch_pop = Char::get_chatPopup();
    if !ch_pop.is_null() {
        ChatPopup::perform(&ch_pop, 1001, CsObj::Null);
    }
    let curr_pop = ChatPopup::get_currChatPopup();
    if !curr_pop.is_null() {
        ChatPopup::set_performDelay(0);
        ChatPopup::perform(&curr_pop, 8000, CsObj::Null);
    }
    let dlg = GameCanvas::get_currentDialog();
    if !dlg.is_null() && MsgDlg::is_instance(&dlg) && !MsgDlg::f(&dlg).isWait.get() {
        GameCanvas::endDlg();
    }
}

pub fn sync_game_visual_for_tx(cmd: i8, payload: &[u8]) {
    if cmd == -7 {
        let mut rd = Reader::new(payload);
        if rd.read_u8().is_ok() {
            if let Ok(x) = rd.read_i16() {
                let me = Char::myCharz();
                if !me.is_null() {
                    let mr = me.r();
                    let prev_x = mr.cx.get();
                    let prev_y = mr.cy.get();
                    if (x as i32) != prev_x {
                        mr.cdir.set(if (x as i32) > prev_x { 1 } else { -1 });
                    }
                    mr.cx.set(x as i32);
                    mr.cxSend.set(x as i32);
                    let mut ny = prev_y;
                    if let Ok(y) = rd.read_i16() {
                        ny = y as i32;
                        mr.cy.set(ny);
                        mr.cySend.set(ny);
                    }
                    mr.cvx.set(0);
                    mr.cvy.set(0);
                    if (ny - prev_y).abs() > 6 {
                        mr.statusMe.set(3);
                    } else if (x as i32 - prev_x).abs() > 4 {
                        mr.statusMe.set(2);
                    } else {
                        mr.statusMe.set(1);
                    }
                }
            }
        }
    } else if cmd == 32 || cmd == 38 || cmd == 22 {
        let menu = GameCanvas::get_menu();
        if !menu.is_null() && menu.r().showMenu.get() {
            Menu::doCloseMenu(&menu);
        }
    }
}

/// Pin `myCharz` visual position to the bot's authoritative `(cx, cy)` on every visible frame
/// while auto is driving so `nro-game`'s local 30-FPS gravity (`Char::update`) never drops the
/// character through floor crusts into the underground void between bot/relay ticks.
pub fn pin_bot_visual_position(cx: i16, cy: i16, cdir: i8) {
    if cx <= 0 || cy <= 0 {
        return;
    }
    let me = Char::myCharz();
    if me.is_null() {
        return;
    }
    let mr = me.r();
    mr.cx.set(cx as i32);
    mr.cy.set(cy as i32);
    mr.cxSend.set(cx as i32);
    mr.cySend.set(cy as i32);
    mr.cvx.set(0);
    mr.cvy.set(0);
    if cdir != 0 {
        mr.cdir.set(if cdir < 0 { -1 } else { 1 });
    }
    if matches!(mr.statusMe.get(), 4 | 10) {
        mr.statusMe.set(1);
    }
}

pub fn apply_profile_visuals(prof: &FarmProfile, blackout_override: bool) {
    let blackout = blackout_override || prof.black_screen_vps;
    set_eco_mode(
        blackout,
        prof.show_mob_graphics,
        true,
        prof.show_char_graphics,
        !prof.fast_attack_no_anim,
    );
}

/// Apply live in-world profile effects matching C# `UpSmPlugin.cs:283` (`cspeed`) & `UpSmCombatAndZone.cs:374` (`FreezeMobs`).
pub fn tick_profile_world_effects(prof: &FarmProfile, paused: bool) {
    let me = Char::myCharz();
    if !me.is_null() {
        let want_spd = prof.char_speed.clamp(4, 9);
        if me.r().cspeed.get() != want_spd {
            me.r().cspeed.set(want_spd);
        }
    }
    if prof.freeze_mobs && !paused {
        let vm = GameScr::get_vMob();
        if !vm.is_null() {
            let n = vm.r().size();
            for i in 0..n {
                let m = <CsRef<Mob> as FromCsObj>::from_obj(&vm.r().element_at(i));
                if m.is_null() {
                    continue;
                }
                let mr = m.r();
                let st = mr.status.get();
                let alive = mr.hp.get() > 0 && st != 0 && st != 1 && !(mr.isDie.get() && st != 5);
                if alive && mr.templateId.get() != 0 && mr.xFirst.get() > 0 && mr.yFirst.get() > 0 {
                    mr.x.set(mr.xFirst.get());
                    mr.y.set(mr.yFirst.get());
                }
            }
        }
    }
}

pub fn apply_relay_sync_visual(frame: &RelaySyncFrame, prev_hits: u32) {
    let me = Char::myCharz();
    if me.is_null() {
        return;
    }
    let mr = me.r();
    let nx = frame.cx as i32;
    let ny = frame.cy as i32;
    let dx = (nx - mr.cx.get()).abs();
    let dy = (ny - mr.cy.get()).abs();
    let mut dir = if frame.cdir < 0 { -1 } else { 1 };
    mr.cx.set(nx);
    mr.cy.set(ny);
    mr.cxSend.set(nx);
    mr.cySend.set(ny);
    mr.cvx.set(0);
    mr.cvy.set(0);
    if dy > 6 {
        mr.statusMe.set(3);
    } else if dx > 4 {
        mr.statusMe.set(2);
    } else {
        mr.statusMe.set(1);
    }
    if frame.target_mob_id >= 0 {
        let vm = GameScr::get_vMob();
        if !vm.is_null() {
            let n = vm.r().size();
            for i in 0..n {
                let m = <CsRef<Mob> as FromCsObj>::from_obj(&vm.r().element_at(i));
                if !m.is_null() && m.r().mobId.get() == (frame.target_mob_id as i32) {
                    if frame.total_hits > prev_hits {
                        dir = if m.r().x.get() >= nx { 1 } else { -1 };
                    }
                    mr.mobFocus.set(m);
                    break;
                }
            }
        }
    }
    mr.cdir.set(dir);
    if mr.cFlag.get() != frame.c_flag {
        mr.cFlag.set(frame.c_flag);
    }
    if frame.c_flag > 0 && mr.flagImage.get() <= 0 {
        let vf = GameScr::get_vFlag();
        if !vf.is_null() {
            let n = vf.r().size();
            for i in 0..n {
                let f = <CsRef<PKFlag> as FromCsObj>::from_obj(&vf.r().element_at(i));
                if !f.is_null() && f.r().cflag.get() == frame.c_flag {
                    mr.flagImage.set(f.r().IDimageFlag.get());
                    break;
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn apply_relay_sync_to_bridge(
    frame: &RelaySyncFrame,
    st: &mut SessionState,
    fsm: &mut BotFsm,
    mask_credentials: &mut bool,
    black_screen: bool,
    last_relay_hits: &mut u32,
) {
    st.cx = frame.cx;
    st.cy = frame.cy;
    st.cdir = frame.cdir;
    st.c_flag = frame.c_flag;
    fsm.paused = frame.paused;
    if !frame.status.is_empty() {
        fsm.status_text = frame.status.clone();
    }
    let p = &mut fsm.profile;
    p.freeze_mobs = frame.freeze_mobs();
    p.show_mob_graphics = frame.show_mob_graphics();
    p.show_char_graphics = frame.show_char_graphics();
    p.black_screen_vps = frame.black_screen_vps();
    p.fast_attack_no_anim = frame.fast_attack_no_anim();
    p.game_speed = frame.game_speed();
    p.target_fps = frame.target_fps as i32;
    p.char_speed = frame.char_speed as i32;
    if *mask_credentials != frame.privacy {
        *mask_credentials = frame.privacy;
        set_mask_credentials(frame.privacy);
    }
    apply_profile_visuals(p, black_screen);
    let prev_hits = *last_relay_hits;
    *last_relay_hits = frame.total_hits;
    if !frame.paused {
        apply_relay_sync_visual(frame, prev_hits);
    }
}

pub fn render_upsm_hud_snapshot(
    show_hud: bool,
    mask_credentials: bool,
    measured_fps: u32,
    is_relay: bool,
    paused: bool,
    status_text: &str,
    st: &nro_swarm::state::SessionState,
) {
    if !show_hud || !st.in_world() {
        set_hud_overlay(false, String::new(), String::new(), String::new());
        return;
    }
    let name = if mask_credentials {
        "***".to_string()
    } else {
        st.char_name.clone()
    };
    let sm = format_power(st.power);
    let mode_tag = if paused {
        " [TAY]"
    } else if is_relay {
        " [SOI]"
    } else {
        ""
    };
    let l1 = format!(
        "{} - M{} K{} - {}FPS{}",
        name, st.map_id, st.zone_id, measured_fps, mode_tag
    );
    let l2 = format!(
        "SM {} | TL {}/{} | NV#{}.{}",
        sm, st.stamina, st.max_stamina, st.task.task_id, st.task.index
    );
    let l3 = status_text.replace('—', "-");
    set_hud_overlay(true, l1, l2, l3);
}

pub fn format_power(p: i64) -> String {
    if p >= 1_000_000_000 {
        format!("{:.2}B", p as f64 / 1e9)
    } else if p >= 1_000_000 {
        format!("{:.1}M", p as f64 / 1e6)
    } else if p >= 1_000 {
        format!("{}K", p / 1_000)
    } else {
        p.to_string()
    }
}

/// Resolve exact human-readable server label when QLTK didn't pass `server_name`.
pub fn resolve_server_display_name(server_id: &str, explicit_name: &str, host: &str, port: u16) -> String {
    let trimmed = explicit_name.trim();
    if !trimmed.is_empty() {
        return trimmed.to_string();
    }
    if let Some(entry) = nro_state::ServerList::find_by_id(server_id) {
        return entry.name.to_string();
    }
    if let Some(entry) = nro_state::SERVERS
        .iter()
        .find(|s| s.host.eq_ignore_ascii_case(host) && s.port == port)
    {
        return entry.name.to_string();
    }
    if !server_id.trim().is_empty() {
        server_id.trim().to_string()
    } else {
        format!("{}:{}", host, port)
    }
}

/// Keep `ServerListScreen` aligned 1-to-1 with the real target `(host, port)` instead of a static index
/// (TeaMobi's live server list puts `Vũ trụ 13` at `nro-state`'s `super3` index 17!).
pub fn sync_server_list_selection(target_name: &str, target_host: &str, target_port: u16) {
    let host = target_host.trim();
    if host.is_empty() || target_port == 0 {
        return;
    }
    let port_i32 = target_port as i32;
    GameConfig::set_ServerIp(CsStr::from(host));
    GameConfig::set_ServerPort(port_i32);

    let find_match = || -> Option<(i32, String)> {
        let names = ServerListScreen::get_nameServer();
        let addrs = ServerListScreen::get_address();
        let ports = ServerListScreen::get_port();
        if names.is_null() || addrs.is_null() || ports.is_null() {
            return None;
        }
        let n = names.len().min(addrs.len()).min(ports.len());
        for i in 0..n {
            if addrs.get(i).as_str().eq_ignore_ascii_case(host) && (ports.get(i) as i32) == port_i32 {
                return Some((i, names.get(i).as_str().to_string()));
            }
        }
        None
    };

    let (idx, display_name) = match find_match() {
        Some(hit) => hit,
        None => {
            let safe_name = target_name.replace([':', ','], " ").trim().to_string();
            let label = if safe_name.is_empty() { host.to_string() } else { safe_name };
            ServerListScreen::set_nameServer(CsArr::from_vec(vec![CsStr::from(label.as_str())]));
            ServerListScreen::set_address(CsArr::from_vec(vec![CsStr::from(host)]));
            ServerListScreen::set_port(CsArr::from_vec(vec![target_port as i16]));
            ServerListScreen::set_language(CsArr::from_vec(vec![0i8]));
            ServerListScreen::set_typeSv(CsArr::from_vec(vec![0i8]));
            ServerListScreen::set_isNew(CsArr::from_vec(vec![0i8]));
            ServerListScreen::set_hasConnected(CsArr::from_vec(vec![false, false]));
            (0i32, label)
        }
    };

    if ServerListScreen::get_ipSelect() != idx {
        ServerListScreen::set_ipSelect(idx);
        SettingsStore::SaveServerIndex(idx);
    }
    LoginScr::set_serverName(CsStr::from(display_name.as_str()));

    let ss = GameCanvas::get_serverScreen();
    if !ss.is_null() {
        let cmds = ServerListScreen::f(&ss).cmd.get();
        let btn_idx = 2 + ServerListScreen::f(&ss).nCmdPlay.get();
        if !cmds.is_null() && btn_idx >= 0 && btn_idx < cmds.len() {
            let cmd = cmds.get(btn_idx);
            if !cmd.is_null() {
                let prefix = mResources::get_server();
                let prefix_str = if prefix.is_null() || prefix.as_str().is_empty() {
                    "Máy chủ"
                } else {
                    prefix.as_str()
                };
                let want = format!("{}: {}", prefix_str, display_name);
                if cmd.r().caption.get().as_str() != want {
                    cmd.r().caption.set(CsStr::from(want.as_str()));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{digit_bitmap, extract_stt_tag_from_title};

    #[test]
    fn extracts_leading_stt_digits_and_covers_all_glyphs() {
        assert_eq!(extract_stt_tag_from_title("1 | clone1 | Super 3 | MODX-SM"), "#1");
        assert_eq!(extract_stt_tag_from_title("19 | Acc *** | Super 3 | WinDT"), "#19");
        assert_eq!(extract_stt_tag_from_title("200 | u200 | Super 3 | MODX-SM"), "#200");
        assert_eq!(extract_stt_tag_from_title("MODX-SM | acc"), "");
        for d in '0'..='9' {
            let rows = digit_bitmap(d).expect("digit glyph");
            assert!(rows.iter().any(|&r| r != 0), "empty glyph for {d}");
        }
        assert!(digit_bitmap('#').is_none());
    }
}
