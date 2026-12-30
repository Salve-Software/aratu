//! The glyphs already drawn: masks in the atlas and color glyphs among the images of a scene.

use std::hash::{Hash, Hasher};

use aratu_scene::{
    Atlas, GlyphStyle, Image, ImageId, ImageStyle, Images, RegionMoves, Rgba, Scene,
};
use aratu_vector::{Affine, Mask, PathCommand, Rasterizer};
use rustc_hash::{FxHashMap, FxHashSet};

use crate::fonts::{ColorFormat, FontInstance, Fonts};
use crate::tones::{Tone, Tones};
use crate::words::Glyph;
use crate::{Ink, PictureDecoder, bitmap, color};

// The tangent of 14 degrees.
const SLANT: f32 = 0.249_328;
const HALF_PIXEL_SCALE: f32 = 2.5;
const SOLID_WIDTH: u16 = 64;
const COLOR_BUDGET: usize = 4 << 20;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Subpixels {
    places: f32,
    quarters: i32,
}

impl Subpixels {
    pub(crate) const NONE: Self = Self {
        places: 1.0,
        quarters: 4,
    };

    // On screens of 400 dpi and more, half a pixel is precise enough.
    pub(crate) fn at_scale(scale: f32) -> Self {
        let quarters = if scale >= HALF_PIXEL_SCALE { 2 } else { 1 };
        Self {
            places: 4.0 / quarters as f32,
            quarters,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GlyphKey {
    font: u16,
    glyph: u16,
    size: u32,
    quarter_and_tone: u8,
}

impl GlyphKey {
    pub(crate) fn new(glyph: &Glyph, size: f32, x: f32, within: Subpixels) -> (Self, i32) {
        let subpixel = (x * within.places).round() as i32 * within.quarters;
        let key = Self {
            font: glyph.font,
            glyph: glyph.id,
            size: size.to_bits(),
            quarter_and_tone: subpixel.rem_euclid(4) as u8,
        };
        (key, subpixel.div_euclid(4))
    }

    pub(crate) fn in_tone(self, tone: Tone) -> Self {
        let quarter_and_tone = self.quarter_and_tone | tone.0 << 2;
        Self {
            quarter_and_tone,
            ..self
        }
    }

    // In pixels from its place on the baseline.
    pub(crate) fn outline(self, fonts: &Fonts) -> Vec<PathCommand> {
        let steps = fonts.outline_with_y_up(self.font, self.glyph, self.size());
        let map = self.upright(fonts);
        steps.into_iter().map(|step| step.through(&map)).collect()
    }

    fn upright(self, fonts: &Fonts) -> Affine {
        let lean = if fonts.instance(self.font).fake_italic {
            SLANT
        } else {
            0.0
        };
        Affine([1.0, 0.0, lean, -1.0, self.subpixel(), 0.0])
    }

    pub(crate) fn is_blank(self) -> bool {
        self.glyph == crate::words::NO_GLYPH
    }

    fn size(self) -> f32 {
        f32::from_bits(self.size)
    }

    fn subpixel(self) -> f32 {
        f32::from(self.quarter_and_tone & 3) / 4.0
    }

    fn tone(self) -> Tone {
        Tone(self.quarter_and_tone >> 2)
    }

    fn plain(self) -> Self {
        Self {
            quarter_and_tone: 0,
            ..self
        }
    }
}

// One write in place of four, for it runs once per glyph drawn.
impl Hash for GlyphKey {
    fn hash<H: Hasher>(&self, state: &mut H) {
        let glyph = u64::from(self.font) << 16 | u64::from(self.glyph);
        let size = u64::from(self.size) << 32;
        state.write_u64((glyph | size) ^ u64::from(self.quarter_and_tone) << 30);
    }
}

#[derive(Clone, Copy)]
pub(crate) struct CachedGlyph {
    pixels: GlyphPixels,
    pub left: i32,
    pub top: i32,
    pub size: [u16; 2],
}

#[derive(Clone, Copy)]
enum GlyphPixels {
    Mask([u16; 4]),
    Color { image: ImageId, texels: [u16; 2] },
}

impl CachedGlyph {
    pub(crate) fn ink(&self, color: Rgba) -> Ink {
        match self.pixels {
            GlyphPixels::Mask([x, y, width, height]) => {
                Ink::Mask(GlyphStyle::new(x, y, width, height, color))
            }
            GlyphPixels::Color {
                image,
                texels: [width, height],
            } => Ink::Color(ImageStyle::new(image.slot(), [0, 0, width, height])),
        }
    }
}

pub(crate) struct AtlasFull(pub [u32; 2]);

pub(crate) struct GlyphCache {
    rasterizer: Rasterizer,
    coverage: Vec<u8>,
    known: FxHashMap<GlyphKey, Option<CachedGlyph>>,
    pub decode: Option<PictureDecoder>,
    pub tones: Option<Tones>,
    color_bytes: usize,
    color_budget: usize,
}

impl GlyphCache {
    pub(crate) fn new() -> Self {
        Self {
            rasterizer: Rasterizer::default(),
            coverage: Vec::new(),
            known: FxHashMap::default(),
            decode: None,
            tones: None,
            color_bytes: 0,
            color_budget: COLOR_BUDGET,
        }
    }

    pub(crate) fn clear(&mut self) {
        self.known.clear();
        self.color_bytes = 0;
    }

    pub(crate) fn find(&self, key: &GlyphKey) -> Option<&Option<CachedGlyph>> {
        self.known.get(key)
    }

    pub(crate) fn tone_of(&self, color: Rgba) -> Tone {
        let tones = self.tones.as_ref();
        tones.map_or(Tone::default(), |_| Tone::of(color))
    }

    #[inline(never)]
    pub(crate) fn rasterize(
        &mut self,
        fonts: &Fonts,
        key: GlyphKey,
        scene: &mut Scene,
    ) -> Result<Option<CachedGlyph>, AtlasFull> {
        if fonts.instance(key.font).colors != ColorFormat::None
            && let Some(cached) = self.color_glyph(fonts, key, &mut scene.images)
        {
            self.known.insert(key, Some(cached));
            return Ok(Some(cached));
        }
        if fonts.is_icon_font(key.font) {
            return self.icon(fonts, key, &mut scene.atlas);
        }
        let map = key.upright(fonts);
        fonts.draw_glyph(key.font, key.glyph, key.size(), map, &mut self.rasterizer);
        let mut mask = self.rasterizer.mask(Atlas::LARGEST);
        if let (Some(mask), Some(tones)) = (&mut mask, &mut self.tones) {
            mask.texels = tones.weigh(key.tone(), mask.texels, &mut self.coverage);
        }
        let cached = store_mask(mask, &mut scene.atlas)?;
        self.known.insert(key, cached);
        Ok(cached)
    }

    fn icon(
        &mut self,
        fonts: &Fonts,
        key: GlyphKey,
        atlas: &mut Atlas,
    ) -> Result<Option<CachedGlyph>, AtlasFull> {
        let plain = key.plain();
        let cached = if let Some(known) = self.find(&plain) {
            *known
        } else {
            let of_system = (fonts.platform.draw_symbol, &mut self.coverage);
            let (icons, drawn) = (&fonts.icons, &mut self.rasterizer);
            store_mask(icons.cover(key.glyph, key.size(), drawn, of_system), atlas)?
        };
        self.known.insert(plain, cached);
        self.known.insert(key, cached);
        Ok(cached)
    }

    pub(crate) fn solid_region(
        &mut self,
        thick: u16,
        scene: &mut Scene,
    ) -> Result<[u16; 4], AtlasFull> {
        let key = GlyphKey {
            font: u16::MAX,
            glyph: thick,
            size: 0,
            quarter_and_tone: 0,
        };
        if let Some(Some(cached)) = self.known.get(&key)
            && let GlyphPixels::Mask(region) = cached.pixels
        {
            return Ok(region);
        }
        let texels = vec![255; usize::from(SOLID_WIDTH) * usize::from(thick)];
        let mask = Mask {
            left: 0,
            top: 0,
            width: u32::from(SOLID_WIDTH),
            height: u32::from(thick),
            texels: &texels,
        };
        let cached = store_mask(Some(mask), &mut scene.atlas)?;
        self.known.insert(key, cached);
        Ok(cached.map_or([0; 4], |cached| match cached.pixels {
            GlyphPixels::Mask(region) => region,
            GlyphPixels::Color { .. } => [0; 4],
        }))
    }

    fn color_glyph(
        &mut self,
        fonts: &Fonts,
        key: GlyphKey,
        images: &mut Images,
    ) -> Option<CachedGlyph> {
        let plain = key.plain();
        if let Some(Some(cached)) = self.known.get(&plain)
            && let GlyphPixels::Color { .. } = cached.pixels
        {
            return Some(*cached);
        }
        let font = fonts.instance(key.font);
        let cached = match font.colors {
            ColorFormat::None => None,
            ColorFormat::Layers => paint_layers(font, key, images),
            ColorFormat::Bitmaps => {
                let read =
                    (self.decode).and_then(|decode| decode_bitmap(decode, font, key, images));
                read.or_else(|| {
                    let (image, place) =
                        fonts.platform.paint?(&font.source, key.glyph, key.size())?;
                    store_image(image, place, None, images)
                })
            }
        };
        let cached = cached?;
        if let GlyphPixels::Color { image, .. } = cached.pixels {
            self.color_bytes += images.get(image).map_or(0, Image::byte_len);
        }
        self.known.insert(plain, Some(cached));
        Some(cached)
    }

    pub(crate) fn move_regions(&mut self, moves: &RegionMoves) {
        self.known.retain(|_, cached| match cached {
            Some(CachedGlyph {
                pixels: GlyphPixels::Mask(region),
                ..
            }) => match moves.get(*region) {
                Some(moved) => {
                    *region = moved;
                    true
                }
                None => false,
            },
            Some(_) => true,
            None => false,
        });
    }

    pub(crate) fn free_unused_colors(&mut self, scene: &mut Scene) {
        if self.color_bytes <= self.color_budget {
            return;
        }
        let shown: FxHashSet<u32> = scene
            .layers()
            .iter()
            .flat_map(|layer| layer.pictures.rects().iter().zip(layer.pictures.styles()))
            .filter(|(rect, _)| rect.w > 0.0)
            .map(|(_, style)| style.image())
            .collect();
        self.known.retain(|_, cached| match cached {
            Some(CachedGlyph {
                pixels: GlyphPixels::Color { image, .. },
                ..
            }) if !shown.contains(&image.slot()) => {
                if let Some(gone) = scene.images.remove(*image) {
                    self.color_bytes -= gone.byte_len();
                }
                false
            }
            _ => true,
        });
        self.color_budget = COLOR_BUDGET.max(2 * self.color_bytes);
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.known.len()
    }

    #[cfg(test)]
    pub(crate) fn color_bytes(&self) -> usize {
        self.color_bytes
    }
}

fn store_mask(mask: Option<Mask<'_>>, atlas: &mut Atlas) -> Result<Option<CachedGlyph>, AtlasFull> {
    let Some(mask) = mask else {
        return Ok(None);
    };
    let region = atlas
        .allocate(mask.width, mask.height)
        .ok_or(AtlasFull([mask.width, mask.height]))?;
    atlas.write(region, mask.texels);
    let [.., width, height] = region;
    Ok(Some(CachedGlyph {
        pixels: GlyphPixels::Mask(region),
        left: mask.left,
        top: -mask.top,
        size: [width, height],
    }))
}

fn paint_layers(font: &FontInstance, key: GlyphKey, images: &mut Images) -> Option<CachedGlyph> {
    let glyph = color::paint(&font.font, key.glyph, key.size())?;
    let image = Image::new(glyph.width, glyph.height, glyph.texels)?;
    store_image(image, [glyph.left, glyph.top], None, images)
}

fn decode_bitmap(
    decode: PictureDecoder,
    font: &FontInstance,
    key: GlyphKey,
    images: &mut Images,
) -> Option<CachedGlyph> {
    let picture = bitmap::find(&font.font, key.glyph, key.size())?;
    let size = [picture.width, picture.height];
    let image = decode(picture.png, size.map(u32::from))?;
    store_image(image, [picture.left, picture.top], Some(size), images)
}

fn store_image(
    image: Image,
    [left, top]: [i32; 2],
    size: Option<[u16; 2]>,
    images: &mut Images,
) -> Option<CachedGlyph> {
    let texels = [
        u16::try_from(image.width()).ok()?,
        u16::try_from(image.height()).ok()?,
    ];
    let image = images.insert(image);
    Some(CachedGlyph {
        pixels: GlyphPixels::Color { image, texels },
        left,
        top,
        size: size.unwrap_or(texels),
    })
}
