//! Breaks lines into rows, and tracks for which widths the rows stay the same.

use std::ops::Range;

use super::shaped_row::clusters;
use super::{Line, Lines, Row, Word};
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
    rows: u32,
}

pub(super) fn widest(rows: &[Row]) -> f32 {
    rows.iter().fold(0.0, |widest, row| widest.max(row.width))
}

#[derive(Clone, Copy)]
struct Place {
    byte: u32,
    word: u32,
    skipped: u32,
}

impl Place {
    fn after(self, word: Word) -> Self {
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

    fn end(&self, to: u32, width: f32, line: &Line, rows: &mut Vec<Row>) {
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
        self.holds_at(self.limit)
    }

    pub(crate) fn wrap(&mut self, shaper: &mut Shaper) {
        let mut rows = std::mem::take(&mut self.rows);
        rows.clear();
        self.rebreak(0..self.lines.len(), shaper, &mut rows);
        if self.ellipsize(self.limit, shaper, &mut rows) {
            self.valid_limits = LimitRange::exactly(self.limit);
        }
        self.rows = rows;
    }

    pub(super) fn rebreak(
        &mut self,
        lines: Range<usize>,
        shaper: &mut Shaper,
        rows: &mut Vec<Row>,
    ) {
        for line in lines {
            self.lines[line].valid_limits = self.break_line(line, self.limit, shaper, rows);
        }
        let valid_limits = self.lines.iter().map(|line| line.valid_limits);
        self.valid_limits = valid_limits.fold(LimitRange::default(), LimitRange::intersect);
    }

    pub(crate) fn known_size_at(&self, width: Option<f32>) -> Option<(f32, usize)> {
        let limit = limit_for(width);
        let is_cut = (self.max_lines).is_some_and(|most| self.lines.len() > most.max(1) as usize);
        if self.unwrapped_width <= limit && !is_cut {
            return Some((self.unwrapped_width, self.lines.len()));
        }
        if self.holds_at(limit) {
            return Some((self.width(), self.rows.len()));
        }
        let mut measured = self.measured.iter().flatten();
        let known = measured.find(|known| known.valid_limits.contains(limit))?;
        Some((known.width, known.rows as usize))
    }

    pub(crate) fn measure_at(
        &mut self,
        width: Option<f32>,
        shaper: &mut Shaper,
        scratch: &mut Vec<Row>,
    ) -> (f32, usize) {
        let limit = limit_for(width);
        scratch.clear();
        let mut valid_limits = LimitRange::default();
        for line in 0..self.lines.len() {
            let valid_for_line = self.break_line(line, limit, shaper, scratch);
            valid_limits = valid_limits.intersect(valid_for_line);
        }
        if self.ellipsize(limit, shaper, scratch) {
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

    pub(crate) fn first_row_at(
        &self,
        width: Option<f32>,
        shaper: &mut Shaper,
        scratch: &mut Vec<Row>,
    ) -> Option<Row> {
        let limit = limit_for(width);
        if self.holds_at(limit) {
            return self.rows.first().copied();
        }
        scratch.clear();
        self.break_line(0, limit, shaper, scratch);
        scratch.first().copied()
    }

    fn break_line(
        &self,
        line: usize,
        limit: f32,
        shaper: &mut Shaper,
        rows: &mut Vec<Row>,
    ) -> LimitRange {
        let word = self.first_word(line) as u32;
        let line = &self.lines[line];
        if line.unbroken_width > limit {
            return self.break_words(line, word, limit, shaper, rows);
        }
        rows.push(Row {
            start: line.start,
            end: line.start + line.length,
            word,
            skipped: 0,
            width: line.width,
            ellipsis: false,
            rtl: line.rtl,
        });
        LimitRange {
            from: line.unbroken_width,
            ..LimitRange::default()
        }
    }

    fn break_words(
        &self,
        line: &Line,
        first: u32,
        limit: f32,
        shaper: &mut Shaper,
        rows: &mut Vec<Row>,
    ) -> LimitRange {
        let mut next = Place {
            byte: line.start,
            word: first,
            skipped: 0,
        };
        let mut open = OpenRow::new(next, limit);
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
        rows: &mut Vec<Row>,
    ) -> OpenRow {
        if word.is_joined() {
            return self.break_clusters(open, word, at, line, shaper, rows);
        }
        let fits_alone = open.fits(word.width);
        if open.taken > 0.0 {
            let without_blank = open.before_blank.filter(|_| fits_alone);
            let (to, width) = without_blank.unwrap_or((at.byte, open.taken));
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
        rows: &mut Vec<Row>,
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

    fn ellipsize(&self, limit: f32, shaper: &mut Shaper, rows: &mut Vec<Row>) -> bool {
        let Some(keep) = self.max_lines.map(|lines| lines.max(1) as usize) else {
            return false;
        };
        if rows.len() <= keep {
            return false;
        }
        rows.truncate(keep);
        let last = rows.last_mut().expect("at least one row is kept");
        let (end, width) = self.cut_before_ellipsis(last, limit, shaper);
        last.end = end as u32;
        last.width = width + self.ellipsis_width;
        last.ellipsis = true;
        true
    }

    fn cut_before_ellipsis(&self, row: &Row, limit: f32, shaper: &mut Shaper) -> (usize, f32) {
        let mut kept = (row.start as usize, 0.0);
        let mut taken = 0.0_f32;
        let mut glyphs = Vec::new();
        for (word, bytes) in self.words_of(row) {
            glyphs.clear();
            self.shape_word(word, bytes.start, shaper, &mut glyphs);
            let mut byte = bytes.start;
            for (length, advance) in clusters(&glyphs) {
                byte += length;
                if byte <= row.start as usize {
                    continue;
                }
                taken += self.size * advance;
                if taken + self.ellipsis_width > limit || byte > row.end as usize {
                    return kept;
                }
                if !word.is_blank() {
                    kept = (byte, taken);
                }
            }
            if word.has_space() {
                taken += self.space_width;
            }
        }
        kept
    }
}

fn limit_for(width: Option<f32>) -> f32 {
    width.map_or(f32::MAX, |width| width.clamp(0.0, f32::MAX))
}
