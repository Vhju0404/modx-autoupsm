//! On-demand lazy loader & cache for real NRO `.cpx` map tiles, backgrounds, and race icons.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::cpx::{load_cpx_file, RgbaImage};

pub struct AssetCache {
    res_x1_dir: PathBuf,
    tilesets: HashMap<i8, HashMap<u8, RgbaImage>>,
    bgs: HashMap<i8, Vec<RgbaImage>>,
    pub heads: [Option<RgbaImage>; 3],
}

impl AssetCache {
    pub fn new(assets_root: &Path) -> Self {
        let candidates = [
            assets_root.join("files").join("res").join("x1"),
            assets_root.join("res").join("x1"),
            assets_root.to_path_buf(),
        ];
        let res_x1_dir = candidates
            .into_iter()
            .find(|p| p.join("t").is_dir() || p.join("bg").is_dir())
            .unwrap_or_else(|| assets_root.join("files").join("res").join("x1"));

        let heads = [
            load_cpx_file(&res_x1_dir.join("iconhead_0.cpx")),
            load_cpx_file(&res_x1_dir.join("iconhead_1.cpx")),
            load_cpx_file(&res_x1_dir.join("iconhead_2.cpx")),
        ];

        Self {
            res_x1_dir,
            tilesets: HashMap::new(),
            bgs: HashMap::new(),
            heads,
        }
    }

    pub fn get_tileset(&mut self, tile_id: i8) -> &HashMap<u8, RgbaImage> {
        if !self.tilesets.contains_key(&tile_id) {
            let mut set = HashMap::new();
            let dir = self.res_x1_dir.join("t").join(tile_id.max(1).to_string());
            if let Ok(rd) = std::fs::read_dir(&dir) {
                for ent in rd.flatten() {
                    let path = ent.path();
                    if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                        if let Some(num_str) = stem.strip_prefix("t_") {
                            if let Ok(idx) = num_str.parse::<u8>() {
                                if let Some(img) = load_cpx_file(&path) {
                                    set.insert(idx, img);
                                }
                            }
                        }
                    }
                }
            }
            self.tilesets.insert(tile_id, set);
        }
        self.tilesets.get(&tile_id).unwrap()
    }

    pub fn get_bg_layers(&mut self, bg_id: i8) -> &[RgbaImage] {
        if !self.bgs.contains_key(&bg_id) {
            let mut layers = Vec::new();
            let bg_dir = self.res_x1_dir.join("bg");
            let id = bg_id.max(0);
            // NRO layers are named b<bg_id>0.cpx, b<bg_id>1.cpx, b<bg_id>2.cpx, b<bg_id>3.cpx
            // Drawn back-to-front: 3 -> 2 -> 1 -> 0
            for layer in (0..=3).rev() {
                let p = bg_dir.join(format!("b{}{}.cpx", id, layer));
                if let Some(img) = load_cpx_file(&p) {
                    layers.push(img);
                }
            }
            self.bgs.insert(bg_id, layers);
        }
        self.bgs.get(&bg_id).map(|v| v.as_slice()).unwrap_or(&[])
    }
}
