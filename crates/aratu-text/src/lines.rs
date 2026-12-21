//! Left-to-right text made of cached words, broken into lines at a width.

use std::ops::Range;

use cosmic_text::{CacheKey, LineEnding, LineIter};
use unicode_segmentation::UnicodeSegmentation;

use crate::words::{Glyph, Shaper, Words};
use crate::{Align, GlyphKey, Position, snapped};

/// What ends a line cut short by a limit on lines.
const ELLIPSIS: &str = "\u{2026}";

/// How rows sit across a width, or across the widest of them without one.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Across {
    pub align: Align,
    pub width: Option<f32>,
}

/// Where a word ends, in glyphs and in the text, how wide it is, and whether it is only blank.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Word {
    end: u32,
    byte: u32,
    width: f32,
    blank: bool,
}

/// A line the text has by itself: its first byte, where its words end, and how wide it and they are.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Line {
    start: u32,
    end: u32,
    width: f32,
    widest_word: f32,
}

/// One line on screen: the byte it starts at, its glyphs, and its width with any ellipsis.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Row {
    start: u32,
    glyphs: Range<usize>,
    width: f32,
    ellipsis: bool,
}

/// How large a text is when it is broken at a width: across, and in rows.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Measured {
    limit: f32,
    width: f32,
    rows: usize,
}

/// The words of a text, where its own lines end, and the rows they were broken into at `limit`.
#[derive(Clone, Debug, Default, PartialEq)]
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
    widest_word: f32,
    plain: bool,
    measured: [Option<Measured>; 2],
}

impl Lines {
    /// Splits `text` at its line endings and into words; there are no rows until `wrap`.
    pub fn fill(&mut self, text: &str, size: f32, max_lines: Option<u32>, shaper: &mut Shaper) {
        self.glyphs.clear();
        self.words.clear();
        self.lines.clear();
        self.ellipsis.clear();
        self.rows.clear();
        self.measured = [None; 2];
        self.size = size;
        self.max_lines = max_lines;
        self.plain = true;
        let mut open = true;
        for (range, ending) in LineIter::new(text) {
            self.add_line(range.start, &text[range], shaper);
            open = ending != LineEnding::None;
            self.plain &= matches!(ending, LineEnding::None | LineEnding::Lf);
        }
        if open {
            self.end_line(text.len());
        }
        if max_lines.is_some() {
            shaper.append(ELLIPSIS, false, &mut self.ellipsis);
        }
        self.measure_lines();
    }

    fn measure_lines(&mut self) {
        let widest = |of: fn(&Line) -> f32| self.lines.iter().map(of).fold(0.0, f32::max);
        let widths = (widest(|line| line.width), widest(|line| line.widest_word));
        (self.unwrapped_width, self.widest_word) = widths;
    }

    /// Goes over only the lines in which `text` is not `old`; `false` when it has to go over all.
    pub fn refill(&mut self, old: &str, text: &str, shaper: &mut Shaper) -> bool {
        let [before, after] = difference(old.as_bytes(), text.as_bytes());
        let plain = self.plain && !text.as_bytes()[after].contains(&b'\r');
        if !plain || self.max_lines.is_some() || self.rows.is_empty() {
            return false;
        }
        let line_of = |byte: usize| {
            let after = (self.lines).partition_point(|line| line.start as usize <= byte);
            after - 1
        };
        let (first, last) = (line_of(before.start), line_of(before.end));
        let start = self.lines[first].start as usize;
        let next = self.lines.get(last + 1);
        let end = next.map_or(old.len(), |line| line.start as usize - 1);
        let grown = Shift::between(old.len(), text.len());
        let mut fresh = Self {
            size: self.size,
            ..Self::default()
        };
        let mut from = start;
        for line in text[start..grown.of(end)].split('\n') {
            fresh.add_line(from, line, shaper);
            from += line.len() + 1;
        }
        if fresh.has_missing_glyph() {
            return false;
        }
        self.put(first..last + 1, start..end, fresh, grown);
        true
    }

