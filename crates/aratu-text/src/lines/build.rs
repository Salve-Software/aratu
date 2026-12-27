//! Splits a text into lines and words.

use std::ops::Range;

use unicode_bidi::{BidiClass, BidiInfo, Level, bidi_class};
use unicode_segmentation::UnicodeSegmentation;

use super::wrap::LimitRange;
use super::{LevelRun, Line, Lines, MAX_WORD_BYTES, Word};
use crate::breaks::{self, HyphenJoiner, Segment};
use crate::row_box::Reach;
use crate::words::Shaper;
use crate::{LineBreaks, TextStyle};

const SPACES_PER_TAB: f32 = 8.0;
const FIRST_RTL_BYTE: u8 = 0xd6;

impl Lines {
    pub(crate) fn build(
        &mut self,
        shaper: &mut Shaper,
        style: &TextStyle,
        (scale, is_mirrored): (f32, bool),
    ) {
        self.words.clear();
        self.lines.clear();
        self.level_runs.clear();
        self.rows.clear();
        self.measured = [None; 2];
        self.size = shaper.size;
        self.scale = scale;
        self.snaps_letters = style.snaps_letters;
        self.line_breaks = style.line_breaks;
        self.justifies = style.justifies;
        self.is_mirrored = is_mirrored;
        (self.max_lines, self.has_ellipsis) = (style.max_lines, style.has_ellipsis);
        let ends_with = style.max_lines.filter(|_| style.has_ellipsis);
        self.ellipsis_width = ends_with.map_or(0.0, |_| shaper.measure_ellipsis());
        self.has_plain_endings = !shaper.text.contains('\r');
        if self.has_plain_endings {
            self.add_lines(0..shaper.text.len(), shaper);
        } else {
            self.add_lines_with_returns(shaper);
        }
        self.update_widths();
    }

    pub(super) fn add_lines(&mut self, bytes: Range<usize>, shaper: &mut Shaper) {
        let text = &shaper.text[bytes.clone()];
        let one_way = is_left_to_right(text);
        self.make_room_for(text, shaper);
        let mut from = bytes.start;
        for line in text.split('\n') {
            let to = from + line.len();
            self.add_line(from..to, one_way, shaper);
            from = to + 1;
        }
    }

    fn make_room_for(&mut self, text: &str, shaper: &mut Shaper) {
        let spaces = text.bytes().filter(|byte| *byte == b' ').count();
        self.words.reserve_exact(spaces + 1);
        if spaces > 0 {
            self.space_width = shaper.measure_space(0);
        }
    }

    fn add_lines_with_returns(&mut self, shaper: &mut Shaper) {
        let text = shaper.text;
        let one_way = is_left_to_right(text);
        self.make_room_for(text, shaper);
        let mut from = 0;
        for (at, ending) in text.match_indices(['\n', '\r']) {
            let is_second = ending == "\n" && text[..at].ends_with('\r');
            if !is_second {
                self.add_line(from..at, one_way, shaper);
            }
            from = at + 1;
        }
        self.add_line(from..text.len(), one_way, shaper);
    }

    pub(super) fn update_widths(&mut self) {
        let widest = |of: fn(&Line) -> f32| self.lines.iter().map(of).fold(0.0, f32::max);
        let unwrapped_width = widest(|line| line.width);
        let widest_word = widest(|line| line.widest_word);
        self.unwrapped_width = unwrapped_width;
        self.widest_word = widest_word;
    }

    fn add_line(&mut self, bytes: Range<usize>, one_way: bool, shaper: &mut Shaper) {
        let line = &shaper.text[bytes.clone()];
        shaper.reach_of_fallbacks = Reach::default();
        let one_way = one_way || is_left_to_right(line);
        let from_right = || self.is_mirrored && is_mostly_from_right(line);
        let bidi = (!one_way).then(|| BidiInfo::new(line, from_right().then(Level::rtl)));
        let levels = bidi.as_ref().map(|bidi| bidi.levels.as_slice());
        let first = self.words.len();
        let mut widest_word = 0.0_f32;
        let find_breaks = shaper.fonts.platform.line_breaks;
        let mut hyphens = HyphenJoiner::default();
        breaks::segments(line, find_breaks, |mut segment| {
            if self.line_breaks == LineBreaks::Optimal {
                let Some(joined) = hyphens.join(line, segment) else {
                    return;
                };
                segment = joined;
            }
            let Segment {
                start,
                blank_start,
                end,
            } = segment;
            if start < blank_start {
                let word = bytes.start + start..bytes.start + blank_start;
                let levels = levels.map(|levels| &levels[start..blank_start]);
                let width = if levels.is_none() && word.len() <= MAX_WORD_BYTES {
                    self.add_word(word, shaper)
                } else {
                    self.add_word_in_parts(word, levels, shaper)
                };
                widest_word = widest_word.max(width);
            }
            for (at, blank) in line[blank_start..end].char_indices() {
                let at = blank_start + at;
                let from = bytes.start + at;
                let to = from + blank.len_utf8();
                let width = self.blank_width(from..to, blank, first, shaper);
                if let Some(levels) = levels {
                    self.set_level(from..to, levels[at].number());
                }
                self.add_blank(blank, width, first);
            }
        });
        let base = bidi.and_then(|bidi| bidi.paragraphs.first().map(|line| line.level.is_rtl()));
        let mut width = 0.0;
        let mut unbroken_width = 0.0;
        for word in &self.words[first..] {
            unbroken_width = if word.is_blank() {
                width
            } else {
                width + word.width
            };
            width += self.advance(*word);
        }
        self.lines.push(Line {
            start: bytes.start as u32,
            length: bytes.len() as u32,
            end_word: self.words.len() as u32,
            width,
            unbroken_width,
            widest_word,
            valid_limits: LimitRange::default(),
            reach_of_fallbacks: shaper.reach_of_fallbacks,
            rtl: base.unwrap_or(false),
        });
    }

