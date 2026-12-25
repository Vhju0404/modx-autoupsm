use std::io;
use std::sync::Arc;

use crate::proto::codec::{Packet, Reader};
use crate::proto::rx_map::{
    handle_map_info, handle_mob_change_drop, handle_mob_die, handle_mob_hp_or_miss,
    handle_my_pick_item, handle_player_drop, parse_load_point, parse_other_char, read_item_array,
    recount_potions,
};
use crate::proto::rx_shop::{parse_clan_emblems, parse_shop};
use crate::proto::rx_static::{parse_item_new, parse_tile_set};
use crate::proto::rx_world::{handle_not_map, handle_server_notice_packet, handle_sub_command, maybe_send_client_ok};
use crate::proto::tx;
use crate::state::*;
use crate::world::shared::SharedWorld;

/// Apply one decoded RX packet to `SessionState` & `SharedWorld`, returning immediate TX replies.
pub fn handle_packet(
    pkt: &Packet,
    st: &mut SessionState,
    world: &Arc<SharedWorld>,
    now_ms: i64,
) -> Vec<Packet> {
    let mut replies = Vec::new();
    if let Err(e) = dispatch_inner(pkt, st, world, now_ms, &mut replies) {
        let hex: String = pkt.data.iter().take(64).map(|b| format!("{:02x}", b)).collect();
        eprintln!("[RX PARSE ERR] cmd={} len={} err={} hex={}", pkt.cmd, pkt.data.len(), e, hex);
    }
    replies
}

