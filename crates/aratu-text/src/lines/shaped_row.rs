//! The glyphs of a row, shaped each time that it is drawn or that a caret is looked for in it.

use std::ops::Range;

use super::placement::RowAlignment;
use super::{Lines, Row, Word};
use crate::words::{Glyph, Shaper};

#[derive(Clone, Debug, PartialEq)]
pub(super) struct DirectionRun {
    pub(super) glyphs: Range<usize>,
    pub(super) byte: usize,
    pub(super) is_ellipsis: bool,
    level: u8,
}

impl DirectionRun {
    pub(super) fn is_rtl(&self) -> bool {
        self.level % 2 == 1
    }
}

#[derive(Default)]
pub(crate) struct ShapedRow {
    pub(super) glyphs: Vec<Glyph>,
    pub(super) runs: Vec<DirectionRun>,
    pub(super) left: f32,
    pub(super) width: f32,
}

impl Lines {
    pub(crate) fn shape_row(
        &self,
        row: &Row,
        across: RowAlignment,
        shaper: &mut Shaper,
        shaped: &mut ShapedRow,
    ) {
        shaped.glyphs.clear();
        shaped.runs.clear();
        let solid_end = self.append_words(row, shaper, &mut shaped.glyphs);
        shaped.width = row.width;
        if self.justifies && self.wraps_after(row) {
            let words = &shaper.text[row.start as usize..solid_end];
            let left_over = self.room(across) - row.width;
            shaped.width += self.size * stretch(words, left_over / self.size, &mut shaped.glyphs);
        }
        shaped.left = self.row_left(shaped.width, row.rtl, across);
        self.split_directions(row, solid_end, shaped);
        if row.ellipsis {
            let from = shaped.glyphs.len();
            shaper.shape_ellipsis(&mut shaped.glyphs);
            for glyph in &mut shaped.glyphs[from..] {
                glyph.bytes = 0;
            }
            let place = if row.rtl { 0 } else { shaped.runs.len() };
            let ellipsis = DirectionRun {
                glyphs: from..shaped.glyphs.len(),
                byte: row.end as usize,
                is_ellipsis: true,
                level: 0,
            };
            shaped.runs.insert(place, ellipsis);
        }
    }

    fn wraps_after(&self, row: &Row) -> bool {
        let after = (self.lines).partition_point(|line| line.start <= row.start);
        let line = &self.lines[after - 1];
        row.end < line.start + line.length && !row.ellipsis
    }

    fn append_words(&self, row: &Row, shaper: &mut Shaper, glyphs: &mut Vec<Glyph>) -> usize {
        let Range { start, end } = row.bytes();
        let mut solid_end = start;
        let mut shaped_end = start;
        for (word, bytes) in self.words_of(row) {
            self.shape_word(word, bytes.start, shaper, glyphs);
            shaped_end = bytes.start + word.bytes_before_space() as usize;
            if !word.is_blank() {
                solid_end = shaped_end.min(end);
            }
            if word.has_space() && bytes.end <= end {
                glyphs.extend(shaper.space_at(shaped_end));
                shaped_end = bytes.end;
            }
        }
        if row.skipped > 0 {
            glyphs.drain(..glyphs_over(glyphs, row.skipped as usize));
        }
        if shaped_end > end {
            glyphs.truncate(glyphs_over(glyphs, end - start));
        }
        solid_end
    }

    pub(super) fn shape_word(
        &self,
        word: Word,
        from: usize,
        shaper: &mut Shaper,
        glyphs: &mut Vec<Glyph>,
    ) {
        let bytes = from..from + word.bytes_before_space() as usize;
        if !word.is_blank() {
            self.each_level(bytes, |part, level| {
                shaper.shape(part, level % 2 == 1, glyphs);
            });
            return;
        }
        let blank = shaper.text[bytes.clone()].chars().next();
        if blank.is_none_or(|blank| blank != ' ' && !blank.is_control()) {
            return shaper.shape(bytes, false, glyphs);
        }
        if let Some(mut space) = shaper.space_at(from) {
            space.advance = word.width / self.size;
            space.bytes = word.bytes() as u16;
            glyphs.push(space);
        }
    }

