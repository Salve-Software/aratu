//! The words of a text and the rows they are broken into, with no glyph: those of a row are shaped
//! when it is drawn.

mod build;
mod carets;
pub(crate) mod optimal;
pub(crate) mod placement;
pub(crate) mod shaped_row;
mod update;
mod wrap;

use std::ops::Range;

use aratu_scene::RareVec;
use smallvec::SmallVec;

use crate::LineBreaks;
use crate::pixel_grid::{self, PixelGrid};
use crate::row_box::Reach;
use wrap::{LimitRange, Measurement};

const BLANK: u32 = 1 << 31;
const SPACED: u32 = 1 << 30;
const JOINED: u32 = 1 << 29;
const MAX_WORD_BYTES: usize = 256;

// A word with the space after it, or another character of white space. A long word is in parts, all
// but the first joined to the one before.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Word {
    length: u32,
    width: f32,
}

impl Word {
    fn new(bytes: usize, width: f32) -> Self {
        let length = bytes as u32;
        Self { length, width }
    }

    fn joined(bytes: usize, width: f32) -> Self {
        let length = bytes as u32 | JOINED;
        Self { length, width }
    }

    fn blank(bytes: usize, width: f32) -> Self {
        let length = bytes as u32 | BLANK;
        Self { length, width }
    }

    fn may_take_space(self) -> bool {
        self.length & (BLANK | SPACED) == 0
    }

    fn take_space(&mut self) {
        self.length = (self.length + 1) | SPACED;
    }

    fn bytes(self) -> u32 {
        self.length & !(BLANK | SPACED | JOINED)
    }

    fn bytes_before_space(self) -> u32 {
        self.bytes() - u32::from(self.has_space())
    }

    fn before_space(self, from: u32, width: f32) -> Option<(u32, f32)> {
        self.has_space()
            .then_some((from + self.bytes_before_space(), width))
    }

    fn has_space(self) -> bool {
        self.length & SPACED != 0
    }

    fn is_joined(self) -> bool {
        self.length & JOINED != 0
    }

