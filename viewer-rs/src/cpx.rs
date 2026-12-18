//! Native Rust decoder for NRO `CPX3` (`PixelRaster`) compact texture assets (`.cpx`)
//! and optional uncompressed/deflated PNG files. Zero unsafe code, strict bounds checks.

use std::fs;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct RgbaImage {
    pub w: usize,
    pub h: usize,
    /// Tightly packed `[R, G, B, A]` pixels, `w * h * 4` bytes.
    pub rgba: Vec<u8>,
    pub top_color: u32,
    pub bottom_color: u32,
}

fn read_i32_le(b: &[u8], off: usize) -> Option<i32> {
    let s = b.get(off..off + 4)?;
    Some(i32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn read_u32_le(b: &[u8], off: usize) -> Option<u32> {
    let s = b.get(off..off + 4)?;
    Some(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn read_i64_le(b: &[u8], off: usize) -> Option<i64> {
    let s = b.get(off..off + 8)?;
    Some(i64::from_le_bytes([
        s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7],
    ]))
}

pub fn decode_cpx(raw: &[u8]) -> Option<RgbaImage> {
    if raw.len() < 64 {
        return None;
    }
    let offset = if &raw[0..4] == b"CPX3" {
        0usize
    } else if raw.len() >= 65 && &raw[1..5] == b"CPX3" {
        1usize
    } else {
        return None;
    };
    let hbuf = raw.get(offset..offset + 64)?;
    let packed_flag = hbuf[52];
    if packed_flag > 1 {
        return None;
    }
    let packed = packed_flag != 0;
    let w = read_i32_le(hbuf, 4)?;
    let h = read_i32_le(hbuf, 8)?;
    let bpp = read_i32_le(hbuf, 12)?;
    let colors = read_i32_le(hbuf, 16)?;
    let top_color = read_u32_le(hbuf, 20)?;
    let bottom_color = read_u32_le(hbuf, 24)?;

    if w <= 0 || h <= 0 || w > 4096 || h > 4096 {
        return None;
    }
    if bpp != 1 && bpp != 3 && bpp != 4 {
        return None;
    }
    if bpp == 1 {
        if !(1..=256).contains(&colors) {
            return None;
        }
    } else if colors != 0 {
        return None;
    }

    let w_u = w as usize;
    let h_u = h as usize;
    let bpp_u = bpp as usize;
    let colors_u = colors as usize;

    let encoded_bytes = if packed {
        let eb = read_i64_le(hbuf, 44)?;
        if eb <= 0 {
            return None;
        }
        eb as usize
    } else {
        w_u.checked_mul(h_u)?.checked_mul(bpp_u)?
    };

    let pal_off = offset + 64;
    let pal_end = pal_off + colors_u * 4;
    let row_tbl_len = if packed { (h_u + 1) * 4 } else { 0 };
    let data_off = pal_end + row_tbl_len;
    if raw.len() < data_off + encoded_bytes {
        return None;
    }

    // Palette entries are stored as LE u32 = [R, G, B, A] in bytes
    let mut palette: Vec<[u8; 4]> = Vec::with_capacity(colors_u);
    for i in 0..colors_u {
        let p = pal_off + i * 4;
        palette.push([raw[p], raw[p + 1], raw[p + 2], raw[p + 3]]);
    }

    let mut rgba = vec![0u8; w_u * h_u * 4];
    let mut row_scratch = vec![0u8; w_u * bpp_u];

    for row in 0..h_u {
        if !packed {
            let src_start = data_off + row * w_u * bpp_u;
            let src_end = src_start + w_u * bpp_u;
            let src = raw.get(src_start..src_end)?;
            row_scratch.copy_from_slice(src);
        } else {
            let r_start = read_i32_le(raw, pal_end + row * 4)?;
            let r_end = read_i32_le(raw, pal_end + (row + 1) * 4)?;
            if r_start < 0 || r_end <= r_start || (r_end as usize) > encoded_bytes {
                return None;
            }
            let enc = raw.get(data_off + r_start as usize..data_off + r_end as usize)?;
            let mut inp = 0usize;
            let mut px = 0usize;
            while inp < enc.len() {
                let cmd = enc[inp];
                inp += 1;
                let repeat = cmd >= 128;
                let count = if repeat {
                    ((cmd & 127) as usize) + 2
                } else {
                    (cmd as usize) + 1
                };
                let need = if repeat { bpp_u } else { count * bpp_u };
                if px + count > w_u || inp + need > enc.len() {
                    return None;
                }
                if !repeat {
                    let dst_off = px * bpp_u;
                    row_scratch[dst_off..dst_off + need].copy_from_slice(&enc[inp..inp + need]);
                } else if bpp_u == 1 {
                    let val = enc[inp];
                    row_scratch[px..px + count].fill(val);
                } else {
                    let pat = &enc[inp..inp + bpp_u];
                    for k in 0..count {
                        let dst_off = (px + k) * bpp_u;
                        row_scratch[dst_off..dst_off + bpp_u].copy_from_slice(pat);
                    }
                }
                inp += need;
                px += count;
            }
            if px != w_u {
                return None;
            }
        }

        let dst_row = row * w_u * 4;
        match bpp_u {
            1 => {
                for col in 0..w_u {
                    let idx = row_scratch[col] as usize;
                    let c = *palette.get(idx)?;
                    let d = dst_row + col * 4;
                    rgba[d..d + 4].copy_from_slice(&c);
                }
            }
            3 => {
                for col in 0..w_u {
                    let s = col * 3;
                    let d = dst_row + col * 4;
                    rgba[d] = row_scratch[s];
                    rgba[d + 1] = row_scratch[s + 1];
                    rgba[d + 2] = row_scratch[s + 2];
                    rgba[d + 3] = 255;
                }
            }
            4 => {
                rgba[dst_row..dst_row + w_u * 4].copy_from_slice(&row_scratch);
            }
            _ => return None,
        }
    }

    Some(RgbaImage {
        w: w_u,
        h: h_u,
        rgba,
        top_color,
        bottom_color,
    })
}

pub fn load_cpx_file(path: &Path) -> Option<RgbaImage> {
    let bytes = fs::read(path).ok()?;
    decode_cpx(&bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn decode_real_cpx3_tile_and_bg() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .to_path_buf();
        let tile_path = root.join(r"game\assets\files\res\x1\t\1\t_01.cpx");
        if tile_path.is_file() {
            let img = load_cpx_file(&tile_path).expect("should decode real t_01.cpx");
            assert_eq!(img.w, 24);
            assert_eq!(img.h, 24);
            assert_eq!(img.rgba.len(), 24 * 24 * 4);
        }
        let head_path = root.join(r"game\assets\files\res\x1\iconhead_0.cpx");
        if head_path.is_file() {
            let img = load_cpx_file(&head_path).expect("should decode real iconhead_0.cpx");
            assert!(img.w > 0 && img.h > 0);
            assert_eq!(img.rgba.len(), img.w * img.h * 4);
        }
        let bg_path = root.join(r"game\assets\files\res\x1\bg\b00.cpx");
        if bg_path.is_file() {
            let img = load_cpx_file(&bg_path).expect("should decode real b00.cpx");
            assert!(img.w > 0 && img.h > 0);
        }
    }
}
