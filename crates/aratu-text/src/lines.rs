//! Left-to-right text made of cached words, broken into lines at a width.

use std::ops::Range;

use cosmic_text::{CacheKey, LineEnding, LineIter};
use unicode_segmentation::UnicodeSegmentation;

use crate::breaks::{self, Part};
use crate::words::{Glyph, Shaper, Words};
use crate::{Align, Change, GlyphKey, Position, runs_left_to_right, snapped};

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

/// A line the text has by itself; `whole` is the least limit at which it is all in one row.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Line {
    start: u32,
    end: u32,
    width: f32,
    whole: f32,
    widest_word: f32,
    holds: Holds,
}

/// The limits at which text is broken into the same rows: from the first, and below the second.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Holds {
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

    fn at(self, limit: f32) -> bool {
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

/// One line on screen: the byte it starts at, its glyphs, and its width with any ellipsis.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Row {
    start: u32,
    glyphs: Range<usize>,
    width: f32,
    ellipsis: bool,
}

/// How large a text is when it is broken at some limits: across, and in rows.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Measured {
    holds: Holds,
    width: f32,
    rows: u32,
}

/// The words of a text, where its own lines end, and the rows they are broken into at `limit`.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Lines {
    glyphs: Vec<Glyph>,
    words: Vec<Word>,
    lines: Vec<Line>,
    rows: Vec<Row>,
    ellipsis: Vec<Glyph>,
    size: f32,
    max_lines: Option<u32>,
    limit: f32,
    holds: Holds,
    unwrapped_width: f32,
    widest_word: f32,
    plain: bool,
    misses: bool,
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
        self.plain = !text.contains('\r');
        self.glyphs.reserve_exact(text.chars().count());
        let spaces = text.bytes().filter(|byte| *byte == b' ').count();
        self.words.reserve_exact(2 * spaces + 1);
        if self.plain {
            self.add_lines(0, text, shaper);
        } else {
            self.add_lines_by_ending(text, shaper);
        }
        if max_lines.is_some() {
            shaper.append(ELLIPSIS, false, &mut self.ellipsis);
        }
        self.misses = shaper.misses;
        self.measure_lines();
    }

    fn add_lines(&mut self, mut from: usize, text: &str, shaper: &mut Shaper) {
        for line in text.split('\n') {
            self.add_line(from, line, shaper);
            from += line.len() + 1;
        }
    }

    fn add_lines_by_ending(&mut self, text: &str, shaper: &mut Shaper) {
        let mut open = true;
        for (range, ending) in LineIter::new(text) {
            self.add_line(range.start, &text[range], shaper);
            open = ending != LineEnding::None;
        }
        if open {
            self.end_line(text.len());
        }
    }

    fn measure_lines(&mut self) {
        let widest = |of: fn(&Line) -> f32| self.lines.iter().map(of).fold(0.0, f32::max);
        let widths = (widest(|line| line.width), widest(|line| line.widest_word));
        (self.unwrapped_width, self.widest_word) = widths;
    }

    /// Goes over only the lines in which `text` is not `old`; `None` when it has to go over all.
    pub fn refill(&mut self, old: &str, text: &str, shaper: &mut Shaper) -> Option<Change> {
        let [before, after] = difference(old.as_bytes(), text.as_bytes());
        let plain = self.plain && !text.as_bytes()[after].contains(&b'\r');
        if !plain || self.max_lines.is_some() || self.rows.is_empty() {
            return None;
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
        let changed = &text[start..grown.of(end)];
        if !runs_left_to_right(changed) {
            return None;
        }
        fresh.add_lines(start, changed, shaper);
        if shaper.misses {
            return None;
        }
        Some(self.put(first..last + 1, start..end, fresh, grown))
    }

    /// Replaces some lines, whose bytes were `bytes`, and their rows with the lines of `fresh`.
    fn put(
        &mut self,
        lines: Range<usize>,
        bytes: Range<usize>,
        mut fresh: Self,
        grown: Shift,
    ) -> Change {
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
        let from = glyphs.start;
        let old_glyphs: Vec<Glyph> = self.glyphs.splice(glyphs, fresh.glyphs).collect();
        self.words.splice(words, fresh.words);
        self.lines.splice(lines.clone(), fresh.lines);
        self.measured = [None; 2];

        let before = self.rows.len();
        let first = (self.rows).partition_point(|row| (row.start as usize) < bytes.start);
        let last = (self.rows).partition_point(|row| row.start as usize <= bytes.end);
        for row in &mut self.rows[last..] {
            row.start = grown.on(row.start);
            row.glyphs = more_glyphs.of(row.glyphs.start)..more_glyphs.of(row.glyphs.end);
        }
        let mut rows = Vec::new();
        self.break_own(lines.start..lines.start + count, &mut rows);
        let old_rows: Vec<Row> = self.rows.splice(first..last, rows).collect();
        self.measure_lines();

        let rows = &self.rows[first..][..self.rows.len() + old_rows.len() - before];
        if rows.len() != old_rows.len() {
            return Change::All;
        }
        let same = |(old, new): (&Row, &Row)| {
            let glyphs = &old_glyphs[old.glyphs.start - from..old.glyphs.end - from];
            old.width == new.width && *glyphs == self.glyphs[new.glyphs.clone()]
        };
        let ahead = old_rows.iter().zip(rows).take_while(|pair| same(*pair));
        let ahead = ahead.count();
        let behind = old_rows.iter().zip(rows).skip(ahead).rev();
        let behind = behind.take_while(|pair| same(*pair)).count();
        let others = first + ahead..last - behind;
        match others.is_empty() {
            true => Change::None,
            false => Change::Rows(others),
        }
    }

    #[cfg(test)]
    pub fn unmeasured(&self) -> Self {
        Self {
            measured: [None; 2],
            ..self.clone()
        }
    }

    #[cfg(test)]
    pub fn holds_in(&self, width: f32) -> bool {
        self.holds.at(width)
    }

    #[cfg(test)]
    pub fn same_rows(&self, other: &Self) -> bool {
        self.rows == other.rows
    }

    #[cfg(test)]
    pub fn row_lengths(&self) -> impl Iterator<Item = usize> + '_ {
        self.rows.iter().map(|row| row.glyphs.len())
    }

    #[cfg(test)]
    pub fn ellipsized(&self) -> bool {
        self.rows.iter().any(|row| row.ellipsis)
    }

    /// Whether no font so far has some of its characters.
    pub fn misses_glyphs(&self) -> bool {
        self.misses
    }

    /// Breaks the lines into rows at `width`; `false` when they are broken into the same already.
    pub fn wrap(&mut self, width: Option<f32>) -> bool {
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
    fn break_own(&mut self, lines: Range<usize>, rows: &mut Vec<Row>) {
        for line in lines {
            self.lines[line].holds = self.break_line(line, self.limit, rows);
        }
        let held = self.lines.iter().map(|line| line.holds);
        self.holds = held.fold(Holds::default(), Holds::and);
    }

    /// The size it would have at `width`, in points and in rows, leaving its rows as they are.
    pub fn size_in(&mut self, width: Option<f32>, scratch: &mut Vec<Row>) -> (f32, usize) {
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
    pub fn first_extremes(
        &self,
        width: Option<f32>,
        words: &Words,
        scratch: &mut Vec<Row>,
    ) -> Option<(f32, f32)> {
        let limit = limit_in(width);
        scratch.clear();
        if self.rows.is_empty() || !self.holds.at(limit) {
            self.break_line(0, limit, scratch);
        }
        let row = scratch.first().or(self.rows.first())?;
        (!row.glyphs.is_empty()).then(|| self.extremes(row, words))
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
        mut place: impl FnMut(usize, i32, GlyphKey, i32, i32),
    ) {
        let size = self.size;
        let first = rows.start;
        for (at, row) in (first..).zip(&self.rows[rows]) {
            let top = at as f32 * line_height;
            let baseline = baseline_in(line_height, self.extremes(row, words));
            let baseline = ((top + baseline) * scale).round() as i32;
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
                place(at, baseline, key, left, down);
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

    /// The words of the lines before one.
    fn words_before(&self, line: usize) -> usize {
        let before = line.checked_sub(1);
        before.map_or(0, |line| self.lines[line].end as usize)
    }

    /// Makes a line, whose first byte is `start`, of the words since the line before.
    fn end_line(&mut self, start: usize) {
        let (mut width, mut whole, mut widest_word) = (0.0, 0.0, 0.0_f32);
        for word in &self.words[self.words_before(self.lines.len())..] {
            let before = width;
            width += word.width;
            whole = if word.blank { before } else { width };
            widest_word = widest_word.max(if word.blank { 0.0 } else { word.width });
        }
        self.lines.push(Line {
            start: start as u32,
            end: self.words.len() as u32,
            width,
            whole,
            widest_word,
            holds: Holds::default(),
        });
    }

    fn add_line(&mut self, from: usize, line: &str, shaper: &mut Shaper) {
        breaks::parts(line, |Part { start, blank, end }| {
            if start < blank {
                let width = shaper.append(&line[start..blank], false, &mut self.glyphs);
                self.end_word(from + blank, width, false);
            }
            let mut at = from + blank;
            for space in line[blank..end].chars() {
                let width = match space {
                    ' ' => shaper.append_space(&mut self.glyphs),
                    _ => shaper.append(space.encode_utf8(&mut [0; 4]), true, &mut self.glyphs),
                };
                at += space.len_utf8();
                self.end_word(at, width, true);
            }
        });
        self.end_line(from);
    }

    /// Makes a word of the glyphs since the one before.
    fn end_word(&mut self, byte: usize, width: f32, blank: bool) {
        self.words.push(Word {
            end: self.glyphs.len() as u32,
            byte: byte as u32,
            width,
            blank,
        });
    }

    fn glyph_start(&self, word: usize) -> usize {
        let before = word.checked_sub(1);
        before.map_or(0, |before| self.words[before].end as usize)
    }

    fn is_blank(&self, glyph: usize) -> bool {
        let word = self
            .words
            .partition_point(|word| word.end as usize <= glyph);
        self.words.get(word).is_some_and(|word| word.blank)
    }

    /// Breaks a line greedily between words, and between glyphs in a word wider than the limit.
    fn break_line(&self, line: usize, limit: f32, rows: &mut Vec<Row>) -> Holds {
        let first = self.words_before(line);
        let Line {
            start,
            end,
            width,
            whole,
            ..
        } = self.lines[line];
        if whole <= limit {
            rows.push(Row {
                start,
                glyphs: self.glyph_start(first)..self.glyph_start(end as usize),
                width,
                ellipsis: false,
            });
            return Holds {
                from: whole,
                ..Holds::default()
            };
        }
        let before = rows.len();
        let mut end_row = |(from, start): (usize, u32), to: usize, width: f32| {
            if from < to {
                rows.push(Row {
                    start,
                    glyphs: from..to,
                    width,
                    ellipsis: false,
                });
            }
        };
        let mut holds = Holds::default();
        let mut next = (self.glyph_start(first), start);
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
        match rows.get_mut(before) {
            Some(first) => first.start = start,
            None => rows.push(Row {
                start,
                glyphs: row.0..row.0,
                width: 0.0,
                ellipsis: false,
            }),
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
}

/// Where the baseline is in a row, which has its glyphs' ascent and descent in the middle.
pub(crate) fn baseline_in(line_height: f32, (ascent, descent): (f32, f32)) -> f32 {
    (line_height - (ascent + descent)) / 2.0 + ascent
}

/// The bytes one text has where another has others, in the one and in the other.
fn difference(one: &[u8], other: &[u8]) -> [Range<usize>; 2] {
    let most = one.len().min(other.len());
    let ahead = longest(most, |part| one[part.clone()] == other[part]);
    let behind = longest(most - ahead, |part| {
        let [one, other] =
            [one, other].map(|text| &text[text.len() - part.end..text.len() - part.start]);
        one == other
    });
    [one, other].map(|text| ahead..text.len() - behind)
}

/// How far, up to `most`, two sequences are alike, asking of one part after another if they are.
fn longest(most: usize, alike: impl Fn(Range<usize>) -> bool) -> usize {
    let (mut from, mut until) = (0, most);
    while from < until {
        let middle = until - (until - from) / 2;
        match alike(from..middle) {
            true => from = middle,
            false => until = middle - 1,
        }
    }
    from
}

/// The most a row may take up in `width`, or without one.
fn limit_in(width: Option<f32>) -> f32 {
    width.map_or(f32::MAX, |width| width.clamp(0.0, f32::MAX))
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
