//! How a text that changed is gone over only where it did.

use std::ops::Range;

use super::{Lines, Row, Turned};
use crate::Change;
use crate::words::{Glyph, Shaper};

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

impl Lines {
    /// Goes over only the lines in which `text` is not `old`; `None` when it has to go over all.
    pub(crate) fn refill(&mut self, old: &str, text: &str, shaper: &mut Shaper) -> Option<Change> {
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
