//! Words shaped once and kept in a cache of bounded size, and the faces their glyphs use.

use cosmic_text::{AttrsList, CacheKeyFlags, FontSystem, ShapeWord, Shaping, fontdb};
use rustc_hash::FxHashMap;
use unicode_bidi::Level;

/// Words one generation of the cache holds; reaching it drops the generation before.
const GENERATION: usize = 2048;

/// A glyph of a shaped word, with advance and offsets in ems: one entry serves every size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Glyph {
    pub id: u16,
    pub face: u16,
    pub advance: f32,
    pub offset: [f32; 2],
}

/// The font a glyph comes from, with its ascent and descent in ems.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Face {
    pub id: fontdb::ID,
    pub weight: fontdb::Weight,
    pub flags: CacheKeyFlags,
    pub ascent: f32,
    pub descent: f32,
}

/// Shaped words by their text: a hit in the older generation moves the word to the younger.
#[derive(Default)]
pub(crate) struct Words {
    young: FxHashMap<Box<str>, Box<[Glyph]>>,
    old: FxHashMap<Box<str>, Box<[Glyph]>>,
    faces: Vec<Face>,
}

impl Words {
    pub fn face(&self, index: u16) -> &Face {
        &self.faces[usize::from(index)]
    }

    /// Appends the glyphs of `word`, shaping it only if neither generation has it.
    pub fn append(
        &mut self,
        fonts: &mut FontSystem,
        attrs: &AttrsList,
        word: &str,
        blank: bool,
        out: &mut Vec<Glyph>,
    ) {
        if let Some(glyphs) = self.young.get(word) {
            out.extend_from_slice(glyphs);
            return;
        }
        let (key, glyphs) = match self.old.remove_entry(word) {
            Some(entry) => entry,
            None => (Box::from(word), self.shape(fonts, attrs, word, blank)),
        };
        out.extend_from_slice(&glyphs);
        if self.young.len() >= GENERATION {
            self.old = std::mem::take(&mut self.young);
        }
        self.young.insert(key, glyphs);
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

    fn shape(
        &mut self,
        fonts: &mut FontSystem,
        attrs: &AttrsList,
        word: &str,
        blank: bool,
    ) -> Box<[Glyph]> {
        let shaped = ShapeWord::new(
            fonts,
            word,
            attrs,
            0..word.len(),
            Level::ltr(),
            blank,
            Shaping::Advanced,
        );
        shaped
            .glyphs
            .iter()
            .map(|glyph| Glyph {
                id: glyph.glyph_id,
                face: self.face_of(Face {
                    id: glyph.font_id,
                    weight: glyph.font_weight,
                    flags: glyph.cache_key_flags,
                    ascent: glyph.ascent,
                    descent: glyph.descent,
                }),
                advance: glyph.x_advance,
                offset: [glyph.x_offset, glyph.y_offset],
            })
            .collect()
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
