//! Left-to-right text made of cached words, broken into lines at a width.

use std::ops::Range;

use cosmic_text::{AttrsList, CacheKey, FontSystem, LineEnding, LineIter};

use crate::words::{Glyph, Words};

/// One line on screen: its glyphs, its width and the tallest ascent and descent in it.
#[derive(Clone, Debug, PartialEq)]
struct Row {
    glyphs: Range<usize>,
    width: f32,
    ascent: f32,
    descent: f32,
}

/// The words of a text in order, where its line endings fall and the lines they wrap into.
/// `words` holds, per word, the end of its glyphs and whether it is white space; `ends` the
/// end of each line of the text in `words`; `limit` the width `rows` were broken at.
#[derive(Debug, Default)]
pub(crate) struct Lines {
    glyphs: Vec<Glyph>,
    words: Vec<(usize, bool)>,
    ends: Vec<usize>,
    rows: Vec<Row>,
    size: f32,
    limit: Option<f32>,
    unwrapped_width: f32,
}

impl Lines {
    /// Splits `text` at its line endings and into words, then lays it out without a limit.
    pub fn fill(
        &mut self,
        text: &str,
        size: f32,
        words: &mut Words,
        fonts: &mut FontSystem,
        attrs: &AttrsList,
    ) {
        self.glyphs.clear();
        self.words.clear();
        self.ends.clear();
        self.size = size;
        let mut open = true;
        for (range, ending) in LineIter::new(text) {
            self.add_line(&text[range], words, fonts, attrs);
            open = ending != LineEnding::None;
        }
        if open {
            self.ends.push(self.words.len());
        }
        self.break_rows(None, words);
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

    /// Each glyph's raster key and pixel position, relative to the baseline of its line.
    pub fn place(
        &self,
        line_height: f32,
        scale: f32,
        words: &Words,
        mut place: impl FnMut(i32, CacheKey, i32, i32),
    ) {
        let size = self.size;
        let mut top = 0.0;
        for row in &self.rows {
            let centering = (line_height - (row.ascent + row.descent)) / 2.0;
            let baseline = ((top + centering + row.ascent) * scale).round() as i32;
            top += line_height;
            let mut x = 0.0_f32;
            for glyph in &self.glyphs[row.glyphs.clone()] {
                let face = words.face(glyph.face);
                let (key, left, down) = CacheKey::new(
                    face.id,
                    glyph.id,
                    size * scale,
                    (
                        (x + size * glyph.offset[0]) * scale,
                        ((0.0 - size * glyph.offset[1]) * scale).trunc(),
                    ),
                    face.weight,
                    face.flags,
                );
                place(baseline, key, left, down);
                x += size * glyph.advance;
            }
        }
    }

    fn add_line(
        &mut self,
        line: &str,
        words: &mut Words,
        fonts: &mut FontSystem,
        attrs: &AttrsList,
    ) {
        let mut start = 0;
        for (end, _) in unicode_linebreak::linebreaks(line) {
            if joins_punctuation(line, end) {
                continue;
            }
            let trimmed = start + line[start..end].trim_end_matches(char::is_whitespace).len();
            if start < trimmed {
                self.add_word(&line[start..trimmed], false, words, fonts, attrs);
            }
            for (offset, blank) in line[trimmed..end].char_indices() {
                let at = trimmed + offset;
                self.add_word(&line[at..at + blank.len_utf8()], true, words, fonts, attrs);
            }
            start = end;
        }
        self.ends.push(self.words.len());
    }

    fn add_word(
        &mut self,
        word: &str,
        blank: bool,
        words: &mut Words,
        fonts: &mut FontSystem,
        attrs: &AttrsList,
    ) {
        words.append(fonts, attrs, word, blank, &mut self.glyphs);
        self.words.push((self.glyphs.len(), blank));
    }

    fn glyph_start(&self, word: usize) -> usize {
        word.checked_sub(1).map_or(0, |before| self.words[before].0)
    }

    fn word_glyphs(&self, word: usize) -> Range<usize> {
        self.glyph_start(word)..self.words[word].0
    }

    /// Greedy breaking, word by word, and glyph by glyph for a word wider than the limit.
    /// The white space before a break that falls on a word is left out of both lines.
    fn break_rows(&mut self, limit: Option<f32>, words: &Words) {
        self.limit = limit;
        self.rows.clear();
        let max = limit.unwrap_or(f32::INFINITY);
        let size = self.size;
        let mut first = 0;
        for at in 0..self.ends.len() {
            let end = self.ends[at];
            let before = self.rows.len();
            let mut start = self.glyph_start(first);
            let mut taken = 0.0_f32;
            let mut before_blank = 0.0_f32;
            for word in first..end {
                let glyphs = self.word_glyphs(word);
                let blank = self.words[word].1;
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
                        if word > first && self.words[word - 1].1 {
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
                    glyphs: start..start,
                    width: 0.0,
                    ascent: 0.0,
                    descent: 0.0,
                });
            }
            first = end;
        }
    }

    fn push_row(&mut self, glyphs: Range<usize>, width: f32, words: &Words) {
        if glyphs.is_empty() {
            return;
        }
        let size = self.size;
        let (ascent, descent) = self.glyphs[glyphs.clone()].iter().fold(
            (0.0_f32, 0.0_f32),
            |(ascent, descent), glyph| {
                let face = words.face(glyph.face);
                (
                    ascent.max(size * face.ascent),
                    descent.max(size * face.descent),
                )
            },
        );
        self.rows.push(Row {
            glyphs,
            width,
            ascent,
            descent,
        });
    }
}

/// A break between two ASCII punctuation marks would split what a font may draw as one
/// glyph, such as `->`: the two stay in one word.
fn joins_punctuation(line: &str, at: usize) -> bool {
    if at == 0 || at >= line.len() {
        return false;
    }
    let before = line[..at].chars().next_back();
    let after = line[at..].chars().next();
    matches!((before, after), (Some(a), Some(b)) if a.is_ascii_punctuation() && b.is_ascii_punctuation())
}
