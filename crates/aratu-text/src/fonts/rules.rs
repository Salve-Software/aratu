//! Tells which letters no rule of a font touches in words of such letters, except for what two that
//! are next to each other do: they may be kerned, or joined in a ligature.

use std::ops::RangeInclusive;

use harfrust::{Feature, ShaperFont};
use read_fonts::model::Font;
use read_fonts::types::Tag;
use read_fonts::{ReadError, TableProvider};

use super::layout::{GlyphSet, Lookup, RuleKind, Table, TableKind};

const FEATURES_THAT_ARE_ALWAYS_ON: [&[u8; 4]; 22] = [
    b"BUZZ", b"Buzz", b"HARF", b"Harf", b"abvm", b"blwm", b"calt", b"ccmp", b"clig", b"curs",
    b"dist", b"kern", b"liga", b"locl", b"ltra", b"ltrm", b"mark", b"mkmk", b"rand", b"rclt",
    b"rlig", b"rvrn",
];

// If two do not go together the first one stays, so letters and digits come before the signs.
const BLOCKS: [&[RangeInclusive<char>]; 8] = [
    &['a'..='z', 'A'..='Z', '0'..='9'],
    &['!'..='/', ':'..='@', '['..='`', '{'..='~'],
    &['\u{a1}'..='\u{ac}', '\u{ae}'..='\u{ff}'],
    &['\u{100}'..='\u{17f}'],
    &['\u{180}'..='\u{24f}'],
    &['\u{386}'..='\u{3ce}'],
    &['\u{400}'..='\u{45f}', '\u{48a}'..='\u{4ff}'],
    &[
        '\u{2012}'..='\u{2027}',
        '\u{2030}'..='\u{2043}',
        '\u{20a0}'..='\u{20bf}',
    ],
];

const WORDS_BEFORE_READING: u32 = 50;

struct Rules<'a> {
    others: Vec<Lookup<'a>>,
    ligatures: Vec<[u16; 2]>,
}

impl<'a> Rules<'a> {
    fn of(font: &'a Font, features: &[Feature]) -> Option<Self> {
        let tables = font.tables();
        let has_other_kerning = has(tables.kern()) || has(tables.kerx());
        let has_state_machines = has(tables.mort()) || has(tables.morx());
        if has_other_kerning || has_state_machines {
            return None;
        }
        let is_on = |tag: Tag| {
            let mut asked = features.iter().rev();
            match asked.find(|feature| feature.tag == tag) {
                Some(feature) => feature.value > 0,
                None => FEATURES_THAT_ARE_ALWAYS_ON.contains(&&tag.to_be_bytes()),
            }
        };
        let mut lookups = Vec::new();
        if has(tables.gsub()) {
            let table = Table(tables.gsub().ok()?.offset_data().as_bytes());
            lookups.extend(table.lookups(TableKind::Substitutions, is_on)?);
        }
        if has(tables.gpos()) {
            let table = Table(tables.gpos().ok()?.offset_data().as_bytes());
            lookups.extend(table.lookups(TableKind::Positions, is_on)?);
        }
        let mut rules = Self {
            others: Vec::new(),
            ligatures: Vec::new(),
        };
        for lookup in lookups {
            match lookup.kind {
                RuleKind::Pair if lookup.moves_first_of_neighbors()? => {}
                RuleKind::Pair => return None,
                RuleKind::Ligature => rules.ligatures.extend(lookup.starts_of_ligatures()?),
                _ => rules.others.push(lookup),
            }
        }
        Some(rules)
    }

    fn forget_those_that_never_touch(&mut self, glyphs: &GlyphSet) {
        let others = &mut self.others;
        others.retain(|lookup| lookup.may_touch(glyphs));
    }

    fn may_touch(&self, glyphs: &GlyphSet) -> bool {
        let mut rules = self.others.iter();
        rules.any(|lookup| lookup.may_touch(glyphs))
    }
}

fn block_of(letter: char) -> Option<usize> {
    let has_letter = |block: &[RangeInclusive<char>]| {
        let mut parts = block.iter();
        parts.any(|part| part.contains(&letter))
    };
    BLOCKS.iter().position(|block| has_letter(block))
}

