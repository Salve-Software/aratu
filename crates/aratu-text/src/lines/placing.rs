//! Where the glyphs of a row go, whichever way its parts run.

use std::ops::Range;

use aratu_scene::Rgba;

use super::{Lines, Row};
use crate::Align;
use crate::fonts::Fonts;
use crate::rasters::GlyphKey;
use crate::spans::{Bar, Span};
use crate::words::Glyph;

/// A glyph of a row: its number in the text, where it is drawn, in pixels, and the room it has.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Placed {
    pub row: usize,
    pub baseline: i32,
    pub glyph: usize,
    pub key: GlyphKey,
    pub left: i32,
    pub down: i32,
    pub from: f32,
    pub to: f32,
}

impl Placed {
    /// Has the lines a span has under and through it go on by the room of the glyph.
    pub(crate) fn draw_bars(&self, span: &Span, color: Rgba, bars: &mut Vec<Bar>) {
        for (strikes, _) in [(false, span.underline), (true, span.strike)]
            .into_iter()
            .filter(|(_, drawn)| *drawn)
        {
            let bar = Bar {
                row: self.row,
                baseline: self.baseline,
                strikes,
                from: self.from,
                to: self.to,
                color,
            };
            bar.join(bars);
        }
    }
}

/// How rows sit across a width, or across the widest of them without one.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Across {
    pub align: Align,
    pub width: Option<f32>,
}

/// Glyphs of a row that run one way, and the byte the first of them in the text is for.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Stretch {
    pub(super) glyphs: Range<usize>,
    pub(super) byte: usize,
    level: u8,
}

impl Stretch {
    pub(super) fn is_rtl(&self) -> bool {
        self.level % 2 == 1
    }
}

/// Where the baseline is in a row, which has its glyphs' ascent and descent in the middle.
pub(crate) fn baseline_in(line_height: f32, (ascent, descent): (f32, f32)) -> f32 {
    (line_height - (ascent + descent)) / 2.0 + ascent
}

impl Lines {
    /// Where each glyph of some rows is, and the raster key of it.
    pub(crate) fn place(
        &self,
        rows: Range<usize>,
        across: Across,
        line_height: f32,
        scale: f32,
        fonts: &Fonts,
        mut place: impl FnMut(Placed),
    ) {
        let size = self.size;
        let first = rows.start;
        for (at, row) in (first..).zip(&self.rows[rows]) {
            let top = at as f32 * line_height;
            let baseline = baseline_in(line_height, self.extremes(row, fonts));
            let baseline = ((top + baseline) * scale).round() as i32;
            let mut x = self.left(row, across);
            let mut put = |(number, glyph): (usize, &Glyph)| {
                let [right, up] = glyph.offset();
                let drawn = fonts.drawn_size(glyph.cut, size) * scale;
                let (key, left) = GlyphKey::at(glyph, drawn, (x + size * right) * scale, scale);
                let from = x;
                x += size * glyph.advance;
                place(Placed {
                    row: at,
                    baseline,
                    glyph: number,
                    key,
                    left,
                    down: (-size * up * scale).round() as i32,
                    from,
                    to: x,
                });
            };
            let ellipsis = match row.ellipsis {
                true => self.ellipsis.as_slice(),
                false => &[],
            };
            let past = row.glyphs.end;
            let ellipsis = ellipsis.iter().map(|glyph| (past, glyph));
            if self.turned.is_empty() {
                let glyphs = row.glyphs.clone().zip(&self.glyphs[row.glyphs.clone()]);
                glyphs.chain(ellipsis).for_each(put);
                continue;
            }
            if row.rtl {
                ellipsis.clone().for_each(&mut put);
            }
            for stretch in self.stretches(row) {
                let glyphs = self.glyphs[stretch.glyphs.clone()].iter();
                let numbered = stretch.glyphs.clone().zip(glyphs);
                match stretch.is_rtl() {
                    true => numbered.rev().for_each(&mut put),
                    false => numbered.for_each(&mut put),
                }
            }
            if !row.rtl {
                ellipsis.for_each(&mut put);
            }
        }
    }

    /// The stretches of a row that run one way, from the left to the right of it.
    pub(super) fn stretches(&self, row: &Row) -> Vec<Stretch> {
        let Range { start, end } = row.glyphs;
        let mut solid = end;
        while solid > start && self.is_blank(solid - 1) {
            solid -= 1;
        }
        let mut stretches: Vec<Stretch> = Vec::new();
        let mut byte = row.start as usize;
        let mut add = |glyphs: Range<usize>, level: u8| {
            if glyphs.is_empty() {
                return;
            }
            let bytes = self.glyphs[glyphs.clone()].iter();
            let from = byte;
            byte += bytes.map(|glyph| usize::from(glyph.bytes)).sum::<usize>();
            match stretches.last_mut() {
                Some(last) if last.level == level => last.glyphs.end = glyphs.end,
                _ => stretches.push(Stretch {
                    glyphs,
                    byte: from,
                    level,
                }),
            }
        };
        let mut at = start;
        let first = self
            .turned
            .partition_point(|turned| turned.to as usize <= at);
        for turned in &self.turned[first..] {
            let [from, to] = [turned.from, turned.to].map(|glyph| glyph as usize);
            if from >= solid {
                break;
            }
            let (from, to) = (from.max(at), to.min(solid));
            add(at..from, 0);
            add(from..to, turned.level);
            at = to;
        }
        add(at..solid, 0);
        add(solid..end, u8::from(row.rtl));
        in_sight(&mut stretches);
        stretches
    }

    /// How far across a row starts.
    pub(super) fn left(&self, row: &Row, Across { align, width }: Across) -> f32 {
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

    /// How far a row goes above and below its baseline.
    pub(super) fn extremes(&self, row: &Row, fonts: &Fonts) -> (f32, f32) {
        let ellipsis = match row.ellipsis {
            true => self.ellipsis.as_slice(),
            false => &[],
        };
        let glyphs = self.glyphs[row.glyphs.clone()].iter().chain(ellipsis);
        let (mut extremes, mut last) = ((0.0_f32, 0.0_f32), None);
        for glyph in glyphs {
            if last.replace(glyph.cut) != Some(glyph.cut) {
                let cut = fonts.cut(glyph.cut);
                extremes.0 = extremes.0.max(self.size * cut.ascent);
                extremes.1 = extremes.1.max(self.size * cut.descent);
            }
        }
        extremes
    }
}

/// Puts stretches in the order they are seen in: from the highest level down, each level turns.
fn in_sight(stretches: &mut [Stretch]) {
    let highest = stretches.iter().map(|stretch| stretch.level).max();
    for level in (1..=highest.unwrap_or(0)).rev() {
        for stretches in
            stretches.chunk_by_mut(|one, next| (one.level >= level) == (next.level >= level))
        {
            if stretches[0].level >= level {
                stretches.reverse();
            }
        }
    }
}
