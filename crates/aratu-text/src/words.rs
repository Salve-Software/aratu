//! Shapes the words of a text, and keeps the last ones in a cache.

use std::hash::{Hash, Hasher};
use std::ops::Range;

use harfrust::Script;
use rustc_hash::{FxHashMap, FxHasher};
use unicode_segmentation::UnicodeSegmentation;

use crate::fonts::Fonts;
use crate::fonts::fallback::{is_invisible, script_of};
use crate::fonts::shaping::{ShapedGlyph, ShapingRun};
use crate::lines::optimal::Break;
use crate::pixel_grid::PixelGrid;
use crate::row_box::Reach;
use crate::style::FontStyle;

const WORDS_PER_GENERATION: usize = 2048;
pub(crate) const OFFSET_UNITS: f32 = 4096.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Glyph {
    pub id: u16,
    pub font: u16,
    pub advance: f32,
    kerning_apart: i16,
    offset_units: [i16; 2],
    pub bytes: u16,
}

impl Glyph {
    pub(crate) fn em_wide((font, id): (u16, u16), bytes: usize) -> Self {
        Self {
            id,
            font,
            advance: 1.0,
            kerning_apart: 0,
            offset_units: [0; 2],
            bytes: u16::try_from(bytes).unwrap_or(u16::MAX),
        }
    }

    pub(crate) fn offset(&self) -> [f32; 2] {
        self.offset_units
            .map(|shift| f32::from(shift) / OFFSET_UNITS)
    }

    fn with_spacing(self, tracking: f32) -> Self {
        let spacing = if self.advance > 0.0 { tracking } else { 0.0 };
        Self {
            advance: self.advance + spacing,
            ..self
        }
    }

    fn width_in_pixels(&self, grid: &PixelGrid, letter_spacing: f32) -> f32 {
        let width = grid.letter_width(self.advance) + grid.kerning(self.kerning_apart);
        if self.advance > 0.0 {
            width + letter_spacing * grid.font_size()
        } else {
            width
        }
    }

    fn positioned(self, fonts: &Fonts, size: f32) -> Self {
        let [advance, right, up] =
            fonts.position_glyph(self.font, self.advance, self.offset(), size);
        Self {
            advance,
            offset_units: [right, up].map(to_offset_units),
            ..self
        }
    }
}

fn to_offset_units(ems: f32) -> i16 {
    (ems * OFFSET_UNITS).round() as i16
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct StyleRun {
    pub end: usize,
    pub style: u16,
    pub icon: Option<(u16, u16)>,
}

pub(crate) const NO_GLYPH: u16 = u16::MAX;
const ELLIPSIS: &str = "\u{2026}";

pub(crate) struct Shaper<'a> {
    pub text: &'a str,
    pub fonts: &'a mut Fonts,
    pub words: &'a mut WordCache,
    pub styles: &'a [FontStyle],
    pub style_runs: &'a [StyleRun],
    pub base_style: u16,
    pub style_index: u16,
    pub size: f32,
    pub grid: PixelGrid,
    pub tracking: f32,
    pub letter_spacing: f32,
    pub space: Option<Glyph>,
    pub breaks: &'a mut Vec<Break>,
    pub misses_glyphs: bool,
    pub reach_of_fallbacks: Reach,
}

