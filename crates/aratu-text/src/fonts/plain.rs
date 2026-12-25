//! Words of letters that only the kerning of their font touches. They are put together from the
//! advances of the letters and from what the words before them told of each pair, which takes a
//! fraction of shaping them.

use std::num::NonZeroU16;

use harfrust::{Buffer, ShaperFont};
use rustc_hash::FxHashMap;
use smallvec::SmallVec;

use super::rules::FreeLetters;
use super::shaping::{ShapedGlyph, ShapingRun};

const SLOTS: usize = 2048;
// Each pair of the first letters that a font shows has a slot of its own.
const LETTERS_APART: usize = 45;

#[derive(Clone, Copy)]
struct Letter {
    glyph: NonZeroU16,
    number: u8,
    advance: i32,
}

// The numbers of letters start at one, so an empty slot has those of no pair.
#[derive(Clone, Copy, Default)]
struct Pair {
    numbers: [u8; 2],
    kerning: i16,
}

struct Tables {
    ascii: [Option<Letter>; 128],
    others: FxHashMap<char, Letter>,
    last_number: u8,
    pairs: [Pair; SLOTS],
}

impl Tables {
    fn new() -> Self {
        Self {
            ascii: [None; 128],
            others: FxHashMap::default(),
            last_number: 0,
            pairs: [Pair::default(); SLOTS],
        }
    }

    fn letter(&self, letter: char) -> Option<Letter> {
        match self.ascii.get(letter as usize) {
            Some(known) => *known,
            None => self.others.get(&letter).copied(),
        }
    }

    fn meet(&mut self, letter: char, font: &ShaperFont, free: &mut FreeLetters) -> Option<Letter> {
        let id = font.nominal_glyph(letter.into())?;
        let glyph = NonZeroU16::new(u16::try_from(id.to_u32()).ok()?)?;
        let number = self.last_number.checked_add(1)?;
        if !free.has(letter, glyph.get()) {
            return None;
        }
        let known = Letter {
            glyph,
            number,
            advance: font.glyph_h_advance(id),
        };
        self.last_number = number;
        match self.ascii.get_mut(letter as usize) {
            Some(slot) => *slot = Some(known),
            None => {
                self.others.insert(letter, known);
            }
        }
        Some(known)
    }

    fn slot([first, second]: [u8; 2]) -> usize {
        (usize::from(first) * LETTERS_APART + usize::from(second)) % SLOTS
    }

    fn kerning(&self, first: Letter, second: Letter) -> Option<i32> {
        let numbers = [first.number, second.number];
        let pair = self.pairs[Self::slot(numbers)];
        (pair.numbers == numbers).then_some(i32::from(pair.kerning))
    }

    fn set_kerning(&mut self, first: Letter, second: Letter, units: i32) {
        let numbers = [first.number, second.number];
        if let Ok(kerning) = i16::try_from(units) {
            self.pairs[Self::slot(numbers)] = Pair { numbers, kerning };
        }
    }
}

#[derive(Default)]
pub(super) struct PlainWords {
    is_off: bool,
    tables: Option<Box<Tables>>,
}

impl PlainWords {
    pub(super) fn compose(
        &self,
        word: &str,
        run: &ShapingRun,
        em: f32,
        out: &mut Vec<ShapedGlyph>,
    ) -> bool {
        let Some(tables) = &self.tables else {
            return false;
        };
        let from = out.len();
        let mut before = None;
        for (at, letter) in word.char_indices() {
            let kerned = tables.letter(letter).and_then(|letter| {
                let kerning = before.map_or(Some(0), |before| tables.kerning(before, letter));
                Some((letter, kerning?))
            });
            let Some((letter, kerning)) = kerned else {
                out.truncate(from);
                return false;
            };
            if let (Some(Letter { advance, .. }), Some(last)) = (before, out.last_mut()) {
                last.advance = (advance + kerning) as f32 / em;
            }
            out.push(ShapedGlyph {
                id: letter.glyph.get(),
                font: run.font,
                start: (run.bytes.start + at) as u32,
                advance: letter.advance as f32 / em,
                kerning: 0.0,
                offset: [0.0; 2],
            });
            before = Some(letter);
        }
        if run.tells_kerning {
            for (glyph, letter) in out[from..].iter_mut().zip(word.chars()) {
                let own = tables.letter(letter).map_or(0, |letter| letter.advance);
                let whole = (glyph.advance * em).round() as i32;
                glyph.kerning = (whole - own) as f32 / em;
            }
        }
        true
    }

    pub(super) fn learn(
        &mut self,
        word: &str,
        shaped: &Buffer,
        font: &ShaperFont,
        free: &mut FreeLetters,
    ) {
        if self.is_off {
            return;
        }
        let tables = self.tables.get_or_insert_with(|| Box::new(Tables::new()));
        let mut letters = SmallVec::<[Letter; 16]>::new();
        for letter in word.chars() {
            let known = tables.letter(letter);
            let Some(letter) = known.or_else(|| tables.meet(letter, font, free)) else {
                return;
            };
            let last = letters.last().map(|last| [last, &letter]);
            let glyphs = last.map(|pair| pair.map(|letter| letter.glyph.get()));
            if glyphs.is_some_and(|glyphs| free.may_join(glyphs)) {
                return;
            }
            letters.push(letter);
        }
        if !is_as_expected(shaped, &letters) {
            (self.is_off, self.tables) = (true, None);
            return;
        }
        for (pair, at) in letters.windows(2).zip(shaped.glyph_positions()) {
            tables.set_kerning(pair[0], pair[1], at.x_advance - pair[0].advance);
        }
    }
}

fn is_as_expected(shaped: &Buffer, letters: &[Letter]) -> bool {
    let (glyphs, positions) = (shaped.glyph_infos(), shaped.glyph_positions());
    let has_glyph = |(info, letter): (&harfrust::GlyphInfo, &Letter)| {
        info.glyph_id == u32::from(letter.glyph.get())
    };
    let last = positions.last().zip(letters.last());
    glyphs.len() == letters.len()
        && glyphs.iter().zip(letters).all(has_glyph)
        && positions
            .iter()
            .all(|at| [at.x_offset, at.y_offset] == [0; 2])
        && last.is_none_or(|(at, letter)| at.x_advance == letter.advance)
}

#[cfg(test)]
mod tests;
