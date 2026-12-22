//! Places the glyphs of each row, in visual order.

use std::ops::Range;

use aratu_scene::Rgba;

use super::{Lines, Row};
use crate::Align;
use crate::fonts::Fonts;
use crate::glyph_cache::GlyphKey;
use crate::spans::{Decoration, Span};
use crate::words::Glyph;

#[derive(Clone, Copy, Debug)]
pub(crate) struct PlacedGlyph {
    pub row: usize,
    pub baseline: i32,
    pub glyph: usize,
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

#[derive(Clone, Debug, PartialEq)]
pub(super) struct DirectionRun {
    pub(super) glyphs: Range<usize>,
    pub(super) byte: usize,
    level: u8,
}

impl DirectionRun {
    pub(super) fn is_rtl(&self) -> bool {
        self.level % 2 == 1
    }
}

pub(crate) fn baseline(line_height: f32, (ascent, descent): (f32, f32)) -> f32 {
    (line_height - (ascent + descent)) / 2.0 + ascent
}

impl Lines {
    pub(crate) fn place_rows(
        &self,
        rows: Range<usize>,
        across: RowAlignment,
        line_height: f32,
        scale: f32,
        fonts: &Fonts,
        mut place: impl FnMut(PlacedGlyph),
    ) {
        let size = self.size;
        let first = rows.start;
        for (at, row) in (first..).zip(&self.rows[rows]) {
            let top = at as f32 * line_height;
            let baseline = baseline(line_height, self.row_extremes(row, fonts));
            let baseline = ((top + baseline) * scale).round() as i32;
            let mut x = self.row_left(row, across);
            let mut put = |(number, glyph): (usize, &Glyph)| {
                let [right, up] = glyph.offset();
                let drawn = fonts.drawn_size(glyph.font, size) * scale;
                let (key, left) = GlyphKey::new(glyph, drawn, (x + size * right) * scale, scale);
                let from = x;
                x += size * glyph.advance;
                place(PlacedGlyph {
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
            if self.level_runs.is_empty() {
                let glyphs = row.glyphs.clone().zip(&self.glyphs[row.glyphs.clone()]);
                glyphs.chain(ellipsis).for_each(put);
                continue;
            }
            if row.rtl {
                ellipsis.clone().for_each(&mut put);
            }
            for run in self.direction_runs(row) {
                let glyphs = self.glyphs[run.glyphs.clone()].iter();
                let numbered = run.glyphs.clone().zip(glyphs);
                match run.is_rtl() {
                    true => numbered.rev().for_each(&mut put),
                    false => numbered.for_each(&mut put),
                }
            }
            if !row.rtl {
                ellipsis.for_each(&mut put);
            }
        }
    }

    pub(super) fn direction_runs(&self, row: &Row) -> Vec<DirectionRun> {
        let Range { start, end } = row.glyphs;
        let mut solid = end;
        while solid > start && self.is_blank(solid - 1) {
            solid -= 1;
        }
        let mut runs: Vec<DirectionRun> = Vec::new();
        let mut byte = row.start as usize;
        let mut add = |glyphs: Range<usize>, level: u8| {
            if glyphs.is_empty() {
                return;
            }
            let bytes = self.glyphs[glyphs.clone()].iter();
            let from = byte;
            byte += bytes.map(|glyph| usize::from(glyph.bytes)).sum::<usize>();
            match runs.last_mut() {
                Some(last) if last.level == level => last.glyphs.end = glyphs.end,
                _ => runs.push(DirectionRun {
                    glyphs,
                    byte: from,
                    level,
                }),
            }
        };
        let mut at = start;
        let first = self
            .level_runs
            .partition_point(|level_runs| level_runs.to as usize <= at);
        for level_runs in &self.level_runs[first..] {
            let [from, to] = [level_runs.from, level_runs.to].map(|glyph| glyph as usize);
            if from >= solid {
                break;
            }
            let (from, to) = (from.max(at), to.min(solid));
            add(at..from, 0);
            add(from..to, level_runs.level);
            at = to;
        }
        add(at..solid, 0);
        add(solid..end, u8::from(row.rtl));
        reorder_visually(&mut runs);
        runs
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

    pub(super) fn row_extremes(&self, row: &Row, fonts: &Fonts) -> (f32, f32) {
        let ellipsis = match row.ellipsis {
            true => self.ellipsis.as_slice(),
            false => &[],
        };
        let glyphs = self.glyphs[row.glyphs.clone()].iter().chain(ellipsis);
        let (mut extremes, mut last) = ((0.0_f32, 0.0_f32), None);
        for glyph in glyphs {
            if last.replace(glyph.font) != Some(glyph.font) {
                let cut = fonts.instance(glyph.font);
                extremes.0 = extremes.0.max(self.size * cut.ascent);
                extremes.1 = extremes.1.max(self.size * cut.descent);
            }
        }
        extremes
    }
}

fn reorder_visually(runs: &mut [DirectionRun]) {
    let highest = runs.iter().map(|run| run.level).max();
    for level in (1..=highest.unwrap_or(0)).rev() {
        for runs in runs.chunk_by_mut(|one, next| (one.level >= level) == (next.level >= level)) {
            if runs[0].level >= level {
                runs.reverse();
            }
        }
    }
}
