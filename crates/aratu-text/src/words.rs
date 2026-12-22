//! Words shaped once and kept in a cache of bounded size.

use std::hash::Hasher;

use harfrust::Script;
use rustc_hash::{FxHashMap, FxHasher};
use unicode_segmentation::UnicodeSegmentation;

use crate::fonts::Fonts;
use crate::fonts::finding::{is_unseen, script_of};
use crate::fonts::shaping::{Run, Shaped};
use crate::style::FontStyle;

/// Words one generation of the cache learns; reaching it drops the generation before.
const GENERATION: usize = 2048;

/// Parts of an em that a glyph's offset is told in.
const FINE: f32 = 4096.0;

/// A glyph of a shaped word, in ems so that one entry serves every size, and the bytes it is for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Glyph {
    pub id: u16,
    pub cut: u16,
    pub advance: f32,
    shift: [i16; 2],
    pub bytes: u16,
}

impl Glyph {
    /// One an em wide, for so many bytes of the text.
    pub(crate) fn square((cut, id): (u16, u16), bytes: usize) -> Self {
        Self {
            id,
            cut,
            advance: 1.0,
            shift: [0; 2],
            bytes: u16::try_from(bytes).unwrap_or(u16::MAX),
        }
    }

    /// How far from the pen it is drawn, in ems.
    pub(crate) fn offset(&self) -> [f32; 2] {
        self.shift.map(|shift| f32::from(shift) / FINE)
    }

    /// With more space after it, unless it is one that takes none.
    fn followed_by(self, tracking: f32) -> Self {
        let more = if self.advance > 0.0 { tracking } else { 0.0 };
        Self {
            advance: self.advance + more,
            ..self
        }
    }

    /// As its font sets it in text of a size.
    fn set_at(self, fonts: &Fonts, size: f32) -> Self {
        let [advance, right, up] = fonts.set(self.cut, self.advance, self.offset(), size);
        Self {
            advance,
            shift: shift([right, up]),
            ..self
        }
    }
}

fn shift(offset: [f32; 2]) -> [i16; 2] {
    offset.map(|by| (by * FINE).round() as i16)
}

/// The part of a text set in one style, or shown as an icon: the byte it ends before, and which.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Setting {
    pub until: usize,
    pub number: u16,
    pub icon: Option<(u16, u16)>,
}

/// What shapes a word: the fonts, the cache, the style and size of it, and the space after glyphs.
/// A text with `settings` of several styles is shaped from its start to its end.
pub(crate) struct Shaper<'a> {
    pub fonts: &'a mut Fonts,
    pub words: &'a mut Words,
    pub styles: &'a [FontStyle],
    pub settings: &'a [Setting],
    pub number: u16,
    pub size: f32,
    pub tracking: f32,
    pub spread: f32,
    pub space: Option<Glyph>,
    pub misses: bool,
}

