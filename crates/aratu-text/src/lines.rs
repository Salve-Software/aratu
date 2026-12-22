//! Text made of cached words, broken into lines at a width, each run placed in its direction.

mod breaking;
mod carets;
mod changes;
mod filling;
pub(crate) mod placing;

use std::ops::Range;

use crate::words::Glyph;
use breaking::{Holds, Measured, widest};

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

/// One line on screen: the byte it starts at, its glyphs, and its width with any ellipsis.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Row {
    start: u32,
    glyphs: Range<usize>,
    width: f32,
    ellipsis: bool,
    rtl: bool,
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
    #[cfg(test)]
    pub(crate) fn unmeasured(&self) -> Self {
        Self {
            measured: [None; 2],
            ..self.clone()
        }
    }

    #[cfg(test)]
    pub(crate) fn holds_in(&self, width: f32) -> bool {
        self.holds.at(width)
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

    /// Whether no font so far has some of its characters.
    pub(crate) fn misses_glyphs(&self) -> bool {
        self.misses
    }

    /// The widest word: no line is narrower than it unless the word is broken.
    pub(crate) fn widest_word(&self) -> f32 {
        self.widest_word
    }

    pub(crate) fn width(&self) -> f32 {
        widest(&self.rows)
    }

    pub(crate) fn rows(&self) -> usize {
        self.rows.len()
    }

    /// Whether some line starts from the right.
    pub(crate) fn has_rtl(&self) -> bool {
        self.lines.iter().any(|line| line.rtl)
    }

    /// How many glyphs are before each of some bytes of the text, which come in order.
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

    /// The words of the lines before one.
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