    /// Replaces some lines, whose bytes were `bytes`, and their rows with the lines of `fresh`.
    fn put(&mut self, lines: Range<usize>, bytes: Range<usize>, mut fresh: Self, grown: Shift) {
        let words = self.words_before(lines.start)..self.words_before(lines.end);
        let glyphs = self.glyph_start(words.start)..self.glyph_start(words.end);
        let more_glyphs = Shift::between(glyphs.len(), fresh.glyphs.len());
        let more_words = Shift::between(words.len(), fresh.words.len());
        for word in &mut fresh.words {
            word.end += glyphs.start as u32;
        }
        for word in &mut self.words[words.end..] {
            (word.end, word.byte) = (more_glyphs.on(word.end), grown.on(word.byte));
        }
        for line in &mut fresh.lines {
            line.end += words.start as u32;
        }
        for line in &mut self.lines[lines.end..] {
            (line.end, line.start) = (more_words.on(line.end), grown.on(line.start));
        }
        let count = fresh.lines.len();
        self.glyphs.splice(glyphs, fresh.glyphs);
        self.words.splice(words, fresh.words);
        self.lines.splice(lines.clone(), fresh.lines);
        self.measured = [None; 2];

        let first = (self.rows).partition_point(|row| (row.start as usize) < bytes.start);
        let last = (self.rows).partition_point(|row| row.start as usize <= bytes.end);
        for row in &mut self.rows[last..] {
            row.start = grown.on(row.start);
            row.glyphs = more_glyphs.of(row.glyphs.start)..more_glyphs.of(row.glyphs.end);
        }
        let mut rows = Vec::new();
        self.break_lines(lines.start..lines.start + count, self.limit, &mut rows);
        self.rows.splice(first..last, rows);
        self.measure_lines();
    }

