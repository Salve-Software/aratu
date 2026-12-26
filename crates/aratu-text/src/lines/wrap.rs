//! Breaks lines into rows, and tracks for which widths the rows stay the same.

use std::num::NonZeroU32;
use std::ops::Range;

use super::shaped_row::clusters;
use super::{Line, Lines, Row, Rows, Word};
use crate::LineBreaks;
use crate::words::Shaper;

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
    pub(super) fn only(limit: f32) -> Self {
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
        if fits {
            self.from = self.from.max(width);
        } else {
            self.to = self.to.min(width);
        }
        fits
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Measurement {
    valid_limits: LimitRange,
    width: f32,
    rows: NonZeroU32,
}

impl Line {
    fn as_row(&self, word: u32) -> Row {
        Row {
            start: self.start,
            end: self.start + self.length,
            word,
            skipped: 0,
            width: self.width,
            ellipsis: false,
            rtl: self.rtl,
        }
    }
}

pub(super) fn widest(rows: &[Row]) -> f32 {
    rows.iter().fold(0.0, |widest, row| widest.max(row.width))
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Place {
    pub(super) byte: u32,
    pub(super) word: u32,
    pub(super) skipped: u32,
}

impl Place {
    pub(super) fn after(self, word: Word) -> Self {
        Self {
            byte: self.byte - self.skipped + word.bytes(),
            word: self.word + 1,
            skipped: 0,
        }
    }
}

#[derive(Clone, Copy)]
struct OpenRow {
    start: Place,
    taken: f32,
    before_blank: Option<(u32, f32)>,
    limit: f32,
    valid_limits: LimitRange,
}

impl OpenRow {
    fn new(start: Place, limit: f32) -> Self {
        Self {
            start,
            taken: 0.0,
            before_blank: None,
            limit,
            valid_limits: LimitRange::default(),
        }
    }

    fn fits(&mut self, width: f32) -> bool {
        self.valid_limits.fits(width, self.limit)
    }

    fn end(&self, to: u32, width: f32, line: &Line, rows: &mut Rows) {
        if self.start.byte < to {
            rows.push(Row {
                start: self.start.byte,
                end: to,
                word: self.start.word,
                skipped: self.start.skipped,
                width,
                ellipsis: false,
                rtl: line.rtl,
            });
        }
    }
}

impl Lines {
    fn holds_at(&self, limit: f32) -> bool {
        !self.rows.is_empty() && self.valid_limits.contains(limit)
    }

    pub(crate) fn keeps_rows_at(&mut self, width: Option<f32>) -> bool {
        self.limit = limit_for(width);
        self.holds_at(self.widened(self.limit))
    }

    pub(crate) fn wrap(&mut self, shaper: &mut Shaper) {
        let mut rows = std::mem::take(&mut self.rows);
        rows.clear();
        if self.max_lines.is_some() {
            let limit = self.widened(self.limit);
            self.valid_limits = self.break_lines(limit, shaper, &mut rows);
        } else {
            self.rebreak(0..self.lines.len(), shaper, &mut rows);
        }
        self.rows = rows;
    }

    pub(super) fn rebreak(&mut self, lines: Range<usize>, shaper: &mut Shaper, rows: &mut Rows) {
        let limit = self.widened(self.limit);
        for line in lines {
            self.lines[line].valid_limits = self.break_line(line, limit, shaper, rows);
        }
        let valid_limits = self.lines.iter().map(|line| line.valid_limits);
        self.valid_limits = valid_limits.fold(LimitRange::default(), LimitRange::intersect);
    }

    pub(crate) fn known_size_at(&self, width: Option<f32>) -> Option<(f32, usize)> {
        let room = limit_for(width);
        let limit = self.widened(room);
        let is_cut = (self.max_lines).is_some_and(|most| self.lines.len() > most.max(1) as usize);
        if self.unwrapped_width <= limit && !is_cut {
            return Some((self.unwrapped_width, self.lines.len()));
        }
        if self.holds_at(limit) {
            return Some((self.width_in(room, widest(&self.rows)), self.rows.len()));
        }
        let mut measured = self.measured.iter().flatten();
        let known = measured.find(|known| known.valid_limits.contains(limit))?;
        Some((self.width_in(room, known.width), known.rows.get() as usize))
    }

    pub(crate) fn measure_at(
        &mut self,
        width: Option<f32>,
        shaper: &mut Shaper,
        scratch: &mut Rows,
    ) -> (f32, usize) {
        scratch.clear();
        let room = limit_for(width);
        let valid_limits = self.break_lines(self.widened(room), shaper, scratch);
        let width = widest(scratch);
        let measured = NonZeroU32::new(scratch.len() as u32).map(|rows| Measurement {
            valid_limits,
            width,
            rows,
        });
        self.measured = [measured, self.measured[0]];
        (self.width_in(room, width), scratch.len())
    }

    fn most_rows(&self) -> usize {
        self.max_lines
            .map_or(usize::MAX, |most| most.max(1) as usize)
    }

    // Tells the limits that give the same rows.
    fn break_lines(&self, limit: f32, shaper: &mut Shaper, rows: &mut Rows) -> LimitRange {
        let most = self.most_rows();
        let mut valid_limits = LimitRange::default();
        for (at, line) in self.lines.iter().enumerate() {
            let is_last = at + 1 == self.lines.len();
            let is_most = rows.len() + 1 == most && self.has_ellipsis;
            if is_most && !(is_last && valid_limits.fits(line.unbroken_width, limit)) {
                rows.push(line.as_row(self.first_word(at) as u32));
                return valid_limits.intersect(self.cut_last(line, limit, shaper, rows));
            }
            valid_limits = valid_limits.intersect(self.break_line(at, limit, shaper, rows));
            if rows.len() > most || rows.len() == most && !is_last {
                rows.truncate(most);
                if self.has_ellipsis {
                    return valid_limits.intersect(self.cut_last(line, limit, shaper, rows));
                }
                return valid_limits;
            }
        }
        valid_limits
    }

    fn break_line(
        &self,
        line: usize,
        limit: f32,
        shaper: &mut Shaper,
        rows: &mut Rows,
    ) -> LimitRange {
        let word = self.first_word(line) as u32;
        let line = &self.lines[line];
        if line.unbroken_width > limit {
            return match self.line_breaks {
                LineBreaks::Greedy => self.break_words(line, word, limit, shaper, rows),
                LineBreaks::Optimal => self.break_optimally(line, word, limit, shaper, rows),
            };
        }
        rows.push(line.as_row(word));
        LimitRange {
            from: line.unbroken_width,
            ..LimitRange::default()
        }
    }

    pub(super) fn break_words(
        &self,
        line: &Line,
        first: u32,
        limit: f32,
        shaper: &mut Shaper,
        rows: &mut Rows,
    ) -> LimitRange {
        let mut next = Place {
            byte: line.start,
            word: first,
            skipped: 0,
        };
        let mut open = OpenRow::new(next, limit);
        let most = self.most_rows();
        for word in &self.words[first as usize..line.end_word as usize] {
            let at = next;
            next = at.after(*word);
            let needed = if word.is_blank() {
                open.taken
            } else {
                open.taken + word.width
            };
            if open.fits(needed) {
                open.before_blank = if word.is_blank() {
                    Some((at.byte, open.taken))
                } else {
                    word.before_space(at.byte, needed)
                };
                open.taken += self.advance(*word);
            } else {
                open = self.overflow(open, *word, at, line, shaper, rows);
                if rows.len() > most {
                    break;
                }
            }
        }
        open.end(next.byte, open.taken, line, rows);
        open.valid_limits
    }

    fn overflow(
        &self,
        mut open: OpenRow,
        word: Word,
        at: Place,
        line: &Line,
        shaper: &mut Shaper,
        rows: &mut Rows,
    ) -> OpenRow {
        if word.is_joined() {
            return self.break_clusters(open, word, at, line, shaper, rows);
        }
        let fits_alone = open.fits(word.width);
        if open.taken > 0.0 {
            let (to, width) = open.before_blank.unwrap_or((at.byte, open.taken));
            open.end(
                if to == line.start { at.byte } else { to },
                width,
                line,
                rows,
            );
            open.start = at;
            open.taken = 0.0;
        }
        open.before_blank = None;
        if !fits_alone {
            return self.break_clusters(open, word, at, line, shaper, rows);
        }
        if word.is_blank() {
            open.start = at.after(word);
            return open;
        }
        open.start = at;
        open.before_blank = word.before_space(at.byte, word.width);
        open.taken = self.advance(word);
        open
    }

    #[inline(never)]
    fn break_clusters(
        &self,
        mut open: OpenRow,
        word: Word,
        at: Place,
        line: &Line,
        shaper: &mut Shaper,
        rows: &mut Rows,
    ) -> OpenRow {
        let mut glyphs = Vec::new();
        self.shape_word(word, at.byte as usize, shaper, &mut glyphs);
        let mut cluster = at;
        for (bytes, advance) in clusters(&glyphs) {
            let width = self.size * advance;
            if !open.fits(open.taken + width) {
                open.end(cluster.byte, open.taken, line, rows);
                open.start = cluster;
                open.taken = 0.0;
            }
            open.taken += width;
            cluster.byte += bytes as u32;
            cluster.skipped += bytes as u32;
        }
        if !word.has_space() {
            return open;
        }
        if open.fits(open.taken) {
            open.before_blank = Some((cluster.byte, open.taken));
            open.taken += self.space_width;
            return open;
        }
        open.end(cluster.byte, open.taken, line, rows);
        let fits_alone = open.fits(self.space_width);
        open.start = if fits_alone { at.after(word) } else { cluster };
        open.taken = if fits_alone { 0.0 } else { self.space_width };
        open
    }

    // The last row takes all that fits of its line before an ellipsis, as a part of a word, so that
    // a text is cut at the same letter in the width that it takes.
    fn cut_last(
        &self,
        line: &Line,
        limit: f32,
        shaper: &mut Shaper,
        rows: &mut Rows,
    ) -> LimitRange {
        let row = rows.last_mut().expect("a row to cut");
        let whole = Row {
            end: line.start + line.length,
            ..*row
        };
        (row.end, row.width, row.ellipsis) = (row.start, self.ellipsis_width, true);
        let mut valid_limits = LimitRange::default();
        let mut taken = self.ellipsis_width;
        let keeps_spaces = self.line_breaks == LineBreaks::Optimal;
        let mut glyphs = Vec::new();
        for (word, bytes) in self.words_of(&whole) {
            glyphs.clear();
            self.shape_word(word, bytes.start, shaper, &mut glyphs);
            let mut byte = bytes.start as u32;
            for (length, advance) in clusters(&glyphs) {
                byte += length as u32;
                if byte <= whole.start {
                    continue;
                }
                taken += self.size * advance;
                if taken > limit {
                    valid_limits.to = taken;
                    return valid_limits;
                }
                if keeps_spaces || !word.is_blank() {
                    (row.end, row.width) = (byte, taken);
                    valid_limits.from = taken;
                }
            }
            if word.has_space() {
                byte += 1;
                taken += self.space_width;
                if keeps_spaces && taken <= limit {
                    (row.end, row.width) = (byte, taken);
                    valid_limits.from = taken;
                }
            }
        }
        valid_limits
    }
}

fn limit_for(width: Option<f32>) -> f32 {
    width.map_or(f32::MAX, |width| width.clamp(0.0, f32::MAX))
}
