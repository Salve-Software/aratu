//! Words shaped once and kept in a cache of bounded size, and the faces their glyphs use.

use std::hash::Hasher;

use cosmic_text::{CacheKeyFlags, FontSystem, ShapeWord, Shaping, fontdb};
use rustc_hash::{FxHashMap, FxHasher};
use unicode_bidi::Level;

use crate::FontStyle;
use crate::optical::Optical;

/// Words one generation of the cache learns; reaching it drops the generation before.
const GENERATION: usize = 2048;

/// Parts of an em that a glyph's offset is told in.
const FINE: f32 = 4096.0;

/// A glyph of a shaped word, in ems so that one entry serves every size, and the bytes it is for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Glyph {
    pub id: u16,
    pub face: u16,
    pub advance: f32,
    shift: [i16; 2],
    pub bytes: u16,
}

impl Glyph {
    /// How far from the pen it is drawn, in ems.
    pub fn offset(&self) -> [f32; 2] {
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
}

/// The bytes each glyph is for, from where in the word it starts: the last of a cluster has them.
fn bytes_from(starts: impl Iterator<Item = usize> + Clone, length: usize) -> Vec<u16> {
    let mut bytes = Vec::new();
    let mut from = 0;
    let after = starts.clone().skip(1).chain([length]);
    for (start, next) in starts.zip(after) {
        let is_last = next != start;
        let held = if is_last { next - from } else { 0 };
        bytes.push(u16::try_from(held).unwrap_or(u16::MAX));
        if is_last {
            from = next;
        }
    }
    bytes
}

fn shift([x, y]: [f32; 2]) -> [i16; 2] {
    [x, y].map(|by| (by * FINE).round() as i16)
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

/// What shapes a word: the fonts, the cache, the style and size of it, and the space after glyphs.
pub(crate) struct Shaper<'a> {
    pub fonts: &'a mut FontSystem,
    pub optical: Option<&'a mut Optical>,
    pub words: &'a mut Words,
    pub style: &'a FontStyle,
    pub number: u16,
    pub size: f32,
    pub tracking: f32,
    pub space: Option<Glyph>,
    pub misses: bool,
}

impl Shaper<'_> {
    /// Appends the glyphs of `word`, shaping it only if the cache does not have it; says how wide.
    pub fn append(&mut self, word: &str, blank: bool, out: &mut Vec<Glyph>) -> f32 {
        let hash = hash(self.number, word);
        let known = self.words.young.find(hash, self.number, word);
        let known = known.unwrap_or_else(|| self.learn(hash, word, blank));
        self.misses |= known.misses;
        let glyphs = self.words.young.glyphs(known);
        let mut width = 0.0;
        out.extend(glyphs.iter().map(|glyph| {
            let glyph = glyph.followed_by(self.tracking);
            width += self.size * glyph.advance;
            glyph
        }));
        width
    }

    /// Appends the space there is between most words, looked for once.
    pub fn append_space(&mut self, out: &mut Vec<Glyph>) -> f32 {
        if let Some(space) = self.space {
            out.push(space);
            return self.size * space.advance;
        }
        let before = out.len();
        let width = self.append(" ", true, out);
        if let [space] = out[before..] {
            self.space = Some(space);
        }
        width
    }

    /// Has the younger generation know a word, from the older one if that does.
    fn learn(&mut self, hash: u64, word: &str, blank: bool) -> Known {
        self.words.make_room();
        if let Some(known) = self.words.old.find(hash, self.number, word) {
            let Words { young, old, .. } = &mut *self.words;
            return young.insert(hash, self.number, word, old.glyphs(known));
        }
        let glyphs = self.shape(word, blank);
        self.words.young.insert(hash, self.number, word, &glyphs)
    }

    fn shape(&mut self, word: &str, blank: bool) -> Vec<Glyph> {
        self.shape_cut(word)
            .unwrap_or_else(|| self.shape_with_fallback(word, blank))
    }

    /// Shapes with the interface font at its optical size, when it has all of the word.
    fn shape_cut(&mut self, word: &str) -> Option<Vec<Glyph>> {
        let (optical, cut) = (self.optical.as_mut()?, self.style.cut?);
        let shaped = optical.shape(cut, word, &self.style.features)?;
        let (font, metrics) = (optical.font(), optical.font().metrics());
        let em = f32::from(metrics.units_per_em);
        let face = self.words.face_of(Face {
            id: font.id(),
            weight: fontdb::Weight(self.style.asked.weight.0),
            flags: match self.style.asked.italic {
                true => CacheKeyFlags::FAKE_ITALIC,
                false => CacheKeyFlags::empty(),
            },
            cut: Some(cut),
            ascent: metrics.ascent / em,
            descent: -metrics.descent / em,
        });
        let bytes = bytes_from(shaped.iter().map(|glyph| glyph.start), word.len());
        let glyphs = shaped.into_iter().zip(bytes).map(|(glyph, bytes)| Glyph {
            id: glyph.id,
            face,
            advance: glyph.advance,
            shift: shift(glyph.offset),
            bytes,
        });
        Some(glyphs.collect())
    }

    fn shape_with_fallback(&mut self, word: &str, blank: bool) -> Vec<Glyph> {
        let shaped = ShapeWord::new(
            self.fonts,
            word,
            &self.style.list,
            0..word.len(),
            Level::ltr(),
            blank,
            Shaping::Advanced,
        );
        let bytes = bytes_from(shaped.glyphs.iter().map(|glyph| glyph.start), word.len());
        let glyph = |(glyph, bytes): (&cosmic_text::ShapeGlyph, u16)| Glyph {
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
            shift: shift([glyph.x_offset, glyph.y_offset]),
            bytes,
        };
        shaped.glyphs.iter().zip(bytes).map(glyph).collect()
    }
}

fn hash(style: u16, word: &str) -> u64 {
    let mut hasher = FxHasher::default();
    hasher.write(word.as_bytes());
    hasher.write_u16(style);
    hasher.finish()
}

/// Where the letters and the glyphs of a word are kept, and whether its font misses any.
#[derive(Clone, Copy)]
struct Known {
    letters: [u32; 2],
    glyphs: [u32; 2],
    style: u16,
    misses: bool,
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

    /// Keeps a word, in the place of one with the same hash if there is any.
    fn insert(&mut self, hash: u64, style: u16, word: &str, glyphs: &[Glyph]) -> Known {
        let (letter, glyph) = (self.letters.len(), self.glyphs.len());
        self.letters.extend_from_slice(word.as_bytes());
        self.glyphs.extend_from_slice(glyphs);
        let known = Known {
            letters: [letter, self.letters.len()].map(|at| at as u32),
            glyphs: [glyph, self.glyphs.len()].map(|at| at as u32),
            style,
            misses: glyphs.iter().any(|glyph| glyph.id == 0),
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
    faces: Vec<Face>,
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
        self.young.words.len() + self.old.words.len()
    }

    /// Drops the older generation once the younger is full, which is the older one from then on.
    fn make_room(&mut self) {
        if self.young.learned >= GENERATION {
            std::mem::swap(&mut self.young, &mut self.old);
            self.young.clear();
        }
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