impl<'a> Shaper<'a> {
    fn style(&self) -> &'a FontStyle {
        &self.styles[usize::from(self.number)]
    }

    /// Has what comes next be in another style.
    pub(crate) fn go_on_in(&mut self, number: u16) {
        if self.number != number {
            (self.number, self.space) = (number, None);
            self.tracking = self.fonts.tracking(self.style().cuts[0], self.size) + self.spread;
        }
    }

    /// Goes on to the setting a byte of the text is in, if the text has more than one.
    fn go_to(&mut self, byte: usize) -> Option<Setting> {
        while let [first, _, ..] = self.settings
            && first.until <= byte
        {
            self.settings = &self.settings[1..];
        }
        let setting = *self.settings.first()?;
        self.go_on_in(setting.number);
        Some(setting)
    }

    /// Appends the glyphs of a word that starts at a byte of the text, in the styles of its parts.
    pub(crate) fn append_at(
        &mut self,
        at: usize,
        word: &str,
        rtl: bool,
        out: &mut Vec<Glyph>,
    ) -> f32 {
        if self.settings.is_empty() {
            return self.append(word, rtl, out);
        }
        let (mut at, mut rest, mut width) = (at, word, 0.0);
        while !rest.is_empty()
            && let Some(Setting { until, icon, .. }) = self.go_to(at)
        {
            let left = until.checked_sub(at).filter(|left| *left > 0);
            let left = left.map_or(rest.len(), |left| left.min(rest.len()));
            let (part, after) = rest.split_at(left);
            width += match icon {
                Some(icon) => {
                    out.push(Glyph::square(icon, part.len()));
                    self.size
                }
                None => self.append(part, rtl, out),
            };
            (at, rest) = (at + left, after);
        }
        width
    }

    /// Appends the space at a byte of the text.
    pub(crate) fn append_space_at(&mut self, at: usize, out: &mut Vec<Glyph>) -> f32 {
        if !self.settings.is_empty() {
            self.go_to(at);
        }
        self.append_space(out)
    }

    /// Appends the glyphs of `word`, shaping it only if the cache does not have it; says how wide.
    pub(crate) fn append(&mut self, word: &str, rtl: bool, out: &mut Vec<Glyph>) -> f32 {
        let style = 2 * self.number + u16::from(rtl);
        let hash = hash(style, word);
        let known = self.words.young.find(hash, style, word);
        let known = known.unwrap_or_else(|| self.learn(hash, style, word, rtl));
        self.misses |= known.misses;
        let glyphs = self.words.young.glyphs(known).iter();
        let mut width = 0.0;
        let mut add = |glyph: Glyph| {
            width += self.size * glyph.advance;
            glyph
        };
        if known.is_plain {
            out.extend(glyphs.map(|glyph| add(glyph.followed_by(self.tracking))));
            return width;
        }
        let own = self.styles[usize::from(self.number)].cuts[0];
        out.extend(glyphs.map(|glyph| match glyph.cut == own {
            true => add(glyph.followed_by(self.tracking)),
            false => add(glyph.set_at(self.fonts, self.size).followed_by(self.spread)),
        }));
        width
    }

    /// Appends the space there is between most words, looked for once.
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

    /// Has the younger generation know a word, from the older one if that does.
    fn learn(&mut self, hash: u64, style: u16, word: &str, rtl: bool) -> Known {
        self.words.make_room();
        if let Some(known) = self.words.old.find(hash, style, word) {
            let Words { young, old, .. } = &mut *self.words;
            let glyphs = old.glyphs(known);
            return young.insert(hash, word, known, |all| all.extend_from_slice(glyphs));
        }
        let mut shaped = std::mem::take(&mut self.words.shaped);
        shaped.clear();
        let misses = self.shape(word, rtl, &mut shaped);
        let own = self.style().cuts[0];
        let known = Known {
            style,
            misses,
            is_plain: shaped.iter().all(|glyph| glyph.cut == own),
            ..Known::default()
        };
        let known = self.words.young.insert(hash, word, known, |glyphs| {
            let mut from = 0;
            glyphs.extend(shaped.iter().enumerate().map(|(at, glyph)| {
                let next = shaped.get(at + 1).map_or(word.len(), |next| next.start);
                let held = if next == glyph.start { 0 } else { next - from };
                from += held;
                Glyph {
                    id: glyph.id,
                    cut: glyph.cut,
                    advance: glyph.advance,
                    shift: shift(glyph.offset),
                    bytes: u16::try_from(held).unwrap_or(u16::MAX),
                }
            }));
        });
        self.words.shaped = shaped;
        known
    }

    /// Shapes a word, whole if the first font has all of it; tells if none had some of its letters.
    fn shape(&mut self, word: &str, rtl: bool, shaped: &mut Vec<Shaped>) -> bool {
        let style = self.style();
        let features = &style.features;
        if let Some(script) = script_of_all(word) {
            let whole = Run {
                bytes: 0..word.len(),
                cut: style.cuts[0],
                script,
            };
            if !self.fonts.shape(word, &whole, rtl, features, shaped) {
                return false;
            }
            shaped.clear();
        }
        let (runs, misses) = self.runs(word);
        for run in runs {
            self.fonts.shape(word, &run, rtl, features, shaped);
        }
        misses
    }

    /// Splits a word where its script or the font of its letters changes; tells if any has no font.
    fn runs(&self, word: &str) -> (Vec<Run>, bool) {
        let mut runs: Vec<Run> = Vec::new();
        let mut misses = false;
        for (at, letter) in word.grapheme_indices(true) {
            let cut = self.fonts.choose(&self.style().cuts, letter);
            misses |= cut.is_none() && !self.fonts.gave_up(letter);
            let cut = cut.unwrap_or(self.style().cuts[0]);
            let (script, end) = (script_of(letter), at + letter.len());
            match runs.last_mut() {
                Some(run) if run.cut == cut && (script.is_none() || run.script == script) => {
                    run.bytes.end = end;
                }
                Some(run) if run.cut == cut && run.script.is_none() => {
                    (run.bytes.end, run.script) = (end, script);
                }
                _ => runs.push(Run {
                    bytes: at..end,
                    cut,
                    script,
                }),
            }
        }
        (runs, misses)
    }
}

