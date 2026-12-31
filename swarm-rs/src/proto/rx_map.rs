use std::io;
use std::sync::Arc;

use crate::proto::codec::{Packet, Reader};
use crate::proto::tx;
use crate::state::*;
use crate::world::shared::{expand_map_grid_to_fit, is_map_grid_too_small, SharedWorld};

pub fn handle_map_info(
    rd: &mut Reader<'_>,
    full_buf: &[u8],
    st: &mut SessionState,
    world: &Arc<SharedWorld>,
    now_ms: i64,
    replies: &mut Vec<Packet>,
) -> io::Result<()> {
    st.is_loading_map = true;
    st.menu = None;
    st.popup_text = None;
    st.shop_open = false;
    st.shop_type = -1;
    st.pending_sale_confirm = None;
    st.magic_tree = MagicTreeState::default();
    st.others.clear();
    st.other_flags.clear();
    st.items.clear();
    st.mobs.clear();
    st.analytics.clear_map_life();
    st.last_attack_sent_ms = 0;
    st.last_attack_mob_ids.clear();
    st.npcs.clear();
    st.waypoints.clear();

    let map_id = rd.read_u8()? as u16;
    let _planet_id = rd.read_i8()?;
    let tile_id = rd.read_i8()?;
    let bg_id = rd.read_i8()?;
    let _type_map = rd.read_i8()?;
    let map_name = rd.read_utf()?;
    let zone_id = rd.read_i8()?;

    if let Some(grid) = world.get_map_grid(map_id) {
        st.pending_map_info_raw = None;
        st.map_id = map_id;
        st.tile_id = tile_id;
        st.bg_id = bg_id;
        st.zone_id = zone_id;
        st.map_name = map_name;
        st.tile_types = world.build_tile_types(tile_id, &grid);
        st.map_grid = Some(grid);
        parse_load_info_map(rd, st, world, false, now_ms, replies)?;
    } else {
        let consumed = full_buf.len() - rd.remaining();
        st.pending_map_info_raw = Some(full_buf[consumed..].to_vec());
        st.pending_map_id = map_id;
        st.pending_tile_id = tile_id;
        st.pending_bg_id = bg_id;
        st.pending_zone_id = zone_id;
        st.pending_map_name = map_name;
        while st.pending_map_template_queue.len() >= 16 {
            st.pending_map_template_queue.pop_front();
        }
        st.pending_map_template_queue.push_back(map_id);
        replies.push(tx::request_map_template(map_id));
    }
    Ok(())
}

