//! Smooth (MSDF) font pages, `font/smooth/smooth_XX.png` + `.fontdata`. Cinnabar ignores a pack's
//! pages, so each glyph is rasterized here and handed over as a sheet glyph, the smooth face's
//! first fallback. A page is 16x16 cells; `.fontdata` is 4 header bytes and 256 little-endian
//! f32 advances, where 1.0 is one cell.

use assets::CellGlyph;

use super::{SmoothFont, top};
use crate::packs::Pack;

/// Bitmap pixels per default-font texel (a texel is 0.5 GUI px): 1:1 at GUI scale 8.
const PX_PER_TEXEL: f32 = 4.0;
/// Where the baseline sits in a cell, from its top.
const BASELINE: f32 = 49.0 / 64.0;
/// The page's distance range in page pixels. The format does not store it; 2 is what our test page used.
const PXRANGE: f32 = 2.0;

struct Page {
    image: image::RgbaImage,
    /// Side of one cell in page pixels.
    cell: u32,
    font: SmoothFont,
}

pub fn cells(packs: &[Pack], font: SmoothFont) -> Vec<CellGlyph> {
    let mut out = Vec::new();
    for high in 0..=u8::MAX {
        let file = |ext: &str| top(packs, &format!("font/smooth/smooth_{high:02X}.{ext}"));
        let (Some(png), Some(data)) = (file("png"), file("fontdata")) else { continue };
        let Ok(image) = image::load_from_memory(png) else { continue };
        let image = image.into_rgba8();
        if image.width() < 16 || image.width() != image.height() || data.len() < 4 + 256 * 4 {
            continue;
        }
        let page = Page { cell: image.width() / 16, image, font };
        for (i, width) in data[4..].chunks_exact(4).take(256).enumerate() {
            let width = f32::from_le_bytes([width[0], width[1], width[2], width[3]]);
            if let Some(c) = char::from_u32(u32::from(high) << 8 | i as u32) {
                out.push(page.glyph(i as u32, c, width));
            }
        }
    }
    out
}

fn median(p: [u8; 4]) -> f32 {
    let [r, g, b] = [p[0], p[1], p[2]].map(|v| f32::from(v) / 255.0);
    r.max(g).min(r.min(g).max(b))
}

impl Page {
    /// Coverage at cell point (x, y) in page pixels, bilinear over the distance field.
    fn coverage(&self, [ox, oy]: [u32; 2], x: f32, y: f32) -> f32 {
        let side = i64::from(self.cell);
        let sample = |sx: i64, sy: i64| -> f32 {
            if sx < 0 || sy < 0 || sx >= side || sy >= side {
                return 0.0;
            }
            median(self.image.get_pixel(ox + sx as u32, oy + sy as u32).0)
        };
        let (fx, fy) = (x - 0.5, y - 0.5);
        let (x0, y0) = (fx.floor() as i64, fy.floor() as i64);
        let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
        let upper = sample(x0, y0) * (1.0 - tx) + sample(x0 + 1, y0) * tx;
        let lower = sample(x0, y0 + 1) * (1.0 - tx) + sample(x0 + 1, y0 + 1) * tx;
        let d = upper * (1.0 - ty) + lower * ty;
        // bitmap px per page px
        let scale = PX_PER_TEXEL * 2.0 * self.font.cell_gui / self.cell as f32;
        ((d - 0.5) * PXRANGE * scale + 0.5).clamp(0.0, 1.0)
    }

    fn glyph(&self, index: u32, codepoint: char, width: f32) -> CellGlyph {
        let side = self.cell;
        let origin = [(index % 16) * side, (index / 16) * side];
        let texel = 2.0 * self.font.cell_gui / side as f32; // texels per page px
        let shift = self.font.pen_shift * 2.0; // texels
        let baseline = BASELINE * side as f32;
        let advance_64 = (width * side as f32 * texel * 64.0).round() as i16;
        // ink bounds in page px
        let (mut l, mut r, mut t, mut b) = (side, 0, side, 0);
        for y in 0..side {
            for x in 0..side {
                if median(self.image.get_pixel(origin[0] + x, origin[1] + y).0) > 0.35 {
                    (l, r, t, b) = (l.min(x), r.max(x + 1), t.min(y), b.max(y + 1));
                }
            }
        }
        if r == 0 {
            return CellGlyph {
                authored: true,
                codepoint,
                size: [0, 0],
                rgba8: Box::default(),
                bearing: [0, 0],
                advance_64,
                draw_size_64: [0, 0],
            };
        }
        // whole texels around the ink, relative to the pen and the baseline
        let left = (l as f32 * texel - shift).floor() as i32 - 1;
        let right = (r as f32 * texel - shift).ceil() as i32 + 1;
        let top = ((t as f32 - baseline) * texel).floor() as i32 - 1;
        let bottom = ((b as f32 - baseline) * texel).ceil() as i32 + 1;
        let size = [((right - left) as f32 * PX_PER_TEXEL) as u32, ((bottom - top) as f32 * PX_PER_TEXEL) as u32];
        let mut rgba8 = Vec::with_capacity((size[0] * size[1] * 4) as usize);
        for py in 0..size[1] {
            for px in 0..size[0] {
                let tx = left as f32 + (px as f32 + 0.5) / PX_PER_TEXEL + shift;
                let ty = top as f32 + (py as f32 + 0.5) / PX_PER_TEXEL;
                let a = self.coverage(origin, tx / texel, ty / texel + baseline);
                rgba8.extend_from_slice(&[255, 255, 255, (a * 255.0).round() as u8]);
            }
        }
        CellGlyph {
            authored: true,
            codepoint,
            size,
            rgba8: rgba8.into(),
            bearing: [left as i16, top as i16],
            advance_64,
            draw_size_64: [((right - left) * 64) as u32, ((bottom - top) * 64) as u32],
        }
    }
}
