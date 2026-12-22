//! Breaks lines into rows, and tracks for which widths the rows stay the same.

use std::ops::Range;

use super::{Line, Lines, Row, Word};
use crate::fonts::Fonts;
use crate::words::Glyph;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct LimitRange {
    from: f32,
    to: f32,
}

impl Default for LimitRange {
    fn default() -> Self {
        Self {
            from: 0.0,
            to: f32::INFINITY,
        }
    }
}

impl LimitRange {
    fn exactly(limit: f32) -> Self {
        Self {
            from: limit,
            to: limit.next_up(),
        }
    }

    pub(super) fn contains(self, limit: f32) -> bool {
        (self.from..self.to).contains(&limit)
    }

    fn intersect(self, other: Self) -> Self {
        Self {
            from: self.from.max(other.from),
            to: self.to.min(other.to),
        }
    }

    fn fits(&mut self, width: f32, limit: f32) -> bool {
        let fits = width <= limit;
        match fits {
            true => self.from = self.from.max(width),
            false => self.to = self.to.min(width),
        }
        fits
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Measurement {
    valid_limits: LimitRange,
    width: f32,
    rows: u32,
}

pub(super) fn widest(rows: &[Row]) -> f32 {
    rows.iter().fold(0.0, |widest, row| widest.max(row.width))
}

impl Lines {
    pub(crate) fn wrap(&mut self, width: Option<f32>) -> bool {
        self.limit = limit_for(width);
        let broken = !self.rows.is_empty() && self.valid_limits.contains(self.limit);
        if !broken {
            let mut rows = std::mem::take(&mut self.rows);
            rows.clear();
            self.rebreak(0..self.lines.len(), &mut rows);
            if self.ellipsize(self.limit, &mut rows) {
                self.valid_limits = LimitRange::exactly(self.limit);
            }
            self.rows = rows;
        }
        !broken
    }

    pub(super) fn rebreak(&mut self, lines: Range<usize>, rows: &mut Vec<Row>) {
        for line in lines {
            self.lines[line].valid_limits = self.break_line(line, self.limit, rows);
        }
        let valid_limits = self.lines.iter().map(|line| line.valid_limits);
        self.valid_limits = valid_limits.fold(LimitRange::default(), LimitRange::intersect);
    }

    pub(crate) fn size_at(&mut self, width: Option<f32>, scratch: &mut Vec<Row>) -> (f32, usize) {
        let limit = limit_for(width);
        let cut = (self.max_lines).is_some_and(|most| self.lines.len() > most.max(1) as usize);
        if self.unwrapped_width <= limit && !cut {
            return (self.unwrapped_width, self.lines.len());
        }
        if !self.rows.is_empty() && self.valid_limits.contains(limit) {
            return (self.width(), self.rows.len());
        }
        let mut known = self.measured.iter().flatten();
        if let Some(known) = known.find(|known| known.valid_limits.contains(limit)) {
            return (known.width, known.rows as usize);
        }
        scratch.clear();
        let mut valid_limits = LimitRange::default();
        for line in 0..self.lines.len() {
            valid_limits = valid_limits.intersect(self.break_line(line, limit, scratch));
        }
        if self.ellipsize(limit, scratch) {
            valid_limits = LimitRange::exactly(limit);
        }
        let measured = Measurement {
            valid_limits,
            width: widest(scratch),
            rows: scratch.len() as u32,
        };
        self.measured = [Some(measured), self.measured[0]];
        (measured.width, scratch.len())
    }

    pub(crate) fn first_row_extremes(
        &self,
        width: Option<f32>,
        fonts: &Fonts,
        scratch: &mut Vec<Row>,
    ) -> Option<(f32, f32)> {
        let limit = limit_for(width);
        scratch.clear();
        if self.rows.is_empty() || !self.valid_limits.contains(limit) {
            self.break_line(0, limit, scratch);
        }
        let row = scratch.first().or(self.rows.first())?;
        (!row.glyphs.is_empty()).then(|| self.row_extremes(row, fonts))
    }

    fn break_line(&self, line: usize, limit: f32, rows: &mut Vec<Row>) -> LimitRange {
        let Line {
            start,
            end,
            width,
            unbroken_width: whole,
            rtl,
            ..
        } = self.lines[line];
        if whole > limit {
            return self.break_words(line, limit, rows);
        }
        let first = self.words_before(line);
        rows.push(Row {
            start,
            glyphs: self.glyph_start(first)..self.glyph_start(end as usize),
            width,
            ellipsis: false,
            rtl,
        });
        LimitRange {
            from: whole,
            ..LimitRange::default()
        }
    }

    fn break_words(&self, line: usize, limit: f32, rows: &mut Vec<Row>) -> LimitRange {
        let first = self.words_before(line);
        let Line {
            start, end, rtl, ..
        } = self.lines[line];
        let before = rows.len();
        let mut end_row = |(from, start): (usize, u32), to: usize, width: f32| {
            if from < to {
                rows.push(Row {
                    start,
                    glyphs: from..to,
                    width,
                    ellipsis: false,
                    rtl,
                });
            }
        };
        let mut valid_limits = LimitRange::default();
        let first_glyph = self.glyph_start(first);
        let mut next = (first_glyph, start);
        let mut row = next;
        let mut taken = 0.0_f32;
        let mut before_blank = None;
        for word in &self.words[first..end as usize] {
            let Word { width, blank, .. } = *word;
            let at = std::mem::replace(&mut next, (word.end as usize, word.byte));
            let needed = if blank { taken } else { taken + width };
            if valid_limits.fits(needed, limit) {
                before_blank = blank.then_some((at.0, taken));
                taken += width;
                continue;
            }
            let whole = valid_limits.fits(width, limit);
            if taken > 0.0 {
                let without_blank = before_blank.filter(|_| whole);
                let (to, width) = without_blank.unwrap_or((at.0, taken));
                let to = if to == first_glyph { at.0 } else { to };
                end_row(row, to, width);
                (row, taken) = (at, 0.0);
            }
            before_blank = None;
            if whole {
                (row, taken) = if blank { (next, 0.0) } else { (at, width) };
                continue;
            }
            let mut byte = at.1;
            for glyph in at.0..next.0 {
                let advance = self.size * self.glyphs[glyph].advance;
                if !valid_limits.fits(taken + advance, limit) {
                    end_row(row, glyph, taken);
                    (row, taken) = ((glyph, byte), 0.0);
                }
                taken += advance;
                byte += u32::from(self.glyphs[glyph].bytes);
            }
        }
        end_row(row, next.0, taken);
        if rows.len() == before {
            rows.push(Row {
                start,
                glyphs: row.0..row.0,
                width: 0.0,
                ellipsis: false,
                rtl,
            });
        }
        valid_limits
    }

    fn ellipsize(&self, limit: f32, rows: &mut Vec<Row>) -> bool {
        let Some(keep) = self.max_lines.map(|lines| lines.max(1) as usize) else {
            return false;
        };
        if rows.len() <= keep {
            return false;
        }
        rows.truncate(keep);
        let size = self.size;
        let across = |glyphs: &[Glyph]| {
            let widths = glyphs.iter().map(|glyph| size * glyph.advance);
            widths.fold(0.0_f32, |sum, width| sum + width)
        };
        let ellipsis = across(&self.ellipsis);
        let last = rows.last_mut().expect("at least one row is kept");
        let mut kept = last.glyphs.start;
        let mut taken = 0.0_f32;
        for glyph in last.glyphs.clone() {
            taken += size * self.glyphs[glyph].advance;
            if taken + ellipsis > limit {
                break;
            }
            kept = glyph + 1;
        }
        while kept > last.glyphs.start && self.is_blank(kept - 1) {
            kept -= 1;
        }
        last.glyphs.end = kept;
        last.width = across(&self.glyphs[last.glyphs.clone()]) + ellipsis;
        last.ellipsis = true;
        true
    }
}

fn limit_for(width: Option<f32>) -> f32 {
    width.map_or(f32::MAX, |width| width.clamp(0.0, f32::MAX))
}
