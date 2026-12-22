//! The words of a text and the rows they are broken into.

mod build;
mod carets;
pub(crate) mod placement;
mod update;
mod wrap;

use std::ops::Range;

use crate::words::Glyph;
use wrap::{LimitRange, Measurement, widest};

#[derive(Clone, Copy, Debug, PartialEq)]
struct Word {
    end: u32,
    byte: u32,
    width: f32,
    blank: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Line {
    start: u32,
    end: u32,
    width: f32,
    unbroken_width: f32,
    widest_word: f32,
    valid_limits: LimitRange,
    rtl: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct LevelRun {
    from: u32,
    to: u32,
    level: u8,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Row {
    start: u32,
    glyphs: Range<usize>,
    width: f32,
    ellipsis: bool,
    rtl: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Lines {
    glyphs: Vec<Glyph>,
    words: Vec<Word>,
    lines: Vec<Line>,
    level_runs: Vec<LevelRun>,
    rows: Vec<Row>,
    ellipsis: Vec<Glyph>,
    size: f32,
    max_lines: Option<u32>,
    limit: f32,
    valid_limits: LimitRange,
    unwrapped_width: f32,
    widest_word: f32,
    has_plain_endings: bool,
    misses_glyphs: bool,
    measured: [Option<Measurement>; 2],
}

impl Lines {
    #[cfg(test)]
    pub(crate) fn unmeasured(&self) -> Self {
        Self {
            measured: [None; 2],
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
    pub(crate) fn row_lengths(&self) -> impl Iterator<Item = usize> + '_ {
        self.rows.iter().map(|row| row.glyphs.len())
    }

    #[cfg(test)]
    pub(crate) fn ellipsized(&self) -> bool {
        self.rows.iter().any(|row| row.ellipsis)
    }

    pub(crate) fn misses_glyphs(&self) -> bool {
        self.misses_glyphs
    }

    pub(crate) fn widest_word(&self) -> f32 {
        self.widest_word
    }

    pub(crate) fn width(&self) -> f32 {
        widest(&self.rows)
    }

    pub(crate) fn rows(&self) -> usize {
        self.rows.len()
    }

    pub(crate) fn has_rtl(&self) -> bool {
        self.lines.iter().any(|line| line.rtl)
    }

    pub(crate) fn glyphs_before(&self, bytes: impl IntoIterator<Item = usize>) -> Vec<u32> {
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

    fn words_before(&self, line: usize) -> usize {
        let before = line.checked_sub(1);
        before.map_or(0, |line| self.lines[line].end as usize)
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
}