pub fn parse_load_info_map(
    rd: &mut Reader<'_>,
    st: &mut SessionState,
    world: &Arc<SharedWorld>,
    cache_grid_if_valid: bool,
    now_ms: i64,
    replies: &mut Vec<Packet>,
) -> io::Result<()> {
    let cx = rd.read_i16()?;
    let cy = rd.read_i16()?;
    st.cx = cx;
    st.cy = cy;
    st.cx_send = cx;
    st.cy_send = cy;

    let n_wp = rd.read_u8()? as usize;
    st.waypoints.clear();
    for _ in 0..n_wp {
        st.waypoints.push(Waypoint {
            min_x: rd.read_i16()?,
            min_y: rd.read_i16()?,
            max_x: rd.read_i16()?,
            max_y: rd.read_i16()?,
            is_enter: rd.read_bool()?,
            is_offline: rd.read_bool()?,
            name: rd.read_utf()?,
        });
    }

    let n_mob = rd.read_u8()? as usize;
    st.mobs.clear();
    st.mob_dead_at_ms.clear();
    for idx in 0..n_mob {
        let _dis = rd.read_bool()?;
        let _dm = rd.read_bool()?;
        let _fire = rd.read_bool()?;
        let _ice = rd.read_bool()?;
        let _wind = rd.read_bool()?;
        let tpl = rd.read_i16()?;
        let _sys = rd.read_i8()?;
        let hp = rd.read_i64()?;
        let _lvl = rd.read_i8()?;
        let max_hp = rd.read_i64()?;
        let mx = rd.read_i16()?;
        let my = rd.read_i16()?;
        let status = rd.read_i8()?;
        let lvl_boss = rd.read_i8()?;
        let is_boss = rd.read_bool()?;
        st.mobs.push(MobState {
            mob_id: idx as u8,
            template_id: tpl,
            hp,
            max_hp,
            x: mx,
            y: my,
            x_first: mx,
            y_first: my,
            status,
            level_boss: lvl_boss,
            is_boss,
            is_die: hp <= 0 || status == 0 || status == 1,
        });
    }

    let _empty_cnt = rd.read_u8()?;

    let n_npc = rd.read_u8()? as usize;
    st.npcs.clear();
    for _ in 0..n_npc {
        let status = rd.read_i8()?;
        let nx = rd.read_i16()?;
        let ny = rd.read_i16()?;
        let tpl = rd.read_i8()?;
        let _av = rd.read_i16()?;
        if tpl == 4 {
            st.magic_tree.present = true;
            st.magic_tree.x = nx;
            st.magic_tree.y = ny;
            replies.push(tx::magic_tree(2));
        }
        st.npcs.push(NpcState {
            template_id: tpl,
            status,
            x: nx,
            y: ny,
        });
    }

    let n_item = rd.read_u8()? as usize;
    st.items.clear();
    for _ in 0..n_item {
        let imid = rd.read_i16()?;
        let tid = rd.read_i16()?;
        let ix = rd.read_i16()?;
        let iy = rd.read_i16()?;
        let pid = rd.read_i32()?;
        if pid == -2 {
            let _ = rd.read_i16();
        }
        st.items.push(ItemMapState {
            item_map_id: imid,
            template_id: tid,
            x: ix,
            y: iy,
            player_id: pid,
        });
    }

    let mut max_req_x = st.cx.max(0);
    let mut max_req_y = st.cy.max(0);
    for wp in &st.waypoints {
        max_req_x = max_req_x.max(wp.max_x);
        max_req_y = max_req_y.max(wp.max_y);
    }
    for npc in &st.npcs {
        max_req_x = max_req_x.max(npc.x);
        max_req_y = max_req_y.max(npc.y);
    }
    if let Some(grid) = st.map_grid.clone() {
        if is_map_grid_too_small(grid.tmw, grid.tmh, max_req_x, max_req_y) {
            world.invalidate_map_grid(st.map_id);
            let expanded = Arc::new(expand_map_grid_to_fit(&grid, max_req_x, max_req_y));
            st.tile_types = world.build_tile_types(st.tile_id, &expanded);
            st.map_grid = Some(expanded);
        } else if cache_grid_if_valid {
            world.store_map_grid(st.map_id, grid.tmw, grid.tmh, grid.maps.clone());
        }
    }

    st.is_loading_map = false;
    st.reset_point_count = 0;
    st.last_reset_point_ms = 0;
    st.map_seq = st.map_seq.wrapping_add(1);
    st.map_entered_ms = now_ms;
    if matches!(st.map_id, 21..=23) && st.hp > 0 {
        st.is_die = false;
    }
    st.phase = ScreenPhase::InWorld;
    replies.push(tx::finish_load_map());
    Ok(())
}

pub fn read_item_array(rd: &mut Reader<'_>) -> io::Result<Vec<Option<ItemSlot>>> {
    let start = rd.pos();
    match read_item_array_inner(rd, false) {
        Ok(items) => Ok(items),
        Err(_) => {
            // TeaMobi CreateChar legacy box payload (-35) encodes ItemOption as u8 id + u16 param.
            rd.set_pos(start);
            read_item_array_inner(rd, true)
        }
    }
}