impl<'a> Shaper<'a> {
    fn style(&self) -> &'a FontStyle {
        &self.styles[usize::from(self.style_index)]
    }

    fn set_style(&mut self, style_index: u16) {
        if self.style_index != style_index {
            self.style_index = style_index;
            self.space = None;
            let own = self.fonts.tracking(self.style().fonts[0], self.size);
            self.tracking = own + self.letter_spacing;
        }
    }

    fn enter_run_at(&mut self, byte: usize) -> Option<StyleRun> {
        let last = self.style_runs.last()?;
        let at = (self.style_runs).partition_point(|run| run.end <= byte);
        let run = *self.style_runs.get(at).unwrap_or(last);
        self.set_style(run.style);
        Some(run)
    }

    pub(crate) fn measure(&mut self, bytes: Range<usize>, rtl: bool) -> f32 {
        let text = self.text;
        if self.style_runs.is_empty() {
            return self.measure_word(&text[bytes], rtl);
        }
        let mut width = 0.0;
        self.each_part(bytes, |shaper, part, icon| {
            width += match icon {
                Some(_) => shaper.size,
                None => shaper.measure_word(part, rtl),
            };
        });
        width
    }

    pub(crate) fn shape(&mut self, bytes: Range<usize>, rtl: bool, out: &mut Vec<Glyph>) {
        let text = self.text;
        if self.style_runs.is_empty() {
            return self.shape_word(&text[bytes], rtl, out);
        }
        self.each_part(bytes, |shaper, part, icon| match icon {
            Some(icon) => out.push(Glyph::em_wide(icon, part.len())),
            None => shaper.shape_word(part, rtl, out),
        });
    }

    fn each_part(
        &mut self,
        bytes: Range<usize>,
        mut each: impl FnMut(&mut Self, &'a str, Option<(u16, u16)>),
    ) {
        let text = self.text;
        let mut at = bytes.start;
        while at < bytes.end
            && let Some(run) = self.enter_run_at(at)
        {
            let end = if run.end > at { run.end } else { bytes.end };
            let part = &text[at..end.min(bytes.end)];
            each(self, part, run.icon);
            at += part.len();
        }
    }

    pub(crate) fn measure_space(&mut self, at: usize) -> f32 {
        let space = self.space_at(at);
        space.map_or(0.0, |space| self.size * space.advance)
    }

    pub(crate) fn space_at(&mut self, at: usize) -> Option<Glyph> {
        self.enter_run_at(at);
        if self.space.is_none() {
            let cached = self.find_word(" ", false);
            let space = self.words.young.glyphs(cached).first();
            self.space = space.map(|space| Glyph {
                id: NO_GLYPH,
                ..self.spaced(space)
            });
        }
        self.space
    }

    pub(crate) fn measure_ellipsis(&mut self) -> f32 {
        self.set_style(self.base_style);
        self.measure_word(ELLIPSIS, false)
    }

    pub(crate) fn shape_ellipsis(&mut self, out: &mut Vec<Glyph>) {
        self.set_style(self.base_style);
        self.shape_word(ELLIPSIS, false, out);
    }

    fn find_word(&mut self, word: &str, rtl: bool) -> CachedWord {
        let key = WordKey::new(2 * self.style_index + u16::from(rtl), word);
        let cached = self.words.young.find(key, word);
        let cached = cached.unwrap_or_else(|| self.cache_word(key, word, rtl));
        self.misses_glyphs |= cached.misses_glyphs;
        cached
    }

    fn measure_word(&mut self, word: &str, rtl: bool) -> f32 {
        let cached = self.find_word(word, rtl);
        if cached.is_proportional {
            return self.size * (cached.advance + cached.spaced * self.tracking);
        }
        if cached.uses_first_font {
            return self.measure_whole_pixels(cached);
        }
        let (mut width, mut reach) = (0.0, self.reach_of_fallbacks);
        for glyph in self.words.young.glyphs(cached) {
            width += self.size * self.spaced(glyph).advance;
            reach = reach.max(self.fonts.instance(glyph.font).reach);
        }
        self.reach_of_fallbacks = reach;
        width
    }

    #[inline(never)]
    fn measure_whole_pixels(&self, cached: CachedWord) -> f32 {
        let tracking = self.tracking - self.letter_spacing;
        let glyphs = self.words.young.glyphs(cached).iter();
        let widths = glyphs.map(|glyph| {
            let glyph = glyph.with_spacing(tracking);
            glyph.width_in_pixels(&self.grid, self.letter_spacing)
        });
        self.grid.to_points(widths.sum())
    }

    fn shape_word(&mut self, word: &str, rtl: bool, out: &mut Vec<Glyph>) {
        let cached = self.find_word(word, rtl);
        let glyphs = self.words.young.glyphs(cached).iter();
        let tracking = self.tracking;
        if cached.is_proportional {
            out.extend(glyphs.map(|glyph| glyph.with_spacing(tracking)));
        } else {
            out.extend(glyphs.map(|glyph| self.spaced(glyph)));
        }
    }

    fn spaced(&self, glyph: &Glyph) -> Glyph {
        let is_own = glyph.font == self.style().fonts[0];
        if self.grid.snaps_letters() {
            let glyph = if is_own {
                glyph.with_spacing(self.tracking - self.letter_spacing)
            } else {
                glyph.positioned(self.fonts, self.size)
            };
            let width = glyph.width_in_pixels(&self.grid, self.letter_spacing);
            let advance = self.grid.to_ems(width);
            return Glyph { advance, ..glyph };
        }
        if is_own {
            return glyph.with_spacing(self.tracking);
        }
        let placed = glyph.positioned(self.fonts, self.size);
        placed.with_spacing(self.letter_spacing)
    }

    fn cache_word(&mut self, key: WordKey, word: &str, rtl: bool) -> CachedWord {
        self.words.rotate();
        if let Some(cached) = self.words.old.find(key, word) {
            let WordCache { young, old, .. } = &mut *self.words;
            let glyphs = old.glyphs(cached);
            return young.insert(key, word, cached, |all| all.extend_from_slice(glyphs));
        }
        let mut shaped = std::mem::take(&mut self.words.shaped);
        shaped.clear();
        let misses_glyphs = self.shape_anew(word, rtl, &mut shaped);
        let FontStyle {
            ref fonts,
            snaps_letters,
            ..
        } = *self.style();
        let own = fonts[0];
        let is_spaced = |glyph: &&ShapedGlyph| glyph.advance > 0.0;
        let uses_first_font = shaped.iter().all(|glyph| glyph.font == own);
        let cached = CachedWord {
            advance: shaped.iter().map(|glyph| glyph.advance).sum(),
            spaced: shaped.iter().filter(is_spaced).count() as f32,
            misses_glyphs,
            uses_first_font,
            is_proportional: uses_first_font && !snaps_letters,
            ..CachedWord::default()
        };
        let cached = self.words.young.insert(key, word, cached, |glyphs| {
            let mut from = 0;
            glyphs.extend(shaped.iter().enumerate().map(|(at, glyph)| {
                let next = shaped.get(at + 1);
                let next = next.map_or(word.len(), |next| next.start as usize);
                let held = if next == glyph.start as usize {
                    0
                } else {
                    next - from
                };
                from += held;
                Glyph {
                    id: glyph.id,
                    font: glyph.font,
                    advance: glyph.advance,
                    kerning_apart: 0,
                    offset_units: glyph.offset.map(to_offset_units),
                    bytes: u16::try_from(held).unwrap_or(u16::MAX),
                }
            }));
            if snaps_letters {
                let first = glyphs.len() - shaped.len();
                for (glyph, shaped) in glyphs[first..].iter_mut().zip(&shaped) {
                    glyph.advance -= shaped.kerning;
                    glyph.kerning_apart = to_offset_units(shaped.kerning);
                }
            }
        });
        self.words.shaped = shaped;
        cached
    }

    fn shape_anew(&mut self, word: &str, rtl: bool, shaped: &mut Vec<ShapedGlyph>) -> bool {
        let style = self.style();
        let features = &style.features;
        let tells_kerning = style.snaps_letters;
        if let Some(script) = single_script(word) {
            let whole = ShapingRun {
                bytes: 0..word.len(),
                font: style.fonts[0],
                script,
                tells_kerning,
            };
            if !self.fonts.shape(word, &whole, rtl, features, shaped) {
                return false;
            }
            shaped.clear();
        }
        let (runs, misses_glyphs) = self.split_runs(word);
        for run in runs {
            self.fonts.shape(word, &run, rtl, features, shaped);
        }
        misses_glyphs
    }

    fn split_runs(&self, word: &str) -> (Vec<ShapingRun>, bool) {
        let mut runs: Vec<ShapingRun> = Vec::new();
        let mut misses_glyphs = false;
        for (at, letter) in word.grapheme_indices(true) {
            let font = self.fonts.font_for(&self.style().fonts, letter);
            misses_glyphs |= font.is_none() && !self.fonts.is_missing(letter);
            let font = font.unwrap_or(self.style().fonts[0]);
            let (script, end) = (script_of(letter), at + letter.len());
            match runs.last_mut() {
                Some(run) if run.font == font && (script.is_none() || run.script == script) => {
                    run.bytes.end = end;
                }
                Some(run) if run.font == font && run.script.is_none() => {
                    (run.bytes.end, run.script) = (end, script);
                }
                _ => runs.push(ShapingRun {
                    bytes: at..end,
                    font,
                    script,
                    tells_kerning: self.style().snaps_letters,
                }),
            }
        }
        (runs, misses_glyphs)
    }
}

