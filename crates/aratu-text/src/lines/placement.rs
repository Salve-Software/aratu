//! Places the glyphs of a row, in visual order.

use aratu_scene::Rgba;

use super::Lines;
use super::shaped_row::ShapedRow;
use crate::Align;
use crate::fonts::Fonts;
use crate::glyph_cache::{GlyphKey, Subpixels};
use crate::pixel_grid;
use crate::row_box::RowBox;
use crate::spans::{Decoration, Span};

#[derive(Clone, Copy, Debug)]
pub(crate) struct PlacedGlyph {
    pub row: usize,
    pub baseline: i32,
    pub byte: usize,
    pub key: GlyphKey,
    pub left: i32,
    pub down: i32,
    pub from: f32,
    pub to: f32,
}

impl PlacedGlyph {
    pub(crate) fn add_decorations(&self, span: &Span, color: Rgba, bars: &mut Vec<Decoration>) {
        for (strikes, _) in [(false, span.underline), (true, span.strike)]
            .into_iter()
            .filter(|(_, drawn)| *drawn)
        {
            let bar = Decoration {
                row: self.row,
                baseline: self.baseline,
                is_strike: strikes,
                from: self.from,
                to: self.to,
                color,
            };
            bar.merge_into(bars);
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct RowAlignment {
    pub align: Align,
    pub width: Option<f32>,
    pub is_mirrored: bool,
}

impl Lines {
    pub(crate) fn place_row(
        &self,
        index: usize,
        shaped: &ShapedRow,
        (row_box, scale): (RowBox, f32),
        fonts: &Fonts,
        mut place: impl FnMut(PlacedGlyph),
    ) {
        let size = self.size;
        let baseline = row_box.baseline_in_pixels(index, self.rows.len(), scale);
        let snaps = self.snaps_letters && scale == self.scale;
        let subpixels = if snaps {
            Subpixels::NONE
        } else {
            Subpixels::at_scale(scale)
        };
        let mut x = shaped.left;
        for run in &shaped.runs {
            let glyphs = &shaped.glyphs[run.glyphs.clone()];
            let is_rtl = run.is_rtl();
            let mut byte = run.byte;
            if is_rtl {
                byte += glyphs
                    .iter()
                    .map(|glyph| usize::from(glyph.bytes))
                    .sum::<usize>();
            }
            for at in 0..glyphs.len() {
                let glyph = &glyphs[if is_rtl { glyphs.len() - 1 - at } else { at }];
                let bytes = usize::from(glyph.bytes);
                byte -= if is_rtl { bytes } else { 0 };
                let [right, up] = glyph.offset();
                let mut drawn = fonts.drawn_size(glyph.font, size) * scale;
                let mut left = (x + size * right) * scale;
                if snaps {
                    drawn = fonts.snapped_size(glyph.font, drawn);
                    left = pixel_grid::nearest(left);
                }
                let (key, left) = GlyphKey::new(glyph, drawn, left, subpixels);
                let from = x;
                x += size * glyph.advance;
                place(PlacedGlyph {
                    row: index,
                    baseline,
                    byte,
                    key,
                    left,
                    down: (-size * up * scale).round() as i32,
                    from,
                    to: x,
                });
                byte += if is_rtl { 0 } else { bytes };
            }
        }
    }

    // From the first letter of a row to its last one, without the blank where it wraps.
    pub(crate) fn sides_of_row(&self, index: usize, across: RowAlignment) -> [f32; 2] {
        let row = self.row(index);
        let left = self.row_left(row.width, row.rtl, across);
        [left, left + row.width]
    }

    pub(super) fn room(&self, across: RowAlignment) -> f32 {
        let given = across.width.map(|width| width.max(0.0));
        given.unwrap_or_else(|| self.width())
    }

    pub(super) fn row_left(&self, taken: f32, rtl: bool, across: RowAlignment) -> f32 {
        let is_centered = match (across.align, rtl || across.is_mirrored) {
            (Align::Start, false) | (Align::End, true) => return 0.0,
            (Align::Center, _) => true,
            (Align::Start, true) | (Align::End, false) => false,
        };
        let room = self.room(across);
        if self.snaps_letters {
            return self.grid().row_start(room, taken, is_centered);
        }
        let left = (room - taken).max(0.0);
        if is_centered { left / 2.0 } else { left }
    }
}