fn read_item_array_inner(rd: &mut Reader<'_>, legacy_opt: bool) -> io::Result<Vec<Option<ItemSlot>>> {
    let n = rd.read_u8()? as usize;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let tpl = rd.read_i16()?;
        if tpl == -1 {
            out.push(None);
            continue;
        }
        let qty = rd.read_i32()?;
        let _info = rd.read_utf()?;
        let _content = rd.read_utf()?;
        let n_opt = rd.read_u8()? as usize;
        let mut opts = Vec::with_capacity(n_opt);
        for _ in 0..n_opt {
            let (oid, param) = if legacy_opt {
                (rd.read_u8()? as i16, rd.read_u16()? as i32)
            } else {
                (rd.read_i16()?, rd.read_i32()?)
            };
            if oid != -1 {
                opts.push(ItemOption { id: oid, param });
            }
        }
        out.push(Some(ItemSlot {
            template_id: tpl,
            quantity: qty,
            index_ui: i as i8,
            options: opts,
        }));
    }
    Ok(out)
}

/// Decode `cmd=-42` (`ME_LOAD_POINT`), handling both v250 8-byte `long` payloads (>=75B)
/// and TeaMobi's 57-byte legacy CreateChar payload (4-byte `int` HP/MP/Dam/Def).
pub fn parse_load_point(rd: &mut Reader<'_>, st: &mut SessionState) -> io::Result<()> {
    let legacy = rd.remaining() < 75;
    st.hp_goc = rd.read_i32()?;
    st.mp_goc = rd.read_i32()?;
    st.dam_goc = rd.read_i32()?;
    if legacy {
        st.hp_max = rd.read_i32()? as i64;
        st.mp_max = rd.read_i32()? as i64;
        st.hp = rd.read_i32()? as i64;
        st.mp = rd.read_i32()? as i64;
    } else {
        st.hp_max = rd.read_i64()?;
        st.mp_max = rd.read_i64()?;
        st.hp = rd.read_i64()?;
        st.mp = rd.read_i64()?;
    }
    if st.hp > 0 {
        st.is_die = false;
    }
    let _speed = rd.read_i8()?;
    let _hp1k = rd.read_i8()?;
    let _mp1k = rd.read_i8()?;
    let _dam1k = rd.read_i8()?;
    if legacy {
        let _dam_full = rd.read_i32()?;
        let _def_full = rd.read_i32()?;
    } else {
        let _dam_full = rd.read_i64()?;
        let _def_full = rd.read_i64()?;
    }
    let _crit_full = rd.read_i8()?;
    st.potential = rd.read_i64()?;
    st.exp_for_one_add = rd.read_i16()?;
    st.def_goc = rd.read_i32()?;
    st.crit_goc = rd.read_i8()?;
    Ok(())
}

pub fn recount_potions(st: &mut SessionState, world: &Arc<SharedWorld>) {
    let mut total = 0;
    for slot in st.bag.iter().flatten() {
        if world.item_type(slot.template_id) == 6 {
            total += slot.quantity;
        }
    }
    st.hp_potion = total;
}

/// Decode `Controller.cs:6147` `readCharInfo(Char, Message)` ONLY (used by `cmd=-30, sub=7` `PLAYER_LOAD_ALL`).
/// Does NOT read trailing `cmd=-5` fields (`_tp/_monkey/_mount/cFlag`); preserves `prev_flag`.
pub fn parse_other_char_core(
    cid: i32,
    clan_id: i32,
    rd: &mut Reader<'_>,
    prev_flag: i8,
    parts_out: &mut std::collections::HashMap<i32, (i16, i16, i16, i16)>,
) -> io::Result<OtherCharState> {
    let _lvl = rd.read_i8()?;
    let _inv = rd.read_bool()?;
    let type_pk = rd.read_i8()?;
    let _nclass = rd.read_i8()?;
    let gender = rd.read_i8()?;
    let head = rd.read_i16()?;
    let name = rd.read_utf()?;
    let hp = rd.read_i64()?;
    let max_hp = rd.read_i64()?;
    let body = rd.read_i16()?;
    let leg = rd.read_i16()?;
    let bag = rd.read_i16()?;
    parts_out.insert(cid, (head, body, leg, bag));
    let _b = rd.read_i8()?;
    let x = rd.read_i16()?;
    let y = rd.read_i16()?;
    let _e1 = rd.read_i16()?;
    let _e2 = rd.read_i16()?;
    let n_eff = rd.read_u8()? as usize;
    for _ in 0..n_eff {
        let _ = rd.read_i8()?;
        let _ = rd.read_i32()?;
        let _ = rd.read_i32()?;
        let _ = rd.read_i16()?;
    }
    Ok(OtherCharState {
        char_id: cid,
        clan_id,
        name,
        gender,
        type_pk,
        c_flag: prev_flag,
        hp,
        max_hp,
        x,
        y,
        is_die: hp <= 0,
    })
}

