//! Splits a text into lines and words.

use unicode_bidi::{BidiClass, BidiInfo, Level, bidi_class};

use super::wrap::LimitRange;
use super::{LevelRun, Line, Lines, Word};
use crate::breaks::{self, Segment};
use crate::words::{Glyph, Shaper};

const ELLIPSIS: &str = "\u{2026}";
const SPACES_PER_TAB: f32 = 8.0;
const FIRST_RTL_BYTE: u8 = 0xd6;

impl Lines {
    fn clear(&mut self, size: f32, max_lines: Option<u32>) {
        self.glyphs.clear();
        self.words.clear();
        self.lines.clear();
        self.level_runs.clear();
        self.ellipsis.clear();
        self.rows.clear();
        self.measured = [None; 2];
        (self.size, self.max_lines) = (size, max_lines);
        (self.has_plain_endings, self.misses_glyphs) = (true, false);
    }

    pub(crate) fn build(
        &mut self,
        text: &str,
        size: f32,
        max_lines: Option<u32>,
        shaper: &mut Shaper,
    ) {
        self.clear(size, max_lines);
        let first_style = shaper.style_index;
        self.has_plain_endings = !text.contains('\r');
        self.reserve_for(text);
        if self.has_plain_endings {
            self.add_lines(0, text, shaper);
        } else {
            self.add_lines_with_returns(text, shaper);
        }
        if max_lines.is_some() {
            shaper.set_style(first_style);
            shaper.append(ELLIPSIS, false, &mut self.ellipsis);
        }
        self.misses_glyphs = shaper.misses_glyphs;
        self.update_widths();
    }

    pub(crate) fn set_single_glyph(&mut self, glyph: Glyph, size: f32) {
        self.clear(size, None);
        self.glyphs.push(glyph);
        self.finish_word(0, size, false);
        self.finish_line(0, false);
        self.update_widths();
    }

    pub(super) fn reserve_for(&mut self, text: &str) {
        self.glyphs.reserve_exact(text.chars().count());
        let spaces = text.bytes().filter(|byte| *byte == b' ').count();
        self.words.reserve_exact(2 * spaces + 1);
    }

    pub(super) fn add_lines(&mut self, mut from: usize, text: &str, shaper: &mut Shaper) {
        let one_way = is_left_to_right(text);
        for line in text.split('\n') {
            self.add_line(from, line, one_way, shaper);
            from += line.len() + 1;
        }
    }

    fn add_lines_with_returns(&mut self, text: &str, shaper: &mut Shaper) {
        let one_way = is_left_to_right(text);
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

    pub(super) fn update_widths(&mut self) {
        let widest = |of: fn(&Line) -> f32| self.lines.iter().map(of).fold(0.0, f32::max);
        let widths = (widest(|line| line.width), widest(|line| line.widest_word));
        (self.unwrapped_width, self.widest_word) = widths;
    }

    fn finish_line(&mut self, start: usize, rtl: bool) {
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
            unbroken_width: whole,
            widest_word,
            valid_limits: LimitRange::default(),
            rtl,
        });
    }

    fn add_line(&mut self, from: usize, line: &str, one_way: bool, shaper: &mut Shaper) {
        let one_way = one_way || is_left_to_right(line);
        let bidi = (!one_way).then(|| BidiInfo::new(line, None));
        let first = [self.words.len(), self.glyphs.len()];
        breaks::segments(
            line,
            shaper.fonts.platform.line_breaks,
            |Segment {
                 start,
                 blank_start: blank,
                 end,
             }| {
                if start < blank {
                    let word = &line[start..blank];
                    let width = match &bidi {
                        None => shaper.append_at(from + start, word, false, &mut self.glyphs),
                        Some(bidi) => {
                            let levels = &bidi.levels[start..blank];
                            self.add_runs(from + start, word, levels, first[1], shaper)
                        }
                    };
                    self.finish_word(from + blank, width, false);
                }
                let mut at = blank;
                for space in line[blank..end].chars() {
                    let glyph = self.glyphs.len();
                    let width = match space {
                        ' ' => shaper.append_space_at(from + at, &mut self.glyphs),
                        _ => self.add_blank(from + at, space, first[0], shaper),
                    };
                    if let Some(bidi) = &bidi {
                        self.set_level(glyph, bidi.levels[at].number(), first[1]);
                    }
                    at += space.len_utf8();
                    self.finish_word(from + at, width, true);
                }
            },
        );
        let base = bidi.and_then(|bidi| bidi.paragraphs.first().map(|line| line.level.is_rtl()));
        self.finish_line(from, base.unwrap_or(false));
    }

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
            self.set_level(first, level.number(), line_start);
            at += run.len();
        }
        width
    }

    fn add_blank(&mut self, at: usize, blank: char, first: usize, shaper: &mut Shaper) -> f32 {
        if !blank.is_control() {
            return shaper.append_at(at, blank.encode_utf8(&mut [0; 4]), false, &mut self.glyphs);
        }
        let stop = SPACES_PER_TAB * shaper.append_space_at(at, &mut self.glyphs);
        let width = if blank == '\t' && stop > 0.0 {
            let before = self.words[first..].iter().map(|word| word.width);
            let x = before.fold(0.0, |sum, width| sum + width);
            ((x / stop).floor() + 1.0) * stop - x
        } else {
            0.0
        };
        if let Some(space) = self.glyphs.last_mut() {
            space.advance = width / self.size;
            space.bytes = blank.len_utf8() as u16;
        }
        width
    }

    fn set_level(&mut self, first: usize, level: u8, line_start: usize) {
        let [from, to] = [first, self.glyphs.len()].map(|glyph| glyph as u32);
        if level == 0 || from == to {
            return;
        }
        let goes_on = |last: &LevelRun| last.level == level && last.to == from;
        match self.level_runs.last_mut() {
            Some(last) if first > line_start && goes_on(last) => last.to = to,
            _ => self.level_runs.push(LevelRun { from, to, level }),
        }
    }

    fn finish_word(&mut self, byte: usize, width: f32, blank: bool) {
        self.words.push(Word {
            end: self.glyphs.len() as u32,
            byte: byte as u32,
            width,
            blank,
        });
    }
}

// `fold` compiles to vector instructions, unlike `Iterator::max` and `any` over the bytes.
fn may_have_rtl(text: &str) -> bool {
    let highest = |chunk: &[u8]| chunk.iter().copied().fold(0, u8::max);
    let mut chunks = text.as_bytes().chunks(64);
    chunks.any(|chunk| highest(chunk) >= FIRST_RTL_BYTE)
}

fn is_left_to_right(text: &str) -> bool {
    if !may_have_rtl(text) {
        return true;
    }
    let turns = |part: char| {
        use BidiClass::{AL, AN, FSI, LRE, LRI, LRO, PDF, PDI, R, RLE, RLI, RLO};
        let turns = [R, AL, AN, LRE, LRO, RLE, RLO, PDF, LRI, RLI, FSI, PDI];
        part.len_utf8() > 1 && turns.contains(&bidi_class(part))
    };
    !text.chars().any(turns)
}
