//! The letters of a paragraph in pixels of their own, for what is painted and is in no scene.

use std::ops::Range;

use aratu_scene::{Image, Scene, TexelRegion};

use crate::glyph_cache::GlyphCache;
use crate::tones::Tones;
use crate::{EmittedGlyph, Ink, Paragraph, TextSystem};

/// An area of pixels: its first corner, and the one after its last pixel.
pub type PixelArea = [[i32; 2]; 2];

/// Letters in pixels, from the corner of their paragraph: how much of each pixel of `area` they
/// cover, in rows from the top, and apart from that those in colors of their own.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DrawnText {
    pub area: PixelArea,
    pub levels: Vec<u8>,
    pub pictures: Vec<(PixelArea, Image)>,
    pub is_whole: bool,
}

pub(crate) struct Apart {
    glyphs: GlyphCache,
    scene: Scene,
    emitted: Vec<EmittedGlyph>,
}

impl TextSystem {
    /// Draws the letters of some rows that are in an area, as `emit` places them in a scene.
    /// `levels` is memory to use again.
    pub fn draw(
        &mut self,
        paragraph: &Paragraph,
        rows: Range<usize>,
        scale: f32,
        area: PixelArea,
        levels: Vec<u8>,
    ) -> DrawnText {
        let mut apart = self.apart.take().unwrap_or_else(|| self.new_apart());
        std::mem::swap(&mut self.glyphs, &mut apart.glyphs);
        self.emit(paragraph, rows, scale, &mut apart.scene, &mut apart.emitted);
        std::mem::swap(&mut self.glyphs, &mut apart.glyphs);
        let drawn = apart.put_together(scale, area, levels);
        self.apart = Some(apart);
        drawn
    }

    /// Frees the letters that `draw` keeps for the next time.
    pub fn forget_drawn(&mut self) {
        self.apart = None;
    }

    fn new_apart(&mut self) -> Box<Apart> {
        let platform = self.typesetter.get_mut().fonts.platform;
        let mut glyphs = GlyphCache::new();
        glyphs.decode = self.glyphs.decode;
        glyphs.tones = platform.letter_gamma.map(Tones::new);
        Box::new(Apart {
            glyphs,
            scene: Scene::new(),
            emitted: Vec::new(),
        })
    }
}

impl Apart {
    fn put_together(&self, scale: f32, area: PixelArea, mut levels: Vec<u8>) -> DrawnText {
        let masks = self.emitted.iter().filter_map(|glyph| match glyph.ink {
            Ink::Mask(style) => Some((area_of(glyph, scale), style.atlas.into())),
            Ink::Color(_) => None,
        });
        let all = masks.clone().map(|(mask, _)| mask).reduce(around);
        let shown = all.and_then(|all| within(all, area)).unwrap_or_default();
        let [width, height] = size_of(shown);
        levels.clear();
        levels.resize(width * height, 0);
        masks.for_each(|mask| self.cover(&mut levels, shown, mask));
        let mut drawn = DrawnText {
            area: shown,
            levels,
            pictures: Vec::new(),
            is_whole: all.is_none_or(|all| all == shown),
        };
        for glyph in &self.emitted {
            if let Ink::Color(style) = glyph.ink
                && let Some((_, image)) = self.scene.images.slot(style.image())
            {
                let place = area_of(glyph, scale);
                drawn.is_whole &= within(place, area) == Some(place);
                drawn.pictures.push((place, image.clone()));
            }
        }
        drawn
    }

    fn cover(&self, levels: &mut [u8], area: PixelArea, (mask, region): (PixelArea, TexelRegion)) {
        let Some(shown) = within(mask, area) else {
            return;
        };
        let from = |corner: [i32; 2]| [0, 1].map(|side| (shown[0][side] - corner[side]) as usize);
        let ([left, top], [first, skipped]) = (from(area[0]), from(mask[0]));
        let ([across, _], [width, height]) = (size_of(area), size_of(shown));
        let rows = self.scene.atlas.texels().rows(region).skip(skipped);
        let below = levels.chunks_exact_mut(across).skip(top);
        for (below, row) in below.zip(rows).take(height) {
            for (below, level) in below[left..][..width].iter_mut().zip(&row[first..]) {
                *below += share(255 - *below, *level);
            }
        }
    }
}

fn share(of: u8, level: u8) -> u8 {
    let sum = u16::from(of) * u16::from(level) + 128;
    ((sum + (sum >> 8)) >> 8) as u8
}

fn area_of(glyph: &EmittedGlyph, scale: f32) -> PixelArea {
    let pixels = |points: f32| (points * scale).round() as i32;
    let corner = [glyph.rect.x, glyph.rect.y].map(pixels);
    let [width, height] = [glyph.rect.w, glyph.rect.h].map(pixels);
    let end = [
        corner[0].saturating_add(width),
        corner[1].saturating_add(height),
    ];
    [corner, end]
}

fn size_of([low, high]: PixelArea) -> [usize; 2] {
    [0, 1].map(|side| (high[side] - low[side]) as usize)
}

fn around(one: PixelArea, other: PixelArea) -> PixelArea {
    [
        [0, 1].map(|side| one[0][side].min(other[0][side])),
        [0, 1].map(|side| one[1][side].max(other[1][side])),
    ]
}

fn within(one: PixelArea, other: PixelArea) -> Option<PixelArea> {
    let low = [0, 1].map(|side| one[0][side].max(other[0][side]));
    let high = [0, 1].map(|side| one[1][side].min(other[1][side]));
    (low[0] < high[0] && low[1] < high[1]).then_some([low, high])
}
