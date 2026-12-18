//! Pure Rust 32-bit top-down BGRX software framebuffer (`0x00RRGGBB`, matches Win32 `BI_RGB` DIB).

use crate::cpx::RgbaImage;

pub struct FrameBuffer {
    pub w: usize,
    pub h: usize,
    /// Top-down `0x00RRGGBB` (matches Win32 32-bit `BI_RGB` DIB section directly).
    pub pixels: Vec<u32>,
}

impl FrameBuffer {
    pub fn new(w: usize, h: usize) -> Self {
        let w = w.max(1);
        let h = h.max(1);
        Self {
            w,
            h,
            pixels: vec![0; w * h],
        }
    }

    pub fn resize(&mut self, w: usize, h: usize) {
        let w = w.max(1);
        let h = h.max(1);
        if self.w != w || self.h != h {
            self.w = w;
            self.h = h;
            self.pixels.resize(w * h, 0);
        }
    }

    #[inline]
    pub fn put_px(&mut self, x: i32, y: i32, rgb: u32) {
        if x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h {
            self.pixels[y as usize * self.w + x as usize] = rgb;
        }
    }

    #[inline]
    pub fn blend_px(&mut self, x: i32, y: i32, r: u8, g: u8, b: u8, a: u8) {
        if a == 0 || x < 0 || y < 0 || (x as usize) >= self.w || (y as usize) >= self.h {
            return;
        }
        let idx = y as usize * self.w + x as usize;
        if a == 255 {
            self.pixels[idx] = ((r as u32) << 16) | ((g as u32) << 8) | (b as u32);
            return;
        }
        let dst = self.pixels[idx];
        let dr = (dst >> 16) & 0xFF;
        let dg = (dst >> 8) & 0xFF;
        let db = dst & 0xFF;
        let aa = a as u32;
        let inv = 255 - aa;
        let nr = (r as u32 * aa + dr * inv) / 255;
        let ng = (g as u32 * aa + dg * inv) / 255;
        let nb = (b as u32 * aa + db * inv) / 255;
        self.pixels[idx] = (nr << 16) | (ng << 8) | nb;
    }

    pub fn clear(&mut self, rgb: u32) {
        self.pixels.fill(rgb);
    }

    pub fn fill_vgradient(&mut self, top: u32, bottom: u32) {
        let tr = ((top >> 16) & 0xFF) as i32;
        let tg = ((top >> 8) & 0xFF) as i32;
        let tb = (top & 0xFF) as i32;
        let br = ((bottom >> 16) & 0xFF) as i32;
        let bg = ((bottom >> 8) & 0xFF) as i32;
        let bb = (bottom & 0xFF) as i32;
        let h_m1 = (self.h.saturating_sub(1)).max(1) as i32;
        for y in 0..self.h {
            let yi = y as i32;
            let r = (tr + (br - tr) * yi / h_m1) as u32;
            let g = (tg + (bg - tg) * yi / h_m1) as u32;
            let b = (tb + (bb - tb) * yi / h_m1) as u32;
            let col = (r << 16) | (g << 8) | b;
            let row_start = y * self.w;
            self.pixels[row_start..row_start + self.w].fill(col);
        }
    }

    pub fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, rgb: u32) {
        let x0 = x.max(0) as usize;
        let y0 = y.max(0) as usize;
        let x1 = (x + w).min(self.w as i32).max(0) as usize;
        let y1 = (y + h).min(self.h as i32).max(0) as usize;
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        for row in y0..y1 {
            let off = row * self.w;
            self.pixels[off + x0..off + x1].fill(rgb);
        }
    }

    pub fn blend_rect(&mut self, x: i32, y: i32, w: i32, h: i32, rgb: u32, alpha: u8) {
        let x0 = x.max(0);
        let y0 = y.max(0);
        let x1 = (x + w).min(self.w as i32);
        let y1 = (y + h).min(self.h as i32);
        let r = ((rgb >> 16) & 0xFF) as u8;
        let g = ((rgb >> 8) & 0xFF) as u8;
        let b = (rgb & 0xFF) as u8;
        for py in y0..y1 {
            for px in x0..x1 {
                self.blend_px(px, py, r, g, b, alpha);
            }
        }
    }

    pub fn draw_rect_outline(&mut self, x: i32, y: i32, w: i32, h: i32, rgb: u32) {
        if w <= 0 || h <= 0 {
            return;
        }
        self.fill_rect(x, y, w, 1, rgb);
        self.fill_rect(x, y + h - 1, w, 1, rgb);
        self.fill_rect(x, y, 1, h, rgb);
        self.fill_rect(x + w - 1, y, 1, h, rgb);
    }

    pub fn fill_circle(&mut self, cx: i32, cy: i32, rad: i32, rgb: u32, alpha: u8) {
        let r2 = rad * rad;
        let r = ((rgb >> 16) & 0xFF) as u8;
        let g = ((rgb >> 8) & 0xFF) as u8;
        let b = (rgb & 0xFF) as u8;
        for dy in -rad..=rad {
            for dx in -rad..=rad {
                if dx * dx + dy * dy <= r2 {
                    self.blend_px(cx + dx, cy + dy, r, g, b, alpha);
                }
            }
        }
    }

    pub fn draw_line(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, rgb: u32, thickness: i32) {
        let dx = (x1 - x0).abs();
        let dy = -(y1 - y0).abs();
        let sx = if x0 < x1 { 1 } else { -1 };
        let sy = if y0 < y1 { 1 } else { -1 };
        let mut err = dx + dy;
        let mut cx = x0;
        let mut cy = y0;
        let r = thickness / 2;
        for _ in 0..2048 {
            if r <= 0 {
                self.put_px(cx, cy, rgb);
            } else {
                self.fill_rect(cx - r, cy - r, thickness, thickness, rgb);
            }
            if cx == x1 && cy == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                cx += sx;
            }
            if e2 <= dx {
                err += dx;
                cy += sy;
            }
        }
    }

    pub fn blit_rgba(&mut self, img: &RgbaImage, dx: i32, dy: i32, flip_x: bool) {
        if dx >= self.w as i32
            || dy >= self.h as i32
            || dx + img.w as i32 <= 0
            || dy + img.h as i32 <= 0
        {
            return;
        }
        let sx0 = (-dx).max(0) as usize;
        let sy0 = (-dy).max(0) as usize;
        let sx1 = ((self.w as i32 - dx).min(img.w as i32)).max(0) as usize;
        let sy1 = ((self.h as i32 - dy).min(img.h as i32)).max(0) as usize;
        for sy in sy0..sy1 {
            let py = dy + sy as i32;
            let row_off = sy * img.w;
            for sx in sx0..sx1 {
                let src_x = if flip_x { img.w - 1 - sx } else { sx };
                let p = (row_off + src_x) * 4;
                let a = img.rgba[p + 3];
                if a != 0 {
                    self.blend_px(
                        dx + sx as i32,
                        py,
                        img.rgba[p],
                        img.rgba[p + 1],
                        img.rgba[p + 2],
                        a,
                    );
                }
            }
        }
    }
}
