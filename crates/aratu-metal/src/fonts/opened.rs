//! The fonts that Core Text has open for the app.

use std::cell::RefCell;

use aratu_fonts::FontSource;
use objc2_core_foundation::{CFRetained, CFType};

use super::{descriptor_in_file, font_from_descriptor, resized};

enum Origin {
    Found(CFRetained<CFType>),
    File(CFRetained<CFType>),
    Nowhere,
}

struct Opened {
    source: FontSource,
    origin: Option<Origin>,
    sizes: Vec<(f32, Option<CFRetained<CFType>>)>,
}

thread_local! {
    static OPENED: RefCell<Vec<Opened>> = const { RefCell::new(Vec::new()) };
}

impl Opened {
    fn open(&mut self, size: f32) -> Option<CFRetained<CFType>> {
        let source = &self.source;
        let origin = self.origin.get_or_insert_with(|| {
            let descriptor = descriptor_in_file(source);
            descriptor.map_or(Origin::Nowhere, Origin::File)
        });
        match origin {
            Origin::Found(font) => resized(font, source, size),
            Origin::File(descriptor) => font_from_descriptor(descriptor, size),
            Origin::Nowhere => None,
        }
    }
}

fn opened_from<'a>(all: &'a mut Vec<Opened>, source: &FontSource) -> &'a mut Opened {
    let known = all.iter().position(|opened| opened.source == *source);
    let at = known.unwrap_or_else(|| {
        all.push(Opened {
            source: source.clone(),
            origin: None,
            sizes: Vec::new(),
        });
        all.len() - 1
    });
    &mut all[at]
}

// To open one from its file takes milliseconds, as Core Text makes each font that is in there.
pub(super) fn keep(source: &FontSource, found: CFRetained<CFType>) {
    OPENED.with_borrow_mut(|all| {
        opened_from(all, source)
            .origin
            .get_or_insert(Origin::Found(found));
    });
}

pub(super) fn with_font<T>(
    source: &FontSource,
    size: f32,
    done: impl FnOnce(&CFType) -> Option<T>,
) -> Option<T> {
    OPENED.with_borrow_mut(|all| {
        let opened = opened_from(all, source);
        let known = opened.sizes.iter().position(|(known, _)| *known == size);
        let at = known.unwrap_or_else(|| {
            let font = opened.open(size);
            opened.sizes.push((size, font));
            opened.sizes.len() - 1
        });
        done(opened.sizes[at].1.as_ref()?)
    })
}

#[cfg(test)]
mod tests {
    use super::super::{PathCommand, find_fallback, glyph_outline, map_to_glyphs};
    use super::*;

    fn outline_of(source: &FontSource, letter: char) -> Vec<PathCommand> {
        let mut glyph = [0];
        with_font(source, 32.0, |font| {
            map_to_glyphs(font, &[letter as u16], &mut glyph);
            Some(())
        });
        let mut steps = Vec::new();
        glyph_outline(source, glyph[0], &mut |step| steps.push(step));
        steps
    }

    fn forget() {
        OPENED.with_borrow_mut(Vec::clear);
    }

    #[test]
    fn a_font_draws_as_found_what_its_file_does() {
        for letter in ['漢', 'あ', '한', 'م', 'ש', 'ก', 'न', '潮'] {
            for weight in [200, 400, 700, 900] {
                for size in [None, Some(17.0), Some(20.0), Some(34.0)] {
                    let source = &find_fallback(&letter.to_string(), weight, false, size)[0];
                    let as_found = outline_of(source, letter);
                    forget();
                    let from_file = outline_of(source, letter);
                    forget();
                    assert!(as_found.len() > 3, "{letter}");
                    let is_same = as_found == from_file;
                    assert!(is_same, "{letter} at {weight}, {size:?}: {source:?}");
                }
            }
        }
    }

    #[test]
    fn a_letter_that_only_core_text_can_draw_does_not_open_a_file() {
        for weight in [400, 600, 700] {
            let source = &find_fallback("漢", weight, false, Some(17.0))[0];
            assert!(!outline_of(source, '漢').is_empty());
        }
        OPENED.with_borrow(|all| {
            assert_eq!(all.len(), 3);
            let is_found = |opened: &Opened| matches!(opened.origin, Some(Origin::Found(_)));
            assert!(all.iter().all(is_found));
        });
    }
}