fn single_script(word: &str) -> Option<Option<Script>> {
    if word.is_ascii() {
        let is_latin = word.bytes().any(|byte| byte.is_ascii_alphabetic());
        return Some(is_latin.then_some(Script::LATIN));
    }
    let mut whole = None;
    for (at, part) in word.char_indices() {
        let script = script_of(&word[at..at + part.len_utf8()]);
        if is_invisible(part) || script.is_some() && whole.is_some() && script != whole {
            return None;
        }
        whole = whole.or(script);
    }
    Some(whole)
}

// Every letter of a word of up to 16 bytes, or a hash of a longer one.
#[derive(Clone, Copy, PartialEq, Eq)]
struct WordKey {
    ends: [u64; 2],
    length: u32,
    style: u16,
}

const MAX_KEY_BYTES: usize = 16;

impl WordKey {
    fn new(style: u16, word: &str) -> Self {
        let letters = word.as_bytes();
        Self {
            ends: ends_of(letters),
            length: letters.len() as u32,
            style,
        }
    }

    fn holds_word(&self) -> bool {
        self.length as usize <= MAX_KEY_BYTES
    }
}

fn ends_of(letters: &[u8]) -> [u64; 2] {
    if letters.len() > MAX_KEY_BYTES {
        let mut hasher = FxHasher::default();
        hasher.write(letters);
        return [hasher.finish(), 0];
    }
    if let (Some(first), Some(last)) = (letters.first_chunk(), letters.last_chunk()) {
        return [u64::from_le_bytes(*first), u64::from_le_bytes(*last)];
    }
    if let (Some(first), Some(last)) = (letters.first_chunk(), letters.last_chunk()) {
        return [*first, *last].map(|end| u64::from(u32::from_le_bytes(end)));
    }
    let letter = |at: usize| letters.get(at).map_or(0, |letter| u64::from(*letter));
    [letter(0) | letter(1) << 8, letter(2)]
}

