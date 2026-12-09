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
    st.npcs.clear();
    st.waypoints.clear();

    let map_id = rd.read_u8()? as u16;
    let _planet_id = rd.read_i8()?;
    let tile_id = rd.read_i8()?;
    let _bg_id = rd.read_i8()?;
    let _type_map = rd.read_i8()?;
    let map_name = rd.read_utf()?;
    let zone_id = rd.read_i8()?;

    if let Some(grid) = world.get_map_grid(map_id) {
        st.pending_map_info_raw = None;
        st.map_id = map_id;
        st.tile_id = tile_id;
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

pub fn parse_other_char(cid: i32, clan_id: i32, rd: &mut Reader<'_>) -> io::Result<OtherCharState> {
    let _lvl = rd.read_i8()?;
    let _inv = rd.read_bool()?;
    let type_pk = rd.read_i8()?;
    let _nclass = rd.read_i8()?;
    let gender = rd.read_i8()?;
    let _head = rd.read_i16()?;
    let name = rd.read_utf()?;
    let hp = rd.read_i64()?;
    let max_hp = rd.read_i64()?;
    let _body = rd.read_i16()?;
    let _leg = rd.read_i16()?;
    let _bag = rd.read_i16()?;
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
    let mut c_flag = 0i8;
    if rd.remaining() >= 5 {
        let _tp = rd.read_i8().ok();
        let _monkey = rd.read_i8().ok();
        let _mount = rd.read_i16().ok();
        if let Ok(fl) = rd.read_i8() {
            c_flag = fl;
        }
    }
    Ok(OtherCharState {
        char_id: cid,
        clan_id,
        name,
        gender,
        type_pk,
        c_flag,
        hp,
        max_hp,
        x,
        y,
        is_die: hp <= 0,
    })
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
}
