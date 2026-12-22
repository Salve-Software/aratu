//! Text made of cached words, broken into lines at a width, each run placed in its direction.

use std::ops::Range;

use aratu_scene::Rgba;
use unicode_bidi::{BidiClass, BidiInfo, Level, bidi_class};
use unicode_segmentation::UnicodeSegmentation;

use crate::breaks::{self, Part};
use crate::fonts::Fonts;
use crate::rasters::GlyphKey;
use crate::spans::{Bar, Span};
use crate::words::{Glyph, Shaper};
use crate::{Align, Change, Position};

/// What ends a line cut short by a limit on lines.
const ELLIPSIS: &str = "\u{2026}";
/// How far apart tab stops are, in spaces.
const TAB: f32 = 8.0;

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
    pub fn draw_bars(&self, span: &Span, color: Rgba, bars: &mut Vec<Bar>) {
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
    rtl: bool,
}

/// Glyphs of a line that are at a level other than 0, odd when they run right to left.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Turned {
    from: u32,
    to: u32,
    level: u8,
}

/// Glyphs of a row that run one way, and the byte the first of them in the text is for.
#[derive(Clone, Debug, PartialEq)]
struct Stretch {
    glyphs: Range<usize>,
    byte: usize,
    level: u8,
}

impl Stretch {
    fn is_rtl(&self) -> bool {
        self.level % 2 == 1
    }
}

/// Letters drawn as one: their bytes, from where across the row, how wide, and which way they run.
#[derive(Clone, Debug, PartialEq)]
struct Cluster {
    bytes: Range<usize>,
    left: f32,
    width: f32,
    rtl: bool,
}

impl Cluster {
    /// Where across the row a caret before a byte of it is.
    fn caret(&self, text: &str, byte: usize) -> f32 {
        let part = share(&text[self.bytes.clone()], byte - self.bytes.start);
        self.left + self.width * if self.rtl { 1.0 - part } else { part }
    }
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
    rtl: bool,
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
    turned: Vec<Turned>,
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
    fn clear(&mut self, size: f32, max_lines: Option<u32>) {
        self.glyphs.clear();
        self.words.clear();
        self.lines.clear();
        self.turned.clear();
        self.ellipsis.clear();
        self.rows.clear();
        self.measured = [None; 2];
        (self.size, self.max_lines) = (size, max_lines);
        (self.plain, self.misses) = (true, false);
    }

    /// Splits `text` at its line endings and into words; there are no rows until `wrap`.
    pub fn fill(&mut self, text: &str, size: f32, max_lines: Option<u32>, shaper: &mut Shaper) {
        self.clear(size, max_lines);
        let first_style = shaper.number;
        self.plain = !text.contains('\r');
        self.make_room(text);
        if self.plain {
            self.add_lines(0, text, shaper);
        } else {
            self.add_lines_by_ending(text, shaper);
        }
        if max_lines.is_some() {
            shaper.go_on_in(first_style);
            shaper.append(ELLIPSIS, false, &mut self.ellipsis);
        }
        self.misses = shaper.misses;
        self.measure_lines();
    }

    /// Holds one glyph an em wide, and nothing of a text; there are no rows until `wrap`.
    pub fn hold(&mut self, glyph: Glyph, size: f32) {
        self.clear(size, None);
        self.glyphs.push(glyph);
        self.end_word(0, size, false);
        self.end_line(0, false);
        self.measure_lines();
    }

    /// Has room for the glyphs and the words of a text, for most of them to find it.
    fn make_room(&mut self, text: &str) {
        self.glyphs.reserve_exact(text.chars().count());
        let spaces = text.bytes().filter(|byte| *byte == b' ').count();
        self.words.reserve_exact(2 * spaces + 1);
    }

    fn add_lines(&mut self, mut from: usize, text: &str, shaper: &mut Shaper) {
        let one_way = runs_left_to_right(text);
        for line in text.split('\n') {
            self.add_line(from, line, one_way, shaper);
            from += line.len() + 1;
        }
    }

