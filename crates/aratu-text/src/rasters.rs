//! Glyphs drawn once: masks in the scene's atlas, and color ones among its images.

use aratu_scene::{
    Atlas, GlyphStyle, Image, ImageId, ImageStyle, Images, RegionMoves, Rgba, Scene,
};
use aratu_vector::{Affine, Mask, Rasterizer};
use rustc_hash::{FxHashMap, FxHashSet};

use crate::fonts::{Colors, Cut, Fonts};
use crate::words::Glyph;
use crate::{Ink, PictureDecoder, bitmap, color};

/// How much a face that has no italic is leaned: the tangent of 14 degrees.
const LEAN: f32 = 0.249_328;
/// Pixels per point from which glyphs sit on half pixels, not quarters: phones of 400 dpi and up.
const DENSE: f32 = 2.5;
/// How wide the pieces are that lines under and through letters are made of, in pixels.
const BAR: u16 = 64;
/// Bytes of color glyphs under which none is dropped.
const COLOR_BUDGET: usize = 4 << 20;

/// What a glyph is known by once drawn: its cut, its size, and how far right of a pixel it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct GlyphKey {
    cut: u16,
    glyph: u16,
    size: u32,
    quarters: u8,
}

impl GlyphKey {
    /// The key of a glyph so many pixels large and across, and the pixel it is drawn from.
    pub(crate) fn at(glyph: &Glyph, size: f32, x: f32, scale: f32) -> (Self, i32) {
        let quarters = match scale >= DENSE {
            true => (x * 2.0).round() as i32 * 2,
            false => (x * 4.0).round() as i32,
        };
        let key = Self {
            cut: glyph.cut,
            glyph: glyph.id,
            size: size.to_bits(),
            quarters: quarters.rem_euclid(4) as u8,
        };
        (key, quarters.div_euclid(4))
    }

    fn size(self) -> f32 {
        f32::from_bits(self.size)
    }
}

/// A glyph once drawn, and the box it goes in: right of the pen, up from it, and its size.
#[derive(Clone, Copy)]
pub(crate) struct Raster {
    pixels: Pixels,
    pub left: i32,
    pub top: i32,
    pub size: [u16; 2],
}

/// Texels in the atlas, or an image of its own, which the box may be larger than.
#[derive(Clone, Copy)]
enum Pixels {
    Mask([u16; 4]),
    Color { image: ImageId, texels: [u16; 2] },
}

impl Raster {
    pub(crate) fn ink(&self, color: Rgba) -> Ink {
        match self.pixels {
            Pixels::Mask([x, y, width, height]) => {
                Ink::Mask(GlyphStyle::new(x, y, width, height, color))
            }
            Pixels::Color {
                image,
                texels: [width, height],
            } => Ink::Color(ImageStyle::new(image.slot(), [0, 0, width, height])),
        }
    }
}

/// The size of a glyph the atlas had no room for.
pub(crate) struct AtlasFull(pub [u32; 2]);

/// Glyphs already in the atlas or among the scene's images; `None` for one that draws nothing.
pub(crate) struct Rasters {
    rasterizer: Rasterizer,
    known: FxHashMap<GlyphKey, Option<Raster>>,
    pub decode: Option<PictureDecoder>,
    color_bytes: usize,
    color_budget: usize,
}

impl Rasters {
    pub(crate) fn new() -> Self {
        Self {
            rasterizer: Rasterizer::default(),
            known: FxHashMap::default(),
            decode: None,
            color_bytes: 0,
            color_budget: COLOR_BUDGET,
        }
    }

    pub(crate) fn has(&self, key: &GlyphKey) -> bool {
        self.known.contains_key(key)
    }

    /// The box and the texels of a glyph, which is drawn the first time it is asked for.
    #[inline(always)]
    pub(crate) fn get(
        &mut self,
        fonts: &Fonts,
        key: GlyphKey,
        scene: &mut Scene,
    ) -> Result<Option<Raster>, AtlasFull> {
        match self.known.get(&key) {
            Some(known) => Ok(*known),
            None => self.draw(fonts, key, scene),
        }
    }

    /// Draws a glyph no text had yet.
    #[inline(never)]
    fn draw(
        &mut self,
        fonts: &Fonts,
        key: GlyphKey,
        scene: &mut Scene,
    ) -> Result<Option<Raster>, AtlasFull> {
        if fonts.cut(key.cut).colors != Colors::None
            && let Some(raster) = self.colored(fonts, key, &mut scene.images)
        {
            self.known.insert(key, Some(raster));
            return Ok(Some(raster));
        }
        if fonts.is_of_icons(key.cut) && key.quarters != 0 {
            let on_pixel = GlyphKey { quarters: 0, ..key };
            let raster = self.get(fonts, on_pixel, scene)?;
            self.known.insert(key, raster);
            return Ok(raster);
        }
        let lean = if fonts.cut(key.cut).leans { LEAN } else { 0.0 };
        let across = f32::from(key.quarters) / 4.0;
        let map = Affine([1.0, 0.0, lean, -1.0, across, 0.0]);
        fonts.draw(key.cut, key.glyph, key.size(), map, &mut self.rasterizer);
        let raster = masked(self.rasterizer.mask(Atlas::LARGEST), &mut scene.atlas)?;
        self.known.insert(key, raster);
        Ok(raster)
    }

