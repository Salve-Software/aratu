//! Finds the fonts that have the letters others lack.

use std::path::{Path, PathBuf};

use aratu_fonts::{FaceId, FontSource};
use harfrust::Script;
use read_fonts::model::Font;
use read_fonts::model::attribute::Style;

use super::opening::weight_near;
use super::{Asked, Colors, Fonts};

/// What follows a letter to have it shown as an emoji.
const IN_COLOR: char = '\u{fe0f}';

/// A font found for texts that the interface font does not have all of.
pub(super) struct Found {
    asked: Asked,
    source: FontSource,
}

/// The script of a letter; `None` for one that many share, as a digit or a mark.
pub(crate) fn script_of(letter: &str) -> Option<Script> {
    let mut scripts = letter
        .chars()
        .map(|part| harfrust::unicode::script(u32::from(part)));
    scripts.find(|script| ![Script::COMMON, Script::INHERITED, Script::UNKNOWN].contains(script))
}

/// The fonts of a file, each with where it is.
pub(super) fn fonts_of(file: &Path) -> Vec<(FontSource, Font)> {
    let Ok(bytes) = aratu_fonts::map(file) else {
        return Vec::new();
    };
    let font = |index: u32| {
        let source = FontSource {
            face: FaceId::Index(index),
            ..FontSource::from(file.to_path_buf())
        };
        Font::new(bytes.clone(), index).map(|font| (source, font))
    };
    (0..).map_while(font).collect()
}

/// How unlike what is asked a font is.
pub(super) fn distance(font: &Font, asked: Asked) -> u32 {
    let is = font.default_attributes();
    let wanted = f32::from(asked.weight);
    let is_other_slant = (is.style != Style::Normal) != asked.italic;
    let width = (is.width.percentage() - 100.0).abs();
    let away = (weight_near(font, wanted) - wanted).abs() + 10.0 * width;
    away as u32 + 1_000 * u32::from(is_other_slant)
}

/// Whether a font is not asked for a character: it joins others, sets a direction or is a control.
pub(crate) fn is_unseen(part: char) -> bool {
    part.is_control()
        || matches!(part,
            '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}'..='\u{1160}' | '\u{17b4}'..='\u{17b5}'
            | '\u{180b}'..='\u{180f}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}' | '\u{3164}' | '\u{fe00}'..='\u{fe0f}' | '\u{feff}'
            | '\u{ffa0}' | '\u{fff0}'..='\u{fff8}' | '\u{1bca0}'..='\u{1bca3}'
            | '\u{1d173}'..='\u{1d17a}' | '\u{e0000}'..='\u{e0fff}')
}

impl Fonts {
    /// The cuts for what a text asks of the fonts found so far for others like it.
    pub(crate) fn found(&mut self, asked: Asked) -> Vec<u16> {
        let sources = self.found.iter().filter(|found| found.asked == asked);
        let sources: Vec<FontSource> = sources.map(|found| found.source.clone()).collect();
        let cuts = sources
            .iter()
            .filter_map(|source| self.cut_for(source, asked));
        cuts.collect()
    }

    /// Finds the fonts for what of a text none of some cuts has, and gives up on what no font has.
    pub(crate) fn find(&mut self, letters: &[&str], text: &str, asked: Asked, cuts: &mut Vec<u16>) {
        if let Some(locate) = self.platform.find_fallback {
            let size = (asked.size > 0).then(|| f32::from(asked.size));
            for source in locate(text, asked.weight, asked.italic, size) {
                self.add(source, asked, cuts);
            }
        }
        let missing = |fonts: &Self, cuts: &[u16]| {
            let letters = letters.iter().copied();
            let missing = letters.filter(|letter| fonts.choose(cuts, letter).is_none());
            missing.collect::<Vec<_>>()
        };
        if let Some(installed) = self.platform.installed_fonts {
            let left = missing(self, cuts);
            if !left.is_empty() {
                for source in search(&installed(), left, asked) {
                    self.add(source, asked, cuts);
                }
            }
        }
        for letter in missing(self, cuts) {
            self.given_up.insert(letter.into());
        }
    }

    /// Adds the cut of a font to the ones a style looks in, for others that ask the same as well.
    fn add(&mut self, source: FontSource, asked: Asked, cuts: &mut Vec<u16>) {
        let Some(cut) = self.cut_for(&source, asked) else {
            return;
        };
        if !cuts.contains(&cut) {
            cuts.push(cut);
            self.found.push(Found { asked, source });
        }
    }

    /// The first of some cuts to have all of a letter, or to have it in color when it asks for it.
    pub(crate) fn choose(&self, cuts: &[u16], letter: &str) -> Option<u16> {
        let has = |cut: &&u16| has(&self.cut(**cut).font, letter);
        let in_color = letter.contains(IN_COLOR);
        let colored = |cut: &&u16| !in_color || self.cut(**cut).colors != Colors::None;
        cuts.iter().filter(colored).find(has).copied()
    }

    /// Whether no font has a letter, as was found out before.
    pub(crate) fn gave_up(&self, letter: &str) -> bool {
        self.given_up.contains(letter)
    }
}

/// The fonts with the most letters of some, the nearest to what is asked, until no other has any.
fn search(files: &[PathBuf], mut letters: Vec<&str>, asked: Asked) -> Vec<FontSource> {
    let mut found = Vec::new();
    while !letters.is_empty() {
        let fonts = files
            .iter()
            .flat_map(|file| fonts_of(file))
            .filter_map(|(source, font)| {
                let had = letters.iter().filter(|letter| has(&font, letter)).count();
                (had > 0).then(|| ((letters.len() - had, distance(&font, asked)), source, font))
            });
        let Some((_, source, font)) = fonts.min_by_key(|(rank, ..)| *rank) else {
            break;
        };
        letters.retain(|letter| !has(&font, letter));
        found.push(source);
    }
    found
}

/// Whether a font has all that shows of a letter.
fn has(font: &Font, letter: &str) -> bool {
    let map = font.charmap();
    let mut shown = letter.chars().filter(|part| !is_unseen(*part));
    shown.all(|part| map.map_unicode(part).is_some())
}