    /// Splits a text at any of the ways to end a line: `\n`, `\r\n` and `\r`.
    fn add_lines_by_ending(&mut self, text: &str, shaper: &mut Shaper) {
        let one_way = runs_left_to_right(text);
        let mut from = 0;
        for (at, ending) in text.match_indices(['\n', '\r']) {
            let is_second = ending == "\n" && text[..at].ends_with('\r');
            if !is_second {
                self.add_line(from, &text[from..at], one_way, shaper);
            }
            from = at + 1;
        }
        self.add_line(from, &text[from..], one_way, shaper);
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
        let changed = &text[start..grown.of(end)];
        let mut fresh = Self {
            size: self.size,
            ..Self::default()
        };
        fresh.make_room(changed);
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
        for turned in &mut fresh.turned {
            turned.from += glyphs.start as u32;
            turned.to += glyphs.start as u32;
        }
        let turned = [glyphs.start, glyphs.end].map(|glyph| {
            let before = |turned: &Turned| (turned.from as usize) < glyph;
            self.turned.partition_point(before)
        });
        for turned in &mut self.turned[turned[1]..] {
            (turned.from, turned.to) = (more_glyphs.on(turned.from), more_glyphs.on(turned.to));
        }
        self.turned.splice(turned[0]..turned[1], fresh.turned);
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
            let alike = old.width == new.width && old.rtl == new.rtl;
            alike && self.turned.is_empty() && *glyphs == self.glyphs[new.glyphs.clone()]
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

    /// Whether some line starts from the right.
    pub fn has_rtl(&self) -> bool {
        self.lines.iter().any(|line| line.rtl)
    }

    /// How many glyphs are before each of some bytes of the text, which come in order.
    pub fn glyphs_before(&self, bytes: impl IntoIterator<Item = usize>) -> Vec<u32> {
        let (mut line, mut glyph, mut byte) = (0, 0, 0);
        let before = |wanted: usize| {
            while line < self.lines.len() {
                let end = self.glyph_start(self.lines[line].end as usize);
                if glyph == self.glyph_start(self.words_before(line)) {
                    byte = self.lines[line].start as usize;
                }
                while glyph < end && byte < wanted {
                    byte += usize::from(self.glyphs[glyph].bytes);
                    glyph += 1;
                }
                if glyph < end || byte >= wanted {
                    break;
                }
                line += 1;
            }
            glyph as u32
        };
        bytes.into_iter().map(before).collect()
    }

    /// Where each glyph of some rows is, and the raster key of it.
    pub fn place(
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
    fn stretches(&self, row: &Row) -> Vec<Stretch> {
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

    /// The clusters of a row, from the left to the right of it.
    fn clusters(&self, row: &Row, across: Across) -> Vec<Cluster> {
        let mut x = self.left(row, across);
        if row.rtl && row.ellipsis {
            let ellipsis = self.ellipsis.iter().map(|glyph| self.size * glyph.advance);
            x += ellipsis.sum::<f32>();
        }
        let mut clusters: Vec<Cluster> = Vec::new();
        for stretch in self.stretches(row) {
            let rtl = stretch.is_rtl();
            let first = clusters.len();
            let (mut byte, mut width) = (stretch.byte, 0.0);
            for glyph in &self.glyphs[stretch.glyphs] {
                width += self.size * glyph.advance;
                if glyph.bytes > 0 {
                    let bytes = byte..byte + usize::from(glyph.bytes);
                    byte = bytes.end;
                    clusters.push(Cluster {
                        bytes,
                        left: 0.0,
                        width,
                        rtl,
                    });
                    width = 0.0;
                }
            }
            if rtl {
                clusters[first..].reverse();
            }
            for cluster in &mut clusters[first..] {
                cluster.left = x;
                x += cluster.width;
            }
        }
        clusters
    }

    /// How far across a row starts.
    fn left(&self, row: &Row, Across { align, width }: Across) -> f32 {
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

    /// The row a caret is on, and how far across it.
    pub fn caret(&self, text: &str, at: Position, across: Across) -> (usize, f32) {
        let row = self.row_of(at);
        let shown = &self.rows[row];
        if !self.turned.is_empty() {
            let caret = caret_among(&self.clusters(shown, across), text, at);
            return (row, caret.unwrap_or_else(|| self.left(shown, across)));
        }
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
        let next = self.rows.get(row + 1).map(|next| next.start as usize);
        if !self.turned.is_empty() {
            let place = position_among(&self.clusters(shown, across), text, x, next);
            return place.unwrap_or_else(|| (shown.start as usize).into());
        }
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
            let goes_on = next.is_some_and(|next| range.end >= next);
            let edge = || across.width.unwrap_or_else(|| self.width());
            if !self.turned.is_empty() {
                let clusters = self.clusters(shown, across);
                let taken = taken(&clusters, text, &range);
                let end = shown.width + self.left(shown, across);
                let past = match (goes_on, shown.rtl) {
                    (false, _) => None,
                    (true, true) => Some([0.0, self.left(shown, across)]),
                    (true, false) => Some([end, edge().max(end)]),
                };
                for [from, to] in joined(taken, past) {
                    each(row, from, to);
                }
                continue;
            }
            let from = match row == first {
                true => self.caret(text, range.start.into(), across).1,
                false => self.left(shown, across),
            };
            let to = match goes_on {
                true => edge().max(from),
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
    fn end_line(&mut self, start: usize, rtl: bool) {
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
            rtl,
        });
    }

    fn add_line(&mut self, from: usize, line: &str, one_way: bool, shaper: &mut Shaper) {
        let one_way = one_way || runs_left_to_right(line);
        let bidi = (!one_way).then(|| BidiInfo::new(line, None));
        let first = [self.words.len(), self.glyphs.len()];
        breaks::parts(line, |Part { start, blank, end }| {
            if start < blank {
                let word = &line[start..blank];
                let width = match &bidi {
                    None => shaper.append_at(from + start, word, false, &mut self.glyphs),
                    Some(bidi) => {
                        let levels = &bidi.levels[start..blank];
                        self.add_runs(from + start, word, levels, first[1], shaper)
                    }
                };
                self.end_word(from + blank, width, false);
            }
            let mut at = blank;
            for space in line[blank..end].chars() {
                let glyph = self.glyphs.len();
                let width = match space {
                    ' ' => shaper.append_space_at(from + at, &mut self.glyphs),
                    _ => self.add_blank(from + at, space, first[0], shaper),
                };
                if let Some(bidi) = &bidi {
                    self.turn(glyph, bidi.levels[at].number(), first[1]);
                }
                at += space.len_utf8();
                self.end_word(from + at, width, true);
            }
        });
        let base = bidi.and_then(|bidi| bidi.paragraphs.first().map(|line| line.level.is_rtl()));
        self.end_line(from, base.unwrap_or(false));
    }

    /// Adds the runs of a word that starts at a byte, its letters at some levels; says how wide it is.
    fn add_runs(
        &mut self,
        from: usize,
        word: &str,
        levels: &[Level],
        line_start: usize,
        shaper: &mut Shaper,
    ) -> f32 {
        let mut width = 0.0;
        let mut at = 0;
        for run in levels.chunk_by(|one, next| one == next) {
            let (first, level) = (self.glyphs.len(), run[0]);
            let letters = &word[at..at + run.len()];
            width += shaper.append_at(from + at, letters, level.is_rtl(), &mut self.glyphs);
            self.turn(first, level.number(), line_start);
            at += run.len();
        }
        width
    }

    /// Adds a blank other than a space to a line, whose first word is told: a tab goes to the next
    /// stop, and what only controls takes no room.
    fn add_blank(&mut self, at: usize, blank: char, first: usize, shaper: &mut Shaper) -> f32 {
        if !blank.is_control() {
            return shaper.append_at(at, blank.encode_utf8(&mut [0; 4]), false, &mut self.glyphs);
        }
        let stop = TAB * shaper.append_space_at(at, &mut self.glyphs);
        let width = match blank == '\t' && stop > 0.0 {
            true => {
                let before = self.words[first..].iter().map(|word| word.width);
                let x = before.fold(0.0, |sum, width| sum + width);
                ((x / stop).floor() + 1.0) * stop - x
            }
            false => 0.0,
        };
        if let Some(space) = self.glyphs.last_mut() {
            space.advance = width / self.size;
            space.bytes = blank.len_utf8() as u16;
        }
        width
    }

    /// Keeps the level of the glyphs from one on, when it is not that of plain text, line by line.
    fn turn(&mut self, first: usize, level: u8, line_start: usize) {
        let [from, to] = [first, self.glyphs.len()].map(|glyph| glyph as u32);
        if level == 0 || from == to {
            return;
        }
        let goes_on = |last: &Turned| last.level == level && last.to == from;
        match self.turned.last_mut() {
            Some(last) if first > line_start && goes_on(last) => last.to = to,
            _ => self.turned.push(Turned { from, to, level }),
        }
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
            rtl,
            ..
        } = self.lines[line];
        if whole <= limit {
            rows.push(Row {
                start,
                glyphs: self.glyph_start(first)..self.glyph_start(end as usize),
                width,
                ellipsis: false,
                rtl,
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

    /// How far a row goes above and below its baseline.
    fn extremes(&self, row: &Row, fonts: &Fonts) -> (f32, f32) {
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

/// How far across a row a caret is, at the edge of the letter it is beside; `None` with none.
fn caret_among(clusters: &[Cluster], text: &str, at: Position) -> Option<f32> {
    let ends_here = |cluster: &&Cluster| cluster.bytes.end == at.byte;
    let before = clusters.iter().find(ends_here);
    let after = (clusters.iter()).find(|cluster| cluster.bytes.contains(&at.byte));
    let beside = match at.upstream {
        true => before.or(after),
        false => after.or(before),
    };
    let last = || clusters.iter().max_by_key(|cluster| cluster.bytes.end);
    let beside = beside.or_else(last)?;
    Some(beside.caret(text, at.byte.min(beside.bytes.end)))
}

/// The place of a caret nearest to a point across a row, before which byte the next one starts.
fn position_among(
    clusters: &[Cluster],
    text: &str,
    x: f32,
    next: Option<usize>,
) -> Option<Position> {
    let past = |cluster: &&Cluster| x < cluster.left + cluster.width;
    let under = clusters.iter().find(past).or(clusters.last())?;
    let part = (x - under.left) / under.width.max(f32::MIN_POSITIVE);
    let part = if under.rtl { 1.0 - part } else { part };
    let byte = under.bytes.start + letters_before(&text[under.bytes.clone()], part.min(1.0));
    let after = (clusters.iter()).find(|cluster| cluster.bytes.contains(&byte));
    let is_elsewhere = match after {
        Some(after) => (after.caret(text, byte) - under.caret(text, byte)).abs() > 0.01,
        None => next == Some(byte),
    };
    Some(Position {
        byte,
        upstream: byte == under.bytes.end && is_elsewhere,
    })
}

/// From where to where across a row the letters of a range are.
fn taken(clusters: &[Cluster], text: &str, range: &Range<usize>) -> Vec<[f32; 2]> {
    let within =
        |cluster: &&Cluster| cluster.bytes.start < range.end && range.start < cluster.bytes.end;
    let part = |cluster: &Cluster| {
        let ends = [
            range.start.max(cluster.bytes.start),
            range.end.min(cluster.bytes.end),
        ];
        let [one, other] = ends.map(|byte| cluster.caret(text, byte));
        [one.min(other), one.max(other)]
    };
    clusters.iter().filter(within).map(part).collect()
}

/// Joins the parts of a row that touch, along with what is past its end.
fn joined(parts: Vec<[f32; 2]>, past: Option<[f32; 2]>) -> Vec<[f32; 2]> {
    let (before, after) = match past {
        Some(past) if past[0] == 0.0 => (Some(past), None),
        past => (None, past),
    };
    let mut joined: Vec<[f32; 2]> = Vec::new();
    for part in before.into_iter().chain(parts).chain(after) {
        match joined.last_mut() {
            Some(last) if (part[0] - last[1]).abs() < 0.01 => last[1] = part[1],
            _ => joined.push(part),
        }
    }
    joined
}

/// The least byte that starts a letter of a script that runs right to left, or a control of that.
const TURNS: u8 = 0xd6;

/// Whether no character runs right to left or controls the direction.
fn runs_left_to_right(text: &str) -> bool {
    let any = |bytes: &[u8]| bytes.iter().fold(false, |any, byte| any | (*byte >= TURNS));
    if !text.as_bytes().chunks(32).any(any) {
        return true;
    }
    let turns = |part: char| {
        use BidiClass::{AL, AN, FSI, LRE, LRI, LRO, PDF, PDI, R, RLE, RLI, RLO};
        let turns = [R, AL, AN, LRE, LRO, RLE, RLO, PDF, LRI, RLI, FSI, PDI];
        part.len_utf8() > 1 && turns.contains(&bidi_class(part))
    };
    !text.chars().any(turns)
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
