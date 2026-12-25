use std::io;

use crate::proto::codec::Reader;
use crate::state::{ClanEmblem, ItemOption, SessionState, ShopItem};

/// Decode `cmd = -44` (`OPEN_SHOP`), mirroring `Controller.cs:2416-2538`.
pub fn parse_shop(rd: &mut Reader<'_>, st: &mut SessionState) {
    st.shop_open = true;
    st.shop_type = -1;
    st.menu = None;
    st.shop_items.clear();

    let start = rd.pos();
    if let Ok((st_type, items)) = parse_shop_inner(rd, false) {
        st.shop_type = st_type;
        st.shop_items = items;
        return;
    }
    rd.set_pos(start);
    if let Ok((st_type, items)) = parse_shop_inner(rd, true) {
        st.shop_type = st_type;
        st.shop_items = items;
    }
}

fn parse_shop_inner(rd: &mut Reader<'_>, legacy_opt: bool) -> io::Result<(i8, Vec<ShopItem>)> {
    let shop_type = rd.read_i8()?;
    let n_tabs = rd.read_u8()? as usize;
    let mut out = Vec::new();
    for _ in 0..n_tabs {
        let _tab_name = rd.read_utf()?;
        if shop_type == 2 {
            let _max_page = rd.read_u8()?;
        }
        let n_items = rd.read_u8()? as usize;
        for _ in 0..n_items {
            let tpl = rd.read_i16()?;
            if tpl == -1 {
                continue;
            }
            let mut buy_coin = 0i32;
            let mut buy_gold = 0i32;
            let mut buy_spec = 0i32;
            let mut is_buy_spec = false;
            let mut power_require = 0i64;
            match shop_type {
                8 => {
                    buy_coin = rd.read_i32()?;
                    buy_gold = rd.read_i32()?;
                    let _qty = rd.read_i32()?;
                }
                4 => {
                    let _reason = rd.read_utf()?;
                }
                0 => {
                    buy_coin = rd.read_i32()?;
                    buy_gold = rd.read_i32()?;
                }
                1 => {
                    power_require = rd.read_i64()?;
                }
                2 => {
                    let _iid = rd.read_i16()?;
                    buy_coin = rd.read_i32()?;
                    buy_gold = rd.read_i32()?;
                    let _btype = rd.read_i8()?;
                    let _qty = rd.read_i32()?;
                    let _isme = rd.read_i8()?;
                }
                3 => {
                    let _icon_spec = rd.read_i16()?;
                    buy_spec = rd.read_i32()?;
                    is_buy_spec = true;
                }
                _ => {}
            }
            let n_opt = rd.read_u8()? as usize;
            let mut options = Vec::with_capacity(n_opt);
            for _ in 0..n_opt {
                let (id, param) = if legacy_opt {
                    (rd.read_u8()? as i16, rd.read_u16()? as i32)
                } else {
                    (rd.read_i16()?, rd.read_i32()?)
                };
                options.push(ItemOption { id, param });
            }
            let _new_item = rd.read_i8()?;
            let has_part = rd.read_i8()?;
            if has_part == 1 {
                let _head = rd.read_i16()?;
                let _body = rd.read_i16()?;
                let _leg = rd.read_i16()?;
                let _bag = rd.read_i16()?;
            }
            if shop_type == 2 && rd.remaining() >= 2 {
                let _seller = rd.read_utf()?;
            }
            out.push(ShopItem {
                template_id: tpl,
                buy_coin,
                buy_gold,
                buy_spec,
                is_buy_spec,
                power_require,
                options,
            });
        }
    }
    Ok((shop_type, out))
}

/// Decode `cmd = -46` (`GET_CLAN` emblem list), mirroring `Controller.cs:1720-1755`.
pub fn parse_clan_emblems(rd: &mut Reader<'_>, st: &mut SessionState) -> io::Result<()> {
    let action = rd.read_i8()?;
    if action == 1 || action == 3 {
        st.clan_emblems.clear();
        let n = rd.read_i16()?.max(0) as usize;
        for _ in 0..n {
            let id = rd.read_i16()?;
            let name = rd.read_utf()?;
            let xu = rd.read_i32()?;
            let luong = rd.read_i32()?;
            st.clan_emblems.push(ClanEmblem { id, name, xu, luong });
        }
    }
    Ok(())
}