/// Decode `cmd=-5` (`PLAYER_ADD`, `Controller.cs:4015-4095`): `readCharInfo` + `_tp/_monkey/_mount/cFlag`.
pub fn parse_other_char(
    cid: i32,
    clan_id: i32,
    rd: &mut Reader<'_>,
    parts_out: &mut std::collections::HashMap<i32, (i16, i16, i16, i16)>,
) -> io::Result<OtherCharState> {
    let mut oc = parse_other_char_core(cid, clan_id, rd, 0, parts_out)?;
    if rd.remaining() >= 5 {
        let _tp = rd.read_i8().ok();
        let _monkey = rd.read_i8().ok();
        let _mount = rd.read_i16().ok();
        if let Ok(fl) = rd.read_i8() {
            oc.c_flag = fl;
        }
    }
    Ok(oc)
}

/// Decode `cmd=-4` / `cmd=54` (`PLAYER_ATTACK_MOB`) to detect own pet (`cid == -st.char_id`) hits/lasthits.
pub fn handle_other_attack_packet(cmd: i8, rd: &mut Reader<'_>, st: &mut SessionState, now_ms: i64) -> io::Result<()> {
    let cid = rd.read_i32()?;
    if st.char_id > 0 && cid == -st.char_id {
        let _skill_id = rd.read_u8()?;
        let mut mob_ids = Vec::new();
        if cmd == -4 {
            let n = rd.read_i8()?.clamp(0, 10) as usize;
            for _ in 0..n {
                if let Ok(mid) = rd.read_u8() { mob_ids.push(mid); }
            }
        } else {
            while rd.remaining() > 0 && mob_ids.len() < 10 {
                if let Ok(mid) = rd.read_u8() { mob_ids.push(mid); } else { break; }
            }
        }
        st.analytics.on_pet_attack(mob_ids, now_ms);
    }
    Ok(())
}

/// Decode `cmd=-9` (`MOB_HP`) & `cmd=45` (`MOB_MISS` / quái né):
/// Mirrors `Controller.cs:4156/4179`:
/// - `cmd=-9` with `dmg==0` resets mob `(x, y)` to `(x_first, y_first)` spawn anchor.
/// - `cmd=-9` with `dmg==1` is TeaMobi's periodic mob HP regen tick (NOT a player hit!).
/// - `cmd=-9` with `dmg==0 && hp==1 && prev_hp==1` within 650ms of dropping to 1 HP is server echo (NOT a hit!).
pub fn handle_mob_hp_or_miss(
    cmd: i8,
    rd: &mut Reader<'_>,
    st: &mut SessionState,
    world: &SharedWorld,
    now_ms: i64,
) -> io::Result<()> {
    let idx = rd.read_u8()? as usize;
    let hp = rd.read_i64()?;
    let dmg = if cmd == -9 && rd.remaining() >= 8 {
        rd.read_i64().unwrap_or(1)
    } else {
        0
    };
    let (mob_id, tpl_id, prev_hp) = if let Some(m) = st.mobs.get_mut(idx) {
        let php = m.hp;
        m.hp = hp;
        if cmd == -9 && dmg == 0 {
            m.x = m.x_first;
            m.y = m.y_first;
        }
        if cmd == -9 && hp <= 0 {
            m.is_die = true;
            m.status = 0;
            st.mob_dead_at_ms.entry(m.mob_id).or_insert(now_ms);
        } else if hp > 0 && (m.is_die || m.status == 0) {
            m.is_die = false;
            m.status = 5;
            st.mob_dead_at_ms.remove(&m.mob_id);
        }
        (Some(m.mob_id), m.template_id, php)
    } else {
        (None, -1, 0)
    };
    if cmd == -9 && dmg == 1 {
        return Ok(());
    }
    if let Some(mid) = mob_id {
        if cmd == -9 && dmg == 0 && st.analytics.is_1hp_followup_echo(mid, hp, prev_hp, now_ms) {
            return Ok(());
        }
        if cmd == -9 && dmg > 1 && hp == 1 {
            st.analytics.note_mob_dropped_to_1hp(mid, now_ms);
        }
        let ours = st.last_attack_sent_ms > 0
            && now_ms - st.last_attack_sent_ms <= 1_200
            && (st.last_attack_mob_ids.contains(&mid)
                || (st.last_attack_mob_ids.is_empty() && st.count_other_players() == 0));
        let pet_hit = !ours && st.analytics.is_recent_pet_target(mid, now_ms);
        if ours {
            st.last_hit_confirm_ms = now_ms;
            st.hit_confirm_count = st.hit_confirm_count.saturating_add(1);
        }
        if cmd == 45 {
            st.analytics.on_mob_miss(ours);
        } else {
            let tname = world.mob_name(tpl_id);
            st.analytics.on_mob_hit(mid, tpl_id, &tname, dmg, ours, pet_hit);
        }
    }
    Ok(())
}

