//! How lines are broken into rows at a width, and at which others the rows are the same.

use std::ops::Range;

use super::{Line, Lines, Row, Word};
use crate::fonts::Fonts;
use crate::words::Glyph;

/// The limits at which text is broken into the same rows: from the first, and below the second.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Holds {
    from: f32,
    until: f32,
}

impl Default for Holds {
    fn default() -> Self {
        Self {
            from: 0.0,
            until: f32::INFINITY,
        }
    }
}

impl Holds {
    fn only(limit: f32) -> Self {
        Self {
            from: limit,
            until: limit.next_up(),
        }
    }

    pub(super) fn at(self, limit: f32) -> bool {
        (self.from..self.until).contains(&limit)
    }

    fn and(self, other: Self) -> Self {
        Self {
            from: self.from.max(other.from),
            until: self.until.min(other.until),
        }
    }

    /// Whether `width` is within `limit`; what is broken on the answer holds where it is the same.
    fn fits(&mut self, width: f32, limit: f32) -> bool {
        let fits = width <= limit;
        match fits {
            true => self.from = self.from.max(width),
            false => self.until = self.until.min(width),
        }
        fits
    }
}

/// How large a text is when it is broken at some limits: across, and in rows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Measured {
    holds: Holds,
    width: f32,
    rows: u32,
}

pub(super) fn widest(rows: &[Row]) -> f32 {
    rows.iter().fold(0.0, |widest, row| widest.max(row.width))
}

impl Lines {
    /// Breaks the lines into rows at `width`; `false` when they are broken into the same already.
    pub(crate) fn wrap(&mut self, width: Option<f32>) -> bool {
        self.limit = limit_in(width);
        let broken = !self.rows.is_empty() && self.holds.at(self.limit);
        if !broken {
            let mut rows = std::mem::take(&mut self.rows);
            rows.clear();
            self.break_own(0..self.lines.len(), &mut rows);
            if self.cut(self.limit, &mut rows) {
                self.holds = Holds::only(self.limit);
            }
            self.rows = rows;
        }
        !broken
    }

    /// Breaks some lines at the limit, and keeps where the rows of each and of all of them hold.
    pub(super) fn break_own(&mut self, lines: Range<usize>, rows: &mut Vec<Row>) {
        for line in lines {
            self.lines[line].holds = self.break_line(line, self.limit, rows);
        }
        let held = self.lines.iter().map(|line| line.holds);
        self.holds = held.fold(Holds::default(), Holds::and);
    }

    /// The size it would have at `width`, in points and in rows, leaving its rows as they are.
    pub(crate) fn size_in(&mut self, width: Option<f32>, scratch: &mut Vec<Row>) -> (f32, usize) {
        let limit = limit_in(width);
        let cut = (self.max_lines).is_some_and(|most| self.lines.len() > most.max(1) as usize);
        if self.unwrapped_width <= limit && !cut {
            return (self.unwrapped_width, self.lines.len());
        }
        if !self.rows.is_empty() && self.holds.at(limit) {
            return (self.width(), self.rows.len());
        }
        let mut known = self.measured.iter().flatten();
        if let Some(known) = known.find(|known| known.holds.at(limit)) {
            return (known.width, known.rows as usize);
        }
        scratch.clear();
        let mut holds = Holds::default();
        for line in 0..self.lines.len() {
            holds = holds.and(self.break_line(line, limit, scratch));
        }
        if self.cut(limit, scratch) {
            holds = Holds::only(limit);
        }
        let measured = Measured {
            holds,
            width: widest(scratch),
            rows: scratch.len() as u32,
        };
        self.measured = [Some(measured), self.measured[0]];
        (measured.width, scratch.len())
    }

    /// How far the first row goes above and below its baseline at `width`, if it has any glyph.
    pub(crate) fn first_extremes(
        &self,
        width: Option<f32>,
        fonts: &Fonts,
        scratch: &mut Vec<Row>,
    ) -> Option<(f32, f32)> {
        let limit = limit_in(width);
        scratch.clear();
        if self.rows.is_empty() || !self.holds.at(limit) {
            self.break_line(0, limit, scratch);
        }
        let row = scratch.first().or(self.rows.first())?;
        (!row.glyphs.is_empty()).then(|| self.extremes(row, fonts))
    }

    /// Breaks a line into rows, one when it is all within the limit.
    fn break_line(&self, line: usize, limit: f32, rows: &mut Vec<Row>) -> Holds {
        let Line {
            start,
            end,
            width,
            whole,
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
        Holds {
            from: whole,
            ..Holds::default()
        }
    }

    /// Breaks a line greedily between words, and between glyphs in a word wider than the limit.
    fn break_words(&self, line: usize, limit: f32, rows: &mut Vec<Row>) -> Holds {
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
        let mut holds = Holds::default();
        let first_glyph = self.glyph_start(first);
        let mut next = (first_glyph, start);
        let mut row = next;
        let mut taken = 0.0_f32;
        let mut before_blank = None;
        for word in &self.words[first..end as usize] {
            let Word { width, blank, .. } = *word;
            let at = std::mem::replace(&mut next, (word.end as usize, word.byte));
            let needed = if blank { taken } else { taken + width };
            if holds.fits(needed, limit) {
                before_blank = blank.then_some((at.0, taken));
                taken += width;
                continue;
            }
            let whole = holds.fits(width, limit);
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
                if !holds.fits(taken + advance, limit) {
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
        holds
    }

    /// Ends the last of the `max_lines` rows with an ellipsis; `false` when there are no more.
    fn cut(&self, limit: f32, rows: &mut Vec<Row>) -> bool {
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

/// The most a row may take up in `width`, or without one.
fn limit_in(width: Option<f32>) -> f32 {
    width.map_or(f32::MAX, |width| width.clamp(0.0, f32::MAX))
}