    fn is_blank(self) -> bool {
        self.length & BLANK != 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Line {
    start: u32,
    length: u32,
    end_word: u32,
    width: f32,
    unbroken_width: f32,
    widest_word: f32,
    valid_limits: LimitRange,
    reach_of_fallbacks: Reach,
    rtl: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct LevelRun {
    from: u32,
    to: u32,
    level: u8,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Row {
    start: u32,
    end: u32,
    word: u32,
    skipped: u32,
    width: f32,
    ellipsis: bool,
    rtl: bool,
}

pub(crate) type Rows = SmallVec<[Row; 1]>;

impl Row {
    fn bytes(&self) -> Range<usize> {
        self.start as usize..self.end as usize
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Lines {
    words: Vec<Word>,
    lines: SmallVec<[Line; 1]>,
    level_runs: RareVec<LevelRun>,
    rows: Rows,
    size: f32,
    scale: f32,
    space_width: f32,
    max_lines: Option<u32>,
    has_ellipsis: bool,
    ellipsis_width: f32,
    limit: f32,
    valid_limits: LimitRange,
    unwrapped_width: f32,
    widest_word: f32,
    has_plain_endings: bool,
    snaps_letters: bool,
    line_breaks: LineBreaks,
    justifies: bool,
    is_mirrored: bool,
    measured: [Option<Measurement>; 2],
}

impl Lines {
    #[cfg(test)]
    pub(crate) fn unmeasured(&self) -> Self {
        let has_spaces = self.words.iter().any(|word| word.has_space());
        Self {
            measured: [None; 2],
            space_width: if has_spaces { self.space_width } else { 0.0 },
            ..self.clone()
        }
    }

    #[cfg(test)]
    pub(crate) fn is_valid_at(&self, width: f32) -> bool {
        self.valid_limits.contains(width)
    }

    #[cfg(test)]
    pub(crate) fn same_rows(&self, other: &Self) -> bool {
        self.rows == other.rows
    }

    #[cfg(test)]
    pub(crate) fn row_starts(&self) -> impl Iterator<Item = usize> + '_ {
        self.rows.iter().map(|row| row.start as usize)
    }

    #[cfg(test)]
    pub(crate) fn row_lengths(&self) -> impl Iterator<Item = usize> + '_ {
        self.rows.iter().map(|row| row.bytes().len())
    }

    #[cfg(test)]
    pub(crate) fn ellipsized(&self) -> bool {
        self.rows.iter().any(|row| row.ellipsis)
    }

    pub(crate) fn copy_from(&mut self, other: &Self) {
        let mut words = std::mem::take(&mut self.words);
        let mut level_runs = std::mem::take(&mut self.level_runs);
        words.clone_from(&other.words);
        level_runs.clone_from(&other.level_runs);
        *self = Self {
            words,
            level_runs,
            lines: other.lines.clone(),
            rows: other.rows.clone(),
            ..*other
        };
    }

    pub(crate) fn widest_word(&self) -> f32 {
        self.widest_word
    }

    pub(crate) fn unwrapped_width(&self) -> f32 {
        self.unwrapped_width
    }

    pub(crate) fn width(&self) -> f32 {
        self.width_in(self.limit, wrap::widest(&self.rows))
    }

    fn grid(&self) -> PixelGrid {
        PixelGrid::new(self.size, self.scale, self.snaps_letters)
    }

    fn widened(&self, limit: f32) -> f32 {
        if self.snaps_letters {
            pixel_grid::widen(limit)
        } else {
            limit
        }
    }

    // Other rows might be better in less room, so rows chosen together take all that there is, as
    // justified ones do.
    fn width_in(&self, limit: f32, widest: f32) -> f32 {
        if self.justifies || self.line_breaks == LineBreaks::Optimal {
            self.unwrapped_width.min(limit)
        } else {
            widest
        }
    }

    pub(crate) fn reach_of_fallbacks(&self) -> Reach {
        let of_lines = self.lines.iter().map(|line| line.reach_of_fallbacks);
        of_lines.fold(Reach::default(), Reach::max)
    }

    pub(crate) fn rows(&self) -> usize {
        self.rows.len()
    }

    pub(crate) fn start_of_row(&self, row: usize) -> usize {
        self.rows[row].start as usize
    }

    pub(crate) fn end_of_rows(&self) -> usize {
        self.rows.last().map_or(0, |row| row.end as usize)
    }

    pub(crate) fn row(&self, index: usize) -> &Row {
        &self.rows[index]
    }

    pub(crate) fn heap_size(&self) -> usize {
        let of_lines = if self.lines.spilled() {
            self.lines.capacity() * size_of::<Line>()
        } else {
            0
        };
        let of_rows = if self.rows.spilled() {
            self.rows.capacity() * size_of::<Row>()
        } else {
            0
        };
        let words = self.words.capacity() * size_of::<Word>();
        let level_runs = self.level_runs.capacity() * size_of::<LevelRun>();
        words + of_lines + level_runs + of_rows
    }

    pub(crate) fn runs_one_way(&self) -> bool {
        self.level_runs.is_empty()
    }

    pub(crate) fn has_rtl(&self) -> bool {
        !self.level_runs.is_empty() && self.lines.iter().any(|line| line.rtl)
    }

    fn words_of(&self, row: &Row) -> impl Iterator<Item = (Word, Range<usize>)> + '_ {
        let mut next = (row.start - row.skipped) as usize;
        let end = row.end as usize;
        let words = self.words[row.word as usize..].iter().map(move |word| {
            let from = next;
            next += word.bytes() as usize;
            (*word, from..next)
        });
        words.take_while(move |(_, bytes)| bytes.start < end)
    }

    fn first_word(&self, line: usize) -> usize {
        let before = line.checked_sub(1);
        before.map_or(0, |line| self.lines[line].end_word as usize)
    }

    fn each_level(&self, bytes: Range<usize>, mut each: impl FnMut(Range<usize>, u8)) {
        if self.level_runs.is_empty() {
            return each(bytes, 0);
        }
        let mut at = bytes.start;
        let first = (self.level_runs).partition_point(|run| run.to as usize <= at);
        for run in &self.level_runs[first..] {
            let from = (run.from as usize).max(at);
            if from >= bytes.end {
                break;
            }
            if at < from {
                each(at..from, 0);
            }
            at = bytes.end.min(run.to as usize);
            each(from..at, run.level);
        }
        if at < bytes.end {
            each(at..bytes.end, 0);
        }
    }
}