    fn split_directions(&self, row: &Row, solid_end: usize, shaped: &mut ShapedRow) {
        let ShapedRow { glyphs, runs, .. } = shaped;
        let bytes = row.bytes();
        if self.level_runs.is_empty() {
            runs.push(DirectionRun {
                glyphs: 0..glyphs.len(),
                byte: bytes.start,
                is_ellipsis: false,
                level: 0,
            });
            return;
        }
        let mut next = 0;
        let mut add = |part: Range<usize>, level: u8| {
            let from = next;
            next += glyphs_over(&glyphs[from..], part.len());
            match runs.last_mut() {
                Some(last) if last.level == level => last.glyphs.end = next,
                _ => runs.push(DirectionRun {
                    glyphs: from..next,
                    byte: part.start,
                    is_ellipsis: false,
                    level,
                }),
            }
        };
        self.each_level(bytes.start..solid_end, &mut add);
        if solid_end < bytes.end {
            add(solid_end..bytes.end, u8::from(row.rtl));
        }
        reorder_visually(runs);
    }
}

// Shares room between the words of a row, and between ideographs, which have no spaces. Returns the
// room that it took.
fn stretch(words: &str, room: f32, glyphs: &mut [Glyph]) -> f32 {
    let places = stretchable(words, glyphs).count();
    if places == 0 || room <= 0.0 {
        return 0.0;
    }
    let share = room / places as f32;
    stretchable(words, glyphs).for_each(|glyph| glyph.advance += share);
    room
}

fn stretchable<'a>(words: &'a str, glyphs: &'a mut [Glyph]) -> impl Iterator<Item = &'a mut Glyph> {
    let mut next = 0;
    glyphs.iter_mut().filter(move |glyph| {
        let from = next;
        next += usize::from(glyph.bytes);
        let after = words.get(next..).filter(|after| !after.is_empty());
        glyph.bytes > 0 && after.is_some_and(|after| parts(&words[from..next], after))
    })
}

fn parts(letters: &str, after: &str) -> bool {
    letters == " " || letters.starts_with(is_ideograph) || after.starts_with(is_ideograph)
}

fn is_ideograph(letter: char) -> bool {
    let ideographs = [
        '\u{2e80}'..='\u{9fff}',
        '\u{f900}'..='\u{faff}',
        '\u{ff00}'..='\u{ffef}',
    ];
    ideographs.iter().any(|range| range.contains(&letter)) || ('\u{20000}'..).contains(&letter)
}

fn glyphs_over(glyphs: &[Glyph], bytes: usize) -> usize {
    let mut left = bytes;
    let covers = |glyph: &&Glyph| {
        let is_covered = left > 0;
        left = left.saturating_sub(usize::from(glyph.bytes));
        is_covered
    };
    glyphs.iter().take_while(covers).count()
}

pub(super) fn clusters(glyphs: &[Glyph]) -> impl Iterator<Item = (usize, f32)> {
    let mut advance = 0.0;
    glyphs.iter().filter_map(move |glyph| {
        advance += glyph.advance;
        let ends_cluster = glyph.bytes > 0;
        ends_cluster.then(|| (usize::from(glyph.bytes), std::mem::take(&mut advance)))
    })
}

fn reorder_visually(runs: &mut [DirectionRun]) {
    let highest = runs.iter().map(|run| run.level).max();
    for level in (1..=highest.unwrap_or(0)).rev() {
        for runs in runs.chunk_by_mut(|one, next| (one.level >= level) == (next.level >= level)) {
            if runs[0].level >= level {
                runs.reverse();
            }
        }
    }
}