/// The script of a word that has one or none; `None` for one with more, or with unseen letters.
fn script_of_all(word: &str) -> Option<Option<Script>> {
    if word.is_ascii() {
        let is_latin = word.bytes().any(|byte| byte.is_ascii_alphabetic());
        return Some(is_latin.then_some(Script::LATIN));
    }
    let mut whole = None;
    for (at, part) in word.char_indices() {
        let script = script_of(&word[at..at + part.len_utf8()]);
        if is_unseen(part) || script.is_some() && whole.is_some() && script != whole {
            return None;
        }
        whole = whole.or(script);
    }
    Some(whole)
}

fn hash(style: u16, word: &str) -> u64 {
    let mut hasher = FxHasher::default();
    hasher.write(word.as_bytes());
    hasher.write_u16(style);
    hasher.finish()
}

/// Where the letters and the glyphs of a word are kept, whether no font has some of them, and
/// whether all are of the first font of its style.
#[derive(Clone, Copy, Default)]
struct Known {
    letters: [u32; 2],
    glyphs: [u32; 2],
    style: u16,
    misses: bool,
    is_plain: bool,
}

/// Shaped words by the hash of their style and text, all their letters and glyphs together.
#[derive(Default)]
struct Generation {
    words: FxHashMap<u64, Known>,
    letters: Vec<u8>,
    glyphs: Vec<Glyph>,
    learned: usize,
}

impl Generation {
    fn find(&self, hash: u64, style: u16, word: &str) -> Option<Known> {
        let known = *self.words.get(&hash)?;
        let [from, to] = known.letters.map(|at| at as usize);
        let is_same = known.style == style && self.letters[from..to] == *word.as_bytes();
        is_same.then_some(known)
    }

    fn glyphs(&self, known: Known) -> &[Glyph] {
        let [from, to] = known.glyphs.map(|at| at as usize);
        &self.glyphs[from..to]
    }

    /// Keeps a word, with the glyphs `add` adds, in the place of any other with the same hash.
    fn insert(
        &mut self,
        hash: u64,
        word: &str,
        known: Known,
        add: impl FnOnce(&mut Vec<Glyph>),
    ) -> Known {
        let (letter, glyph) = (self.letters.len(), self.glyphs.len());
        self.letters.extend_from_slice(word.as_bytes());
        add(&mut self.glyphs);
        let known = Known {
            letters: [letter, self.letters.len()].map(|at| at as u32),
            glyphs: [glyph, self.glyphs.len()].map(|at| at as u32),
            ..known
        };
        self.words.insert(hash, known);
        self.learned += 1;
        known
    }

    fn clear(&mut self) {
        self.words.clear();
        self.letters.clear();
        self.glyphs.clear();
        self.learned = 0;
    }
}

/// The words in use, in two generations: one found in the older moves to the younger.
#[derive(Default)]
pub(crate) struct Words {
    young: Generation,
    old: Generation,
    shaped: Vec<Shaped>,
}

impl Words {
    /// Forgets the words that no font had some letters of, as once others are open.
    pub(crate) fn forget_missed(&mut self) {
        for generation in [&mut self.young, &mut self.old] {
            generation.words.retain(|_, known| !known.misses);
        }
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.young.words.len() + self.old.words.len()
    }

    /// Drops the older generation once the younger is full, which is the older one from then on.
    fn make_room(&mut self) {
        if self.young.learned >= GENERATION {
            std::mem::swap(&mut self.young, &mut self.old);
            self.young.clear();
        }
    }
}