/// Decode `cmd=-12` (`MOB_DIE`): mirrors `Controller.cs:4281-4327` (`b76` is signed `i8`!).
pub fn handle_mob_die(rd: &mut Reader<'_>, st: &mut SessionState, world: &SharedWorld, now_ms: i64) -> io::Result<()> {
    let idx = rd.read_u8()? as usize;
    let (mx, my, mob_id, tpl_id, prev_hp, max_hp, was_alive) = if let Some(m) = st.mobs.get_mut(idx) {
        let alive = !m.is_die && m.status != 0;
        let php = m.hp;
        let mhp = m.max_hp;
        m.hp = 0;
        m.is_die = true;
        m.status = 0;
        st.mob_dead_at_ms.insert(m.mob_id, now_ms);
        (m.x, m.y, m.mob_id, m.template_id, php, mhp, alive)
    } else {
        (0, 0, idx as u8, -1, 0, 0, false)
    };
    if was_alive {
        let ours = st.last_attack_sent_ms > 0
            && now_ms - st.last_attack_sent_ms <= 1_200
            && (st.last_attack_mob_ids.contains(&mob_id)
                || (st.last_attack_mob_ids.is_empty()
                    && (st.count_other_players() == 0
                        || ((mx - st.cx).abs() <= 240 && (my - st.cy).abs() <= 180))));
        let pet_kill = !ours && st.analytics.is_recent_pet_target(mob_id, now_ms);
        if ours {
            st.last_hit_confirm_ms = now_ms;
            st.hit_confirm_count = st.hit_confirm_count.saturating_add(1);
        }
        let tname = world.mob_name(tpl_id);
        if st.analytics.on_mob_die(mob_id, tpl_id, &tname, prev_hp, max_hp, ours, pet_kill, now_ms) {
            st.mobs_killed = st.mobs_killed.saturating_add(1);
        }
    } else {
        st.analytics.on_mob_respawn(mob_id);
    }
    if rd.remaining() >= 9 {
        let _dmg = rd.read_i64()?;
        let _crit = rd.read_bool()?;
        if let Ok(cnt) = rd.read_i8() {
            for _ in 0..cnt.max(0) {
                if rd.remaining() < 12 {
                    break;
                }
                let imid = rd.read_i16()?;
                let tid = rd.read_i16()?;
                let ix = rd.read_i16()?;
                let iy = rd.read_i16()?;
                let pid = rd.read_i32()?;
                if !st.items.iter().any(|i| i.item_map_id == imid) {
                    st.items.push(ItemMapState {
                        item_map_id: imid,
                        template_id: tid,
                        x: if ix != 0 { ix } else { mx },
                        y: if iy != 0 { iy } else { my },
                        player_id: pid,
                    });
                }
            }
        }
    }
    Ok(())
}

