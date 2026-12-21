//! Left-to-right text made of cached words, broken into lines at a width.

use std::ops::Range;

use cosmic_text::{CacheKey, LineEnding, LineIter};
use unicode_segmentation::UnicodeSegmentation;

use crate::words::{Glyph, Shaper, Words};
use crate::{Align, GlyphKey, Position, snapped};

/// What ends a line cut short by a limit on lines.
const ELLIPSIS: &str = "\u{2026}";

/// Where a word ends, in glyphs and in the text, and whether it is only blank.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Word {
    end: u32,
    byte: u32,
    blank: bool,
}

/// One of the lines the text has by itself: the byte it starts at, and where its words end.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Line {
    start: u32,
    end: u32,
}

/// One line on screen: the byte it starts at, its glyphs, its width with any ellipsis, and more.
#[derive(Clone, Debug, PartialEq)]
struct Row {
    start: u32,
    glyphs: Range<usize>,
    width: f32,
    ascent: f32,
    descent: f32,
    ellipsis: bool,
}

/// The words of a text, where its own lines end, and the rows they were broken into at `limit`.
#[derive(Debug, Default)]
pub(crate) struct Lines {
    glyphs: Vec<Glyph>,
    words: Vec<Word>,
    lines: Vec<Line>,
    rows: Vec<Row>,
    ellipsis: Vec<Glyph>,
    size: f32,
    max_lines: Option<u32>,
    limit: Option<f32>,
    unwrapped_width: f32,
}

impl Lines {
    /// Splits `text` at its line endings and into words, then lays it out without a limit.
    pub fn fill(&mut self, text: &str, size: f32, max_lines: Option<u32>, shaper: &mut Shaper) {
        self.glyphs.clear();
        self.words.clear();
        self.lines.clear();
        self.ellipsis.clear();
        self.size = size;
        self.max_lines = max_lines;
        let mut open = true;
        for (range, ending) in LineIter::new(text) {
            self.add_line(range.start, &text[range], shaper);
            open = ending != LineEnding::None;
        }
        if open {
            self.end_line(text.len());
        }
        if max_lines.is_some() {
            shaper.append(ELLIPSIS, false, &mut self.ellipsis);
        }
        self.break_rows(None, shaper.words);
        self.unwrapped_width = self.width();
    }

    #[cfg(test)]
    pub fn limit(&self) -> Option<f32> {
        self.limit
    }