impl Hash for WordKey {
    fn hash<H: Hasher>(&self, state: &mut H) {
        const MIX: [u64; 2] = [0x9e37_79b9_7f4a_7c15, 0xc2b2_ae3d_27d4_eb4f];
        let rest = u64::from(self.length) << 16 | u64::from(self.style);
        let first = self.ends[0] ^ MIX[0];
        let last = (self.ends[1] ^ MIX[1]).wrapping_add(rest.wrapping_mul(MIX[0]));
        let mixed = u128::from(first) * u128::from(last);
        state.write_u64(mixed as u64 ^ (mixed >> 64) as u64);
    }
}

#[derive(Clone, Copy, Default)]
struct CachedWord {
    letters: u32,
    glyphs: [u32; 2],
    advance: f32,
    spaced: f32,
    misses_glyphs: bool,
    uses_first_font: bool,
    is_proportional: bool,
}

#[derive(Default)]
struct Generation {
    words: FxHashMap<WordKey, CachedWord>,
    long_words: Vec<u8>,
    glyphs: Vec<Glyph>,
    learned: usize,
}

impl Generation {
    fn find(&self, key: WordKey, word: &str) -> Option<CachedWord> {
        let cached = *self.words.get(&key)?;
        if key.holds_word() {
            return Some(cached);
        }
        let from = cached.letters as usize;
        let letters = &self.long_words[from..from + word.len()];
        (letters == word.as_bytes()).then_some(cached)
    }

    fn glyphs(&self, cached: CachedWord) -> &[Glyph] {
        let [from, to] = cached.glyphs.map(|at| at as usize);
        &self.glyphs[from..to]
    }

    fn insert(
        &mut self,
        key: WordKey,
        word: &str,
        cached: CachedWord,
        add: impl FnOnce(&mut Vec<Glyph>),
    ) -> CachedWord {
        let letters = self.long_words.len() as u32;
        let glyph = self.glyphs.len() as u32;
        if !key.holds_word() {
            self.long_words.extend_from_slice(word.as_bytes());
        }
        add(&mut self.glyphs);
        let cached = CachedWord {
            letters,
            glyphs: [glyph, self.glyphs.len() as u32],
            ..cached
        };
        self.words.insert(key, cached);
        self.learned += 1;
        cached
    }

    fn clear(&mut self) {
        self.words.clear();
        self.long_words.clear();
        self.glyphs.clear();
        self.learned = 0;
    }
}

#[derive(Default)]
pub(crate) struct WordCache {
    young: Generation,
    old: Generation,
    shaped: Vec<ShapedGlyph>,
}

impl WordCache {
    pub(crate) fn forget_incomplete(&mut self) {
        for generation in [&mut self.young, &mut self.old] {
            generation.words.retain(|_, cached| !cached.misses_glyphs);
        }
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.young.words.len() + self.old.words.len()
    }

    #[cfg(test)]
    pub(crate) fn longest(&self) -> usize {
        let words = self.young.words.values().chain(self.old.words.values());
        words
            .map(|word| (word.glyphs[1] - word.glyphs[0]) as usize)
            .max()
            .unwrap_or(0)
    }

    fn rotate(&mut self) {
        if self.young.learned >= WORDS_PER_GENERATION {
            std::mem::swap(&mut self.young, &mut self.old);
            self.young.clear();
        }
    }
}