/// Decode `cmd=74` (`NPC_CHANGE` — mob turns into ground item with `player_id = 0`): mirrors `Controller.cs:4328-4351`.
pub fn handle_mob_change_drop(
    rd: &mut Reader<'_>,
    st: &mut SessionState,
    world: &SharedWorld,
    now_ms: i64,
) -> io::Result<()> {
    let idx = rd.read_u8()? as usize;
    let (mx, my, mob_id, tpl_id, prev_hp, max_hp, active) = if let Some(m) = st.mobs.get_mut(idx) {
        if m.status != 0 {
            let php = m.hp;
            let mhp = m.max_hp;
            m.hp = 0;
            m.is_die = true;
            m.status = 0;
            st.mob_dead_at_ms.insert(m.mob_id, now_ms);
            (m.x, m.y, m.mob_id, m.template_id, php, mhp, true)
        } else {
            (m.x, m.y, m.mob_id, m.template_id, m.hp, m.max_hp, false)
        }
    } else {
        (0, 0, idx as u8, -1, 0, 0, false)
    };
    if active {
        let ours = st.last_attack_sent_ms > 0
            && now_ms - st.last_attack_sent_ms <= 1_200
            && (st.last_attack_mob_ids.contains(&mob_id)
                || (st.last_attack_mob_ids.is_empty()
                    && (st.count_other_players() == 0
                        || ((mx - st.cx).abs() <= 240 && (my - st.cy).abs() <= 180))));
        let pet_kill = !ours && st.analytics.is_recent_pet_target(mob_id, now_ms);
        if ours {
            st.last_hit_confirm_ms = now_ms;
            st.hit_confirm_count = st.hit_confirm_count.saturating_add(1);
        }
        let tname = world.mob_name(tpl_id);
        if st.analytics.on_mob_die(mob_id, tpl_id, &tname, prev_hp, max_hp, ours, pet_kill, now_ms) {
            st.mobs_killed = st.mobs_killed.saturating_add(1);
        }
    }
    if active && rd.remaining() >= 8 {
        let imid = rd.read_i16()?;
        let tid = rd.read_i16()?;
        let ix = rd.read_i16()?;
        let iy = rd.read_i16()?;
        if !st.items.iter().any(|i| i.item_map_id == imid) {
            st.items.push(ItemMapState {
                item_map_id: imid,
                template_id: tid,
                x: if ix != 0 { ix } else { mx },
                y: if iy != 0 { iy } else { my },
                player_id: 0,
            });
        }
    }
    Ok(())
}

/// Decode `cmd=-14` (`ITEM_MAP_PLAYER_DROP`): mirrors `Controller.cs:3399-3407` (`findCharInMap` checks `myCharz` first!).
pub fn handle_player_drop(rd: &mut Reader<'_>, st: &mut SessionState) -> io::Result<()> {
    let cid = rd.read_i32()?;
    let Some((cx, cy)) = (if cid == st.char_id {
        Some((st.cx, st.cy))
    } else {
        st.others.iter().find(|c| c.char_id == cid).map(|c| (c.x, c.y))
    }) else {
        return Ok(());
    };
    if rd.remaining() >= 8 {
        let imid = rd.read_i16()?;
        let tid = rd.read_i16()?;
        let ix = rd.read_i16()?;
        let iy = rd.read_i16()?;
        if !st.items.iter().any(|i| i.item_map_id == imid) {
            st.items.push(ItemMapState {
                item_map_id: imid,
                template_id: tid,
                x: if ix != 0 { ix } else { cx },
                y: if iy != 0 { iy } else { cy },
                player_id: 0,
            });
        }
    }
    Ok(())
}