    #[cfg(test)]
    pub fn row_lengths(&self) -> impl Iterator<Item = usize> + '_ {
        self.rows.iter().map(|row| row.glyphs.len())
    }

    #[cfg(test)]
    pub fn ellipsized(&self) -> bool {
        self.rows.iter().any(|row| row.ellipsis)
    }

    pub fn has_missing_glyph(&self) -> bool {
        self.glyphs.iter().any(|glyph| glyph.id == 0)
    }

    /// Breaks the lines at `width`, keeping the unwrapped ones when they all fit.
    pub fn wrap(&mut self, width: Option<f32>, words: &Words) {
        let limit = width
            .map(|width| width.max(0.0))
            .filter(|width| self.unwrapped_width > *width);
        if limit != self.limit {
            self.break_rows(limit, words);
        }
    }

    /// The widest word: no line is narrower than it unless the word is broken.
    pub fn widest_word(&self) -> f32 {
        (0..self.words.len())
            .filter(|word| !self.words[*word].blank)
            .map(|word| {
                self.glyphs[self.word_glyphs(word)]
                    .iter()
                    .fold(0.0_f32, |sum, glyph| sum + self.size * glyph.advance)
            })
            .fold(0.0, f32::max)
    }

    pub fn width(&self) -> f32 {
        self.rows
            .iter()
            .fold(0.0, |widest, row| widest.max(row.width))
    }

    pub fn height(&self, line_height: f32) -> f32 {
        let mut top = 0.0;
        let mut height = 0.0;
        for _ in &self.rows {
            height = top + line_height;
            top += line_height;
        }
        height
    }

    /// Each glyph's raster key and position in pixels, with the lines aligned across `width`.
    pub fn place(
        &self,
        align: Align,
        width: Option<f32>,
        line_height: f32,
        scale: f32,
        words: &Words,
        mut place: impl FnMut(i32, GlyphKey, i32, i32),
    ) {
        let size = self.size;
        let mut top = 0.0;
        for row in &self.rows {
            let centering = (line_height - (row.ascent + row.descent)) / 2.0;
            let baseline = ((top + centering + row.ascent) * scale).round() as i32;
            top += line_height;
            let mut x = self.left(row, align, width);
            let ellipsis = match row.ellipsis {
                true => self.ellipsis.as_slice(),
                false => &[],
            };
            for glyph in self.glyphs[row.glyphs.clone()].iter().chain(ellipsis) {
                let face = words.face(glyph.face);
                let (key, left, down) = CacheKey::new(
                    face.id,
                    glyph.id,
                    size * scale,
                    (
                        snapped((x + size * glyph.offset()[0]) * scale, scale),
                        ((0.0 - size * glyph.offset()[1]) * scale).trunc(),
                    ),
                    face.weight,
                    face.flags,
                );
                let key = GlyphKey { key, cut: face.cut };
                place(baseline, key, left, down);
                x += size * glyph.advance;
            }
        }
    }

    /// Where a row starts, with the rows aligned across `width`.
    fn left(&self, row: &Row, align: Align, width: Option<f32>) -> f32 {
        let across = || width.map_or_else(|| self.width(), |width| width.max(0.0));
        match align {
            Align::Start => 0.0,
            Align::Center => (across() - row.width).max(0.0) / 2.0,
            Align::End => (across() - row.width).max(0.0),
        }
    }

    /// The row a caret is on, and how far across it with the rows aligned in `width`.
    pub fn caret(
        &self,
        text: &str,
        at: Position,
        align: Align,
        width: Option<f32>,
    ) -> (usize, f32) {
        let row = self.row_of(at);
        let shown = &self.rows[row];
        let mut x = self.left(shown, align, width);
        let mut byte = shown.start as usize;
        for glyph in &self.glyphs[shown.glyphs.clone()] {
            if at.byte <= byte {
                break;
            }
            let next = byte + usize::from(glyph.bytes);
            x += self.size * glyph.advance * share(&text[byte..next], at.byte - byte);
            byte = next;
        }
        (row, x)
    }

    /// The place of a caret nearest to a point across a row, the nearest there is.
    pub fn position_at(
        &self,
        text: &str,
        row: usize,
        x: f32,
        align: Align,
        width: Option<f32>,
    ) -> Position {
        let row = row.min(self.rows.len() - 1);
        let shown = &self.rows[row];
        let mut x = x - self.left(shown, align, width);
        let mut byte = shown.start as usize;
        let mut wide = 0.0;
        for glyph in &self.glyphs[shown.glyphs.clone()] {
            wide += self.size * glyph.advance;
            if glyph.bytes == 0 {
                continue;
            }
            let next = byte + usize::from(glyph.bytes);
            if x < wide {
                byte += letters_before(&text[byte..next], x / wide);
                break;
            }
            x -= wide;
            (wide, byte) = (0.0, next);
        }
        let next = self.rows.get(row + 1).map(|next| next.start as usize);
        Position {
            byte,
            upstream: next == Some(byte),
        }
    }

    /// Calls `each` with every row that has some of a range, and from where to where across it.
    pub fn highlight(
        &self,
        text: &str,
        range: Range<usize>,
        align: Align,
        width: Option<f32>,
        mut each: impl FnMut(usize, f32, f32),
    ) {
        if range.is_empty() {
            return;
        }
        let first = self.row_of(range.start.into());
        for row in first..self.rows.len() {
            let shown = &self.rows[row];
            if shown.start as usize >= range.end && row > first {
                break;
            }
            let next = self.rows.get(row + 1).map(|next| next.start as usize);
            let from = match row == first {
                true => self.caret(text, range.start.into(), align, width).1,
                false => self.left(shown, align, width),
            };
            let to = match next.is_some_and(|next| range.end >= next) {
                true => width.unwrap_or_else(|| self.width()).max(from),
                false => self.caret(text, range.end.into(), align, width).1,
            };
            each(row, from, to);
        }
    }

    fn row_of(&self, at: Position) -> usize {
        let after = self
            .rows
            .partition_point(|row| row.start as usize <= at.byte);
        let row = after.saturating_sub(1);
        let broke_here = || {
            let before = &self.rows[row - 1];
            let bytes = self.glyphs[before.glyphs.clone()].iter();
            let length: usize = bytes.map(|glyph| usize::from(glyph.bytes)).sum();
            before.start as usize + length == at.byte
        };
        let starts_here = self.rows[row].start as usize == at.byte;
        match at.upstream && row > 0 && starts_here && broke_here() {
            true => row - 1,
            false => row,
        }
    }

    /// The byte of the text a glyph's word is at, and the ones before the glyph in it.
    fn byte_of(&self, glyph: usize) -> u32 {
        let word = self
            .words
            .partition_point(|word| word.end as usize <= glyph);
        let line = self.lines.partition_point(|line| line.end as usize <= word);
        let first = line
            .checked_sub(1)
            .map_or(0, |line| self.lines[line].end as usize);
        let start = match word > first {
            true => self.words[word - 1].byte,
            false => self.lines[line].start,
        };
        let before = self.glyphs[self.glyph_start(word)..glyph].iter();
        start + before.map(|glyph| u32::from(glyph.bytes)).sum::<u32>()
    }

    fn end_line(&mut self, start: usize) {
        self.lines.push(Line {
            start: start as u32,
            end: self.words.len() as u32,
        });
    }

    fn add_line(&mut self, from: usize, line: &str, shaper: &mut Shaper) {
        let mut start = 0;
        for (end, _) in unicode_linebreak::linebreaks(line) {
            if joins_punctuation(line, end) {
                continue;
            }
            let trimmed = start + line[start..end].trim_end_matches(char::is_whitespace).len();
            if start < trimmed {
                self.add_word(from, line, start..trimmed, false, shaper);
            }
            for (offset, blank) in line[trimmed..end].char_indices() {
                let at = trimmed + offset;
                self.add_word(from, line, at..at + blank.len_utf8(), true, shaper);
            }
            start = end;
        }
        self.end_line(from);
    }

    fn add_word(
        &mut self,
        from: usize,
        line: &str,
        word: Range<usize>,
        blank: bool,
        shaper: &mut Shaper,
    ) {
        shaper.append(&line[word.clone()], blank, &mut self.glyphs);
        self.words.push(Word {
            end: self.glyphs.len() as u32,
            byte: (from + word.end) as u32,
            blank,
        });
    }

    fn glyph_start(&self, word: usize) -> usize {
        let before = word.checked_sub(1);
        before.map_or(0, |before| self.words[before].end as usize)
    }

    fn word_glyphs(&self, word: usize) -> Range<usize> {
        self.glyph_start(word)..self.words[word].end as usize
    }

    fn is_blank(&self, glyph: usize) -> bool {
        let word = self
            .words
            .partition_point(|word| word.end as usize <= glyph);
        self.words.get(word).is_some_and(|word| word.blank)
    }

    /// Breaks greedily between words, and between glyphs in a word wider than the limit.
    fn break_rows(&mut self, limit: Option<f32>, words: &Words) {
        self.limit = limit;
        self.rows.clear();
        let max = limit.unwrap_or(f32::INFINITY);
        let size = self.size;
        let mut first = 0;
        for at in 0..self.lines.len() {
            let line = self.lines[at];
            let end = line.end as usize;
            let before = self.rows.len();
            let mut start = self.glyph_start(first);
            let mut taken = 0.0_f32;
            let mut before_blank = 0.0_f32;
            for word in first..end {
                let glyphs = self.word_glyphs(word);
                let blank = self.words[word].blank;
                let width = self.glyphs[glyphs.clone()]
                    .iter()
                    .fold(0.0, |sum, glyph| sum + size * glyph.advance);
                if taken + width <= max || (blank && taken <= max) {
                    if blank {
                        before_blank = taken;
                    }
                    taken += width;
                } else if width > max {
                    if taken > 0.0 {
                        self.push_row(start..glyphs.start, taken, words);
                        taken = 0.0;
                        start = glyphs.start;
                    }
                    for glyph in glyphs {
                        let advance = size * self.glyphs[glyph].advance;
                        if taken + advance <= max {
                            taken += advance;
                        } else {
                            self.push_row(start..glyph, taken, words);
                            taken = advance;
                            start = glyph;
                        }
                    }
                } else {
                    if taken > 0.0 {
                        if word > first && self.words[word - 1].blank {
                            let blank = self.glyph_start(word - 1);
                            self.push_row(start..blank, before_blank, words);
                        } else {
                            self.push_row(start..glyphs.start, taken, words);
                        }
                    }
                    (taken, start) = match blank {
                        true => (0.0, glyphs.end),
                        false => (width, glyphs.start),
                    };
                }
            }
            self.push_row(start..self.glyph_start(end), taken, words);
            if self.rows.len() == before {
                self.rows.push(Row {
                    start: line.start,
                    glyphs: start..start,
                    width: 0.0,
                    ascent: 0.0,
                    descent: 0.0,
                    ellipsis: false,
                });
            }
            self.rows[before].start = line.start;
            first = end;
        }
        self.cut(max, words);
    }

    /// Keeps the first `max_lines` lines and ends the last with an ellipsis, making room for it.
    fn cut(&mut self, max: f32, words: &Words) {
        let Some(keep) = self.max_lines.map(|lines| lines.max(1) as usize) else {
            return;
        };
        if self.rows.len() <= keep {
            return;
        }
        self.rows.truncate(keep);
        let size = self.size;
        let ellipsis = self
            .ellipsis
            .iter()
            .fold(0.0_f32, |sum, glyph| sum + size * glyph.advance);
        let last = self.rows.pop().expect("at least one line is kept");
        let mut kept = last.glyphs.start;
        let mut taken = 0.0_f32;
        for glyph in last.glyphs.clone() {
            taken += size * self.glyphs[glyph].advance;
            if taken + ellipsis > max {
                break;
            }
            kept = glyph + 1;
        }
        while kept > last.glyphs.start && self.is_blank(kept - 1) {
            kept -= 1;
        }
        let glyphs = last.glyphs.start..kept;
        let width = self.glyphs[glyphs.clone()]
            .iter()
            .fold(0.0_f32, |sum, glyph| sum + size * glyph.advance);
        let (ascent, descent) = self.extremes(glyphs.clone(), words, true);
        self.rows.push(Row {
            start: last.start,
            glyphs,
            width: width + ellipsis,
            ascent,
            descent,
            ellipsis: true,
        });
    }

    fn extremes(&self, glyphs: Range<usize>, words: &Words, ellipsis: bool) -> (f32, f32) {
        let size = self.size;
        let ellipsis = match ellipsis {
            true => self.ellipsis.as_slice(),
            false => &[],
        };
        self.glyphs[glyphs].iter().chain(ellipsis).fold(
            (0.0_f32, 0.0_f32),
            |(ascent, descent), glyph| {
                let face = words.face(glyph.face);
                (
                    ascent.max(size * face.ascent),
                    descent.max(size * face.descent),
                )
            },
        )
    }

    fn push_row(&mut self, glyphs: Range<usize>, width: f32, words: &Words) {
        if glyphs.is_empty() {
            return;
        }
        let (ascent, descent) = self.extremes(glyphs.clone(), words, false);
        self.rows.push(Row {
            start: self.byte_of(glyphs.start),
            glyphs,
            width,
            ascent,
            descent,
            ellipsis: false,
        });
    }
}

/// Whether a break would split two punctuation marks a font may draw as one glyph, as in `->`.
fn joins_punctuation(line: &str, at: usize) -> bool {
    if at == 0 || at >= line.len() {
        return false;
    }
    let before = line[..at].chars().next_back();
    let after = line[at..].chars().next();
    matches!((before, after), (Some(a), Some(b)) if a.is_ascii_punctuation() && b.is_ascii_punctuation())
}

/// How much of a cluster's width comes before a byte of it: its letters share it alike.
fn share(cluster: &str, byte: usize) -> f32 {
    let whole = byte >= cluster.len();
    let letters = || cluster.grapheme_indices(true);
    match whole {
        true => 1.0,
        false => {
            let before = letters().filter(|(at, letter)| at + letter.len() <= byte);
            before.count() as f32 / letters().count() as f32
        }
    }
}

/// The bytes of the letters of a cluster that are before a part of its width, to the nearest.
fn letters_before(cluster: &str, part: f32) -> usize {
    let letters = cluster.graphemes(true).count();
    let before = (part.max(0.0) * letters as f32).round() as usize;
    cluster.graphemes(true).take(before).map(str::len).sum()
}
