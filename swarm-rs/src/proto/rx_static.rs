use std::collections::HashMap;
use std::io;
use std::sync::Arc;

use crate::proto::codec::Reader;
use crate::world::shared::{ItemTemplateMeta, MobTemplateMeta, NpcTemplateMeta, SharedWorld, SkillMeta};

pub fn parse_tile_set(rd: &mut Reader<'_>, world: &Arc<SharedWorld>) -> io::Result<()> {
    // Match official TeaMobi `Controller.cs:950-974` (`case -82`): signed counts + incremental commit so
    // servers whose `tile_set_info` header count exceeds serialized entries (e.g. Super 2 `n_tile=37`)
    // preserve every complete tileset parsed before EOF instead of leaving `tile_types` all-zero.
    let n_tile_raw = rd.read_i8()?;
    if n_tile_raw <= 0 {
        return Ok(());
    }
    let n_tile = n_tile_raw as usize;
    let mut sets = Vec::with_capacity(n_tile);
    let mut truncated = false;
    for _ in 0..n_tile {
        let Ok(n_type_raw) = rd.read_i8() else {
            truncated = true;
            break;
        };
        if n_type_raw < 0 {
            truncated = true;
            break;
        }
        let n_type = n_type_raw as usize;
        let mut rules = Vec::with_capacity(n_type);
        let mut rule_err = false;
        for _ in 0..n_type {
            let Ok(mask) = rd.read_i32() else {
                rule_err = true;
                break;
            };
            let Ok(n_idx_raw) = rd.read_i8() else {
                rule_err = true;
                break;
            };
            if n_idx_raw < 0 {
                rule_err = true;
                break;
            }
            let Ok(indices) = rd.read_bytes(n_idx_raw as usize) else {
                rule_err = true;
                break;
            };
            rules.push((mask, indices.to_vec()));
        }
        if !rules.is_empty() || !rule_err {
            sets.push(rules);
        }
        if rule_err {
            truncated = true;
            break;
        }
    }
    if truncated {
        use std::sync::atomic::{AtomicBool, Ordering};
        static LOGGED_PARTIAL: AtomicBool = AtomicBool::new(false);
        if !LOGGED_PARTIAL.swap(true, Ordering::Relaxed) {
            eprintln!(
                "[TILE_SET] partial parse preserved {}/{} sets (pos={} rem={})",
                sets.len(),
                n_tile,
                rd.pos(),
                rd.remaining()
            );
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
    let mut npc_parts = HashMap::with_capacity(n_npc);
    for id in 0..n_npc {
        let name = rd.read_utf()?;
        let h = rd.read_i16()?;
        let b = rd.read_i16()?;
        let l = rd.read_i16()?;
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
        npc_parts.insert(id as i8, (h, b, l));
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
        m.npc_parts = npc_parts;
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
        let mut item_icons = HashMap::with_capacity(n);
        let mut item_parts = HashMap::with_capacity(n);
        for id in 0..n {
            let item_type = rd.read_i8()?;
            let gender = rd.read_i8()?;
            let name = rd.read_utf()?;
            let _desc = rd.read_utf()?;
            let _lvl = rd.read_i8()?;
            let str_req = rd.read_i32()?;
            let icon = rd.read_i16()?;
            let part = rd.read_i16()?;
            let _is_up = rd.read_bool()?;
            item_icons.insert(id as i16, icon);
            item_parts.insert(id as i16, part);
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
            m.item_icons = item_icons;
            m.item_parts = item_parts;
        }
    }
    Ok(t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::shared::MapGrid;
    use std::path::Path;

    #[test]
    fn parse_tile_set_preserves_completed_sets_on_trailing_eof() {
        let world = SharedWorld::load(Path::new("."));
        // Header claims 37 tilesets (like Super 2 `0x25`), but payload only serializes 5 complete sets.
        let mut buf: Vec<u8> = vec![37];
        for _ in 0..5 {
            buf.push(2); // 2 rules
            buf.extend_from_slice(&2i32.to_be_bytes()); // T_TOP = 2
            buf.push(3);
            buf.extend_from_slice(&[7, 10, 16]);
            buf.extend_from_slice(&4096i32.to_be_bytes()); // T_SOLIDGROUND = 4096
            buf.push(2);
            buf.extend_from_slice(&[18, 3]);
        }
        let mut rd = Reader::new(&buf);
        parse_tile_set(&mut rd, &world).expect("truncated cmd -82 must still succeed");

        let grid = MapGrid { tmw: 4, tmh: 1, maps: vec![0, 16, 18, 7] };
        let types = world.build_tile_types(5, &grid);
        assert_eq!(types, vec![0, 2, 4096, 2], "tile_id=5 must retain T_TOP & T_SOLIDGROUND");
    }
}