fn has<T>(table: Result<T, ReadError>) -> bool {
    !matches!(table, Err(ReadError::TableIsMissing(_)))
}

pub(super) struct FreeLetters {
    face: Font,
    features: Vec<Feature>,
    words: u32,
    ligatures: Option<Vec<[u16; 2]>>,
    glyphs: GlyphSet,
    asked: [bool; BLOCKS.len()],
}

impl FreeLetters {
    pub(super) fn new(face: Font, features: &[Feature]) -> Self {
        Self {
            features: features.to_vec(),
            words: 0,
            ligatures: None,
            glyphs: GlyphSet::default(),
            asked: [false; BLOCKS.len()],
            face,
        }
    }

    pub(super) fn are_known(&self) -> bool {
        self.ligatures.is_some()
    }

    pub(super) fn count(&mut self, word: &str) {
        if word.chars().next().and_then(block_of).is_none() {
            return;
        }
        self.words = self.words.saturating_add(1);
        if self.words == WORDS_BEFORE_READING {
            self.ask(0);
        }
    }

    pub(super) fn has_features(&self, features: &[Feature]) -> bool {
        self.features == features
    }

    pub(super) fn has(&mut self, letter: char, glyph: u16) -> bool {
        let Some(block) = block_of(letter) else {
            return false;
        };
        if !self.asked[block] {
            self.ask(block);
        }
        self.glyphs.has(glyph)
    }

    pub(super) fn may_join(&self, pair: [u16; 2]) -> bool {
        let ligatures = self.ligatures.as_ref();
        ligatures.is_none_or(|ligatures| ligatures.contains(&pair))
    }

    #[cfg(test)]
    pub(super) fn read_no_rules(&mut self) {
        (self.words, self.asked) = (WORDS_BEFORE_READING, [true; BLOCKS.len()]);
        self.ligatures = Some(Vec::new());
        self.glyphs = self.glyphs.with(&(0..u16::MAX).collect::<Vec<_>>());
    }

    fn ask(&mut self, block: usize) {
        self.asked[block] = true;
        let face = self.face.clone();
        let Some(mut rules) = Rules::of(&face, &self.features) else {
            return;
        };
        let letters = BLOCKS[block].iter().cloned().flatten();
        let font = ShaperFont::new(&face);
        let glyphs = letters.filter_map(|letter| font.nominal_glyph(letter.into()));
        let glyphs = glyphs.filter_map(|glyph| u16::try_from(glyph.to_u32()).ok());
        let glyphs: Vec<u16> = glyphs.collect();
        rules.forget_those_that_never_touch(&self.glyphs.with(&glyphs));
        self.add_free(&rules, &glyphs);
        self.ligatures = Some(rules.ligatures);
    }

    fn add_free(&mut self, rules: &Rules, glyphs: &[u16]) {
        let all = self.glyphs.with(glyphs);
        if !rules.may_touch(&all) {
            self.glyphs = all;
        } else if glyphs.len() > 1 {
            let (first, second) = glyphs.split_at(glyphs.len() / 2);
            self.add_free(rules, first);
            self.add_free(rules, second);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn font(file: &str) -> Font {
        let bytes = aratu_fonts::map(file.as_ref()).expect("a file of the system");
        Font::new(bytes, 0).expect("a font")
    }

    #[test]
    fn a_font_that_moves_both_letters_of_a_pair_is_not_known() {
        let folder = "/System/Library/Fonts/Supplemental";
        for (name, is_known) in [("Marchen", true), ("InscriptionalParthian", false)] {
            let font = font(&format!("{folder}/NotoSans{name}-Regular.ttf"));
            assert_eq!(Rules::of(&font, &[]).is_some(), is_known, "{name}");
        }
    }

    #[test]
    fn a_font_is_asked_after_some_words_in_letters_it_could_have_rules_for() {
        let mut letters = FreeLetters::new(font("/System/Library/Fonts/SFNS.ttf"), &[]);
        (0..1_000).for_each(|_| letters.count("\u{6f6e}"));
        assert!(!letters.are_known());
        (0..1_000).for_each(|_| letters.count("tide"));
        assert!(letters.are_known());
    }
}
