//! Words shaped once and kept in a cache of bounded size, and the faces their glyphs use.

use cosmic_text::{CacheKeyFlags, FontSystem, ShapeWord, Shaping, fontdb};
use rustc_hash::FxHashMap;
use unicode_bidi::Level;

use crate::FontStyle;
use crate::optical::Optical;

/// Words one generation of the cache holds; reaching it drops the generation before.
const GENERATION: usize = 2048;
/// The character a cache key starts with for the first font style: one per style after it.
const STYLE_KEYS: u32 = 0xF_0000;

/// A glyph of a shaped word, with advance and offsets in ems: one entry serves every size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Glyph {
    pub id: u16,
    pub face: u16,
    pub advance: f32,
    pub offset: [f32; 2],
}

/// The font a glyph comes from, and its cut if that has any, with ascent and descent in ems.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Face {
    pub id: fontdb::ID,
    pub weight: fontdb::Weight,
    pub flags: CacheKeyFlags,
    pub cut: Option<u16>,
    pub ascent: f32,
    pub descent: f32,
}

/// What shapes a word: the fonts, the cache, the style of the word, and the space after glyphs.
pub(crate) struct Shaper<'a> {
    pub fonts: &'a mut FontSystem,
    pub optical: Option<&'a mut Optical>,
    pub words: &'a mut Words,
    pub style: &'a FontStyle,
    pub number: u16,
    pub tracking: f32,
}

impl Shaper<'_> {
    /// Appends the glyphs of `word`, shaping it only if the cache does not have it.
    pub fn append(&mut self, word: &str, blank: bool, out: &mut Vec<Glyph>) {
        let before = out.len();
        let words = &mut *self.words;
        words.key.clear();
        let style = char::from_u32(STYLE_KEYS + u32::from(self.number));
        words.key.push(style.expect("a private use character"));
        words.key.push_str(word);
        if let Some(glyphs) = words.young.get(words.key.as_str()) {
            out.extend_from_slice(glyphs);
        } else {
            let (key, glyphs) = match words.old.remove_entry(words.key.as_str()) {
                Some(entry) => entry,
                None => (Box::from(words.key.as_str()), self.shape(word, blank)),
            };
            out.extend_from_slice(&glyphs);
            let words = &mut *self.words;
            if words.young.len() >= GENERATION {
                words.old = std::mem::take(&mut words.young);
            }
            words.young.insert(key, glyphs);
        }
        if self.tracking != 0.0 {
            for glyph in out[before..].iter_mut().filter(|glyph| glyph.advance > 0.0) {
                glyph.advance += self.tracking;
            }
        }
    }

    fn shape(&mut self, word: &str, blank: bool) -> Box<[Glyph]> {
        self.shape_cut(word)
            .unwrap_or_else(|| self.shape_with_fallback(word, blank))
    }

    /// Shapes with the interface font at its optical size, when it has all of the word.
    fn shape_cut(&mut self, word: &str) -> Option<Box<[Glyph]>> {
        let (optical, cut) = (self.optical.as_mut()?, self.style.cut?);
        let shaped = optical.shape(cut, word)?;
        let (font, metrics) = (optical.font(), optical.font().metrics());
        let em = f32::from(metrics.units_per_em);
        let face = self.words.face_of(Face {
            id: font.id(),
            weight: fontdb::Weight(self.style.weight.0),
            flags: match self.style.italic {
                true => CacheKeyFlags::FAKE_ITALIC,
                false => CacheKeyFlags::empty(),
            },
            cut: Some(cut),
            ascent: metrics.ascent / em,
            descent: -metrics.descent / em,
        });
        let glyphs = shaped.into_iter().map(|glyph| Glyph {
            id: glyph.id,
            face,
            advance: glyph.advance,
            offset: glyph.offset,
        });
        Some(glyphs.collect())
    }

    fn shape_with_fallback(&mut self, word: &str, blank: bool) -> Box<[Glyph]> {
        let shaped = ShapeWord::new(
            self.fonts,
            word,
            &self.style.list,
            0..word.len(),
            Level::ltr(),
            blank,
            Shaping::Advanced,
        );
        let glyph = |glyph: &cosmic_text::ShapeGlyph| Glyph {
            id: glyph.glyph_id,
            face: self.words.face_of(Face {
                id: glyph.font_id,
                weight: glyph.font_weight,
                flags: glyph.cache_key_flags,
                cut: None,
                ascent: glyph.ascent,
                descent: glyph.descent,
            }),
            advance: glyph.x_advance,
            offset: [glyph.x_offset, glyph.y_offset],
        };
        shaped.glyphs.iter().map(glyph).collect()
    }
}

/// Shaped words by style and text, in two generations: a hit in the older moves to the younger.
#[derive(Default)]
pub(crate) struct Words {
    young: FxHashMap<Box<str>, Box<[Glyph]>>,
    old: FxHashMap<Box<str>, Box<[Glyph]>>,
    faces: Vec<Face>,
    key: String,
}

impl Words {
    pub fn face(&self, index: u16) -> &Face {
        &self.faces[usize::from(index)]
    }

    /// Forgets every word, as after more fonts were loaded; the faces stay valid.
    pub fn clear(&mut self) {
        self.young.clear();
        self.old.clear();
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.young.len() + self.old.len()
    }

    fn face_of(&mut self, face: Face) -> u16 {
        let index = match self.faces.iter().position(|known| *known == face) {
            Some(index) => index,
            None => {
                self.faces.push(face);
                self.faces.len() - 1
            }
        };
        u16::try_from(index).expect("fewer than 65,536 faces in use")
    }
}
