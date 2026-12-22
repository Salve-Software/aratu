//! A cache of shaped words, bounded by dropping the older of two generations.

use std::hash::Hasher;

use harfrust::Script;
use rustc_hash::{FxHashMap, FxHasher};
use unicode_segmentation::UnicodeSegmentation;

use crate::fonts::Fonts;
use crate::fonts::fallback::{is_invisible, script_of};
use crate::fonts::shaping::{ShapedGlyph, ShapingRun};
use crate::style::FontStyle;

const WORDS_PER_GENERATION: usize = 2048;

const OFFSET_UNITS: f32 = 4096.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Glyph {
    pub id: u16,
    pub font: u16,
    pub advance: f32,
    offset_units: [i16; 2],
    pub bytes: u16,
}

impl Glyph {
    pub(crate) fn em_wide((font, id): (u16, u16), bytes: usize) -> Self {
        Self {
            id,
            font,
            advance: 1.0,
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

    fn positioned(self, fonts: &Fonts, size: f32) -> Self {
        let [advance, right, up] =
            fonts.position_glyph(self.font, self.advance, self.offset(), size);
        Self {
            advance,
            offset_units: to_offset_units([right, up]),
            ..self
        }
    }
}

fn to_offset_units(offset: [f32; 2]) -> [i16; 2] {
    offset.map(|by| (by * OFFSET_UNITS).round() as i16)
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct StyleRun {
    pub end: usize,
    pub style: u16,
    pub icon: Option<(u16, u16)>,
}

pub(crate) struct Shaper<'a> {
    pub fonts: &'a mut Fonts,
    pub words: &'a mut WordCache,
    pub styles: &'a [FontStyle],
    pub style_runs: &'a [StyleRun],
    pub style_index: u16,
    pub size: f32,
    pub tracking: f32,
    pub letter_spacing: f32,
    pub space: Option<Glyph>,
    pub misses_glyphs: bool,
}

impl<'a> Shaper<'a> {
    fn style(&self) -> &'a FontStyle {
        &self.styles[usize::from(self.style_index)]
    }

    pub(crate) fn set_style(&mut self, style_index: u16) {
        if self.style_index != style_index {
            (self.style_index, self.space) = (style_index, None);
            self.tracking =
                self.fonts.tracking(self.style().fonts[0], self.size) + self.letter_spacing;
        }
    }

    fn enter_run_at(&mut self, byte: usize) -> Option<StyleRun> {
        while let [first, _, ..] = self.style_runs
            && first.end <= byte
        {
            self.style_runs = &self.style_runs[1..];
        }
        let run = *self.style_runs.first()?;
        self.set_style(run.style);
        Some(run)
    }

    pub(crate) fn append_at(
        &mut self,
        at: usize,
        word: &str,
        rtl: bool,
        out: &mut Vec<Glyph>,
    ) -> f32 {
        if self.style_runs.is_empty() {
            return self.append(word, rtl, out);
        }
        let (mut at, mut rest, mut width) = (at, word, 0.0);
        while !rest.is_empty()
            && let Some(StyleRun { end, icon, .. }) = self.enter_run_at(at)
        {
            let left = end.checked_sub(at).filter(|left| *left > 0);
            let left = left.map_or(rest.len(), |left| left.min(rest.len()));
            let (part, after) = rest.split_at(left);
            width += match icon {
                Some(icon) => {
                    out.push(Glyph::em_wide(icon, part.len()));
                    self.size
                }
                None => self.append(part, rtl, out),
            };
            (at, rest) = (at + left, after);
        }
        width
    }

    pub(crate) fn append_space_at(&mut self, at: usize, out: &mut Vec<Glyph>) -> f32 {
        if !self.style_runs.is_empty() {
            self.enter_run_at(at);
        }
        self.append_space(out)
    }

    pub(crate) fn append(&mut self, word: &str, rtl: bool, out: &mut Vec<Glyph>) -> f32 {
        let style = 2 * self.style_index + u16::from(rtl);
        let hash = hash_word(style, word);
        let cached = self.words.young.find(hash, style, word);
        let cached = cached.unwrap_or_else(|| self.cache_word(hash, style, word, rtl));
        self.misses_glyphs |= cached.misses_glyphs;
        let glyphs = self.words.young.glyphs(cached).iter();
        let mut width = 0.0;
        let mut add = |glyph: Glyph| {
            width += self.size * glyph.advance;
            glyph
        };
        if cached.uses_first_font {
            out.extend(glyphs.map(|glyph| add(glyph.with_spacing(self.tracking))));
            return width;
        }
        let own = self.styles[usize::from(self.style_index)].fonts[0];
        out.extend(glyphs.map(|glyph| {
            match glyph.font == own {
                true => add(glyph.with_spacing(self.tracking)),
                false => add(glyph
                    .positioned(self.fonts, self.size)
                    .with_spacing(self.letter_spacing)),
            }
        }));
        width
    }

    pub(crate) fn append_space(&mut self, out: &mut Vec<Glyph>) -> f32 {
        if let Some(space) = self.space {
            out.push(space);
            return self.size * space.advance;
        }
        let before = out.len();
        let width = self.append(" ", false, out);
        if let [space] = out[before..] {
            self.space = Some(space);
        }
        width
    }

    fn cache_word(&mut self, hash: u64, style: u16, word: &str, rtl: bool) -> CachedWord {
        self.words.rotate();
        if let Some(cached) = self.words.old.find(hash, style, word) {
            let WordCache { young, old, .. } = &mut *self.words;
            let glyphs = old.glyphs(cached);
            return young.insert(hash, word, cached, |all| all.extend_from_slice(glyphs));
        }
        let mut shaped = std::mem::take(&mut self.words.shaped);
        shaped.clear();
        let misses_glyphs = self.shape(word, rtl, &mut shaped);
        let own = self.style().fonts[0];
        let cached = CachedWord {
            style,
            misses_glyphs,
            uses_first_font: shaped.iter().all(|glyph| glyph.font == own),
            ..CachedWord::default()
        };
        let cached = self.words.young.insert(hash, word, cached, |glyphs| {
            let mut from = 0;
            glyphs.extend(shaped.iter().enumerate().map(|(at, glyph)| {
                let next = shaped.get(at + 1).map_or(word.len(), |next| next.start);
                let held = if next == glyph.start { 0 } else { next - from };
                from += held;
                Glyph {
                    id: glyph.id,
                    font: glyph.font,
                    advance: glyph.advance,
                    offset_units: to_offset_units(glyph.offset),
                    bytes: u16::try_from(held).unwrap_or(u16::MAX),
                }
            }));
        });
        self.words.shaped = shaped;
        cached
    }

    fn shape(&mut self, word: &str, rtl: bool, shaped: &mut Vec<ShapedGlyph>) -> bool {
        let style = self.style();
        let features = &style.features;
        if let Some(script) = single_script(word) {
            let whole = ShapingRun {
                bytes: 0..word.len(),
                font: style.fonts[0],
                script,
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

fn hash_word(style: u16, word: &str) -> u64 {
    let mut hasher = FxHasher::default();
    hasher.write(word.as_bytes());
    hasher.write_u16(style);
    hasher.finish()
}

#[derive(Clone, Copy, Default)]
struct CachedWord {
    text: [u32; 2],
    glyphs: [u32; 2],
    style: u16,
    misses_glyphs: bool,
    uses_first_font: bool,
}

#[derive(Default)]
struct Generation {
    words: FxHashMap<u64, CachedWord>,
    letters: Vec<u8>,
    glyphs: Vec<Glyph>,
    learned: usize,
}

impl Generation {
    fn find(&self, hash: u64, style: u16, word: &str) -> Option<CachedWord> {
        let cached = *self.words.get(&hash)?;
        let [from, to] = cached.text.map(|at| at as usize);
        let is_same = cached.style == style && self.letters[from..to] == *word.as_bytes();
        is_same.then_some(cached)
    }

    fn glyphs(&self, cached: CachedWord) -> &[Glyph] {
        let [from, to] = cached.glyphs.map(|at| at as usize);
        &self.glyphs[from..to]
    }

    fn insert(
        &mut self,
        hash: u64,
        word: &str,
        cached: CachedWord,
        add: impl FnOnce(&mut Vec<Glyph>),
    ) -> CachedWord {
        let (letter, glyph) = (self.letters.len(), self.glyphs.len());
        self.letters.extend_from_slice(word.as_bytes());
        add(&mut self.glyphs);
        let cached = CachedWord {
            text: [letter, self.letters.len()].map(|at| at as u32),
            glyphs: [glyph, self.glyphs.len()].map(|at| at as u32),
            ..cached
        };
        self.words.insert(hash, cached);
        self.learned += 1;
        cached
    }

    fn clear(&mut self) {
        self.words.clear();
        self.letters.clear();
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

    fn rotate(&mut self) {
        if self.young.learned >= WORDS_PER_GENERATION {
            std::mem::swap(&mut self.young, &mut self.old);
            self.young.clear();
        }
    }
}