    /// A region that is all covered, so many pixels thick, to draw lines with parts of.
    pub(crate) fn bar(&mut self, thick: u16, scene: &mut Scene) -> Result<[u16; 4], AtlasFull> {
        let key = GlyphKey {
            cut: u16::MAX,
            glyph: thick,
            size: 0,
            quarters: 0,
        };
        if let Some(Some(raster)) = self.known.get(&key)
            && let Pixels::Mask(region) = raster.pixels
        {
            return Ok(region);
        }
        let texels = vec![255; usize::from(BAR) * usize::from(thick)];
        let mask = Mask {
            left: 0,
            top: 0,
            width: u32::from(BAR),
            height: u32::from(thick),
            texels: &texels,
        };
        let raster = masked(Some(mask), &mut scene.atlas)?;
        self.known.insert(key, raster);
        Ok(raster.map_or([0; 4], |raster| match raster.pixels {
            Pixels::Mask(region) => region,
            Pixels::Color { .. } => [0; 4],
        }))
    }

    /// The picture of a color glyph, the same wherever it is on a pixel.
    fn colored(&mut self, fonts: &Fonts, key: GlyphKey, images: &mut Images) -> Option<Raster> {
        let on_pixel = GlyphKey { quarters: 0, ..key };
        if let Some(Some(raster)) = self.known.get(&on_pixel)
            && let Pixels::Color { .. } = raster.pixels
        {
            return Some(*raster);
        }
        let cut = fonts.cut(key.cut);
        let raster = match cut.colors {
            Colors::None => None,
            Colors::Layers => painted(cut, key, images),
            Colors::Pictures => {
                let read = (self.decode).and_then(|decode| pictured(decode, cut, key, images));
                read.or_else(|| {
                    let (image, place) = fonts.platform.paint?(&cut.source, key.glyph, key.size())?;
                    colored(image, place, None, images)
                })
            }
        };
        let raster = raster?;
        if let Pixels::Color { image, .. } = raster.pixels {
            self.color_bytes += images.get(image).map_or(0, |image| image.pixels().len());
        }
        self.known.insert(on_pixel, Some(raster));
        Some(raster)
    }

    /// Takes the masks to where the atlas moved them, and forgets the ones it dropped.
    pub(crate) fn follow(&mut self, moves: &RegionMoves) {
        self.known.retain(|_, raster| match raster {
            Some(Raster {
                pixels: Pixels::Mask(region),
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

    /// Drops the color glyphs no layer shows once there are twice as many as the last time.
    pub(crate) fn sweep_colors(&mut self, scene: &mut Scene) {
        if self.color_bytes <= self.color_budget {
            return;
        }
        let shown: FxHashSet<u32> = scene
            .layers()
            .iter()
            .flat_map(|layer| layer.pictures.rects().iter().zip(layer.pictures.styles()))
            .filter(|(rect, _)| rect.w > 0.0)
            .map(|(_, style)| style.image)
            .collect();
        self.known.retain(|_, raster| match raster {
            Some(Raster {
                pixels: Pixels::Color { image, .. },
                ..
            }) if !shown.contains(&image.slot()) => {
                if let Some(gone) = scene.images.remove(*image) {
                    self.color_bytes -= gone.pixels().len();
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

/// Puts what a glyph covers in the atlas; `None` when that is nothing, or more than fits in one.
fn masked(mask: Option<Mask<'_>>, atlas: &mut Atlas) -> Result<Option<Raster>, AtlasFull> {
    let Some(mask) = mask else {
        return Ok(None);
    };
    let region = atlas
        .allocate(mask.width, mask.height)
        .ok_or(AtlasFull([mask.width, mask.height]))?;
    atlas.write(region, mask.texels);
    let [.., width, height] = region;
    Ok(Some(Raster {
        pixels: Pixels::Mask(region),
        left: mask.left,
        top: -mask.top,
        size: [width, height],
    }))
}

/// Paints a color glyph from the layers its font keeps.
fn painted(cut: &Cut, key: GlyphKey, images: &mut Images) -> Option<Raster> {
    let glyph = color::paint(&cut.font, key.glyph, key.size())?;
    let image = Image::new(glyph.width, glyph.height, glyph.texels)?;
    colored(image, [glyph.left, glyph.top], None, images)
}

/// Decodes the picture a font keeps of a color glyph, nearest to its size.
fn pictured(
    decode: PictureDecoder,
    cut: &Cut,
    key: GlyphKey,
    images: &mut Images,
) -> Option<Raster> {
    let picture = bitmap::find(&cut.font, key.glyph, key.size())?;
    let size = [picture.width, picture.height];
    let image = decode(picture.png, size.map(u32::from))?;
    colored(image, [picture.left, picture.top], Some(size), images)
}

/// Puts a color glyph among the scene's images, in a box of its size unless another is told.
fn colored(
    image: Image,
    [left, top]: [i32; 2],
    size: Option<[u16; 2]>,
    images: &mut Images,
) -> Option<Raster> {
    let texels = [
        u16::try_from(image.width()).ok()?,
        u16::try_from(image.height()).ok()?,
    ];
    let image = images.insert(image);
    Some(Raster {
        pixels: Pixels::Color { image, texels },
        left,
        top,
        size: size.unwrap_or(texels),
    })
}
