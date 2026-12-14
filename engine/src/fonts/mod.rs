//! The packs' own glyphs: `font/glyph_XX.png` sheets and smooth pages (`font/smooth`).

mod smooth;

use std::sync::Arc;

use client_ui::ui_runtime::presentation::SessionGlyphSheets;

use crate::packs::Pack;

/// How the smooth page is placed, see the `smooth-font-size` rule.
#[derive(Clone, Copy)]
pub struct SmoothFont {
    /// GUI px one page cell covers at font scale 1.
    pub cell_gui: f32,
    /// GUI px (at scale 1) the glyphs are drawn left of the pen.
    pub pen_shift: f32,
}

/// The top pack's copy of `path`.
fn top<'a>(packs: &'a [Pack], path: &str) -> Option<&'a [u8]> {
    packs.iter().rev().find_map(|p| p.files.get(path)).map(Vec::as_slice)
}

pub fn glyphs(packs: &[Pack], smooth: SmoothFont) -> Arc<SessionGlyphSheets> {
    let mut cells = assets::emoticons::builtin_emoticon_cells();
    for high_byte in 0..=u8::MAX {
        let sheet = packs.iter().rev().find_map(|pack| {
            [format!("font/glyph_{high_byte:02X}.png"), format!("font/glyph_{high_byte:02x}.png")]
                .iter()
                .find_map(|path| image::load_from_memory(pack.files.get(path)?).ok())
        });
        if let Some(sheet) = sheet {
            let sheet = sheet.into_rgba8();
            cells.extend(assets::extract_cells(&assets::GlyphSheet {
                high_byte,
                width: sheet.width(),
                height: sheet.height(),
                rgba8: sheet.into_raw().into_boxed_slice(),
            }));
        }
    }
    cells.extend(smooth::cells(packs, smooth));
    Arc::new(SessionGlyphSheets::with_named(cells, Default::default()))
}
