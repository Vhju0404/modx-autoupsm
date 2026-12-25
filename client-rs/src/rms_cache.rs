//! Strict visual-only RMS cache seeding & periodic persistence for Pure Rust NRO v250 client.
//! Shares public sprites (`Small*`, `Mob*`, `Effect*`, `ImgByName*`, `x1Big*`, `NR_*`) between
//! `%LOCALAPPDATA%\nro-client-rs\rms` and `game\rms_cache` while strictly isolating account keys
//! (`acc`, `pass`, `svselect`, `userAo*`, `check`).

use std::fs;
use std::path::{Path, PathBuf};

pub fn local_shared_rms_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .map(|p| p.join("nro-client-rs").join("rms"))
}

pub fn is_public_visual_rms_file(name: &str, zoom: i32) -> bool {
    let z = zoom.clamp(1, 4);
    let z_big = format!("x{}", z);
    let z_small = format!("{}Small", z);
    let z_bg = format!("{}bgItem", z);
    let z_mob = format!("{}Mob", z);
    let z_eff = format!("{}Effect", z);
    let z_img = format!("{}ImgByName", z);
    name.starts_with(&z_big)
        || name.starts_with(&z_small)
        || name.starts_with(&z_bg)
        || name.starts_with(&z_mob)
        || name.starts_with(&z_eff)
        || name.starts_with(&z_img)
        || matches!(
            name,
            "NR_image"
                | "NR_part"
                | "NR_dart"
                | "NR_arrow"
                | "NR_effect"
                | "ResVersion"
                | "NRdataVersion"
        )
}

fn copy_whitelisted_into(src_dir: &Path, dst_dir: &Path, zoom: i32, overwrite_ver: bool) {
    let Ok(entries) = fs::read_dir(src_dir) else {
        return;
    };
    let _ = fs::create_dir_all(dst_dir);
    let pid = std::process::id();
    for ent in entries.flatten() {
        let fname = ent.file_name();
        let Some(name) = fname.to_str() else {
            continue;
        };
        if !is_public_visual_rms_file(name, zoom) || !ent.path().is_file() {
            continue;
        }
        let is_ver = matches!(name, "ResVersion" | "NRdataVersion");
        let dst = dst_dir.join(name);
        if dst.exists() && !(overwrite_ver && is_ver) {
            continue;
        }
        let tmp = dst_dir.join(format!(".tmp_{}_{}", pid, name));
        if fs::copy(ent.path(), &tmp).is_ok() {
            if fs::rename(&tmp, &dst).is_err() {
                let _ = fs::remove_file(&tmp);
            }
        }
    }
}

pub fn seed_public_visual_cache(temp_rms_dir: &Path, portable_cache: Option<&Path>, zoom: i32) {
    if let Some(local_dir) = local_shared_rms_dir() {
        if local_dir.is_dir() {
            copy_whitelisted_into(&local_dir, temp_rms_dir, zoom, false);
        }
    }
    if let Some(portable) = portable_cache {
        if portable.is_dir() {
            copy_whitelisted_into(portable, temp_rms_dir, zoom, false);
        }
    }
}

pub fn persist_public_visual_cache(temp_rms_dir: &Path, portable_cache: Option<&Path>, zoom: i32) {
    if let Some(portable) = portable_cache {
        copy_whitelisted_into(temp_rms_dir, portable, zoom, true);
    }
    if let Some(local_dir) = local_shared_rms_dir() {
        copy_whitelisted_into(temp_rms_dir, &local_dir, zoom, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_visual_whitelist_keeps_sprites_and_rejects_account_keys() {
        assert!(is_public_visual_rms_file("1Small13221", 1));
        assert!(is_public_visual_rms_file("1MobPixels_54", 1));
        assert!(is_public_visual_rms_file("1MobMeta_54", 1));
        assert!(is_public_visual_rms_file("NR_image", 1));
        for forbidden in ["acc", "pass", "svselect", "userAo0", "passAo0", "check", "NRlink3"] {
            assert!(!is_public_visual_rms_file(forbidden, 1));
        }
    }
}