    #[cfg(test)]
    pub fn unmeasured(&self) -> Self {
        Self {
            measured: [None; 2],
            ..self.clone()
        }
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

    /// The width the lines have to be broken at to fit in `width`, if they do not already.
    fn limit_in(&self, width: Option<f32>) -> Option<f32> {
        let width = width.map(|width| width.max(0.0));
        width.filter(|width| self.unwrapped_width > *width)
    }

    /// Breaks the lines into rows at `width`, or leaves them whole when they all fit.
    pub fn wrap(&mut self, width: Option<f32>) {
        let limit = self.limit_in(width);
        if self.rows.is_empty() || limit != self.limit {
            let mut rows = std::mem::take(&mut self.rows);
            self.break_into(limit, &mut rows);
            (self.rows, self.limit) = (rows, limit);
        }
    }

    /// The size it would have at `width`, in points and in rows, leaving its rows as they are.
    pub fn size_in(&mut self, width: Option<f32>, scratch: &mut Vec<Row>) -> (f32, usize) {
        let limit = self.limit_in(width);
        let cut = (self.max_lines).is_some_and(|most| self.lines.len() > most.max(1) as usize);
        if limit.is_none() && !cut {
            return (self.unwrapped_width, self.lines.len());
        }
        if !self.rows.is_empty() && limit == self.limit {
            return (self.width(), self.rows.len());
        }
        let limit = limit.unwrap_or(f32::INFINITY);
        let known = self.measured.iter().flatten();
        if let Some(known) = known.into_iter().find(|known| known.limit == limit) {
            return (known.width, known.rows);
        }
        self.break_into(Some(limit), scratch);
        let measured = Measured {
            limit,
            width: widest(scratch),
            rows: scratch.len(),
        };
        self.measured = [Some(measured), self.measured[0]];
        (measured.width, measured.rows)
    }

    /// The widest word: no line is narrower than it unless the word is broken.
    pub fn widest_word(&self) -> f32 {
        self.widest_word
    }

    pub fn width(&self) -> f32 {
        widest(&self.rows)
    }

    pub fn rows(&self) -> usize {
        self.rows.len()
    }

    /// The raster key and position in pixels of each glyph of some rows.
    pub fn place(
        &self,
        rows: Range<usize>,
        across: Across,
        line_height: f32,
        scale: f32,
        words: &Words,
        mut place: impl FnMut(i32, GlyphKey, i32, i32),
    ) {
        let size = self.size;
        let first = rows.start;
        for (at, row) in self.rows[rows].iter().enumerate() {
            let top = (first + at) as f32 * line_height;
            let (ascent, descent) = self.extremes(row, words);
            let centering = (line_height - (ascent + descent)) / 2.0;
            let baseline = ((top + centering + ascent) * scale).round() as i32;
            let mut x = self.left(row, across);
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

    /// How far across a row starts.
    fn left(&self, row: &Row, Across { align, width }: Across) -> f32 {
        let left = || {
            let width = width.map_or_else(|| self.width(), |width| width.max(0.0));
            (width - row.width).max(0.0)
        };
        match align {
            Align::Start => 0.0,
            Align::Center => left() / 2.0,
            Align::End => left(),
        }
    }

    /// The row a caret is on, and how far across it.
    pub fn caret(&self, text: &str, at: Position, across: Across) -> (usize, f32) {
        let row = self.row_of(at);
        let shown = &self.rows[row];
        let mut x = self.left(shown, across);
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
    pub fn position_at(&self, text: &str, row: usize, x: f32, across: Across) -> Position {
        let row = row.min(self.rows.len() - 1);
        let shown = &self.rows[row];
        let mut x = x - self.left(shown, across);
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
        across: Across,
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
                true => self.caret(text, range.start.into(), across).1,
                false => self.left(shown, across),
            };
            let to = match next.is_some_and(|next| range.end >= next) {
                true => across.width.unwrap_or_else(|| self.width()).max(from),
                false => self.caret(text, range.end.into(), across).1,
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

    /// The words of the lines before one.
    fn words_before(&self, line: usize) -> usize {
        let before = line.checked_sub(1);
        before.map_or(0, |line| self.lines[line].end as usize)
    }

    /// Makes a line, whose first byte is `start`, of the words since the line before.
    fn end_line(&mut self, start: usize) {
        let words = self.words[self.words_before(self.lines.len())..].iter();
        let solid = words.clone().filter(|word| !word.blank);
        self.lines.push(Line {
            start: start as u32,
            end: self.words.len() as u32,
            width: words.fold(0.0, |sum, word| sum + word.width),
            widest_word: solid.fold(0.0, |widest, word| word.width.max(widest)),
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
        let first = self.glyphs.len();
        shaper.append(&line[word.clone()], blank, &mut self.glyphs);
        let glyphs = self.glyphs[first..].iter();
        self.words.push(Word {
            end: self.glyphs.len() as u32,
            byte: (from + word.end) as u32,
            width: glyphs.fold(0.0, |sum, glyph| sum + self.size * glyph.advance),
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

    fn break_into(&self, limit: Option<f32>, rows: &mut Vec<Row>) {
        rows.clear();
        self.break_lines(0..self.lines.len(), limit, rows);
        self.cut(limit.unwrap_or(f32::INFINITY), rows);
    }

    /// Breaks greedily between words, and between glyphs in a word wider than the limit.
    fn break_lines(&self, lines: Range<usize>, limit: Option<f32>, rows: &mut Vec<Row>) {
        let max = limit.unwrap_or(f32::INFINITY);
        let mut first = self.words_before(lines.start);
        for line in &self.lines[lines] {
            let end = line.end as usize;
            let before = rows.len();
            let mut start = self.glyph_start(first);
            let mut taken = 0.0_f32;
            let mut before_blank = 0.0_f32;
            for word in first..end {
                let Word { width, blank, .. } = self.words[word];
                if taken + width <= max || (blank && taken <= max) {
                    if blank {
                        before_blank = taken;
                    }
                    taken += width;
                    continue;
                }
                let glyphs = self.word_glyphs(word);
                if width > max {
                    if taken > 0.0 {
                        self.push_row(rows, start..glyphs.start, taken);
                        taken = 0.0;
                        start = glyphs.start;
                    }
                    for glyph in glyphs {
                        let advance = self.size * self.glyphs[glyph].advance;
                        if taken + advance <= max {
                            taken += advance;
                        } else {
                            self.push_row(rows, start..glyph, taken);
                            taken = advance;
                            start = glyph;
                        }
                    }
                } else {
                    if taken > 0.0 {
                        if word > first && self.words[word - 1].blank {
                            let blank = self.glyph_start(word - 1);
                            self.push_row(rows, start..blank, before_blank);
                        } else {
                            self.push_row(rows, start..glyphs.start, taken);
                        }
                    }
                    (taken, start) = match blank {
                        true => (0.0, glyphs.end),
                        false => (width, glyphs.start),
                    };
                }
            }
            self.push_row(rows, start..self.glyph_start(end), taken);
            if rows.len() == before {
                rows.push(Row {
                    start: line.start,
                    glyphs: start..start,
                    width: 0.0,
                    ellipsis: false,
                });
            }
            rows[before].start = line.start;
            first = end;
        }
    }

    /// Keeps the first `max_lines` rows and ends the last with an ellipsis, making room for it.
    fn cut(&self, max: f32, rows: &mut Vec<Row>) {
        let Some(keep) = self.max_lines.map(|lines| lines.max(1) as usize) else {
            return;
        };
        if rows.len() <= keep {
            return;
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
            if taken + ellipsis > max {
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
    }

    /// How far a row goes above and below its baseline.
    fn extremes(&self, row: &Row, words: &Words) -> (f32, f32) {
        let ellipsis = match row.ellipsis {
            true => self.ellipsis.as_slice(),
            false => &[],
        };
        let glyphs = self.glyphs[row.glyphs.clone()].iter().chain(ellipsis);
        let size = self.size;
        glyphs.fold((0.0_f32, 0.0_f32), |(ascent, descent), glyph| {
            let face = words.face(glyph.face);
            (
                ascent.max(size * face.ascent),
                descent.max(size * face.descent),
            )
        })
    }

    fn push_row(&self, rows: &mut Vec<Row>, glyphs: Range<usize>, width: f32) {
        if !glyphs.is_empty() {
            rows.push(Row {
                start: self.byte_of(glyphs.start),
                glyphs,
                width,
                ellipsis: false,
            });
        }
    }
}

/// The bytes one text has where another has others, in the one and in the other.
fn difference(one: &[u8], other: &[u8]) -> [Range<usize>; 2] {
    let ahead = alike(one.iter(), other.iter());
    let behind = alike(one[ahead..].iter().rev(), other[ahead..].iter().rev());
    [one, other].map(|text| ahead..text.len() - behind)
}

/// How many items two sequences have in common before the first that is not.
fn alike<T: PartialEq>(one: impl Iterator<Item = T>, other: impl Iterator<Item = T>) -> usize {
    one.zip(other)
        .take_while(|(one, other)| one == other)
        .count()
}

/// How much further something is after a change than it was before.
#[derive(Clone, Copy)]
struct Shift(isize);

impl Shift {
    fn between(before: usize, after: usize) -> Self {
        Self(after as isize - before as isize)
    }

    fn of(self, at: usize) -> usize {
        at.wrapping_add_signed(self.0)
    }

    fn on(self, at: u32) -> u32 {
        self.of(at as usize) as u32
    }
}

fn widest(rows: &[Row]) -> f32 {
    rows.iter().fold(0.0, |widest, row| widest.max(row.width))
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