fn dispatch_inner(
    pkt: &Packet,
    st: &mut SessionState,
    world: &Arc<SharedWorld>,
    now_ms: i64,
    replies: &mut Vec<Packet>,
) -> io::Result<()> {
    let mut rd = Reader::new(&pkt.data);
    match pkt.cmd {
        -101 => {
            let real_user = rd.read_utf()?;
            if !real_user.trim().is_empty() {
                st.registered_user = Some(real_user.clone());
                st.phase = ScreenPhase::LoggingIn;
                replies.push(tx::set_client_type(&world.info_blob));
                replies.push(tx::login_with_type(&real_user, "", 1));
            }
        }
        -29 => {
            let sub = rd.read_i8()?;
            if sub == 2 {
                let _link = rd.read_utf()?;
                let _ = rd.read_i8();
                st.client_info_ok = true;
            }
        }
        -28 => handle_not_map(&mut rd, st, world, now_ms, replies)?,
        -30 => handle_sub_command(&mut rd, st, world, replies)?,
        -87 => {
            let vc_data = crate::proto::rx_visual::handle_update_data_visual(&mut rd, world)?;
            if let Ok(mut m) = world.meta.write() {
                m.vs_data = vc_data;
                m.has_data = true;
            }
            st.pending_data = false;
            maybe_send_client_ok(st, replies);
        }
        11 => { let _ = crate::proto::rx_visual::handle_mob_template_visual(&mut rd, world); }
        -67 => { let _ = crate::proto::rx_visual::handle_icon_visual(&mut rd, world); }
        12 => {
            let sub = rd.read_i8()?;
            if sub == 0 {
                let _ = parse_item_new(&mut rd, world, Some(1));
                st.pending_item = false;
                maybe_send_client_ok(st, replies);
            }
        }
        -82 => {
            parse_tile_set(&mut rd, world)?;
            if st.tile_id > 0 {
                if let Some(grid) = st.map_grid.as_ref() {
                    st.tile_types = world.build_tile_types(st.tile_id, grid);
                }
            }
        }
        0 => {
            let n = rd.read_u8()? as usize;
            st.choose_chars.clear();
            for _ in 0..n {
                let pid = rd.read_i32()?;
                let name = rd.read_utf()?;
                let _head = rd.read_i16()?;
                let _body = rd.read_i16()?;
                let _leg = rd.read_i16()?;
                let _pow = rd.read_i64()?;
                st.choose_chars.push((pid, name));
            }
            st.phase = ScreenPhase::ChooseChar;
        }
        2 => {
            st.is_loading_map = false;
            st.phase = ScreenPhase::CreateChar;
        }
        42 => {
            st.is_loading_map = false;
            st.kyc_have_name = rd.read_i8().unwrap_or(0);
            st.phase = ScreenPhase::RegisterKyc;
        }
        -26 => {
            let text = rd.read_utf()?;
            st.is_loading_map = false;
            st.last_dialog = Some(text.clone());
            st.pending_dialog_queue.push(text);
        }
        -25 | 94 | 35 | 92 | -70 => handle_server_notice_packet(pkt.cmd, &mut rd, st)?,
        65 => {
            let _id = rd.read_i8()?;
            let text = rd.read_utf()?;
            let secs = rd.read_i16().unwrap_or(0);
            if secs != 0 && !text.trim().is_empty() {
                st.pending_info_queue.push(text);
            }
        }
        -24 => {
            st.transport_pending = false;
            handle_map_info(&mut rd, &pkt.data, st, world, now_ms, replies)?;
        }
        -42 => parse_load_point(&mut rd, st)?,
        -37 => {
            let act = rd.read_i8()?;
            if act == 0 {
                st.head = rd.read_i16()?;
                st.body = read_item_array(&mut rd)?;
            }
        }
        -36 => {
            let act = rd.read_i8()?;
            if act == 0 {
                st.bag = read_item_array(&mut rd)?;
                recount_potions(st, world);
            } else if act == 2 {
                let idx = rd.read_u8()? as usize;
                let qty = rd.read_i32()?;
                if let Some(slot) = st.bag.get_mut(idx) {
                    if qty <= 0 {
                        *slot = None;
                    } else if let Some(it) = slot {
                        it.quantity = qty;
                    }
                }
                recount_potions(st, world);
            }
        }
        -35 => {
            if rd.read_i8()? == 0 {
                st.box_items = read_item_array(&mut rd)?;
            }
        }
        -34 => {
            let act = rd.read_i8()?;
            if act == 0 {
                let _id = rd.read_i16()?;
                let _name = rd.read_utf()?;
                st.magic_tree.x = rd.read_i16()?;
                st.magic_tree.y = rd.read_i16()?;
                st.magic_tree.level = rd.read_i8()?;
                st.magic_tree.curr_peas = rd.read_i16()?;
                st.magic_tree.max_peas = rd.read_i16()?;
                st.magic_tree.is_update = false;
                st.magic_tree.seconds = 0;
                if rd.read_utf().is_ok() {
                    if let Ok(secs) = rd.read_i32() {
                        st.magic_tree.seconds = secs;
                        if let Ok(cnt) = rd.read_i8() {
                            let mut pos_ok = true;
                            for _ in 0..cnt.max(0) {
                                if rd.read_i8().is_err() || rd.read_i8().is_err() { pos_ok = false; break; }
                            }
                            if pos_ok { if let Ok(upd) = rd.read_bool() { st.magic_tree.is_update = upd; } }
                        }
                    }
                }
                st.magic_tree.present = true;
            } else if act == 1 {
                let mut opts = Vec::new();
                while rd.remaining() >= 2 {
                    if let Ok(s) = rd.read_utf() {
                        opts.push(s);
                    } else {
                        break;
                    }
                }
                if !opts.is_empty() {
                    st.menu = Some(MenuState {
                        npc_id: 4,
                        chat: String::new(),
                        options: opts,
                        sub_options: Vec::new(),
                        is_magic_tree: true,
                        use_cmd22: true,
                    });
                }
            } else if act == 2 {
                st.magic_tree.curr_peas = rd.read_i16()?;
                let _secs = rd.read_i32()?;
            }
        }
        -43 => {
            let item_action = rd.read_i8()?;
            let where_loc = rd.read_i8()?;
            let index = rd.read_i8()?;
            let info = rd.read_utf()?;
            st.pending_item_confirm = Some((item_action, where_loc, index, info));
        }
        -45 => {
            let sub = rd.read_i8()?;
            let cid = rd.read_i32()?;
            let _sk_id = rd.read_i16()?;
            if sub == 3 && cid == st.char_id {
                st.is_charge = false;
            }
        }
        -44 => {
            parse_shop(&mut rd, st);
        }
        -46 => {
            let _ = parse_clan_emblems(&mut rd, st);
        }
        -116 => {
            st.can_auto_play = rd.read_i8()? == 1;
        }
        -106 => {
            let icon_id = rd.read_i16()?;
            let secs = rd.read_i16()? as i32;
            if icon_id == 4387 {
                st.tdlt_item_time_sec = secs.max(0);
                st.tdlt_item_time_at_ms = now_ms;
            }
        }
        -105 => {
            let max_time = rd.read_i16().unwrap_or(0);
            let _t_type = rd.read_i8().unwrap_or(0);
            st.transport_pending = true;
            st.transport_max_time = max_time;
            st.transport_sent_ms = 0;
        }
        -103 => {
            let act = rd.read_i8()?;
            if act == 1 {
                let cid = rd.read_i32()?;
                let new_flag = rd.read_i8()?;
                if cid == st.char_id {
                    st.c_flag = new_flag;
                } else {
                    st.other_flags.insert(cid, new_flag);
                    if let Some(oc) = st.others.iter_mut().find(|c| c.char_id == cid) {
                        oc.c_flag = new_flag;
                    }
                }
            }
        }
        -59 => {
            let type_pk = rd.read_i8()?;
            let player_id = rd.read_i32()?;
            let xu = rd.read_i32()?;
            let info = rd.read_utf()?;
            st.pending_pvp_invite = Some((type_pk, player_id, xu, info));
        }
        7 => {
            let sale_type = rd.read_i8()?;
            let sale_id = rd.read_i16()?;
            let _info = rd.read_utf()?;
            st.pending_sale_confirm = Some((sale_type, sale_id));
        }
        40 => {
            let task_id = rd.read_i16()?;
            let index = rd.read_i8()?;
            let name = rd.read_utf()?;
            let detail = rd.read_utf()?;
            let n = rd.read_u8()? as usize;
            let mut sub_names = Vec::with_capacity(n);
            let mut sub_npc_ids = Vec::with_capacity(n);
            let mut sub_map_ids = Vec::with_capacity(n);
            for _ in 0..n {
                let sub = rd.read_utf()?;
                let npc_id = rd.read_i8()?;
                let map_id = rd.read_i16()?;
                let _content = rd.read_utf()?;
                sub_names.push(sub);
                sub_npc_ids.push(npc_id);
                sub_map_ids.push(map_id);
            }
            let count = rd.read_i16().unwrap_or(0);
            let mut sub_counts = Vec::with_capacity(n);
            for _ in 0..n {
                sub_counts.push(rd.read_i16().unwrap_or(-1));
            }
            st.task = TaskState {
                task_id,
                index,
                name,
                detail,
                sub_names,
                sub_npc_ids,
                sub_map_ids,
                sub_counts,
                count,
            };
        }
        41 => {
            st.task.index += 1;
            st.task.count = 0;
        }
        43 => {
            st.task.count = rd.read_i16()?;
        }
        46 => {
            let rx = rd.read_i16()?;
            let ry = rd.read_i16()?;
            st.cx = rx;
            st.cy = ry;
            st.cx_send = rx;
            st.cy_send = ry;
            st.reset_point_count += 1;
            st.last_reset_point_ms = now_ms;
        }
        38 => {
            let npc_id = rd.read_i16()?;
            let text = rd.read_utf()?;
            if (npc_id == 23 || matches!(st.map_id, 51 | 52)) && !text.trim().is_empty() && st.pending_npc_texts.len() < 32 {
                st.pending_npc_texts.push(text.clone());
            }
            st.popup_text = Some((npc_id, text));
        }
        32 => {
            let npc_id = rd.read_i16()?;
            let chat = rd.read_utf()?;
            let n = rd.read_u8()? as usize;
            let mut opts = Vec::with_capacity(n);
            for _ in 0..n {
                opts.push(rd.read_utf()?);
            }
            if (npc_id == 23 || matches!(st.map_id, 51 | 52)) && !chat.trim().is_empty() && st.pending_npc_texts.len() < 32 {
                st.pending_npc_texts.push(chat.clone());
            }
            st.menu = Some(MenuState {
                npc_id,
                chat,
                options: opts,
                sub_options: Vec::new(),
                is_magic_tree: false,
                use_cmd22: false,
            });
        }
        33 => {
            let mut opts = Vec::new();
            let mut sub_options: Vec<Vec<String>> = Vec::new();
            while rd.remaining() >= 2 {
                if let Ok(s) = rd.read_utf() {
                    opts.push(s);
                    sub_options.push(Vec::new());
                } else {
                    break;
                }
            }
            // Mirror Controller.cs:3052-3056: append static NpcTemplate.menu entries after dynamic strings
            // (crucial for Thần Mèo Karin #18 & static NPCs which send cmd=33 len=0!).
            if st.last_opened_npc_id >= 0 {
                for row in world.npc_menus(st.last_opened_npc_id as i8) {
                    if let Some((head, tail)) = row.split_first() {
                        opts.push(head.clone());
                        sub_options.push(tail.to_vec());
                    }
                }
            }
            if !opts.is_empty() && st.last_opened_npc_id >= 0 {
                st.menu = Some(MenuState {
                    npc_id: st.last_opened_npc_id,
                    chat: String::new(),
                    options: opts,
                    sub_options,
                    is_magic_tree: false,
                    use_cmd22: true,
                });
            }
        }
        -125 => {
            let title = rd.read_utf()?;
            let n = rd.read_u8()? as usize;
            let mut fields = Vec::with_capacity(n);
            for _ in 0..n {
                let fname = rd.read_utf()?;
                let _ftype = rd.read_i8()?;
                fields.push(fname);
            }
            st.client_input = Some(ClientInputState { title, fields });
        }
        -85 => {
            let sub = rd.read_i8()?;
            if sub == 0 {
                let len = rd.read_u16()? as usize; let png = rd.read_bytes(len)?.to_vec();
                st.captcha_seq = st.captcha_seq.wrapping_add(1).max(1);
                st.captcha = Some(CaptchaState { png_bytes: png, challenge: rd.read_utf().unwrap_or_default(), seq: st.captcha_seq });
                st.captcha_verdict = None; st.captcha_answer_started_seq = 0; st.captcha_answer_sent_seq = 0;
            } else if sub == 1 || sub == 2 {
                if st.captcha.is_some() { st.captcha_verdict = Some((sub, now_ms)); } if sub == 2 { st.captcha = None; }
            }
        }
        -113 => {
            let mut arr = [-1i8; 10];
            for slot in &mut arr {
                if let Ok(v) = rd.read_i8() {
                    *slot = v;
                } else {
                    break;
                }
            }
            st.key_skill = arr;
            st.key_skill_loaded = true;
        }
        -111 => replies.push(tx::image_source_ack()),
        122 => {
            let secs = rd.read_i16().unwrap_or(0);
            if secs > 0 {
                // TeaMobi `LoginScr.timeLogin`: keep TCP socket OPEN and resend `tx::login` after `secs + 1.2s`
                // (mirrors `SessionGuard.cs:232` `timeLogin + 1` so clock skew never fires early).
                st.login_retry_after_ms = now_ms + (secs as i64) * 1000 + 1200;
                st.last_dialog = Some(format!("Xin chờ {}s", secs));
            }
        }
        -110 => {
            if rd.read_i8()? == 1 {
                let _id = rd.read_i32()?;
                replies.push(tx::send_server_data_empty(-1));
            }
        }
        29 => {
            let n = rd.read_u8()? as usize;
            st.zones.clear();
            for _ in 0..n {
                let zid = rd.read_i8()?;
                let _pts = rd.read_i8()?;
                let num_p = rd.read_i8()?;
                let max_p = rd.read_i8()?;
                if rd.read_i8()? == 1 {
                    let _ = rd.read_utf()?;
                    let _ = rd.read_i32()?;
                    let _ = rd.read_utf()?;
                    let _ = rd.read_i32()?;
                }
                st.zones.push(ZoneEntry {
                    zone_id: zid,
                    num_players: num_p,
                    max_players: max_p,
                });
            }
            st.zones_updated_ms = now_ms;
        }
        -51 => {
            read_clan_msg_entry(&mut rd, st)?;
        }
        -52 => {
            let sub = rd.read_i8()?;
            if sub == 0 {
                st.clan_curr_member = st.clan_curr_member.saturating_add(1);
            } else if sub == 1 {
                st.clan_curr_member = st.clan_curr_member.saturating_sub(1);
            }
        }
        -53 => {
            let cid = rd.read_i32()?;
            st.clan_info_received = true;
            st.clan_id = cid;
            if cid == -1 {
                st.clan_name.clear();
                st.clan_leader_name.clear();
                st.clan_curr_member = 0;
                st.clan_max_member = 0;
                st.clan_role = -1;
                st.clan_join_requests.clear();
                st.clan_bean_requests.clear();
            } else {
                st.clan_name = rd.read_utf().unwrap_or_default();
                if rd.remaining() > 0 {
                    let _slogan = rd.read_utf()?;
                    let _img_id = rd.read_i16()?;
                    let _power_pt = rd.read_utf()?;
                    st.clan_leader_name = rd.read_utf()?;
                    st.clan_curr_member = rd.read_u8()? as i32;
                    st.clan_max_member = rd.read_u8()? as i32;
                    st.clan_role = rd.read_i8()?;
                    let _clan_point = rd.read_i32()?;
                    let _level = rd.read_i8()?;
                    for _ in 0..st.clan_curr_member.max(0) {
                        let _mid = rd.read_i32()?;
                        let _head = rd.read_i16()?;
                        let _head_icon = rd.read_i16()?;
                        let _leg = rd.read_i16()?;
                        let _body = rd.read_i16()?;
                        let _mname = rd.read_utf()?;
                        let _mrole = rd.read_i8()?;
                        let _mpow = rd.read_utf()?;
                        let _donate = rd.read_i32()?;
                        let _recv_donate = rd.read_i32()?;
                        let _cpoint = rd.read_i32()?;
                        let _cur_cpoint = rd.read_i32()?;
                        let _join_time = rd.read_i32()?;
                    }
                    if rd.remaining() > 0 {
                        let msg_cnt = rd.read_u8()? as usize;
                        for _ in 0..msg_cnt {
                            if read_clan_msg_entry(&mut rd, st).is_err() {
                                break;
                            }
                        }
                    }
                }
            }
        }
        -47 => {
            let n = rd.read_u8()? as usize;
            st.clan_candidates.clear();
            for _ in 0..n {
                let id = rd.read_i32()?;
                let name = rd.read_utf()?;
                let _slogan = rd.read_utf()?;
                let _img = rd.read_i16()?;
                let _pow = rd.read_utf()?;
                let _leader = rd.read_utf()?;
                let cur_mem = rd.read_u8()? as i32;
                let max_mem = rd.read_u8()? as i32;
                let _time = rd.read_i32()?;
                st.clan_candidates.push((id, name, cur_mem, max_mem));
            }
        }
        -3 => {
            let kind = rd.read_i8()?;
            let delta = rd.read_i32()? as i64;
            if kind == 0 || kind == 2 {
                st.power += delta;
            }
            if kind == 1 || kind == 2 {
                st.potential += delta;
            }
            if delta > 0 && (kind == 0 || kind == 2 || st.power >= 40_000_000_000) {
                st.last_exp_ms = now_ms;
                st.last_power_seen = st.power;
                // Only use EXP as ACK for non-target AoE; single/multi-target uses exact -9/45/-12/74 ACK (avoids clan-share false ACK).
                if st.last_attack_mob_ids.is_empty()
                    && st.last_attack_sent_ms > 0
                    && now_ms - st.last_attack_sent_ms <= 800
                {
                    st.last_hit_confirm_ms = now_ms;
                }
            }
        }
        -9 | 45 => handle_mob_hp_or_miss(pkt.cmd, &mut rd, st, now_ms)?,
        -12 => handle_mob_die(&mut rd, st, now_ms)?,
        74 => handle_mob_change_drop(&mut rd, st, now_ms)?,
        -14 => handle_player_drop(&mut rd, st)?,
        -13 => {
            let idx = rd.read_u8()? as usize;
            let _sys = rd.read_i8()?;
            let lvl_boss = rd.read_i8()?;
            let hp = rd.read_i64()?;
            if let Some(m) = st.mobs.get_mut(idx) {
                m.level_boss = lvl_boss;
                m.x = m.x_first;
                m.y = m.y_first;
                m.hp = hp;
                m.max_hp = hp;
                m.status = 5;
                m.is_die = false;
            }
        }
        -11 => {
            let _idx = rd.read_u8()?;
            let dmg_hp = rd.read_i64()?;
            let dmg_mp = rd.read_i64().unwrap_or(0);
            // Server-authoritative death: cmd=-11 NEVER kills without cmd=-17 (ME_DIE); clamp to 1 so Bùa Bất tử never false-dies!
            st.hp = (st.hp - dmg_hp).max(1);
            st.mp = (st.mp - dmg_mp).max(0);
        }
        68 => {
            let imid = rd.read_i16()?;
            let tid = rd.read_i16()?;
            let x = rd.read_i16()?;
            let y = rd.read_i16()?;
            let pid = rd.read_i32()?;
            if pid == -2 {
                let _ = rd.read_i16();
            }
            if !st.items.iter().any(|i| i.item_map_id == imid) {
                st.items.push(ItemMapState {
                    item_map_id: imid,
                    template_id: tid,
                    x,
                    y,
                    player_id: pid,
                });
            }
        }
        -20 => handle_my_pick_item(&mut rd, st, world)?,
        -19 => {
            // ITEM_MAP_OTHER_PICK (Controller.cs:3328-3355): remove item picked up by another player
            // so bot never blinks to ghost items!
            let imid = rd.read_i16()?;
            let _picker_cid = rd.read_i32().ok();
            st.items.retain(|i| i.item_map_id != imid);
        }
        -18 => {
            // ITEM_MAP_MY_DROP (Controller.cs:3357-3364): move dropped bag item onto map
            let bag_idx = rd.read_u8()? as usize;
            let imid = rd.read_i16()?;
            let x_end = rd.read_i16()?;
            let y_end = rd.read_i16()?;
            if let Some(slot) = st.bag.get_mut(bag_idx) {
                if let Some(dropped) = slot.take() {
                    if !st.items.iter().any(|i| i.item_map_id == imid) {
                        st.items.push(ItemMapState {
                            item_map_id: imid,
                            template_id: dropped.template_id,
                            x: x_end,
                            y: y_end,
                            player_id: st.char_id,
                        });
                    }
                }
            }
        }
        -21 => {
            let imid = rd.read_i16()?;
            st.items.retain(|i| i.item_map_id != imid);
        }
        -5 => {
            let cid = rd.read_i32()?;
            let clan_id = rd.read_i32()?;
            if let Ok(oc) = parse_other_char(cid, clan_id, &mut rd, &mut st.other_parts) {
                st.other_flags.insert(cid, oc.c_flag);
                if let Some(ex) = st.others.iter_mut().find(|c| c.char_id == cid) {
                    *ex = oc;
                } else {
                    st.others.push(oc);
                }
            }
        }
        -6 => {
            let cid = rd.read_i32()?;
            st.others.retain(|c| c.char_id != cid);
            st.other_parts.remove(&cid);
        }
        -7 => {
            let cid = rd.read_i32()?;
            let nx = rd.read_i16()?;
            let ny = rd.read_i16()?;
            if let Some(c) = st.others.iter_mut().find(|c| c.char_id == cid) {
                c.x = nx;
                c.y = ny;
            }
        }
        56 => {
            let (cid, hp) = (rd.read_i32()?, rd.read_i64()?);
            if cid == st.char_id {
                st.hp = hp;
                if hp > 0 { st.is_die = false; }
            } else if let Some(c) = st.others.iter_mut().find(|c| c.char_id == cid) {
                c.hp = hp;
                if hp <= 0 { c.is_die = true; }
            }
        }
        -17 => { st.is_die = true; st.hp = 0; }
        -16 => st.is_die = false,
        -69 => st.max_stamina = rd.read_i16()?,
        -68 => st.stamina = rd.read_i16()?,
        -76 => { let _ = crate::bot::achievement::parse_achievement_packet(&mut rd, st); }
        6 => { st.xu = rd.read_i64()?; st.luong = rd.read_i32()?; st.luong_khoa = rd.read_i32()?; }
        _ => {}
    }
    Ok(())
}

