//! Incremental layout: only the lines that changed are shaped again.

use std::ops::Range;

use smallvec::{Array, SmallVec};

use super::{Lines, Row, Rows};
use crate::Change;
use crate::glance::Glance;
use crate::words::Shaper;

#[derive(Clone, Copy)]
struct Shift(isize);

impl Shift {
    fn between(before: usize, after: usize) -> Self {
        Self(after as isize - before as isize)
    }

    fn apply(self, at: usize) -> usize {
        at.wrapping_add_signed(self.0)
    }

    fn apply_u32(self, at: u32) -> u32 {
        self.apply(at as usize) as u32
    }
}

impl Lines {
    pub(crate) fn update(&mut self, old: &str, shaper: &mut Shaper) -> Option<Change> {
        let text = shaper.text;
        let [before, after] = changed_ranges(old.as_bytes(), text.as_bytes());
        let plain = self.has_plain_endings && !text.as_bytes()[after].contains(&b'\r');
        if !plain || self.max_lines.is_some() || self.rows.is_empty() {
            return None;
        }
        let line_of = |byte: usize| {
            let after = (self.lines).partition_point(|line| line.start as usize <= byte);
            after - 1
        };
        let lines = line_of(before.start)..line_of(before.end) + 1;
        let last = &self.lines[lines.end - 1];
        let bytes = self.lines[lines.start].start as usize..(last.start + last.length) as usize;
        let grown = Shift::between(old.len(), text.len());
        let mut fresh = Self {
            size: self.size,
            scale: self.scale,
            snaps_letters: self.snaps_letters,
            line_breaks: self.line_breaks,
            justifies: self.justifies,
            is_mirrored: self.is_mirrored,
            ..Self::default()
        };
        let changed = bytes.start..grown.apply(bytes.end);
        let seen = Glance::at(&text[changed.clone()]);
        fresh.add_lines(changed, seen, shaper);
        if shaper.misses_glyphs {
            return None;
        }
        let first = (self.rows).partition_point(|row| (row.start as usize) < bytes.start);
        let last = (self.rows).partition_point(|row| row.start as usize <= bytes.end);
        let fresh_lines = lines.start..lines.start + fresh.lines.len();
        self.replace_lines(lines, bytes, fresh, grown);
        let mut rows = Rows::new();
        self.rebreak(fresh_lines, shaper, &mut rows);
        let count = rows.len();
        let old_rows = replace(&mut self.rows, first..last, &rows);
        self.update_widths();

        if count != old_rows.len() {
            return Some(Change::All);
        }
        let may_be_same = self.level_runs.is_empty() && !self.justifies;
        let same = |(before, after): (&Row, &Row)| {
            let alike = before.width == after.width && before.rtl == after.rtl;
            alike && may_be_same && old[before.bytes()] == text[after.bytes()]
        };
        let rows = &self.rows[first..first + count];
        let ahead = old_rows.iter().zip(rows).take_while(|pair| same(*pair));
        let ahead = ahead.count();
        let behind = old_rows.iter().zip(rows).skip(ahead).rev();
        let behind = behind.take_while(|pair| same(*pair)).count();
        let others = first + ahead..last - behind;
        Some(if others.is_empty() {
            Change::None
        } else {
            Change::Rows(others)
        })
    }

    fn replace_lines(
        &mut self,
        lines: Range<usize>,
        bytes: Range<usize>,
        mut fresh: Self,
        grown: Shift,
    ) {
        let words = self.first_word(lines.start)..self.first_word(lines.end);
        let more_words = Shift::between(words.len(), fresh.words.len());
        for line in &mut fresh.lines {
            line.end_word += words.start as u32;
        }
        for line in &mut self.lines[lines.end..] {
            line.start = grown.apply_u32(line.start);
            line.end_word = more_words.apply_u32(line.end_word);
        }
        let [from, to] = [bytes.start, bytes.end]
            .map(|byte| (self.level_runs).partition_point(|run| (run.from as usize) < byte));
        for run in &mut self.level_runs[to..] {
            run.from = grown.apply_u32(run.from);
            run.to = grown.apply_u32(run.to);
        }
        let after = (self.rows).partition_point(|row| row.start as usize <= bytes.end);
        for row in &mut self.rows[after..] {
            row.start = grown.apply_u32(row.start);
            row.end = grown.apply_u32(row.end);
            row.word = more_words.apply_u32(row.word);
        }
        make_room(&mut self.words, fresh.words.len());
        if from < to || !fresh.level_runs.is_empty() {
            let runs = fresh.level_runs.iter().copied();
            self.level_runs.make().splice(from..to, runs);
        }
        self.words.splice(words, fresh.words);
        replace(&mut self.lines, lines, &fresh.lines);
        self.measured = [None; 2];
        self.space_width = self.space_width.max(fresh.space_width);
    }
}

fn replace<T: Copy, const INLINE: usize>(
    all: &mut SmallVec<[T; INLINE]>,
    range: Range<usize>,
    fresh: &[T],
) -> Vec<T>
where
    [T; INLINE]: Array<Item = T>,
{
    let old = all[range.clone()].to_vec();
    if old.len() == fresh.len() {
        all[range].copy_from_slice(fresh);
    } else {
        all.drain(range.clone());
        all.insert_from_slice(range.start, fresh);
    }
    old
}

// A long text would take twice its room for the first word typed in it.
fn make_room<T>(all: &mut Vec<T>, more: usize) {
    if all.capacity() - all.len() < more {
        all.reserve_exact(more + all.len() / 16);
    }
}

fn changed_ranges(one: &[u8], other: &[u8]) -> [Range<usize>; 2] {
    let most = one.len().min(other.len());
    let ahead = common_length(most, |part| one[part.clone()] == other[part]);
    let behind = common_length(most - ahead, |part| {
        let [one, other] =
            [one, other].map(|text| &text[text.len() - part.end..text.len() - part.start]);
        one == other
    });
    [one, other].map(|text| ahead..text.len() - behind)
}

fn common_length(most: usize, alike: impl Fn(Range<usize>) -> bool) -> usize {
    let (mut from, mut until) = (0, most);
    while from < until {
        let middle = until - (until - from) / 2;
        if alike(from..middle) {
            from = middle;
        } else {
            until = middle - 1;
        }
    }
    from
}