    fn add_word(&mut self, bytes: Range<usize>, shaper: &mut Shaper) -> f32 {
        let length = bytes.len();
        let width = shaper.measure(bytes, false);
        self.words.push(Word::new(length, width));
        width
    }

    #[inline(never)]
    fn add_word_in_parts(
        &mut self,
        bytes: Range<usize>,
        levels: Option<&[Level]>,
        shaper: &mut Shaper,
    ) -> f32 {
        let mut whole_width = 0.0;
        let mut from = 0;
        while from < bytes.len() {
            let start = bytes.start + from;
            let length = part_length(&shaper.text[start..bytes.end]);
            let width = match levels {
                None => shaper.measure(start..start + length, false),
                Some(levels) => self.measure_runs(start, &levels[from..from + length], shaper),
            };
            self.words.push(if from == 0 {
                Word::new(length, width)
            } else {
                Word::joined(length, width)
            });
            whole_width += width;
            from += length;
        }
        whole_width
    }

    fn add_blank(&mut self, blank: char, width: f32, first: usize) {
        if blank == ' '
            && width == self.space_width
            && let Some(word) = self.words[first..].last_mut()
            && word.may_take_space()
        {
            word.take_space();
            return;
        }
        self.words.push(Word::blank(blank.len_utf8(), width));
    }

    pub(super) fn advance(&self, word: Word) -> f32 {
        if word.has_space() {
            word.width + self.space_width
        } else {
            word.width
        }
    }

    fn measure_runs(&mut self, from: usize, levels: &[Level], shaper: &mut Shaper) -> f32 {
        let mut width = 0.0;
        let mut at = from;
        for run in levels.chunk_by(|one, next| one == next) {
            let bytes = at..at + run.len();
            width += shaper.measure(bytes.clone(), run[0].is_rtl());
            at = bytes.end;
            self.set_level(bytes, run[0].number());
        }
        width
    }

    fn blank_width(
        &self,
        bytes: Range<usize>,
        blank: char,
        first: usize,
        shaper: &mut Shaper,
    ) -> f32 {
        if blank == ' ' {
            return shaper.measure_space(bytes.start);
        }
        if !blank.is_control() {
            return shaper.measure(bytes, false);
        }
        let stop = SPACES_PER_TAB * shaper.measure_space(bytes.start);
        if blank != '\t' || stop <= 0.0 {
            return 0.0;
        }
        let before = self.words[first..].iter();
        let x = before.fold(0.0, |x, word| x + self.advance(*word));
        ((x / stop).floor() + 1.0) * stop - x
    }

    fn set_level(&mut self, bytes: Range<usize>, level: u8) {
        if level == 0 {
            return;
        }
        let from = bytes.start as u32;
        let to = bytes.end as u32;
        let runs = self.level_runs.make();
        match runs.last_mut() {
            Some(last) if last.level == level && last.to == from => last.to = to,
            _ => runs.push(LevelRun { from, to, level }),
        }
    }
}

fn part_length(word: &str) -> usize {
    if word.len() <= MAX_WORD_BYTES {
        return word.len();
    }
    let mut ends = word
        .grapheme_indices(true)
        .map(|(at, letter)| at + letter.len());
    let first = ends.next().unwrap_or(word.len());
    let last = ends.take_while(|end| *end <= MAX_WORD_BYTES).last();
    last.unwrap_or(first)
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

// The first letter tells the direction of a line. In what runs from right to left it may be that of a
// name, such as "iPhone", in a sentence that goes on in other letters.
fn is_mostly_from_right(line: &str) -> bool {
    let mut letters = [0_u32; 2];
    for letter in line.chars() {
        match bidi_class(letter) {
            BidiClass::L => letters[0] += 1,
            BidiClass::R | BidiClass::AL => letters[1] += 1,
            _ => {}
        }
    }
    let [from_left, from_right] = letters;
    3 * from_right >= 2 * from_left && from_right > 0
}