fn read_clan_msg_entry(rd: &mut Reader<'_>, st: &mut SessionState) -> io::Result<()> {
    let msg_type = rd.read_i8()?;
    let id = rd.read_i32()?;
    let player_id = rd.read_i32()?;
    let player_name = rd.read_utf()?;
    let _role = rd.read_i8()?;
    let _time = rd.read_i32()?;
    if msg_type == 0 {
        let _text = rd.read_utf()?;
        let _color = rd.read_i8()?;
    } else if msg_type == 1 {
        let recv = rd.read_i8()?;
        let max_cap = rd.read_i8()?;
        let _is_new = rd.read_i8()?;
        st.clan_bean_requests
            .retain(|r| r.id != id && (r.max_cap == 0 || r.recieve < r.max_cap));
        if max_cap > 0 && recv < max_cap {
            if st.clan_bean_requests.len() >= 32 {
                st.clan_bean_requests.remove(0);
            }
            st.clan_bean_requests.push(ClanBeanRequest {
                id,
                player_id,
                player_name,
                recieve: recv,
                max_cap,
            });
        }
    } else if msg_type == 2 {
        if let Some(ex) = st.clan_join_requests.iter_mut().find(|r| r.id == id) {
            ex.player_id = player_id;
            ex.player_name = player_name;
        } else {
            if st.clan_join_requests.len() >= 64 {
                st.clan_join_requests.remove(0);
            }
            st.clan_join_requests.push(ClanJoinRequest {
                id,
                player_id,
                player_name,
            });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put_utf(buf: &mut Vec<u8>, s: &str) {
        let b = s.as_bytes();
        buf.extend_from_slice(&(b.len() as u16).to_be_bytes());
        buf.extend_from_slice(b);
    }

    #[test]
    fn decodes_cmd_neg47_search_clan_with_2byte_img_id() {
        let world = SharedWorld::load(std::path::Path::new("nonexistent"));
        let mut st = SessionState::default();
        let mut data = Vec::new();
        data.push(2u8); // 2 clans
        for (id, name, img_id, cur, max) in [(101i32, "BangAlpha", 512i16, 4u8, 10u8), (202, "BangBeta", 1024, 9, 10)] {
            data.extend_from_slice(&id.to_be_bytes());
            put_utf(&mut data, name);
            put_utf(&mut data, "slogan");
            data.extend_from_slice(&img_id.to_be_bytes()); // i16 (2 bytes!) per Controller.cs:1650
            put_utf(&mut data, "10M");
            put_utf(&mut data, "Leader");
            data.push(cur);
            data.push(max);
            data.extend_from_slice(&123456i32.to_be_bytes());
        }
        let pkt = Packet { cmd: -47, data };
        let _ = handle_packet(&pkt, &mut st, &world, 1000);
        assert_eq!(st.clan_candidates.len(), 2);
        assert_eq!(st.clan_candidates[0], (101, "BangAlpha".into(), 4, 10));
        assert_eq!(st.clan_candidates[1], (202, "BangBeta".into(), 9, 10));
    }

    #[test]
    fn cmd33_empty_payload_loads_static_npc_template_menus_for_karin() {
        let world = SharedWorld::load(std::path::Path::new("nonexistent"));
        if let Ok(mut m) = world.meta.write() {
            m.npcs.insert(
                18,
                crate::world::shared::NpcTemplateMeta {
                    id: 18,
                    name: "Thần Mèo Karin".into(),
                    menus: vec![
                        vec!["Nói chuyện".into()],
                        vec!["Tập luyện".into(), "Tập luyện với Thần Mèo".into(), "Thách đấu Thần Mèo".into()],
                    ],
                },
            );
        }
        let mut st = SessionState::default();
        st.last_opened_npc_id = 18;
        let _ = handle_packet(&Packet { cmd: 33, data: Vec::new() }, &mut st, &world, 1000);
        let menu = st.menu.expect("cmd=33 len=0 must load static NpcTemplate[18] menus");
        assert_eq!(menu.npc_id, 18);
        assert!(menu.use_cmd22);
        assert_eq!(menu.options, vec!["Nói chuyện", "Tập luyện"]);
        assert_eq!(menu.sub_options[1], vec!["Tập luyện với Thần Mèo", "Thách đấu Thần Mèo"]);
    }
}
