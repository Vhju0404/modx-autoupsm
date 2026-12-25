//! Visual static/resource packet persistence for the Full-Rust 1-to-1 `nro-viewer.exe` renderer.
//! Saves `cmd=-87` (`NR_part`, `NR_image`, `NR_skill`, `NR_dart`, `NR_arrow`, `NR_effect`),
//! `cmd=11` (`{z}MobMeta_{id}` + `{z}MobPixels_{id}`), and `cmd=-67` (`{z}Small{id}`)
//! directly into `game\rms_cache\` in exact `nro-engine::RmsStore` format.

use std::io;
use std::sync::Arc;

use crate::proto::codec::Reader;
use crate::world::shared::SharedWorld;

pub fn handle_update_data_visual(rd: &mut Reader<'_>, world: &Arc<SharedWorld>) -> io::Result<i8> {
    let vc_data = rd.read_i8()?;
    let read_opt = |r: &mut Reader<'_>| -> Vec<u8> {
        if r.remaining() < 4 {
            return Vec::new();
        }
        r.read_byte_array_i32().unwrap_or_default()
    };
    let blobs = [
        ("NR_dart", read_opt(rd)),
        ("NR_arrow", read_opt(rd)),
        ("NR_effect", read_opt(rd)),
        ("NR_image", read_opt(rd)),
        ("NR_part", read_opt(rd)),
        ("NR_skill", read_opt(rd)),
    ];
    for (key, data) in blobs {
        if !data.is_empty() {
            world.save_rms_cache(key, &data);
        }
    }
    Ok(vc_data)
}

/// Decode `cmd = 11` (`MobTemplatePacket`, matches `nro-proto/src/rx_static.rs:586`)
/// and persist `{z}MobMeta_{id}` + `{z}MobPixels_{id}` for zoom 1 and 2.
pub fn handle_mob_template_visual(rd: &mut Reader<'_>, world: &Arc<SharedWorld>) -> io::Result<()> {
    let template_id = rd.read_i16()?;
    if template_id < 0 {
        return Ok(());
    }
    let new_boss_flag = rd.read_i8()?;
    let metadata = rd.read_byte_array_i32()?;
    let image_bytes = rd.read_byte_array_i32()?;
    let type_data = rd.read_i8().unwrap_or(0);
    if metadata.is_empty() || image_bytes.len() < 8 {
        return Ok(());
    }
    let mut rec = Vec::with_capacity(6 + metadata.len());
    rec.push(new_boss_flag as u8);
    rec.push(type_data as u8);
    rec.extend_from_slice(&(metadata.len() as i32).to_be_bytes());
    rec.extend_from_slice(&metadata);
    for z in [1i32, 2i32] {
        world.save_rms_cache(&format!("{z}MobPixels_{template_id}"), &image_bytes);
        world.save_rms_cache(&format!("{z}MobMeta_{template_id}"), &rec);
    }
    Ok(())
}

/// Decode `cmd = -67` (`IconPacket`, matches `nro-proto/src/rx_static.rs:517`)
/// and persist `{z}Small{id}` for zoom 1 and 2.
pub fn handle_icon_visual(rd: &mut Reader<'_>, world: &Arc<SharedWorld>) -> io::Result<()> {
    let id = rd.read_i32()?;
    if id < 0 {
        return Ok(());
    }
    let image_bytes = rd.read_byte_array_i32()?;
    if image_bytes.len() < 8 {
        return Ok(());
    }
    for z in [1i32, 2i32] {
        world.save_rms_cache(&format!("{z}Small{id}"), &image_bytes);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn persists_update_data_and_mob_and_icon_to_rms_cache() {
        let tmp = std::env::temp_dir().join(format!(
            "swarm_rx_visual_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&tmp);
        let res_dir = tmp.join("assets").join("files").join("res");
        let _ = fs::create_dir_all(&res_dir);
        let world = SharedWorld::load(&res_dir);

        // 1. cmd=-87 updateData
        let mut raw = vec![7u8]; // vc_data = 7
        for blob in [b"DART".as_slice(), b"ARR", b"EFF", b"IMG_DATA", b"PART_DATA", b"SKL"] {
            raw.extend_from_slice(&(blob.len() as i32).to_be_bytes());
            raw.extend_from_slice(blob);
        }
        let mut rd = Reader::new(&raw);
        assert_eq!(handle_update_data_visual(&mut rd, &world).unwrap(), 7);
        assert!(world.has_rms_cache("NR_part"));
        assert!(world.has_rms_cache("NR_image"));
        assert_eq!(fs::read(world.rms_cache_dir().join("NR_part")).unwrap(), b"PART_DATA");

        // 2. cmd=11 MobTemplate
        let mut mraw = Vec::new();
        mraw.extend_from_slice(&5i16.to_be_bytes());
        mraw.push(0); // new_boss_flag
        mraw.extend_from_slice(&4i32.to_be_bytes());
        mraw.extend_from_slice(b"META");
        mraw.extend_from_slice(&8i32.to_be_bytes());
        mraw.extend_from_slice(b"\x89PNG\r\n\x1a\n");
        mraw.push(0); // type_data
        let mut mrd = Reader::new(&mraw);
        handle_mob_template_visual(&mut mrd, &world).unwrap();
        assert!(world.has_rms_cache("1MobMeta_5"));
        assert!(world.has_rms_cache("1MobPixels_5"));

        // 3. cmd=-67 Icon
        let mut iraw = Vec::new();
        iraw.extend_from_slice(&420i32.to_be_bytes());
        iraw.extend_from_slice(&8i32.to_be_bytes());
        iraw.extend_from_slice(b"\x89PNG\r\n\x1a\n");
        let mut ird = Reader::new(&iraw);
        handle_icon_visual(&mut ird, &world).unwrap();
        assert!(world.has_rms_cache("1Small420"));

        let _ = fs::remove_dir_all(&tmp);
    }
}