/// Decode `cmd=-20` (`ITEM_MAP_MYPICK`): mirrors `Controller.cs:3248-3287` (updates `st.xu`/`luong`/`luong_khoa`).
pub fn handle_my_pick_item(rd: &mut Reader<'_>, st: &mut SessionState, world: &SharedWorld) -> io::Result<()> {
    let imid = rd.read_i16()?;
    let picked_tpl = st.items.iter().find(|i| i.item_map_id == imid).map(|i| i.template_id);
    st.items.retain(|i| i.item_map_id != imid);
    if let Some(tid) = picked_tpl {
        st.pick_ok = st.pick_ok.saturating_add(1);
        st.analytics.on_item_picked();
        let _text = rd.read_utf().ok();
        let first = rd.read_i16().ok();
        let tp = world.item_type(tid);
        if matches!(tp, 9 | 10 | 34) {
            let amt = rd.read_i16().ok().or(first).unwrap_or(0) as i64;
            if amt > 0 {
                match tp {
                    9 => {
                        st.xu = st.xu.saturating_add(amt);
                        st.gained_gold_accum = st.gained_gold_accum.saturating_add(amt);
                    }
                    10 => st.luong = st.luong.saturating_add(amt as i32),
                    34 => st.luong_khoa = st.luong_khoa.saturating_add(amt as i32),
                    _ => {}
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex_bytes(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn decodes_live_create_char_legacy_box_and_load_point() {
        // Real wire capture from dragon6.teamobi.com CreateChar: cmd=-35 (54B)
        let box_raw = hex_bytes(
            "0014000c0000000100000000010e0001\
             ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff",
        );
        let mut rd = Reader::new(&box_raw);
        assert_eq!(rd.read_i8().unwrap(), 0);
        let items = read_item_array(&mut rd).unwrap();
        assert_eq!(items.len(), 20);
        let radar = items[0].as_ref().expect("slot 0 radar");
        assert_eq!(radar.template_id, 12);
        assert_eq!(radar.quantity, 1);
        assert_eq!(radar.options.len(), 1);
        assert_eq!(radar.options[0].id, 14);
        assert_eq!(radar.options[0].param, 1);
        assert_eq!(rd.remaining(), 0);

        // Real wire capture from dragon6.teamobi.com CreateChar: cmd=-42 (57B)
        let pt_raw = hex_bytes(
            "00000064000000c80000000c00000078000000c800000078000000c805141401\
             0000000c0000000a0000000000000004b00064000000000000",
        );
        let mut prd = Reader::new(&pt_raw);
        let mut st = SessionState::default();
        parse_load_point(&mut prd, &mut st).unwrap();
        assert_eq!(st.hp_goc, 100);
        assert_eq!(st.mp_goc, 200);
        assert_eq!(st.dam_goc, 12);
        assert_eq!(st.hp_max, 120);
        assert_eq!(st.hp, 120);
        assert_eq!(st.mp_max, 200);
        assert_eq!(st.potential, 1200);
    }

    #[test]
    fn decodes_cmd74_mob_change_drop_and_cmd_neg20_gold_delta() {
        let world = SharedWorld::load(std::path::Path::new("nonexistent"));
        if let Ok(mut m) = world.meta.write() {
            m.items.insert(190, crate::world::shared::ItemTemplateMeta { id: 190, item_type: 9, gender: -1, name: "Vàng".into(), str_require: 0 });
        }
        let mut st = SessionState::default();
        st.xu = 2000;
        st.mobs.push(MobState { mob_id: 0, template_id: 10, hp: 1000, max_hp: 1000, x: 612, y: 168, x_first: 612, y_first: 168, status: 5, level_boss: 0, is_boss: false, is_die: false });
        // cmd 74: mob idx 0 -> itemMapID=55, templateID=20 (7 sao), xEnd=637, yEnd=360
        let mut buf74 = Vec::new();
        buf74.push(0u8);
        buf74.extend_from_slice(&55i16.to_be_bytes());
        buf74.extend_from_slice(&20i16.to_be_bytes());
        buf74.extend_from_slice(&637i16.to_be_bytes());
        buf74.extend_from_slice(&360i16.to_be_bytes());
        handle_mob_change_drop(&mut Reader::new(&buf74), &mut st, &world, 1000).unwrap();
        assert!(st.mobs[0].is_die);
        assert_eq!(st.items.len(), 1);
        assert_eq!((st.items[0].item_map_id, st.items[0].template_id, st.items[0].player_id, st.items[0].x, st.items[0].y), (55, 20, 0, 637, 360));

        // cmd -20 gold pickup: imid=77, text="", first=0, gold=250
        st.items.push(ItemMapState { item_map_id: 77, template_id: 190, x: 637, y: 360, player_id: -1 });
        let mut buf20 = Vec::new();
        buf20.extend_from_slice(&77i16.to_be_bytes());
        buf20.extend_from_slice(&0u16.to_be_bytes());
        buf20.extend_from_slice(&0i16.to_be_bytes());
        buf20.extend_from_slice(&250i16.to_be_bytes());
        handle_my_pick_item(&mut Reader::new(&buf20), &mut st, &world).unwrap();
        assert_eq!(st.xu, 2250);
        assert!(!st.items.iter().any(|i| i.item_map_id == 77));
    }

    #[test]
    fn cmd122_sets_same_socket_login_retry_without_disconnect_notice() {
        let world = SharedWorld::load(std::path::Path::new("nonexistent"));
        let mut st = SessionState::default();
        let pkt = crate::proto::codec::Packet {
            cmd: 122,
            data: 3i16.to_be_bytes().to_vec(),
        };
        let _ = crate::proto::rx::handle_packet(&pkt, &mut st, &world, 10_000);
        assert_eq!(st.login_retry_after_ms, 14_200);
        assert!(
            st.pending_info_queue.is_empty(),
            "cmd=122 must NOT trigger socket close via pending_info_queue"
        );
    }

    #[test]
    fn cmd_neg9_ignores_regen_tick_and_1hp_echo_and_resets_pos_on_dmg0() {
        let world = SharedWorld::load(std::path::Path::new("nonexistent"));
        let mut st = SessionState::default();
        st.mobs.push(MobState {
            mob_id: 0, template_id: 54, hp: 500, max_hp: 1000,
            x: 340, y: 200, x_first: 220, y_first: 240,
            status: 5, level_boss: 0, is_boss: false, is_die: false,
        });
        st.last_attack_sent_ms = 10_000;
        st.last_attack_mob_ids = vec![0];

        // 1. Periodic regen tick (dmg==1): updates HP but MUST NOT confirm hit!
        let mut b_regen = Vec::new();
        b_regen.push(0u8);
        b_regen.extend_from_slice(&520i64.to_be_bytes());
        b_regen.extend_from_slice(&1i64.to_be_bytes());
        handle_mob_hp_or_miss(-9, &mut Reader::new(&b_regen), &mut st, &world, 10_050).unwrap();
        assert_eq!(st.mobs[0].hp, 520);
        assert_eq!(st.last_hit_confirm_ms, 0);

        // 2. Real hit drops mob to 1 HP (dmg=519): confirms hit & records 1-HP timestamp.
        let mut b_hit = Vec::new();
        b_hit.push(0u8);
        b_hit.extend_from_slice(&1i64.to_be_bytes());
        b_hit.extend_from_slice(&519i64.to_be_bytes());
        handle_mob_hp_or_miss(-9, &mut Reader::new(&b_hit), &mut st, &world, 10_100).unwrap();
        assert_eq!(st.last_hit_confirm_ms, 10_100);

        // 3. 300ms follow-up echo (hp=1, dmg=0): resets pos to spawn anchor, MUST NOT re-confirm hit!
        st.last_attack_sent_ms = 10_350;
        let mut b_echo = Vec::new();
        b_echo.push(0u8);
        b_echo.extend_from_slice(&1i64.to_be_bytes());
        b_echo.extend_from_slice(&0i64.to_be_bytes());
        handle_mob_hp_or_miss(-9, &mut Reader::new(&b_echo), &mut st, &world, 10_400).unwrap();
        assert_eq!((st.mobs[0].x, st.mobs[0].y), (220, 240));
        assert_eq!(st.last_hit_confirm_ms, 10_100);
    }
}
