//! Finds fallback fonts for the characters that a style lacks.

use std::path::{Path, PathBuf};

use aratu_fonts::{FaceId, FontSource};
use harfrust::Script;
use read_fonts::model::Font;
use read_fonts::model::attribute::Style;

use super::instances::nearest_weight;
use super::{ColorFormat, FontRequest, Fonts};

const EMOJI_SELECTOR: char = '\u{fe0f}';

pub(super) struct FallbackFont {
    request: FontRequest,
    source: FontSource,
}

pub(crate) fn script_of(letter: &str) -> Option<Script> {
    let mut scripts = letter
        .chars()
        .map(|part| harfrust::unicode::script(u32::from(part)));
    scripts.find(|script| ![Script::COMMON, Script::INHERITED, Script::UNKNOWN].contains(script))
}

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

pub(super) fn style_distance(font: &Font, request: FontRequest) -> u32 {
    let is = font.default_attributes();
    let wanted = f32::from(request.weight);
    let is_other_slant = (is.style != Style::Normal) != request.italic;
    let width = (is.width.percentage() - 100.0).abs();
    let away = (nearest_weight(font, wanted) - wanted).abs() + 10.0 * width;
    away as u32 + 1_000 * u32::from(is_other_slant)
}

pub(crate) fn is_invisible(part: char) -> bool {
    part.is_control()
        || matches!(part,
            '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}'..='\u{1160}' | '\u{17b4}'..='\u{17b5}'
            | '\u{180b}'..='\u{180f}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}' | '\u{3164}' | '\u{fe00}'..='\u{fe0f}' | '\u{feff}'
            | '\u{ffa0}' | '\u{fff0}'..='\u{fff8}' | '\u{1bca0}'..='\u{1bca3}'
            | '\u{1d173}'..='\u{1d17a}' | '\u{e0000}'..='\u{e0fff}')
}

impl Fonts {
    pub(crate) fn known_fallbacks(&mut self, request: FontRequest) -> Vec<u16> {
        let sources = self
            .fallbacks
            .iter()
            .filter(|fallback| fallback.request == request);
        let sources: Vec<FontSource> = sources.map(|fallback| fallback.source.clone()).collect();
        let fonts = sources
            .iter()
            .filter_map(|source| self.font_from(source, request));
        fonts.collect()
    }

    pub(crate) fn find_fallbacks(
        &mut self,
        letters: &[&str],
        text: &str,
        request: FontRequest,
        fonts: &mut Vec<u16>,
    ) {
        if let Some(find_fallback) = self.platform.find_fallback {
            let size = (request.size > 0).then(|| f32::from(request.size));
            for source in find_fallback(text, request.weight, request.italic, size) {
                self.add_fallback(source, request, fonts);
            }
        }
        let mut missing = self.not_in(fonts, letters);
        if let Some(installed_fonts) = self.platform.installed_fonts
            && !missing.is_empty()
        {
            for source in search_installed(&installed_fonts(), missing, request) {
                self.add_fallback(source, request, fonts);
            }
            missing = self.not_in(fonts, letters);
        }
        for letter in missing {
            self.missing_letters.insert(letter.into());
        }
    }

    fn not_in<'a>(&self, fonts: &[u16], letters: &[&'a str]) -> Vec<&'a str> {
        let missing = |letter: &&str| self.font_for(fonts, letter).is_none();
        letters.iter().copied().filter(missing).collect()
    }

    fn add_fallback(&mut self, source: FontSource, request: FontRequest, fonts: &mut Vec<u16>) {
        let Some(font) = self.font_from(&source, request) else {
            return;
        };
        if !fonts.contains(&font) {
            fonts.push(font);
            self.fallbacks.push(FallbackFont { request, source });
        }
    }

    pub(crate) fn font_for(&self, fonts: &[u16], letter: &str) -> Option<u16> {
        let has = |font: &&u16| covers(&self.instance(**font).font, letter);
        let in_color = letter.contains(EMOJI_SELECTOR);
        let colored = |font: &&u16| !in_color || self.instance(**font).colors != ColorFormat::None;
        fonts.iter().filter(colored).find(has).copied()
    }

    pub(crate) fn is_missing(&self, letter: &str) -> bool {
        self.missing_letters.contains(letter)
    }
}

fn search_installed(
    files: &[PathBuf],
    mut letters: Vec<&str>,
    request: FontRequest,
) -> Vec<FontSource> {
    let mut fallback = Vec::new();
    while !letters.is_empty() {
        let fonts = files
            .iter()
            .flat_map(|file| fonts_of(file))
            .filter_map(|(source, font)| {
                let had = letters
                    .iter()
                    .filter(|letter| covers(&font, letter))
                    .count();
                (had > 0).then(|| {
                    (
                        (letters.len() - had, style_distance(&font, request)),
                        source,
                        font,
                    )
                })
            });
        let Some((_, source, font)) = fonts.min_by_key(|(rank, ..)| *rank) else {
            break;
        };
        letters.retain(|letter| !covers(&font, letter));
        fallback.push(source);
    }
    fallback
}

fn covers(font: &Font, letter: &str) -> bool {
    let map = font.charmap();
    let mut shown = letter.chars().filter(|part| !is_invisible(*part));
    shown.all(|part| map.map_unicode(part).is_some())
}
