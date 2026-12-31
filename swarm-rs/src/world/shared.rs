use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

pub const TILE_SIZE: i16 = 24;
pub const T_TOP: i32 = 2;

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct SkillMeta {
    pub skill_id: i16,
    pub template_id: i8,
    pub point: i8,
    pub name: String,
    pub skill_type: i8, // 1=attack, 2=buff/support, 3=special, 4=passive
    pub mana_use_type: i8,
    pub mana_use: i16,
    pub cooldown_ms: i32,
    pub dx: i16,
    pub dy: i16,
    pub max_fight: i8,
    pub damage: i16,
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct ItemTemplateMeta {
    pub id: i16,
    pub item_type: i8, // 0=ao,1=quan,2=gang,3=giay,4=rada,6=dau,12=ngoc...
    pub gender: i8,
    pub name: String,
    pub str_require: i32,
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct MobTemplateMeta {
    pub id: i16,
    pub mob_type: i8,
    pub name: String,
    pub hp: i64,
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct NpcTemplateMeta {
    pub id: i8,
    pub name: String,
    pub menus: Vec<Vec<String>>,
}

#[derive(Clone, Default)]
pub struct TileSetTable {
    /// `sets[tile_id - 1]` = list of `(type_bitmask, tile_indices)`.
    pub sets: Vec<Vec<(i32, Vec<u8>)>>,
}

impl TileSetTable {
    pub fn build_types(&self, tile_id: i8, maps: &[u8]) -> Vec<i32> {
        let mut types = vec![0i32; maps.len()];
        let idx = (tile_id as i32) - 1;
        if idx < 0 || (idx as usize) >= self.sets.len() {
            return types;
        }
        let rules = &self.sets[idx as usize];
        for (i, &cell) in maps.iter().enumerate() {
            let mut mask = 0i32;
            for (bit, indices) in rules {
                if indices.contains(&cell) {
                    mask |= *bit;
                }
            }
            types[i] = mask;
        }
        types
    }
}

#[derive(Clone)]
pub struct MapGrid {
    pub tmw: u16,
    pub tmh: u16,
    pub maps: Vec<u8>,
}

impl MapGrid {
    pub fn pxw(&self) -> i16 {
        (self.tmw as i16).saturating_mul(TILE_SIZE)
    }

    pub fn pxh(&self) -> i16 {
        (self.tmh as i16).saturating_mul(TILE_SIZE)
    }

    pub fn tile_type_at_pixel(&self, types: &[i32], px: i16, py: i16) -> i32 {
        if px < 0 || py < 0 || self.tmw == 0 || self.tmh == 0 {
            return 0;
        }
        let tx = (px / TILE_SIZE) as usize;
        let ty = (py / TILE_SIZE) as usize;
        if tx >= self.tmw as usize || ty >= self.tmh as usize {
            return 0;
        }
        types.get(ty * self.tmw as usize + tx).copied().unwrap_or(0)
    }

    /// Nearest valid walkable `T_TOP` surface tile (never sinks under floor crust).
    pub fn find_floor_y(&self, types: &[i32], x: i16, ref_y: i16) -> i16 {
        let pxw = self.pxw();
        let pxh = self.pxh();
        if pxw <= 0 || pxh <= 0 || types.is_empty() {
            return ref_y;
        }
        let cx = x.clamp(TILE_SIZE, (pxw - TILE_SIZE).max(TILE_SIZE));
        if let Some(fy) = crate::world::ground_guard::find_walkable_floor_y(self, types, cx, ref_y) {
            return fy;
        }
        let start_y = ((ref_y.clamp(TILE_SIZE, pxh - TILE_SIZE)) / TILE_SIZE) * TILE_SIZE;
        let mut y = start_y;
        while y < pxh - TILE_SIZE {
            if (self.tile_type_at_pixel(types, cx, y) & T_TOP) == T_TOP {
                return y;
            }
            y += TILE_SIZE;
        }
        let mut y2 = start_y;
        while y2 >= TILE_SIZE {
            if (self.tile_type_at_pixel(types, cx, y2) & T_TOP) == T_TOP {
                return y2;
            }
            y2 -= TILE_SIZE;
        }
        ref_y
    }
}

/// Mirror `GameOps.ComputeSafeStepY` (Vực maima [12] cliff-clear + exact portal snap + air map).
#[allow(dead_code)]
pub fn compute_safe_step_y(raw_y: i16, surface_y: i16, is_final_exact: bool, is_air_map: bool) -> i16 {
    if is_final_exact || is_air_map {
        return raw_y;
    }
    if surface_y > 0 && surface_y < raw_y {
        surface_y
    } else {
        raw_y
    }
}

pub fn compute_bounded_step_y(
    cur_y: i16,
    raw_y: i16,
    surface_y: i16,
    max_step_px: i16,
    is_final_exact: bool,
    is_air_map: bool,
) -> i16 {
    let step = max_step_px.max(24);
    let mut y = raw_y;
    if !is_final_exact && !is_air_map && surface_y > 0 && surface_y < raw_y && cur_y - surface_y <= step {
        y = surface_y;
    }
    y.clamp(cur_y.saturating_sub(step), cur_y.saturating_add(step))
}

pub fn is_map_grid_too_small(tmw: u16, tmh: u16, max_req_x: i16, max_req_y: i16) -> bool {
    if tmw == 0 || tmh == 0 {
        return true;
    }
    let pxw = (tmw as i32).saturating_mul(TILE_SIZE as i32);
    let pxh = (tmh as i32).saturating_mul(TILE_SIZE as i32);
    (max_req_x as i32) > pxw || (max_req_y as i32) > pxh
}

pub fn expand_map_grid_to_fit(grid: &MapGrid, max_req_x: i16, max_req_y: i16) -> MapGrid {
    let old_w = grid.tmw as usize;
    let old_h = grid.tmh as usize;
    let req_w = (((max_req_x.max(0) as usize) + (TILE_SIZE as usize - 1)) / (TILE_SIZE as usize)).max(old_w).clamp(1, 512);
    let req_h = (((max_req_y.max(0) as usize) + (TILE_SIZE as usize - 1)) / (TILE_SIZE as usize)).max(old_h).clamp(1, 256);
    let mut next = vec![0u8; req_w * req_h];
    if old_w > 0 && old_h > 0 && !grid.maps.is_empty() {
        let copy_h = old_h.min(req_h);
        let copy_w = old_w.min(req_w);
        for y in 0..copy_h {
            let old_row = y * old_w;
            let new_row = y * req_w;
            let last_tile = grid.maps.get(old_row + copy_w - 1).copied().unwrap_or(0);
            for x in 0..req_w {
                next[new_row + x] = if x < copy_w {
                    grid.maps.get(old_row + x).copied().unwrap_or(0)
                } else {
                    last_tile
                };
            }
        }
    }
    MapGrid {
        tmw: req_w as u16,
        tmh: req_h as u16,
        maps: next,
    }
}

pub fn is_air_map(map_id: u16) -> bool {
    matches!(map_id, 45 | 46 | 48)
}

pub fn is_offline_map(map_id: u16) -> bool {
    matches!(map_id, 21 | 22 | 23 | 39 | 40 | 41)
}

#[derive(Default)]
pub struct StaticMeta {
    pub vs_data: i8,
    pub vs_map: i8,
    pub vs_skill: i8,
    pub vs_item: i8,
    pub has_data: bool,
    pub has_map: bool,
    pub has_skill: bool,
    pub has_item: bool,
    pub map_names: Vec<String>,
    pub npcs: HashMap<i8, NpcTemplateMeta>,
    pub npc_parts: HashMap<i8, (i16, i16, i16)>,
    pub mobs: HashMap<i16, MobTemplateMeta>,
    pub skills: HashMap<i16, SkillMeta>,
    pub items: HashMap<i16, ItemTemplateMeta>,
    pub item_icons: HashMap<i16, i16>,
    pub item_parts: HashMap<i16, i16>,
    pub option_names: HashMap<i16, String>,
}

#[derive(Default, Clone)]
pub struct RawStaticRelayCache {
    pub small_ver_pkt: Option<Vec<u8>>,
    pub client_info_pkt: Option<Vec<u8>>,
    pub img_src_pkt: Option<Vec<u8>>,
    pub bg_ver_pkt: Option<Vec<u8>>,
    pub bg_item_pkt: Option<Vec<u8>>,
    pub tile_set_pkt: Option<Vec<u8>>,
    pub version_pkt: Option<Vec<u8>>,
    pub update_data_pkt: Option<Vec<u8>>,
    pub update_map_pkt: Option<Vec<u8>>,
    pub update_skill_pkt: Option<Vec<u8>>,
    pub item_sync_pkts: Vec<(i8, Vec<u8>)>,
}

impl RawStaticRelayCache {
    pub fn record_packet(&mut self, cmd: i8, data: &[u8]) {
        match cmd {
            -111 => self.small_ver_pkt = Some(data.to_vec()),
            -29 if data.first() == Some(&2) => self.client_info_pkt = Some(data.to_vec()),
            -77 => self.img_src_pkt = Some(data.to_vec()),
            -93 => self.bg_ver_pkt = Some(data.to_vec()),
            -31 => self.bg_item_pkt = Some(data.to_vec()),
            -82 => self.tile_set_pkt = Some(data.to_vec()),
            -87 => self.update_data_pkt = Some(data.to_vec()),
            -28 => match data.first().copied() {
                Some(4) => self.version_pkt = Some(data.to_vec()),
                Some(6) => self.update_map_pkt = Some(data.to_vec()),
                Some(7) => self.update_skill_pkt = Some(data.to_vec()),
                Some(8) => {
                    // `data = [8, vcItem, type, ...]` -> reset ordered list on type == 0.
                    if data.get(2).copied() == Some(0) {
                        self.item_sync_pkts.clear();
                    }
                    if self.item_sync_pkts.len() < 12 {
                        self.item_sync_pkts.push((-28, data.to_vec()));
                    }
                }
                _ => {}
            },
            12 if data.first() == Some(&0) => {
                if !self.item_sync_pkts.iter().any(|(c, _)| *c == 12) && self.item_sync_pkts.len() < 12 {
                    self.item_sync_pkts.push((12, data.to_vec()));
                }
            }
            _ => {}
        }
    }
}

/// Read-only / write-once shared data across ALL sessions in the process (`Arc<SharedWorld>`).
#[allow(dead_code)]
pub struct SharedWorld {
    pub assets_res_dir: PathBuf,
    pub info_blob: Vec<u8>,
    pub tile_sets: RwLock<TileSetTable>,
    pub map_grids: RwLock<HashMap<u16, Arc<MapGrid>>>,
    pub meta: RwLock<StaticMeta>,
    pub raw_static: RwLock<RawStaticRelayCache>,
}

impl SharedWorld {
    pub fn empty() -> Arc<Self> {
        Arc::new(Self {
            assets_res_dir: PathBuf::new(),
            info_blob: Vec::new(),
            tile_sets: RwLock::new(TileSetTable::default()),
            map_grids: RwLock::new(HashMap::new()),
            meta: RwLock::new(StaticMeta::default()),
            raw_static: RwLock::new(RawStaticRelayCache::default()),
        })
    }

    pub fn load(assets_res_dir: &Path) -> Arc<Self> {
        let info_path = assets_res_dir.join("info");
        let info_blob = fs::read(&info_path).unwrap_or_default();

        let mut grids = HashMap::new();
        let mymap_dir = assets_res_dir.join("mymap");
        if let Ok(entries) = fs::read_dir(&mymap_dir) {
            for ent in entries.flatten() {
                if let Some(name) = ent.file_name().to_str() {
                    if let Ok(map_id) = name.parse::<u16>() {
                        if let Ok(raw) = fs::read(ent.path()) {
                            if raw.len() >= 2 {
                                let tmw = raw[0] as u16;
                                let tmh = raw[1] as u16;
                                let need = (tmw as usize) * (tmh as usize);
                                if raw.len() >= 2 + need {
                                    grids.insert(
                                        map_id,
                                        Arc::new(MapGrid {
                                            tmw,
                                            tmh,
                                            maps: raw[2..2 + need].to_vec(),
                                        }),
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }

        Arc::new(Self {
            assets_res_dir: assets_res_dir.to_path_buf(),
            info_blob,
            tile_sets: RwLock::new(TileSetTable::default()),
            map_grids: RwLock::new(grids),
            meta: RwLock::new(StaticMeta::default()),
            raw_static: RwLock::new(RawStaticRelayCache::default()),
        })
    }

    pub fn get_map_grid(&self, map_id: u16) -> Option<Arc<MapGrid>> {
        self.map_grids.read().ok()?.get(&map_id).cloned()
    }

    pub fn store_map_grid(&self, map_id: u16, tmw: u16, tmh: u16, maps: Vec<u8>) -> Arc<MapGrid> {
        let grid = Arc::new(MapGrid { tmw, tmh, maps });
        if let Ok(mut w) = self.map_grids.write() {
            w.insert(map_id, grid.clone());
        }
        grid
    }

    pub fn invalidate_map_grid(&self, map_id: u16) {
        if let Ok(mut w) = self.map_grids.write() {
            w.remove(&map_id);
        }
    }

    pub fn build_tile_types(&self, tile_id: i8, grid: &MapGrid) -> Vec<i32> {
        self.tile_sets
            .read()
            .map(|ts| ts.build_types(tile_id, &grid.maps))
            .unwrap_or_else(|_| vec![0; grid.maps.len()])
    }

    pub fn item_name(&self, tpl_id: i16) -> String {
        self.meta
            .read()
            .ok()
            .and_then(|m| m.items.get(&tpl_id).map(|t| t.name.clone()))
            .unwrap_or_default()
    }

    pub fn item_type(&self, tpl_id: i16) -> i8 {
        self.meta
            .read()
            .ok()
            .and_then(|m| m.items.get(&tpl_id).map(|t| t.item_type))
            .unwrap_or(-1)
    }

    pub fn item_icon(&self, tpl_id: i16) -> i16 {
        self.meta
            .read()
            .ok()
            .and_then(|m| m.item_icons.get(&tpl_id).copied())
            .unwrap_or(-1)
    }

    pub fn item_part(&self, tpl_id: i16) -> i16 {
        self.meta
            .read()
            .ok()
            .and_then(|m| m.item_parts.get(&tpl_id).copied())
            .unwrap_or(-1)
    }

    pub fn npc_parts(&self, tpl_id: i8) -> (i16, i16, i16) {
        self.meta
            .read()
            .ok()
            .and_then(|m| m.npc_parts.get(&tpl_id).copied())
            .unwrap_or((-1, -1, -1))
    }

    /// Shared disk RMS cache directory (`game\rms_cache\`) read by `nro-viewer.exe`.
    pub fn rms_cache_dir(&self) -> PathBuf {
        // `assets_res_dir` is typically `...\game\assets\files\res` -> walk up to `...\game\rms_cache`
        let mut cur = self.assets_res_dir.as_path();
        for _ in 0..4 {
            if cur.file_name().and_then(|s| s.to_str()).map(|s| s.eq_ignore_ascii_case("assets")).unwrap_or(false) {
                if let Some(parent) = cur.parent() {
                    return parent.join("rms_cache");
                }
            }
            match cur.parent() {
                Some(p) => cur = p,
                None => break,
            }
        }
        self.assets_res_dir.join("rms_cache")
    }

    pub fn has_rms_cache(&self, key: &str) -> bool {
        if key.is_empty() || key.contains('/') || key.contains('\\') || key.contains("..") {
            return false;
        }
        self.rms_cache_dir().join(key).is_file()
    }

    pub fn save_rms_cache(&self, key: &str, data: &[u8]) {
        if key.is_empty() || data.is_empty() || key.contains('/') || key.contains('\\') || key.contains("..") {
            return;
        }
        let dir = self.rms_cache_dir();
        let _ = fs::create_dir_all(&dir);
        let dest = dir.join(key);
        let tmp = dir.join(format!("{}.{}.tmp", key, std::process::id()));
        if fs::write(&tmp, data).is_ok() {
            if fs::rename(&tmp, &dest).is_err() {
                let _ = fs::copy(&tmp, &dest);
                let _ = fs::remove_file(&tmp);
            }
        }
    }

    pub fn mob_name(&self, tpl_id: i16) -> String {
        self.meta
            .read()
            .ok()
            .and_then(|m| m.mobs.get(&tpl_id).map(|t| t.name.clone()))
            .unwrap_or_default()
    }

    pub fn mob_type(&self, tpl_id: i16) -> i8 {
        self.meta
            .read()
            .ok()
            .and_then(|m| m.mobs.get(&tpl_id).map(|t| t.mob_type))
            .unwrap_or(0)
    }

    pub fn map_name(&self, map_id: u16) -> String {
        self.meta
            .read()
            .ok()
            .and_then(|m| m.map_names.get(map_id as usize).cloned())
            .unwrap_or_else(|| format!("Map#{}", map_id))
    }

    pub fn npc_menus(&self, tpl_id: i8) -> Vec<Vec<String>> {
        self.meta
            .read()
            .ok()
            .and_then(|m| m.npcs.get(&tpl_id).map(|n| n.menus.clone()))
            .unwrap_or_default()
    }

    pub fn format_item_option(&self, opt_id: i16, param: i32) -> String {
        let mut id = opt_id;
        if id == 22 {
            id = 6;
        } else if id == 23 {
            id = 7;
        }
        let tpl = self
            .meta
            .read()
            .ok()
            .and_then(|m| m.option_names.get(&id).cloned())
            .unwrap_or_default();
        if tpl.is_empty() {
            return String::new();
        }
        tpl.replace('#', &param.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_step_y_clears_cliffs_and_preserves_portals_and_air() {
        assert_eq!(compute_safe_step_y(384, 288, false, false), 288);
        assert_eq!(compute_safe_step_y(384, 432, false, false), 384);
        assert_eq!(compute_safe_step_y(384, 288, true, false), 384);
        assert_eq!(compute_safe_step_y(576, 408, false, true), 576);
    }
}
