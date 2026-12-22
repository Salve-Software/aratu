//! How a text becomes words and lines.

use unicode_bidi::{BidiClass, BidiInfo, Level, bidi_class};

use super::breaking::Holds;
use super::{Line, Lines, Turned, Word};
use crate::breaks::{self, Part};
use crate::words::{Glyph, Shaper};

/// What ends a line cut short by a limit on lines.
const ELLIPSIS: &str = "\u{2026}";

/// How far apart tab stops are, in spaces.
const TAB: f32 = 8.0;

/// The least byte that starts a letter of a script that runs right to left, or a control of that.
const TURNS: u8 = 0xd6;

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
    pub(crate) fn fill(
        &mut self,
        text: &str,
        size: f32,
        max_lines: Option<u32>,
        shaper: &mut Shaper,
    ) {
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
    pub(crate) fn hold(&mut self, glyph: Glyph, size: f32) {
        self.clear(size, None);
        self.glyphs.push(glyph);
        self.end_word(0, size, false);
        self.end_line(0, false);
        self.measure_lines();
    }

    /// Has room for the glyphs and the words of a text, for most of them to find it.
    pub(super) fn make_room(&mut self, text: &str) {
        self.glyphs.reserve_exact(text.chars().count());
        let spaces = text.bytes().filter(|byte| *byte == b' ').count();
        self.words.reserve_exact(2 * spaces + 1);
    }

    pub(super) fn add_lines(&mut self, mut from: usize, text: &str, shaper: &mut Shaper) {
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

    pub(super) fn measure_lines(&mut self) {
        let widest = |of: fn(&Line) -> f32| self.lines.iter().map(of).fold(0.0, f32::max);
        let widths = (widest(|line| line.width), widest(|line| line.widest_word));
        (self.unwrapped_width, self.widest_word) = widths;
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
}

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
