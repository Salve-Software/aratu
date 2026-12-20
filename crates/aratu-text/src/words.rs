//! Words shaped once and kept in a cache of bounded size, and the faces their glyphs use.

use cosmic_text::{AttrsList, CacheKeyFlags, FontSystem, ShapeWord, Shaping, fontdb};
use rustc_hash::FxHashMap;
use unicode_bidi::Level;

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

/// The font a glyph comes from, with its ascent and descent in ems.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Face {
    pub id: fontdb::ID,
    pub weight: fontdb::Weight,
    pub flags: CacheKeyFlags,
    pub ascent: f32,
    pub descent: f32,
}

/// What shapes a word: the fonts, the cache, and the style the word is shaped in.
pub(crate) struct Shaper<'a> {
    pub fonts: &'a mut FontSystem,
    pub words: &'a mut Words,
    pub attrs: &'a AttrsList,
    pub style: u16,
}

impl Shaper<'_> {
    pub fn append(&mut self, word: &str, blank: bool, out: &mut Vec<Glyph>) {
        self.words
            .append(self.fonts, self.attrs, self.style, word, blank, out);
    }
}

/// Shaped words by their style and text: a hit in the older generation moves the word to the
/// younger. A key is one character for the style followed by the word.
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

    /// Appends the glyphs of `word`, shaping it only if neither generation has it.
    fn append(
        &mut self,
        fonts: &mut FontSystem,
        attrs: &AttrsList,
        style: u16,
        word: &str,
        blank: bool,
        out: &mut Vec<Glyph>,
    ) {
        self.key.clear();
        self.key
            .push(char::from_u32(STYLE_KEYS + u32::from(style)).expect("a private use character"));
        self.key.push_str(word);
        if let Some(glyphs) = self.young.get(self.key.as_str()) {
            out.extend_from_slice(glyphs);
            return;
        }
        let (key, glyphs) = match self.old.remove_entry(self.key.as_str()) {
            Some(entry) => entry,
            None => (
                Box::from(self.key.as_str()),
                self.shape(fonts, attrs, word, blank),
            ),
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
