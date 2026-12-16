use std::collections::HashMap;
use std::io;
use std::sync::Arc;

use crate::proto::codec::Reader;
use crate::world::shared::{ItemTemplateMeta, MobTemplateMeta, NpcTemplateMeta, SharedWorld, SkillMeta};

pub fn parse_tile_set(rd: &mut Reader<'_>, world: &Arc<SharedWorld>) -> io::Result<()> {
    let n_tile = rd.read_u8()? as usize;
    let mut sets = Vec::with_capacity(n_tile);
    for _ in 0..n_tile {
        // TeaMobi v250 sends n_tile=37 with only 36 sets (1670B), hitting EOF at tile=36.
        // Official Controller.cs mutates TileMap.tileType[0..35] in-place before catching EOF,
        // so we commit all complete sets parsed before EOF instead of discarding the entire table.
        let Ok(n_type_raw) = rd.read_i8() else { break };
        if n_type_raw < 0 {
            break;
        }
        let n_type = n_type_raw as usize;
        let mut rules = Vec::with_capacity(n_type);
        let mut eof = false;
        for _ in 0..n_type {
            let (Ok(mask), Ok(n_idx_raw)) = (rd.read_i32(), rd.read_i8()) else {
                eof = true;
                break;
            };
            if n_idx_raw < 0 {
                eof = true;
                break;
            }
            let Ok(indices) = rd.read_bytes(n_idx_raw as usize) else {
                eof = true;
                break;
            };
            rules.push((mask, indices.to_vec()));
        }
        if !rules.is_empty() || !eof {
            sets.push(rules);
        }
        if eof {
            break;
        }
    }
    if !sets.is_empty() {
        if let Ok(mut w) = world.tile_sets.write() {
            w.sets = sets;
        }
    }
    Ok(())
}

pub fn parse_update_map(rd: &mut Reader<'_>, world: &Arc<SharedWorld>) -> io::Result<()> {
    let vc_map = rd.read_i8()?;
    let n_maps = rd.read_u16()? as usize;
    let mut map_names = Vec::with_capacity(n_maps);
    for _ in 0..n_maps {
        map_names.push(rd.read_utf()?);
    }
    let n_npc = rd.read_u8()? as usize;
    let mut npcs = HashMap::with_capacity(n_npc);
    for id in 0..n_npc {
        let name = rd.read_utf()?;
        let _h = rd.read_i16()?;
        let _b = rd.read_i16()?;
        let _l = rd.read_i16()?;
        let n_menu = rd.read_u8()? as usize;
        let mut menus = Vec::with_capacity(n_menu);
        for _ in 0..n_menu {
            let n_opt = rd.read_u8()? as usize;
            let mut row = Vec::with_capacity(n_opt);
            for _ in 0..n_opt {
                row.push(rd.read_utf()?);
            }
            menus.push(row);
        }
        npcs.insert(id as i8, NpcTemplateMeta { id: id as i8, name, menus });
    }
    let n_mob = rd.read_u16()? as usize;
    let mut mobs = HashMap::with_capacity(n_mob);
    for id in 0..n_mob {
        let mob_type = rd.read_i8()?;
        let name = rd.read_utf()?;
        let hp = rd.read_i64()?;
        let _rm = rd.read_i8()?;
        let _sp = rd.read_i8()?;
        let _dt = rd.read_i8()?;
        mobs.insert(
            id as i16,
            MobTemplateMeta {
                id: id as i16,
                mob_type,
                name,
                hp,
            },
        );
    }
    if let Ok(mut m) = world.meta.write() {
        m.vs_map = vc_map;
        m.has_map = true;
        m.map_names = map_names;
        m.npcs = npcs;
        m.mobs = mobs;
    }
    Ok(())
}

pub fn parse_update_skill(rd: &mut Reader<'_>, world: &Arc<SharedWorld>) -> io::Result<()> {
    let vc_skill = rd.read_i8()?;
    let n_opt = rd.read_u8()? as usize;
    for _ in 0..n_opt {
        let _ = rd.read_utf()?;
    }
    let n_class = rd.read_u8()? as usize;
    let mut skills = HashMap::new();
    for _ in 0..n_class {
        let _cname = rd.read_utf()?;
        let n_tpl = rd.read_u8()? as usize;
        for _ in 0..n_tpl {
            let tpl_id = rd.read_i8()?;
            let name = rd.read_utf()?;
            let _max_pt = rd.read_i8()?;
            let mana_use_type = rd.read_i8()?;
            let skill_type = rd.read_i8()?;
            let _icon = rd.read_i16()?;
            let _dam_info = rd.read_utf()?;
            let _desc = rd.read_utf()?;
            let n_sk = rd.read_u8()? as usize;
            for _ in 0..n_sk {
                let skill_id = rd.read_i16()?;
                let point = rd.read_i8()?;
                let _pow = rd.read_i64()?;
                let mana_use = rd.read_i16()?;
                let cooldown_ms = rd.read_i32()?;
                let dx = rd.read_i16()?;
                let dy = rd.read_i16()?;
                let max_fight = rd.read_i8()?;
                let damage = rd.read_i16()?;
                let _price = rd.read_i16()?;
                let _more = rd.read_utf()?;
                skills.insert(
                    skill_id,
                    SkillMeta {
                        skill_id,
                        template_id: tpl_id,
                        point,
                        name: name.clone(),
                        skill_type,
                        mana_use_type,
                        mana_use,
                        cooldown_ms,
                        dx,
                        dy,
                        max_fight,
                        damage,
                    },
                );
            }
        }
    }
    if let Ok(mut m) = world.meta.write() {
        m.vs_skill = vc_skill;
        m.has_skill = true;
        m.skills = skills;
    }
    Ok(())
}

pub fn parse_item_new(rd: &mut Reader<'_>, world: &Arc<SharedWorld>, forced_type: Option<i8>) -> io::Result<i8> {
    let vc_item = rd.read_i8()?;
    let t = match forced_type {
        Some(ft) => {
            let _ = rd.read_i8()?;
            ft
        }
        None => rd.read_i8()?,
    };
    if t == 0 {
        let n = rd.read_i16()?.max(0) as usize;
        let mut opt_names = HashMap::with_capacity(n);
        for id in 0..n {
            let name = rd.read_utf()?;
            let _opt_type = rd.read_i8()?;
            opt_names.insert(id as i16, name);
        }
        if let Ok(mut m) = world.meta.write() {
            m.option_names = opt_names;
        }
    } else if t == 1 {
        let n = rd.read_u16()? as usize;
        let mut items = HashMap::with_capacity(n);
        for id in 0..n {
            let item_type = rd.read_i8()?;
            let gender = rd.read_i8()?;
            let name = rd.read_utf()?;
            let _desc = rd.read_utf()?;
            let _lvl = rd.read_i8()?;
            let str_req = rd.read_i32()?;
            let _icon = rd.read_i16()?;
            let _part = rd.read_i16()?;
            let _is_up = rd.read_bool()?;
            items.insert(
                id as i16,
                ItemTemplateMeta {
                    id: id as i16,
                    item_type,
                    gender,
                    name,
                    str_require: str_req,
                },
            );
        }
        if let Ok(mut m) = world.meta.write() {
            m.vs_item = vc_item;
            m.has_item = true;
            m.items = items;
        }
    }
    Ok(t)
}
