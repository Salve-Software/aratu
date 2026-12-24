//! Places the glyphs of a row, in visual order.

use aratu_scene::Rgba;

use super::shaped_row::ShapedRow;
use super::{Lines, Row};
use crate::Align;
use crate::fonts::Fonts;
use crate::glyph_cache::GlyphKey;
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
}

pub(crate) fn baseline(line_height: f32, (ascent, descent): (f32, f32)) -> f32 {
    (line_height - (ascent + descent)) / 2.0 + ascent
}

impl ShapedRow {
    pub(crate) fn extremes(&self, size: f32, fonts: &Fonts) -> (f32, f32) {
        let mut ascent = 0.0_f32;
        let mut descent = 0.0_f32;
        let mut last = None;
        for glyph in &self.glyphs {
            if last.replace(glyph.font) != Some(glyph.font) {
                let font = fonts.instance(glyph.font);
                ascent = ascent.max(size * font.ascent);
                descent = descent.max(size * font.descent);
            }
        }
        (ascent, descent)
    }
}

impl Lines {
    pub(crate) fn place_row(
        &self,
        index: usize,
        shaped: &ShapedRow,
        across: RowAlignment,
        [line_height, scale]: [f32; 2],
        fonts: &Fonts,
        mut place: impl FnMut(PlacedGlyph),
    ) {
        let size = self.size;
        let row = &self.rows[index];
        let top = index as f32 * line_height;
        let baseline = baseline(line_height, shaped.extremes(size, fonts));
        let baseline = ((top + baseline) * scale).round() as i32;
        let mut x = self.row_left(row, across);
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
                let drawn = fonts.drawn_size(glyph.font, size) * scale;
                let (key, left) = GlyphKey::new(glyph, drawn, (x + size * right) * scale, scale);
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

    pub(super) fn row_left(&self, row: &Row, RowAlignment { align, width }: RowAlignment) -> f32 {
        let left = || {
            let width = width.map_or_else(|| self.width(), |width| width.max(0.0));
            (width - row.width).max(0.0)
        };
        match (align, row.rtl) {
            (Align::Start, false) | (Align::End, true) => 0.0,
            (Align::Center, _) => left() / 2.0,
            (Align::Start, true) | (Align::End, false) => left(),
        }
    }
}
