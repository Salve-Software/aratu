//! Text: shapes the lines and rasterizes each glyph once into the scene's atlas.

mod bitmap;
mod breaks;
mod color;
mod lines;
mod optical;
mod raster;
mod words;

use aratu_scene::{
    Atlas, GlyphStyle, Image, ImageId, ImageStyle, Images, Moves, Rect, Rgba, Room, Scene,
};
use std::ops::Range;
use std::path::{Path, PathBuf};

use cosmic_text::{
    Attrs, AttrsList, Buffer, CacheKey, CacheKeyFlags, Cursor, Ellipsize, EllipsizeHeightLimit,
    FeatureTag, FontFeatures, FontSystem, Metrics, Shaping, SubpixelBin, fontdb, harfrust,
};
use rustc_hash::{FxHashMap, FxHashSet};
use skrifa::instance::{Location, Size};
use skrifa::{FontRef, GlyphId, MetadataProvider, Tag};
use unicode_bidi::BidiClass;

use lines::{Across, Lines, Row};
use optical::Optical;
use raster::{Affine, Mask, Rasterizer};
use words::{Shaper, Words};

/// Where each system keeps its interface font.
const INTERFACE_FONTS: &[&str] = &[
    "/System/Library/Fonts/SFNS.ttf",
    "/System/Library/Fonts/CoreUI/SFUI.ttf",
    "/System/Library/Fonts/Core/SFUI.ttf",
    "/system/fonts/Roboto-Regular.ttf",
];

/// Stroke thickness from 100 to 900, as CSS and OpenType number it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Weight(pub u16);

impl Weight {
    pub const THIN: Self = Self(100);
    pub const LIGHT: Self = Self(300);
    pub const REGULAR: Self = Self(400);
    pub const MEDIUM: Self = Self(500);
    pub const SEMIBOLD: Self = Self(600);
    pub const BOLD: Self = Self(700);
    pub const HEAVY: Self = Self(800);
    pub const BLACK: Self = Self(900);
}

/// Where each line sits across the width of its paragraph, in the direction of the text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    Start,
    Center,
    End,
}

/// A place for a caret: before a byte, or after what is before it when a row broke right there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Position {
    pub byte: usize,
    pub upstream: bool,
}

impl From<usize> for Position {
    fn from(byte: usize) -> Self {
        Self {
            byte,
            upstream: false,
        }
    }
}

/// How a text looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextStyle {
    pub size: f32,
    pub line_height: f32,
    pub color: Rgba,
    pub weight: Weight,
    pub italic: bool,
    pub align: Align,
    pub max_lines: Option<u32>,
    pub letter_spacing: f32,
    pub tabular: bool,
}

impl TextStyle {
    pub fn new(size: f32, color: Rgba) -> Self {
        Self {
            size,
            line_height: (size * 1.25).round(),
            color,
            weight: Weight::REGULAR,
            italic: false,
            align: Align::Start,
            max_lines: None,
            letter_spacing: 0.0,
            tabular: false,
        }
    }

    /// What it puts after each letter, in ems.
    fn spread(&self) -> f32 {
        self.letter_spacing / self.size.max(f32::MIN_POSITIVE)
    }

    fn face(&self) -> FaceStyle {
        FaceStyle {
            weight: self.weight,
            italic: self.italic,
            apart: self.letter_spacing != 0.0,
            tabular: self.tabular,
        }
    }
}

/// What a style asks of a font: letters kept `apart` make no ligatures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FaceStyle {
    weight: Weight,
    italic: bool,
    apart: bool,
    tabular: bool,
}

/// What a font is asked as cosmic-text takes it, and the cut of the interface font for it.
struct FontStyle {
    asked: FaceStyle,
    cut: Option<u16>,
    features: Vec<harfrust::Feature>,
    attrs: Attrs<'static>,
    list: AttrsList,
}

/// What a glyph is known by once drawn: its font, size and place on the pixel, and its cut.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct GlyphKey {
    key: CacheKey,
    cut: Option<u16>,
}

/// The features of a font turned on or off for letters kept apart, and for digits of one width.
const APART: [(&[u8; 4], u32); 2] = [(b"liga", 0), (b"clig", 0)];
const TABULAR: [(&[u8; 4], u32); 1] = [(b"tnum", 1)];

impl FontStyle {
    fn new(asked: FaceStyle, cut: Option<u16>) -> Self {
        let slant = match asked.italic {
            true => fontdb::Style::Italic,
            false => fontdb::Style::Normal,
        };
        let apart = APART.iter().filter(|_| asked.apart);
        let turned: Vec<_> = apart
            .chain(TABULAR.iter().filter(|_| asked.tabular))
            .collect();
        let mut told = FontFeatures::new();
        for (tag, value) in &turned {
            told.set(FeatureTag::new(tag), *value);
        }
        let weight = fontdb::Weight(asked.weight.0);
        let attrs = Attrs::new().weight(weight).style(slant).font_features(told);
        let feature = |(tag, value): &(&[u8; 4], u32)| {
            harfrust::Feature::new(harfrust::Tag::new(tag), *value, ..)
        };
        Self {
            asked,
            cut,
            features: turned.into_iter().map(feature).collect(),
            list: AttrsList::new(&attrs),
            attrs,
        }
    }
}

/// What a glyph is drawn with: a mask tinted by the text's color, or a picture in its own colors.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ink {
    Mask(GlyphStyle),
    Color(ImageStyle),
}

/// A glyph of a text to draw: its row, and its rectangle from the text's corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Emitted {
    pub row: u32,
    pub rect: Rect,
    pub ink: Ink,
}

/// A glyph once drawn, and the box it goes in: right of the pen, up from it, and its size.
#[derive(Clone, Copy)]
struct Raster {
    pixels: Pixels,
    left: i32,
    top: i32,
    size: [u16; 2],
}

/// Texels in the atlas, or an image of its own, which the box may be larger than.
#[derive(Clone, Copy)]
enum Pixels {
    Mask([u16; 4]),
    Color { image: ImageId, texels: [u16; 2] },
}

impl Raster {
    fn ink(&self, color: Rgba) -> Ink {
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

/// Loads every font of the system; Android keeps its own in a folder fontdb does not look in.
fn load_system_fonts(db: &mut fontdb::Database) {
    db.load_system_fonts();
    if cfg!(target_os = "android") {
        db.load_fonts_dir("/system/fonts");
    }
}

/// The size of a glyph the atlas had no room for.
struct AtlasFull([u32; 2]);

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
fn painted(fonts: &mut FontSystem, key: CacheKey, images: &mut Images) -> Option<Raster> {
    let face = fonts.db().face(key.font_id)?.index;
    let font = fonts.get_font(key.font_id, key.font_weight)?;
    let size = f32::from_bits(key.font_size_bits);
    let glyph = color::paint(font.data(), face, key.glyph_id, size)?;
    let image = Image::new(glyph.width, glyph.height, glyph.texels)?;
    colored(image, [glyph.left, glyph.top], None, images)
}

/// Decodes the picture a font keeps of a color glyph, nearest to its size.
fn pictured(
    decode: PictureDecoder,
    fonts: &mut FontSystem,
    key: CacheKey,
    images: &mut Images,
) -> Option<Raster> {
    let face = fonts.db().face(key.font_id)?.index;
    let font = fonts.get_font(key.font_id, key.font_weight)?;
    let font = FontRef::from_index(font.data(), face).ok()?;
    let picture = bitmap::find(&font, key.glyph_id, f32::from_bits(key.font_size_bits))?;
    let size = [picture.width, picture.height];
    let image = decode(picture.png, size.map(u32::from))?;
    colored(image, [picture.left, picture.top], Some(size), images)
}

/// Draws a color glyph with the platform's rasterizer, from the file its font was loaded from.
fn drawn(
    draw: ColorRasterizer,
    fonts: &FontSystem,
    key: CacheKey,
    images: &mut Images,
) -> Option<Raster> {
    let face = fonts.db().face(key.font_id)?;
    let (fontdb::Source::File(file) | fontdb::Source::SharedFile(file, _)) = &face.source else {
        return None;
    };
    let size = f32::from_bits(key.font_size_bits);
    let (image, place) = draw(file, face.index, key.glyph_id, size)?;
    colored(image, place, None, images)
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

/// Bytes of color glyphs under which none is dropped.
const COLOR_BUDGET: usize = 4 << 20;

/// Glyphs already in the atlas or among the scene's images; `None` for one that draws nothing.
struct Rasters {
    rasterizer: Rasterizer,
    known: FxHashMap<GlyphKey, Option<Raster>>,
    places: FxHashMap<(fontdb::ID, fontdb::Weight), Location>,
    draw: Option<ColorRasterizer>,
    decode: Option<PictureDecoder>,
    colors: FxHashMap<fontdb::ID, Colors>,
    color_bytes: usize,
    color_budget: usize,
}

/// How a font keeps its color glyphs, if it has any.
#[derive(Clone, Copy, PartialEq)]
enum Colors {
    None,
    Layers,
    Pictures,
}

const LAYERS: Tag = Tag::new(b"COLR");
/// Tables of pictures or vector drawings, which the platform draws if it can.
const PICTURES: [Tag; 3] = [Tag::new(b"sbix"), Tag::new(b"CBDT"), Tag::new(b"SVG ")];
const WEIGHT: Tag = Tag::new(b"wght");
/// How much a face that has no italic is leaned: the tangent of 14 degrees, as cosmic-text does.
const LEAN: f32 = 0.249_328;

/// From an outline to pixels: leaning if it is to, off its pixel as told, and with rows down.
fn placed(key: CacheKey) -> Affine {
    let lean = match key.flags.contains(CacheKeyFlags::FAKE_ITALIC) {
        true => LEAN,
        false => 0.0,
    };
    let [x, y] = [key.x_bin, key.y_bin].map(|bin| bin.as_float());
    Affine([1.0, 0.0, lean, -1.0, x, -y])
}

impl Rasters {
    fn new() -> Self {
        Self {
            rasterizer: Rasterizer::default(),
            known: FxHashMap::default(),
            places: FxHashMap::default(),
            draw: None,
            decode: None,
            colors: FxHashMap::default(),
            color_bytes: 0,
            color_budget: COLOR_BUDGET,
        }
    }

    fn get(
        &mut self,
        fonts: &mut FontSystem,
        optical: Option<&Optical>,
        glyph: GlyphKey,
        scene: &mut Scene,
    ) -> Result<Option<Raster>, AtlasFull> {
        if let Some(known) = self.known.get(&glyph) {
            return Ok(*known);
        }
        let key = glyph.key;
        let size = f32::from_bits(key.font_size_bits);
        if let Some((optical, cut)) = optical.zip(glyph.cut) {
            let pen = self.rasterizer.begin(placed(key));
            optical.draw(cut, key.glyph_id, size, pen);
            return self.keep(glyph, &mut scene.atlas);
        }
        let upright = GlyphKey {
            key: CacheKey {
                x_bin: SubpixelBin::Zero,
                y_bin: SubpixelBin::Zero,
                ..key
            },
            cut: None,
        };
        if let Some(Some(raster)) = self.known.get(&upright)
            && matches!(raster.pixels, Pixels::Color { .. })
        {
            let raster = *raster;
            self.known.insert(glyph, Some(raster));
            return Ok(Some(raster));
        }
        let images = &mut scene.images;
        let color = match self.colors(fonts, key) {
            Colors::Layers => painted(fonts, key, images),
            Colors::Pictures => {
                let read = self
                    .decode
                    .and_then(|decode| pictured(decode, fonts, key, images));
                read.or_else(|| self.draw.and_then(|draw| drawn(draw, fonts, key, images)))
            }
            Colors::None => None,
        };
        if let Some(raster) = color {
            if let Pixels::Color { image, .. } = raster.pixels {
                self.color_bytes += images.get(image).map_or(0, |image| image.pixels().len());
            }
            self.known.insert(upright, Some(raster));
            self.known.insert(glyph, Some(raster));
            return Ok(Some(raster));
        }
        self.outline(fonts, key, size);
        self.keep(glyph, &mut scene.atlas)
    }

    /// Puts the outline drawn last in the atlas as a glyph.
    fn keep(&mut self, glyph: GlyphKey, atlas: &mut Atlas) -> Result<Option<Raster>, AtlasFull> {
        let raster = masked(self.rasterizer.mask(Atlas::LARGEST), atlas)?;
        self.known.insert(glyph, raster);
        Ok(raster)
    }

    /// Draws the outline of a glyph of any font, at its weight if the font has it on an axis.
    fn outline(&mut self, fonts: &mut FontSystem, key: CacheKey, size: f32) -> Option<()> {
        let pen = self.rasterizer.begin(placed(key));
        let face = fonts.db().face(key.font_id)?.index;
        let font = fonts.get_font(key.font_id, key.font_weight)?;
        let font = FontRef::from_index(font.data(), face).ok()?;
        let place = self.places.entry((key.font_id, key.font_weight));
        let weight = f32::from(key.font_weight.0);
        let place = place.or_insert_with(|| font.axes().location([(WEIGHT, weight)]));
        let (glyph, size) = (GlyphId::from(key.glyph_id), Size::new(size));
        raster::outline(&font, (&*place).into(), glyph, size, pen)
    }

    /// Takes the masks to where the atlas moved them, and forgets the ones it dropped.
    fn follow(&mut self, moves: &Moves) {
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
    fn sweep_colors(&mut self, scene: &mut Scene) {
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

    /// How the font of a glyph keeps colors, looked up once per font.
    fn colors(&mut self, fonts: &mut FontSystem, key: CacheKey) -> Colors {
        *self.colors.entry(key.font_id).or_insert_with(|| {
            let face = fonts.db().face(key.font_id).map_or(0, |face| face.index);
            let Some(font) = fonts.get_font(key.font_id, key.font_weight) else {
                return Colors::None;
            };
            let Ok(font) = FontRef::from_index(font.data(), face) else {
                return Colors::None;
            };
            let has = |tag: &Tag| font.table_data(*tag).is_some();
            match has(&LAYERS) {
                true => Colors::Layers,
                false if PICTURES.iter().any(has) => Colors::Pictures,
                false => Colors::None,
            }
        })
    }
}

/// The fonts loaded so far, the words already shaped and the glyphs already drawn.
pub struct TextSystem {
    fonts: FontSystem,
    optical: Option<Optical>,
    styles: Vec<FontStyle>,
    words: Words,
    rows: Vec<Row>,
    rasters: Rasters,
    every_font: bool,
    locate: Option<FontLocator>,
    located: Vec<PathBuf>,
}

/// Names the files of installed fonts for a text, as the platform's own fallback would.
pub type FontLocator = fn(&str) -> Vec<PathBuf>;

/// Draws a glyph from its font file, face, index and size, with its left and top from the pen.
pub type ColorRasterizer = fn(&Path, u32, u16, f32) -> Option<(Image, [i32; 2])>;

/// Decodes the PNG of a color glyph, no larger than it takes to show it so wide and so tall.
pub type PictureDecoder = fn(&[u8], [u32; 2]) -> Option<Image>;

impl Default for TextSystem {
    fn default() -> Self {
        Self::new()
    }
}

impl TextSystem {
    /// Reads only the interface font; the others wait for the first text it does not cover.
    pub fn new() -> Self {
        let mut db = fontdb::Database::new();
        for path in INTERFACE_FONTS {
            if db.is_empty() {
                let _ = db.load_font_file(path);
            }
        }
        let every_font = db.is_empty();
        if every_font {
            load_system_fonts(&mut db);
        }
        let mut fonts = font_system(db);
        let optical = match every_font {
            true => None,
            false => Optical::open(&mut fonts),
        };
        Self {
            fonts,
            optical,
            styles: Vec::new(),
            words: Words::default(),
            rows: Vec::new(),
            rasters: Rasters::new(),
            every_font,
            locate: None,
            located: Vec::new(),
        }
    }

    /// Draws with `draw` the color glyphs whose pictures the text system does not read.
    pub fn with_color_rasterizer(mut self, draw: ColorRasterizer) -> Self {
        self.rasters.draw = Some(draw);
        self
    }

    /// Shows the color glyphs a font keeps as PNG, which `decode` reads.
    pub fn with_picture_decoder(mut self, decode: PictureDecoder) -> Self {
        self.rasters.decode = Some(decode);
        self
    }

    /// For text the loaded fonts miss, loads the files `locate` names before every font.
    pub fn with_locator(mut self, locate: FontLocator) -> Self {
        self.locate = Some(locate);
        self
    }

    /// Shapes `text` with no width limit; the paragraph keeps the result to be reused.
    pub fn paragraph(&mut self, text: &str, style: TextStyle) -> Paragraph {
        let mut paragraph = Paragraph {
            style,
            width: None,
            layout: Layout::Lines(Lines::default()),
            change: Change::All,
        };
        self.shape(&mut paragraph, text);
        paragraph
    }

    /// Reuses a paragraph for a new label, with no width constraint from the previous layout.
    pub fn reset(&mut self, paragraph: &mut Paragraph, text: &str, style: TextStyle) {
        paragraph.style = style;
        paragraph.width = None;
        self.shape(paragraph, text);
    }

    /// Gives a paragraph whose text was `old` another; of a long one, lays out only what changed.
    pub fn set_text(&mut self, paragraph: &mut Paragraph, old: &str, text: &str) {
        if old.len() < LONG || !self.shape_change(paragraph, old, text) {
            self.shape(paragraph, text);
        }
    }

    /// Lays out the lines of a text that are not as in `old`; `false` when that is not enough.
    fn shape_change(&mut self, paragraph: &mut Paragraph, old: &str, text: &str) -> bool {
        let Layout::Lines(lines) = &mut paragraph.layout else {
            return false;
        };
        let number = self.style_of(paragraph.style);
        let shaper = &mut self.shaper(paragraph.style, number);
        let Some(change) = lines.refill(old, text, shaper) else {
            return false;
        };
        paragraph.change.join(change);
        self.wrap(paragraph);
        true
    }

    /// Lays out without a width limit, then wraps if the lines do not fit the paragraph's.
    fn shape(&mut self, paragraph: &mut Paragraph, text: &str) {
        if runs_left_to_right(text) {
            self.shape_lines(paragraph, text);
        } else {
            self.shape_buffer(paragraph, text);
        }
        paragraph.change = Change::All;
        self.wrap(paragraph);
    }

    fn style_of(&mut self, style: TextStyle) -> u16 {
        let asked = style.face();
        let optical = self.optical.as_mut();
        let cut = optical.and_then(|optical| optical.cut(asked.weight.0, style.size));
        let known = |style: &FontStyle| (style.asked, style.cut) == (asked, cut);
        let index = match self.styles.iter().position(known) {
            Some(index) => index,
            None => {
                self.styles.push(FontStyle::new(asked, cut));
                self.styles.len() - 1
            }
        };
        u16::try_from(index).expect("fewer than 65,536 font styles")
    }

    fn shaper(&mut self, style: TextStyle, number: u16) -> Shaper<'_> {
        let optical = self.optical.as_ref();
        let tracking = optical.map_or(0.0, |optical| optical.tracking(style.size));
        Shaper {
            fonts: &mut self.fonts,
            optical: self.optical.as_mut(),
            words: &mut self.words,
            style: &self.styles[usize::from(number)],
            number,
            size: style.size,
            tracking: tracking + style.spread(),
            space: None,
            misses: false,
        }
    }

    fn shape_lines(&mut self, paragraph: &mut Paragraph, text: &str) {
        let style = paragraph.style;
        let number = self.style_of(style);
        let lines = paragraph.layout.lines();
        let mut located = false;
        loop {
            let shaper = &mut self.shaper(style, number);
            lines.fill(text, style.size, style.max_lines, shaper);
            if self.every_font || !lines.misses_glyphs() {
                break;
            }
            self.widen(text, &mut located);
        }
    }

    fn shape_buffer(&mut self, paragraph: &mut Paragraph, text: &str) {
        let style = paragraph.style;
        let index = usize::from(self.style_of(style));
        let spacing = self.spacing(style.size, index) + style.spread();
        let metrics = Metrics::new(style.size, style.line_height);
        let shaped = paragraph.layout.shaped(&mut self.fonts, metrics);
        let buffer = &mut shaped.buffer;
        let align = match style.align {
            Align::Start => None,
            Align::Center => Some(cosmic_text::Align::Center),
            Align::End => Some(cosmic_text::Align::End),
        };
        buffer.set_ellipsize(match style.max_lines {
            Some(lines) => Ellipsize::End(EllipsizeHeightLimit::Lines(lines.max(1) as usize)),
            None => Ellipsize::None,
        });
        buffer.set_size(None, None);
        let attrs = self.styles[index].attrs.clone().letter_spacing(spacing);
        buffer.set_text(text, &attrs, Shaping::Advanced, align);
        buffer.shape_until_scroll(&mut self.fonts, false);
        let mut located = false;
        while !self.every_font && has_missing_glyph(buffer) {
            self.widen(text, &mut located);
            buffer.set_text(text, &attrs, Shaping::Advanced, align);
            buffer.shape_until_scroll(&mut self.fonts, false);
        }
        shaped.unwrapped_width = match style.align {
            Align::Start => unwrapped_width(buffer),
            Align::Center | Align::End => None,
        };
    }

    /// The space after each glyph, in ems, for cosmic-text to set a text as wide as this crate does.
    fn spacing(&mut self, size: f32, style: usize) -> f32 {
        let (optical, cut) = (self.optical.as_mut(), self.styles[style].cut);
        let cut = optical.zip(cut);
        cut.map_or(0.0, |(optical, cut)| {
            optical.widening(cut) + optical.tracking(size)
        })
    }

    /// Loads more fonts for a text: the ones the locator names, once, and then every font.
    fn widen(&mut self, text: &str, located: &mut bool) {
        if !std::mem::replace(located, true) && self.load_located(text) {
            return;
        }
        self.load_every_font();
    }

    /// The files of the fonts loaded so far.
    fn loaded_files(&self) -> Vec<PathBuf> {
        let faces = self.fonts.db().faces();
        let file = |face: &fontdb::FaceInfo| match &face.source {
            fontdb::Source::File(path) | fontdb::Source::SharedFile(path, _) => Some(path.clone()),
            fontdb::Source::Binary(_) => None,
        };
        faces.filter_map(file).collect()
    }

    /// Loads the fonts the locator names that are not loaded yet; `false` when there were none.
    fn load_located(&mut self, text: &str) -> bool {
        let Some(locate) = self.locate else {
            return false;
        };
        let loaded = self.loaded_files();
        let fresh: Vec<PathBuf> = locate(text)
            .into_iter()
            .filter(|file| !self.located.contains(file) && !loaded.contains(file))
            .collect();
        if fresh.is_empty() {
            return false;
        }
        let lean = std::mem::replace(&mut self.fonts, font_system(fontdb::Database::new()));
        let (_, mut db) = lean.into_locale_and_db();
        for file in &fresh {
            let _ = db.load_font_file(file);
        }
        self.located.extend(fresh);
        self.fonts = font_system(db);
        self.words.clear();
        true
    }

    fn load_every_font(&mut self) {
        let lean = std::mem::replace(&mut self.fonts, font_system(fontdb::Database::new()));
        let (_, mut db) = lean.into_locale_and_db();
        load_system_fonts(&mut db);
        self.fonts = font_system(db);
        self.words.clear();
        self.every_font = true;
    }

    /// Wraps the lines at `width`; lays out again only if the lines break differently there.
    pub fn set_width(&mut self, paragraph: &mut Paragraph, width: Option<f32>) {
        if paragraph.width != width {
            paragraph.width = width;
            self.wrap(paragraph);
        }
    }

    fn wrap(&mut self, paragraph: &mut Paragraph) {
        let width = paragraph.width;
        match &mut paragraph.layout {
            Layout::Lines(lines) => {
                if lines.wrap(width) {
                    paragraph.change = Change::All;
                }
            }
            Layout::Shaped(shaped) => {
                let fits = shaped
                    .unwrapped_width
                    .is_some_and(|unwrapped| width.is_none_or(|width| unwrapped <= width.max(0.0)));
                let limit = if fits { None } else { width };
                if shaped.buffer.size().0 != limit {
                    shaped.buffer.set_size(limit, None);
                    shaped.buffer.shape_until_scroll(&mut self.fonts, false);
                }
            }
        }
    }

    /// The width and height the paragraph would have in `width`; a new one is broken there at once.
    pub fn size_in(&mut self, paragraph: &mut Paragraph, width: Option<f32>) -> (f32, f32) {
        let is_new = paragraph.change == Change::All;
        if let Layout::Lines(lines) = &mut paragraph.layout
            && !is_new
        {
            let (width, rows) = lines.size_in(width, &mut self.rows);
            return (width, rows as f32 * paragraph.style.line_height);
        }
        self.set_width(paragraph, width);
        paragraph.extent()
    }

    /// How far from the top the first row's baseline would be in `width`.
    pub fn baseline_in(&mut self, paragraph: &mut Paragraph, width: Option<f32>) -> f32 {
        let style = paragraph.style;
        if let Layout::Shaped(_) = paragraph.layout {
            self.set_width(paragraph, width);
        }
        match &paragraph.layout {
            Layout::Lines(lines) => {
                let first = lines.first_extremes(width, &self.words, &mut self.rows);
                let extremes = first.unwrap_or_else(|| self.extremes_of(style));
                lines::baseline_in(style.line_height, extremes)
            }
            Layout::Shaped(shaped) => {
                let first = shaped.buffer.layout_runs().next();
                first.map_or(style.line_height, |run| run.line_y)
            }
        }
    }

    /// How far the font of a style goes above and below the baseline, for a text with no glyphs.
    fn extremes_of(&mut self, style: TextStyle) -> (f32, f32) {
        let number = self.style_of(style);
        let mut blank = Vec::new();
        self.shaper(style, number).append(" ", true, &mut blank);
        let face = blank.first().map(|glyph| self.words.face(glyph.face));
        face.map_or((0.0, 0.0), |face| {
            (style.size * face.ascent, style.size * face.descent)
        })
    }

    /// Puts in `out` a glyph per visible character of some rows, from the corner of the paragraph.
    pub fn emit(
        &mut self,
        paragraph: &Paragraph,
        rows: Range<usize>,
        scale: f32,
        scene: &mut Scene,
        out: &mut Vec<Emitted>,
    ) {
        self.rasters.sweep_colors(scene);
        loop {
            out.clear();
            let Err(AtlasFull(size)) = self.place(paragraph, rows.clone(), scale, scene, out)
            else {
                return;
            };
            let placed = out.iter().filter_map(|glyph| match glyph.ink {
                Ink::Mask(style) => Some(style.atlas),
                Ink::Color(_) => None,
            });
            match scene.make_room(size, placed) {
                Some(Room::Grown) => {}
                Some(Room::Packed(moves)) => self.rasters.follow(&moves),
                None => return,
            }
        }
    }

    /// Places the glyphs of some rows; past one the atlas has no room for, only known ones.
    fn place(
        &mut self,
        paragraph: &Paragraph,
        rows: Range<usize>,
        scale: f32,
        scene: &mut Scene,
        out: &mut Vec<Emitted>,
    ) -> Result<(), AtlasFull> {
        let color = paragraph.style.color;
        let Self {
            fonts,
            optical,
            words,
            rasters,
            ..
        } = self;
        let mut full = Ok(());
        let mut place = |row: usize, baseline: i32, key: GlyphKey, left: i32, down: i32| {
            if full.is_err() && !rasters.known.contains_key(&key) {
                return;
            }
            match rasters.get(fonts, optical.as_ref(), key, scene) {
                Ok(Some(raster)) => {
                    let [width, height] = raster.size;
                    let rect = Rect::new(
                        (left + raster.left) as f32 / scale,
                        (baseline + down - raster.top) as f32 / scale,
                        f32::from(width) / scale,
                        f32::from(height) / scale,
                    );
                    out.push(Emitted {
                        row: row as u32,
                        rect,
                        ink: raster.ink(color),
                    });
                }
                Ok(None) => {}
                Err(no_room) => full = Err(no_room),
            }
        };
        match &paragraph.layout {
            Layout::Lines(lines) => {
                let style = &paragraph.style;
                lines.place(
                    rows,
                    paragraph.across(),
                    style.line_height,
                    scale,
                    words,
                    place,
                );
            }
            Layout::Shaped(shaped) => {
                let runs = shaped.buffer.layout_runs().enumerate();
                for (row, run) in runs.skip(rows.start).take(rows.len()) {
                    let baseline = (run.line_y * scale).round() as i32;
                    for glyph in run.glyphs {
                        let x = (glyph.x + glyph.font_size * glyph.x_offset) * scale;
                        let physical = glyph.physical((snapped(x, scale) - x, 0.0), scale);
                        let key = GlyphKey {
                            key: physical.cache_key,
                            cut: None,
                        };
                        place(row, baseline, key, physical.x, physical.y);
                    }
                }
            }
        }
        full
    }

    /// Width and height the text takes up, wrapping lines at `max_width` when given.
    pub fn measure(&mut self, text: &str, style: TextStyle, max_width: Option<f32>) -> (f32, f32) {
        let mut paragraph = self.paragraph(text, style);
        self.set_width(&mut paragraph, max_width);
        paragraph.extent()
    }
}

/// Bytes of a text from which finding what changed in it costs less than laying out all of it.
const LONG: usize = 512;
/// Pixels per point from which glyphs sit on half pixels, not quarters: phones of 400 dpi and up.
const DENSE: f32 = 2.5;

/// Where across the display a glyph is drawn: a dense one takes fewer offsets of each.
fn snapped(x: f32, scale: f32) -> f32 {
    match scale >= DENSE {
        true => (x * 2.0).round() / 2.0,
        false => x,
    }
}

fn font_system(mut db: fontdb::Database) -> FontSystem {
    let family = db
        .faces()
        .next()
        .and_then(|face| face.families.first())
        .map(|family| family.0.clone());
    if let Some(family) = family {
        db.set_sans_serif_family(family);
    }
    let locale = sys_locale::get_locale().unwrap_or_else(|| String::from("en-US"));
    FontSystem::new_with_locale_and_db(locale, db)
}

/// Whether no character runs right to left or controls the direction, and none is a tab.
fn runs_left_to_right(text: &str) -> bool {
    let may_control = |byte: u8| (byte < b' ') & (byte != b'\n') & (byte != b'\r');
    let may_not = |byte: u8| may_control(byte) | (byte == 0xc2) | (byte >= 0xd6);
    let any = |bytes: &[u8]| bytes.iter().fold(false, |any, byte| any | may_not(*byte));
    if !text.as_bytes().chunks(32).any(any) {
        return true;
    }
    text.chars().all(|c| match c {
        '\n' | '\r' => true,
        '\t' | '\u{0b}' | '\u{1c}'..='\u{1f}' => false,
        ' '..='~' => true,
        c => !matches!(
            unicode_bidi::bidi_class(c),
            BidiClass::R
                | BidiClass::AL
                | BidiClass::AN
                | BidiClass::B
                | BidiClass::S
                | BidiClass::LRE
                | BidiClass::LRO
                | BidiClass::RLE
                | BidiClass::RLO
                | BidiClass::PDF
                | BidiClass::LRI
                | BidiClass::RLI
                | BidiClass::FSI
                | BidiClass::PDI
        ),
    })
}

/// The widest line when all of them run left to right, whose glyphs stay put at any width.
fn unwrapped_width(buffer: &Buffer) -> Option<f32> {
    buffer.layout_runs().try_fold(0.0_f32, |widest, run| {
        (!run.rtl).then_some(widest.max(run.line_w))
    })
}

fn has_missing_glyph(buffer: &Buffer) -> bool {
    buffer
        .layout_runs()
        .any(|run| run.glyphs.iter().any(|glyph| glyph.glyph_id == 0))
}

/// A paragraph laid out by cosmic-text, with its widest line when all of them run left to right.
struct Shaped {
    buffer: Buffer,
    unwrapped_width: Option<f32>,
}

impl Shaped {
    /// The line of the text a byte is in and where in it, as cosmic-text counts them.
    fn cursor(text: &str, byte: usize) -> Cursor {
        let starts = line_starts(text).enumerate();
        let line = starts.take_while(|(_, start)| *start <= byte).last();
        let (line, start) = line.unwrap_or((0, 0));
        Cursor::new(line, byte - start)
    }

    fn caret(&self, text: &str, at: Position) -> Option<[f32; 3]> {
        let Cursor { line, index, .. } = Self::cursor(text, at.byte);
        let mut end = None;
        for run in self.buffer.layout_runs().filter(|run| run.line_i == line) {
            for glyph in run.glyphs {
                let rtl = glyph.level.is_rtl();
                if glyph.start >= index {
                    let x = if rtl { glyph.x + glyph.w } else { glyph.x };
                    return Some([x, run.line_top, run.line_height]);
                }
                let x = if rtl { glyph.x } else { glyph.x + glyph.w };
                end = Some([x, run.line_top, run.line_height]);
            }
            if run.glyphs.is_empty() {
                end = Some([0.0, run.line_top, run.line_height]);
            }
        }
        end
    }

    fn position_at(&self, text: &str, x: f32, y: f32) -> Position {
        let hit = self.buffer.hit(x, y).unwrap_or_default();
        let start = line_starts(text).nth(hit.line).unwrap_or(0);
        (start + hit.index).into()
    }

    fn highlight(&self, text: &str, range: Range<usize>, mut each: impl FnMut(Rect)) {
        let [start, end] = [range.start, range.end].map(|byte| Self::cursor(text, byte));
        for run in self.buffer.layout_runs() {
            for (x, width) in run.highlight(start, end) {
                each(Rect::new(x, run.line_top, width, run.line_height));
            }
        }
    }
}

/// The byte each line of a text starts at.
fn line_starts(text: &str) -> impl Iterator<Item = usize> + '_ {
    let after = text.match_indices('\n').map(|(at, _)| at + 1);
    std::iter::once(0).chain(after)
}

/// Left-to-right text is laid out from cached words, and any other by cosmic-text.
enum Layout {
    Lines(Lines),
    Shaped(Box<Shaped>),
}

impl Layout {
    fn lines(&mut self) -> &mut Lines {
        if let Self::Shaped(_) = self {
            *self = Self::Lines(Lines::default());
        }
        match self {
            Self::Lines(lines) => lines,
            Self::Shaped(_) => unreachable!("replaced above"),
        }
    }

    fn shaped(&mut self, fonts: &mut FontSystem, metrics: Metrics) -> &mut Shaped {
        match self {
            Self::Shaped(shaped) => shaped.buffer.set_metrics(metrics),
            Self::Lines(_) => {
                *self = Self::Shaped(Box::new(Shaped {
                    buffer: Buffer::new(fonts, metrics),
                    unwrapped_width: None,
                }));
            }
        }
        match self {
            Self::Shaped(shaped) => shaped,
            Self::Lines(_) => unreachable!("replaced above"),
        }
    }
}

/// An already shaped text, which keeps the lines to measure and emit without shaping again.
pub struct Paragraph {
    style: TextStyle,
    width: Option<f32>,
    layout: Layout,
    change: Change,
}

/// What in a paragraph is not where it was, or not as it was: some of its rows, or all of them.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Change {
    #[default]
    None,
    Rows(Range<usize>),
    All,
}

impl Change {
    /// Has this change also be another that came after it.
    fn join(&mut self, next: Self) {
        *self = match (std::mem::take(self), next) {
            (Self::None, change) | (change, Self::None) => change,
            (Self::Rows(rows), Self::Rows(more)) => {
                Self::Rows(rows.start.min(more.start)..rows.end.max(more.end))
            }
            _ => Self::All,
        };
    }
}

impl Paragraph {
    /// What changed in its rows since this was last asked, but for a new width to place them in.
    pub fn take_change(&mut self) -> Change {
        std::mem::take(&mut self.change)
    }

    /// The width its rows are placed across, when that is not just from its start.
    pub fn placed_across(&self) -> Option<f32> {
        let from_start =
            matches!(self.layout, Layout::Lines(_)) && self.style.align == Align::Start;
        self.width.filter(|_| !from_start)
    }

    fn across(&self) -> Across {
        Across {
            align: self.style.align,
            width: self.width,
        }
    }

    /// The size of its font, in points.
    pub fn size(&self) -> f32 {
        self.style.size
    }

    /// How it looks.
    pub fn style(&self) -> TextStyle {
        self.style
    }

    /// How tall each of its rows is, in points.
    pub fn line_height(&self) -> f32 {
        self.style.line_height
    }

    /// How many rows it was broken into.
    pub fn rows(&self) -> usize {
        match &self.layout {
            Layout::Lines(lines) => lines.rows(),
            Layout::Shaped(shaped) => shaped.buffer.layout_runs().count(),
        }
    }

    pub fn color(&self) -> Rgba {
        self.style.color
    }

    /// Applies to the glyphs emitted from now on; those already in the scene do not change.
    pub fn set_color(&mut self, color: Rgba) {
        self.style.color = color;
    }

    /// The x, top and height of a caret at a place in the paragraph's `text`.
    pub fn caret(&self, text: &str, at: Position) -> [f32; 3] {
        let height = self.style.line_height;
        match &self.layout {
            Layout::Lines(lines) => {
                let (row, x) = lines.caret(text, at, self.across());
                [x, row as f32 * height, height]
            }
            Layout::Shaped(shaped) => shaped.caret(text, at).unwrap_or([0.0, 0.0, height]),
        }
    }

    /// The place in the paragraph's `text` nearest to a point, for a caret put there.
    pub fn position_at(&self, text: &str, x: f32, y: f32) -> Position {
        match &self.layout {
            Layout::Lines(lines) => {
                let row = (y / self.style.line_height).max(0.0) as usize;
                lines.position_at(text, row, x, self.across())
            }
            Layout::Shaped(shaped) => shaped.position_at(text, x, y),
        }
    }

    /// Calls `each` with a rectangle for each row that has some of a range of the `text`.
    pub fn highlight(&self, text: &str, range: Range<usize>, mut each: impl FnMut(Rect)) {
        match &self.layout {
            Layout::Lines(lines) => {
                let height = self.style.line_height;
                lines.highlight(text, range, self.across(), |row, from, to| {
                    each(Rect::new(from, row as f32 * height, to - from, height));
                });
            }
            Layout::Shaped(shaped) => shaped.highlight(text, range, each),
        }
    }

    /// The narrowest the paragraph gets without breaking a word: its widest word.
    pub fn min_width(&self) -> f32 {
        match &self.layout {
            Layout::Lines(lines) => lines.widest_word(),
            Layout::Shaped(shaped) => shaped
                .buffer
                .lines
                .iter()
                .filter_map(|line| line.shape_opt())
                .flat_map(|shape| &shape.spans)
                .flat_map(|span| &span.words)
                .filter(|word| !word.blank)
                .map(|word| word.width(self.style.size))
                .fold(0.0, f32::max),
        }
    }

    pub fn extent(&self) -> (f32, f32) {
        match &self.layout {
            Layout::Lines(lines) => (lines.width(), lines.rows() as f32 * self.style.line_height),
            Layout::Shaped(shaped) => shaped
                .buffer
                .layout_runs()
                .fold((0.0, 0.0), |(width, _), run| {
                    (f32::max(width, run.line_w), run.line_top + run.line_height)
                }),
        }
    }
}

#[cfg(test)]
mod tests {
    use unicode_segmentation::UnicodeSegmentation;

    use super::*;
    use aratu_scene::LayerId;

    fn mask(ink: Ink) -> GlyphStyle {
        match ink {
            Ink::Mask(glyph) => glyph,
            Ink::Color(_) => panic!("a color glyph"),
        }
    }

    const STYLE: TextStyle = TextStyle {
        size: 16.0,
        line_height: 20.0,
        color: Rgba::BLACK,
        weight: Weight::REGULAR,
        italic: false,
        align: Align::Start,
        max_lines: None,
        letter_spacing: 0.0,
        tabular: false,
    };

    fn inks(system: &mut TextSystem, paragraph: &Paragraph, scene: &mut Scene) -> Vec<(Rect, Ink)> {
        inks_at(2.0, system, paragraph, scene)
    }

    fn inks_at(
        scale: f32,
        system: &mut TextSystem,
        paragraph: &Paragraph,
        scene: &mut Scene,
    ) -> Vec<(Rect, Ink)> {
        let mut out = Vec::new();
        system.emit(paragraph, 0..paragraph.rows(), scale, scene, &mut out);
        out.iter().map(|glyph| (glyph.rect, glyph.ink)).collect()
    }

    fn emitted(
        system: &mut TextSystem,
        paragraph: &Paragraph,
        scene: &mut Scene,
    ) -> Vec<(Rect, GlyphStyle)> {
        let inks = inks(system, paragraph, scene).into_iter();
        inks.map(|(rect, ink)| (rect, mask(ink))).collect()
    }

    fn glyphs(system: &mut TextSystem, scene: &mut Scene, text: &str) -> Vec<(Rect, GlyphStyle)> {
        let paragraph = system.paragraph(text, STYLE);
        emitted(system, &paragraph, scene)
    }

    fn shaped_by_cosmic_text(system: &mut TextSystem, text: &str, style: TextStyle) -> Paragraph {
        let mut paragraph = Paragraph {
            style,
            width: None,
            layout: Layout::Lines(Lines::default()),
            change: Change::All,
        };
        system.shape_buffer(&mut paragraph, text);
        system.wrap(&mut paragraph);
        paragraph
    }

    #[test]
    fn cached_words_lay_out_like_cosmic_text() {
        let mut system = TextSystem::new();
        system.optical = None;
        let mut scene = Scene::new();
        scene.atlas = Atlas::new(1024, 4096);
        let texts = [
            "",
            "Hello",
            "a row of the list",
            "Row 1234",
            "one two three four five six seven",
            "  leading",
            "trailing  ",
            "multiple   spaces in   between",
            "line\nbreak",
            "ends with a break\n",
            "\n\n",
            "a\r\nb",
            "e-mail x/y/z (a) [b]",
            "naïve café déjà vu",
            "WWWWWWWWWWWWWWWWWWWWWWWWWWWW",
            "日本語のテキストです",
            "emoji 😀 inside",
        ];
        let widths = [
            None,
            Some(0.0),
            Some(1.0),
            Some(12.0),
            Some(30.0),
            Some(55.5),
            Some(80.0),
            Some(140.0),
            Some(1000.0),
        ];
        let styles = [
            STYLE,
            TextStyle::new(13.0, Rgba::WHITE),
            TextStyle {
                weight: Weight::BOLD,
                ..STYLE
            },
            TextStyle {
                align: Align::Center,
                ..STYLE
            },
            TextStyle {
                align: Align::End,
                weight: Weight::SEMIBOLD,
                ..STYLE
            },
            TextStyle {
                letter_spacing: 0.5,
                ..STYLE
            },
            TextStyle {
                tabular: true,
                ..STYLE
            },
        ];
        for style in styles {
            for text in texts {
                for width in widths {
                    if width.is_none() && style.align != Align::Start {
                        continue;
                    }
                    let mut words = system.paragraph(text, style);
                    let mut cosmic = shaped_by_cosmic_text(&mut system, text, style);
                    system.set_width(&mut words, width);
                    system.set_width(&mut cosmic, width);
                    assert!(matches!(words.layout, Layout::Lines(_)), "{text:?}");
                    assert_eq!(words.extent(), cosmic.extent(), "{text:?} at {width:?}");
                    assert_eq!(
                        inks(&mut system, &words, &mut scene),
                        inks(&mut system, &cosmic, &mut scene),
                        "{text:?} at {width:?}"
                    );
                }
            }
        }
    }

    fn first_glyph_x(system: &mut TextSystem, paragraph: &Paragraph) -> f32 {
        emitted(system, paragraph, &mut Scene::new())
            .first()
            .expect("a visible glyph")
            .0
            .x
    }

    /// Puts what a label emitted in a layer of its own, as the host does.
    fn shown(scene: &mut Scene, inks: &[(Rect, Ink)]) -> LayerId {
        let layer = scene.push_layer();
        for (rect, ink) in inks {
            match ink {
                Ink::Mask(style) => drop(scene[layer].glyphs.insert(*rect, *style)),
                Ink::Color(style) => drop(scene[layer].pictures.insert(*rect, *style)),
            }
        }
        layer
    }

    /// The texels of every glyph a layer draws.
    fn texels(scene: &Scene, layer: LayerId) -> Vec<Vec<u8>> {
        let across = scene.atlas.size().0 as usize;
        let styles = scene[layer].glyphs.styles().iter();
        styles
            .map(|style| {
                let [x, y, width, height] = style.atlas.map(usize::from);
                let rows = (y..y + height).map(|row| &scene.atlas.pixels()[row * across + x..]);
                rows.flat_map(|row| &row[..width]).copied().collect()
            })
            .collect()
    }

    /// A text system that reads the pictures of color glyphs.
    #[cfg(target_vendor = "apple")]
    fn with_pictures() -> TextSystem {
        TextSystem::new().with_picture_decoder(|png, [width, height]| {
            let size = aratu_image::Size::Covering(width, height);
            aratu_image::decode(png, size, None).ok()
        })
    }

    fn sized(size: f32, weight: Weight) -> TextStyle {
        TextStyle {
            weight,
            ..TextStyle::new(size, Rgba::BLACK)
        }
    }

    #[test]
    fn seven_styles_of_latin_text_are_all_drawn_on_a_dense_display() {
        let mut system = TextSystem::new();
        let mut scene = Scene::new();
        let text: String = (0..3)
            .flat_map(|shift| (33_u8..127).map(move |c| (c - 33 + shift * 31) % 94 + 33))
            .map(char::from)
            .collect();
        let styles = [
            (34.0, Weight::BOLD),
            (22.0, Weight::BOLD),
            (17.0, Weight::SEMIBOLD),
            (17.0, Weight::REGULAR),
            (15.0, Weight::REGULAR),
            (13.0, Weight::REGULAR),
            (11.0, Weight::MEDIUM),
        ];

        for (size, weight) in styles {
            let paragraph = system.paragraph(&text, sized(size, weight));
            let out = inks_at(3.0, &mut system, &paragraph, &mut scene);
            assert_eq!(out.len(), text.len(), "{size} points, weight {}", weight.0);
            shown(&mut scene, &out);
        }
        let (width, height) = scene.atlas.size();
        assert!(width == 1024 && height > 256, "{width} by {height}");
    }

    #[test]
    fn a_dense_display_takes_two_offsets_of_a_glyph_and_others_four() {
        let offsets = |scale: f32, text: &str| {
            let mut system = TextSystem::new();
            let paragraph = system.paragraph(text, STYLE);
            let out = inks_at(scale, &mut system, &paragraph, &mut Scene::new());
            assert_eq!(out.len(), text.chars().count());
            system.rasters.known.len()
        };

        for text in ["i", "ו"].map(|letter| letter.repeat(24)) {
            assert_eq!(offsets(2.0, &text), 4, "{text}");
            assert_eq!(offsets(2.625, &text), 2, "{text}");
            assert_eq!(offsets(3.0, &text), 2, "{text}");
        }
    }

    #[test]
    fn glyphs_no_layer_draws_leave_when_the_atlas_fills_up() {
        let mut system = TextSystem::new();
        let mut scene = Scene::new();
        let kept = system.paragraph("Kept crab", STYLE);
        let kept = inks(&mut system, &kept, &mut scene);
        let kept = shown(&mut scene, &kept);
        let before = texels(&scene, kept);
        let mut last = None;

        for step in 0..400_u16 {
            let size = 12.0 + f32::from(step) / 8.0;
            let paragraph = system.paragraph("Shell 0123", sized(size, Weight::REGULAR));
            let out = inks(&mut system, &paragraph, &mut scene);
            assert_eq!(out.len(), 9, "at {size} points");
            if let Some(last) = last.replace(shown(&mut scene, &out)) {
                scene.remove_layer(last);
            }
        }

        assert!(scene.atlas.generation() > 2, "packed more than once");
        assert_eq!(scene.atlas.size(), (1024, 2048), "one label at a time");
        assert_eq!(texels(&scene, kept), before);
        let again = system.paragraph("Kept", STYLE);
        let again = emitted(&mut system, &again, &mut scene);
        let styles = scene[kept].glyphs.styles();
        for ((_, style), kept) in again.iter().zip(styles) {
            assert_eq!(style.atlas, kept.atlas, "known where it is now");
        }
    }

    #[test]
    #[ignore = "prints counts and timings, as time_the_first_label"]
    fn time_a_screen_of_latin_text() {
        let text = include_str!("../../../README.md");
        for scale in [2.0, 3.0] {
            let mut system = TextSystem::new();
            let mut scene = Scene::new();
            let mut out = Vec::new();
            let mut spent = std::time::Duration::ZERO;
            let mut drawn = 0;
            for (size, weight) in [
                (28.0, Weight::BOLD),
                (17.0, Weight::SEMIBOLD),
                (16.0, Weight::REGULAR),
                (13.0, Weight::REGULAR),
            ] {
                for line in text.lines().take(60) {
                    let mut paragraph = system.paragraph(line, sized(size, weight));
                    system.set_width(&mut paragraph, Some(360.0));
                    let start = std::time::Instant::now();
                    system.emit(&paragraph, 0..paragraph.rows(), scale, &mut scene, &mut out);
                    spent += start.elapsed();
                    drawn += out.len();
                    let out: Vec<_> = out.iter().map(|glyph| (glyph.rect, glyph.ink)).collect();
                    shown(&mut scene, &out);
                }
            }
            println!(
                "{scale}x: {drawn} glyphs from {} rasters, {} rows, {spent:?}",
                system.rasters.known.len(),
                scene.atlas.used_height()
            );
        }
    }

    #[test]
    fn a_glyph_larger_than_any_atlas_leaves_the_rest_of_the_label() {
        let mut system = TextSystem::new();
        let paragraph = system.paragraph(".W.", sized(3_000.0, Weight::REGULAR));

        let out = inks(&mut system, &paragraph, &mut Scene::new());

        assert_eq!(out.len(), 2, "both periods");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn color_glyphs_no_layer_shows_leave_past_their_budget() {
        let mut system = with_pictures();
        let mut scene = Scene::new();
        let kept = system.paragraph("🦀", STYLE);
        let kept = inks(&mut system, &kept, &mut scene);
        shown(&mut scene, &kept);
        let mut last = None;

        for size in 40..120_u8 {
            let paragraph = system.paragraph("🎉🎊", sized(f32::from(size), Weight::REGULAR));
            let out = inks(&mut system, &paragraph, &mut scene);
            assert_eq!(out.len(), 2);
            if let Some(last) = last.replace(shown(&mut scene, &out)) {
                scene.remove_layer(last);
            }
            assert!(scene.images.bytes() <= COLOR_BUDGET + 2 * 4 * 240 * 240);
        }

        let Ink::Color(crab) = kept[0].1 else {
            panic!("a color glyph")
        };
        assert!(scene.images.slot(crab.image).is_some());
        assert_eq!(system.rasters.color_bytes, scene.images.bytes());
    }

    #[test]
    fn bold_text_is_wider_and_has_rasters_of_its_own() {
        let mut system = TextSystem::new();
        let mut scene = Scene::new();
        let regular = system.paragraph("Hello crab", STYLE);
        let bold = system.paragraph(
            "Hello crab",
            TextStyle {
                weight: Weight::BOLD,
                ..STYLE
            },
        );

        assert!(
            bold.extent().0 > regular.extent().0,
            "bold strokes take room"
        );
        let regular = emitted(&mut system, &regular, &mut scene);
        let bold = emitted(&mut system, &bold, &mut scene);
        assert_eq!(regular.len(), bold.len());
        assert_ne!(regular[0].1.atlas, bold[0].1.atlas, "another raster");
    }

    #[test]
    fn letters_are_spread_by_as_many_points_at_any_size() {
        let mut system = TextSystem::new();
        for size in [12.0, 20.0, 34.0] {
            let style = TextStyle::new(size, Rgba::BLACK);
            let spread = TextStyle {
                letter_spacing: 2.0,
                ..style
            };
            let [plain, spread] =
                [style, spread].map(|style| system.paragraph("spread", style).extent().0);
            assert!((spread - plain - 12.0).abs() <= 1.0, "{plain} to {spread}");
        }
    }

    #[test]
    fn tabular_figures_are_all_as_wide() {
        let mut system = TextSystem::new();
        let style = TextStyle {
            tabular: true,
            ..STYLE
        };
        let numbers = ["111111111", "000000000", "747474747"];
        let widths = numbers.map(|number| system.paragraph(number, style).extent().0);
        assert_eq!(widths, [widths[0]; 3]);
        let widths = numbers.map(|number| system.paragraph(number, STYLE).extent().0);
        if cfg!(target_os = "macos") {
            assert!(widths[0] < widths[1], "the system's ones are narrow");
        }
    }

    #[test]
    fn each_weight_shapes_a_word_of_its_own() {
        let mut system = TextSystem::new();
        system.paragraph("crab", STYLE);
        let known = system.words.len();

        system.paragraph(
            "crab",
            TextStyle {
                weight: Weight::BOLD,
                ..STYLE
            },
        );

        assert_eq!(system.words.len(), known + 1);
    }

    #[test]
    fn aligned_lines_take_the_room_left_in_the_width() {
        let mut system = TextSystem::new();
        let aligned = |system: &mut TextSystem, align| {
            let mut paragraph = system.paragraph("Hi", TextStyle { align, ..STYLE });
            system.set_width(&mut paragraph, Some(200.0));
            paragraph
        };
        let start = aligned(&mut system, Align::Start);
        let center = aligned(&mut system, Align::Center);
        let end = aligned(&mut system, Align::End);
        let room = 200.0 - start.extent().0;

        let start = first_glyph_x(&mut system, &start);
        let center = first_glyph_x(&mut system, &center);
        let end = first_glyph_x(&mut system, &end);

        assert!(
            (center - start - room / 2.0).abs() <= 1.0,
            "{start} {center}"
        );
        assert!((end - start - room).abs() <= 1.0, "{start} {end}");
    }

    #[test]
    fn max_lines_cuts_wrapped_text_with_an_ellipsis() {
        let mut system = TextSystem::new();
        let style = TextStyle {
            max_lines: Some(2),
            ..STYLE
        };
        let mut paragraph = system.paragraph("one two three four five six seven", style);
        let (unwrapped, height) = paragraph.extent();

        system.set_width(&mut paragraph, Some(unwrapped / 3.0));

        let (width, cut) = paragraph.extent();
        assert_eq!(cut, 2.0 * height, "two lines");
        assert!(width <= unwrapped / 3.0, "{width} fits");
        let Layout::Lines(lines) = &paragraph.layout else {
            panic!("left-to-right text is laid out from words");
        };
        assert!(lines.ellipsized());
    }

    #[test]
    fn max_lines_counts_lines_made_by_line_endings() {
        let mut system = TextSystem::new();
        let style = TextStyle {
            max_lines: Some(2),
            ..STYLE
        };

        let paragraph = system.paragraph("a\nb\nc", style);

        assert_eq!(paragraph.extent().1, 40.0, "two lines of 20");
        let Layout::Lines(lines) = &paragraph.layout else {
            panic!("left-to-right text is laid out from words");
        };
        assert!(lines.ellipsized());
    }

    #[test]
    fn text_that_fits_in_its_lines_has_no_ellipsis() {
        let mut system = TextSystem::new();
        let style = TextStyle {
            max_lines: Some(1),
            ..STYLE
        };
        let mut paragraph = system.paragraph("short", style);
        let plain = system.paragraph("short", STYLE);

        system.set_width(&mut paragraph, Some(200.0));

        assert_eq!(paragraph.extent(), plain.extent());
        let Layout::Lines(lines) = &paragraph.layout else {
            panic!("left-to-right text is laid out from words");
        };
        assert!(!lines.ellipsized());
    }

    #[test]
    fn a_single_line_cut_ends_with_one_more_glyph_than_it_keeps() {
        let mut system = TextSystem::new();
        let mut scene = Scene::new();
        let style = TextStyle {
            max_lines: Some(1),
            ..STYLE
        };
        let mut paragraph = system.paragraph("abcdefghij", style);
        let (unwrapped, _) = paragraph.extent();

        system.set_width(&mut paragraph, Some(unwrapped / 2.0));

        let glyphs = emitted(&mut system, &paragraph, &mut scene);
        assert!(
            glyphs.len() > 1 && glyphs.len() < 10,
            "{} glyphs",
            glyphs.len()
        );
        assert!(paragraph.extent().0 <= unwrapped / 2.0);
    }

    #[test]
    fn the_narrowest_width_is_the_widest_word() {
        let mut system = TextSystem::new();
        let mut paragraph = system.paragraph("a wide crab", STYLE);
        let (wide, _) = system.measure("wide", STYLE, None);
        let (crab, _) = system.measure("crab", STYLE, None);

        let narrowest = paragraph.min_width();
        system.set_width(&mut paragraph, Some(narrowest));

        assert_eq!(narrowest, wide.max(crab));
        assert_eq!(
            paragraph.extent().1,
            60.0,
            "one word a line, \"a wide\" does not fit"
        );
    }

    #[test]
    fn right_to_left_text_also_reports_its_widest_word() {
        let mut system = TextSystem::new();
        let paragraph = system.paragraph("שלום עולם", STYLE);

        assert!(matches!(paragraph.layout, Layout::Shaped(_)));
        let narrowest = paragraph.min_width();
        assert!(
            narrowest > 0.0 && narrowest < paragraph.extent().0,
            "{narrowest}"
        );
    }

    #[test]
    fn a_caret_stands_between_the_glyphs_around_its_byte() {
        let mut system = TextSystem::new();
        let paragraph = system.paragraph("crab", STYLE);
        let (width, _) = paragraph.extent();
        let (cr, _) = system.measure("cr", STYLE, None);
        let caret = |byte: usize| paragraph.caret("crab", byte.into());

        let middle = caret(2);

        assert_eq!(caret(0), [0.0, 0.0, 20.0]);
        assert!(
            (middle[0] - cr).abs() < 0.5,
            "{middle:?} against {cr}, give or take the kerning of r and a"
        );
        assert!((caret(4)[0] - width).abs() < 0.01, "at the end");
    }

    #[test]
    fn an_empty_paragraph_has_a_caret_at_its_start() {
        let mut system = TextSystem::new();
        let paragraph = system.paragraph("", STYLE);
        assert_eq!(paragraph.caret("", 0.into()), [0.0, 0.0, 20.0]);
        assert_eq!(paragraph.position_at("", 50.0, 50.0), 0.into());
    }

    #[test]
    fn a_point_maps_to_the_nearest_byte_and_back() {
        let mut system = TextSystem::new();
        let paragraph = system.paragraph("crab", STYLE);
        let [x, _, _] = paragraph.caret("crab", 2.into());
        let at = |x: f32| paragraph.position_at("crab", x, 10.0).byte;

        assert_eq!((at(x + 0.5), at(x - 0.5)), (2, 2));
        assert_eq!((at(-5.0), at(500.0)), (0, 4));
    }

    #[test]
    fn carets_follow_the_rows_a_text_wraps_into() {
        let mut system = TextSystem::new();
        let text = "one two three";
        let mut paragraph = system.paragraph(text, STYLE);
        let (wide, _) = system.measure("one two", STYLE, None);
        system.set_width(&mut paragraph, Some(wide + 1.0));
        let caret = |byte: usize| paragraph.caret(text, byte.into());

        assert_eq!(caret(7)[1], 0.0, "after the last letter of the first row");
        assert!((caret(7)[0] - wide).abs() < 0.5);
        assert_eq!(caret(8), [0.0, 20.0, 20.0], "past the blank it broke at");
        let end = paragraph.position_at(text, f32::MAX, 5.0);
        assert_eq!(end, 7.into(), "the blank is after the end of the row");
        assert_eq!(paragraph.position_at(text, -1.0, 25.0), 8.into());
        assert_eq!(
            paragraph.position_at(text, 0.0, 900.0).byte,
            8,
            "the last row"
        );
    }

    #[test]
    fn a_word_broken_in_two_has_a_caret_on_either_row_at_the_break() {
        let mut system = TextSystem::new();
        let text = "wwwwwwww";
        let mut paragraph = system.paragraph(text, STYLE);
        let (half, _) = system.measure("wwww", STYLE, None);
        system.set_width(&mut paragraph, Some(half + 1.0));

        let end = paragraph.position_at(text, f32::MAX, 5.0);
        assert_eq!((end.byte, end.upstream), (4, true));
        let [x, top, _] = paragraph.caret(text, end);
        assert!(
            (x - half).abs() < 0.01 && top == 0.0,
            "{x} on the first row"
        );
        assert_eq!(paragraph.caret(text, 4.into()), [0.0, 20.0, 20.0]);
    }

    #[test]
    fn lines_of_the_text_have_carets_even_when_empty() {
        let mut system = TextSystem::new();
        for text in ["ab\n\ncd\n", "ab\r\n\r\ncd\r\n", "אב\n\nגד\n"] {
            let paragraph = system.paragraph(text, STYLE);
            let starts: Vec<usize> = line_starts(text).collect();
            assert_eq!(starts.len(), 4, "{text:?}");
            for (row, start) in starts.into_iter().enumerate() {
                let [_, top, height] = paragraph.caret(text, start.into());
                assert_eq!((top, height), (20.0 * row as f32, 20.0), "{text:?}, {row}");
                let found = paragraph.position_at(text, 0.0, top + 10.0);
                let [_, back, _] = paragraph.caret(text, found);
                assert_eq!(back, top, "{text:?}: {found:?} is on the row");
            }
        }
    }

    #[test]
    fn a_highlight_covers_the_bytes_between_two_carets() {
        let mut system = TextSystem::new();
        let text = "hello crab";
        let paragraph = system.paragraph(text, STYLE);
        let [from, to] = [6, 10].map(|byte: usize| paragraph.caret(text, byte.into())[0]);
        let mut rects = Vec::new();

        paragraph.highlight(text, 6..10, |rect| rects.push(rect));
        paragraph.highlight(text, 3..3, |_| panic!("nothing is in it"));

        assert_eq!(rects, [Rect::new(from, 0.0, to - from, 20.0)]);
    }

    #[test]
    fn a_highlight_goes_to_the_edge_on_rows_it_goes_past() {
        let mut system = TextSystem::new();
        let text = "one two three\n\nfour";
        let mut paragraph = system.paragraph(text, STYLE);
        let (wide, _) = system.measure("one two", STYLE, None);
        system.set_width(&mut paragraph, Some(wide + 1.0));
        let mut rects = Vec::new();

        paragraph.highlight(text, 4..17, |rect| rects.push(rect));

        let [from, _, _] = paragraph.caret(text, 4.into());
        let [to, _, _] = paragraph.caret(text, 17.into());
        let edge = wide + 1.0;
        let rows = [
            Rect::new(from, 0.0, edge - from, 20.0),
            Rect::new(0.0, 20.0, edge, 20.0),
            Rect::new(0.0, 40.0, edge, 20.0),
            Rect::new(0.0, 60.0, to, 20.0),
        ];
        assert_eq!(rects, rows);
    }

    #[test]
    fn a_letter_of_several_bytes_has_no_caret_inside() {
        let mut system = TextSystem::new();
        let text = "ae\u{301}👨‍👩‍👧b";
        let paragraph = system.paragraph(text, STYLE);
        let bounds: Vec<usize> = text.grapheme_indices(true).map(|(at, _)| at).collect();
        let carets: Vec<f32> = bounds
            .iter()
            .map(|at| paragraph.caret(text, (*at).into())[0])
            .collect();
        assert!(
            carets.windows(2).all(|pair| pair[0] < pair[1]),
            "{carets:?}"
        );
        for x in 0..80 {
            let found = paragraph.position_at(text, x as f32, 5.0).byte;
            assert!(bounds.contains(&found) || found == text.len(), "{found}");
        }
    }

    #[test]
    fn a_long_text_edited_is_laid_out_as_if_it_had_been_written_so() {
        let words = [
            "crab", "mangrove", "é", "漢字", "->", " ", "\n", "\n\n", "🦀", "\r\n",
        ];
        let mut system = TextSystem::new();
        let mut seed = 11_u32;
        let mut next = |below: usize| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) as usize % below
        };
        let mut kept = 0;
        for round in 0..60 {
            let words = &words[..words.len() - usize::from(round % 10 != 9)];
            let parts = (0..400).map(|_| words[next(9)]);
            let mut text = parts.collect::<Vec<_>>().join([" ", ""][round % 2]);
            let mut edited = system.paragraph(&text, STYLE);
            system.set_width(&mut edited, Some(60.0 + next(400) as f32));
            for step in 0..20 {
                let bounds: Vec<usize> = text.char_indices().map(|(at, _)| at).collect();
                let at = bounds[next(bounds.len())];
                let most = [0, 3, 40, 400][next(4)];
                let to = at + next(1 + most);
                let to = text.ceil_char_boundary(to.min(text.len()));
                let typed = (0..next(4)).map(|_| words[next(words.len())]);
                let mut new = text.clone();
                new.replace_range(at..to, &typed.collect::<String>());

                match system.shape_change(&mut edited, &text, &new) {
                    true => kept += 1,
                    false => system.set_text(&mut edited, "", &new),
                }
                let mut written = system.paragraph(&new, STYLE);
                system.set_width(&mut written, edited.width);
                let width = Some(60.0 + next(400) as f32);
                let sizes = [&mut edited, &mut written].map(|text| system.size_in(text, width));
                assert_eq!(sizes[0], sizes[1], "round {round}, step {step}");
                let (Layout::Lines(edited), Layout::Lines(written)) =
                    (&edited.layout, &written.layout)
                else {
                    panic!("left-to-right text is laid out from words");
                };
                let same = edited.unmeasured() == written.unmeasured();
                assert!(same, "round {round}, step {step}");
                text = new;
            }
        }
        assert!(kept > 1_000, "{kept} of 1,200 were changed in place");
    }

    #[test]
    fn an_edit_tells_which_rows_are_others() {
        let mut system = TextSystem::new();
        let mut scene = Scene::new();
        let lines = [
            "The crabs climb the roots when the tide comes in.",
            "",
            "Mud.",
        ];
        let mut text = lines.repeat(20).join("\n");
        let mut paragraph = system.paragraph(&text, STYLE);
        system.set_width(&mut paragraph, Some(150.0));
        let mut rows_of = |system: &mut TextSystem, paragraph: &Paragraph| {
            let mut out = Vec::new();
            system.emit(paragraph, 0..paragraph.rows(), 2.0, &mut scene, &mut out);
            let row = |row: usize| {
                let of_row = out.iter().filter(move |glyph| glyph.row as usize == row);
                of_row.copied().collect::<Vec<_>>()
            };
            (0..paragraph.rows()).map(row).collect::<Vec<_>>()
        };
        assert_eq!(paragraph.take_change(), Change::All);
        let mut before = rows_of(&mut system, &paragraph);

        let mut seed = 9_u32;
        let mut next = |below: usize| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) as usize % below
        };
        let mut told = [0, 0, 0];
        for step in 0..600 {
            let edits = 1 + step % 3 / 2;
            for _ in 0..edits {
                let at = next(text.len());
                let to = (at + next(3)).min(text.len());
                let mut new = text.clone();
                new.replace_range(at..to, ["", "i", "l", "w", "crab", " "][next(6)]);
                system.set_text(&mut paragraph, &text, &new);
                text = new;
            }
            let now = rows_of(&mut system, &paragraph);
            match paragraph.take_change() {
                Change::None => {
                    assert_eq!(before, now, "step {step}");
                    told[0] += 1;
                }
                Change::Rows(rows) => {
                    let others = |(at, pair): (usize, (_, _))| (pair.0 != pair.1).then_some(at);
                    let others = before.iter().zip(&now).enumerate().filter_map(others);
                    let others: Vec<usize> = others.collect();
                    let span = match (others.first(), others.last()) {
                        (Some(first), Some(last)) => last + 1 - first,
                        _ => 0,
                    };
                    let within = others.iter().all(|row| rows.contains(row));
                    let near = rows.len() <= span + 1 || edits > 1;
                    assert_eq!(before.len(), now.len());
                    assert!(within && near, "step {step}: {rows:?}, {others:?}");
                    told[1] += 1;
                }
                Change::All => told[2] += 1,
            }
            before = now;
        }
        assert!(told.iter().all(|times| *times > 20), "{told:?}");
    }

    #[test]
    fn rows_are_told_to_hold_at_the_widths_that_give_the_same_ones() {
        let words = [
            "crab",
            "mangroves",
            "é",
            "漢字",
            "->",
            "well-known",
            " ",
            "\n",
            "🦀",
        ];
        let mut system = TextSystem::new();
        let mut seed = 5_u32;
        let mut next = |below: usize| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) as usize % below
        };
        let mut seen = [0, 0];
        for round in 0..400 {
            let parts = (0..1 + next(24)).map(|_| words[next(words.len())]);
            let text = parts.collect::<Vec<_>>().join([" ", ""][round % 2]);
            let max_lines = [None, None, Some(2)][round % 3];
            let style = TextStyle { max_lines, ..STYLE };
            let mut broken = |width: f32| {
                let mut paragraph = system.paragraph(&text, style);
                system.set_width(&mut paragraph, Some(width));
                match paragraph.layout {
                    Layout::Lines(lines) => lines,
                    Layout::Shaped(_) => panic!("left-to-right text is laid out from words"),
                }
            };
            let width = next(2_400) as f32 / 8.0;
            let lines = broken(width);
            let taken = lines.width().ceil();
            if max_lines.is_none() && taken <= width {
                assert!(
                    lines.holds_in(taken),
                    "{text:?} in {width}, as wide as {taken}"
                );
            }
            for _ in 0..12 {
                let other = next(2_400) as f32 / 8.0;
                let holds = lines.holds_in(other);
                let same = broken(other).same_rows(&lines);
                seen[usize::from(holds)] += 1;
                let every_glyph_fits = width.min(other) > 30.0;
                let exact = every_glyph_fits && max_lines.is_none();
                let told = if exact { holds == same } else { same || !holds };
                assert!(
                    told,
                    "{text:?} in {width} and in {other}, {max_lines:?}: {same}"
                );
            }
        }
        assert!(seen.iter().all(|times| *times > 500), "{seen:?}");
    }

    #[test]
    fn a_script_first_typed_in_a_long_text_finds_its_font() {
        let mut system = TextSystem::new();
        let text = "crab ".repeat(200);
        let typed = text.clone() + "漢字";
        let mut edited = system.paragraph(&text, STYLE);
        system.set_text(&mut edited, &text, &typed);
        let written = system.paragraph(&typed, STYLE);
        assert_eq!(edited.extent(), written.extent());
        let Layout::Lines(lines) = &edited.layout else {
            panic!("left-to-right text is laid out from words");
        };
        assert!(!lines.misses_glyphs());
    }

    #[test]
    fn a_long_text_is_laid_out_whole_while_some_of_it_runs_right_to_left() {
        let mut system = TextSystem::new();
        let text = "crab ".repeat(200);
        let mixed = text.clone() + "שלום";
        let mut paragraph = system.paragraph(&text, STYLE);
        system.set_text(&mut paragraph, &text, &mixed);
        assert!(matches!(paragraph.layout, Layout::Shaped(_)));
        system.set_text(&mut paragraph, &mixed, &text);
        assert!(matches!(paragraph.layout, Layout::Lines(_)));
    }

    #[test]
    fn a_size_in_a_width_is_told_without_moving_the_rows() {
        let mut system = TextSystem::new();
        let text = "one two three four five six seven eight\nnine ten";
        for max_lines in [None, Some(1), Some(3)] {
            let style = TextStyle { max_lines, ..STYLE };
            let mut asked = system.paragraph(text, style);
            system.set_width(&mut asked, Some(120.0));
            asked.take_change();
            let rows = asked.rows();
            for width in [None, Some(60.0), Some(200.0), None, Some(60.0), Some(120.0)] {
                let mut broken = system.paragraph(text, style);
                system.set_width(&mut broken, width);
                let size = system.size_in(&mut asked, width);
                assert_eq!(size, broken.extent(), "{max_lines:?} rows in {width:?}");
            }
            assert_eq!(asked.rows(), rows, "still broken at 120 points");
        }
    }

    #[test]
    fn every_caret_is_found_again_where_it_stands() {
        let mut system = TextSystem::new();
        let words = [
            "crab",
            "a",
            "mangrove",
            "é",
            "漢字かな",
            "->",
            " ",
            "\n",
            "wwwwwwwwwwww",
        ];
        let mut seed = 7_u32;
        let mut next = |below: usize| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) as usize % below
        };
        for round in 0..300 {
            let parts = (0..1 + next(14)).map(|_| words[next(words.len())]);
            let text = parts.collect::<Vec<_>>().join([" ", ""][next(2)]);
            let align = [Align::Start, Align::Center, Align::End][next(3)];
            let mut paragraph = system.paragraph(&text, TextStyle { align, ..STYLE });
            system.set_width(&mut paragraph, Some(30.0 + next(140) as f32));

            let bounds = text.grapheme_indices(true).map(|(at, _)| at);
            let mut last = [-1.0_f32; 2];
            for byte in bounds.chain([text.len()]) {
                let [x, top, height] = paragraph.caret(&text, byte.into());
                assert!(
                    [top, x] >= last,
                    "round {round}: {text:?} goes back at {byte}"
                );
                last = [top, x];
                let found = paragraph.position_at(&text, x, top + height / 2.0);
                let again = paragraph.caret(&text, found);
                assert!(
                    again[1] == top && (again[0] - x).abs() < 0.01,
                    "round {round}: {text:?}, {byte} is found at {found:?}"
                );
            }
        }
    }

    #[test]
    fn text_with_a_right_to_left_run_is_laid_out_by_cosmic_text() {
        let mut system = TextSystem::new();

        let mixed = system.paragraph("abc שלום", STYLE);
        let tabbed = system.paragraph("a\tb", STYLE);
        let latin = system.paragraph("abc", STYLE);

        assert!(matches!(mixed.layout, Layout::Shaped(_)));
        assert!(matches!(tabbed.layout, Layout::Shaped(_)));
        assert!(matches!(latin.layout, Layout::Lines(_)));
    }

    #[test]
    fn a_word_is_shaped_once_for_every_size() {
        let mut system = TextSystem::new();
        system.paragraph("crab crab", STYLE);
        let known = system.words.len();

        system.paragraph("crab", TextStyle::new(12.0, Rgba::BLACK));

        assert_eq!(known, 2, "the word and the space");
        assert_eq!(system.words.len(), known, "no new entry");
    }

    #[test]
    fn the_word_cache_keeps_two_generations_at_most() {
        let mut system = TextSystem::new();
        for word in 0..5_000 {
            system.paragraph(&format!("w{word}"), STYLE);
        }
        assert!(
            system.words.len() <= 2 * 2048,
            "{} words",
            system.words.len()
        );
        assert!(system.words.len() > 2048, "the younger generation is full");
    }

    #[test]
    fn punctuation_marks_stay_in_one_word() {
        let mut system = TextSystem::new();
        let arrow = system.paragraph("a->b", STYLE);
        let (width, height) = arrow.extent();
        let mut narrow = system.paragraph("a->b", STYLE);

        system.set_width(&mut narrow, Some(width * 0.6));

        assert!(narrow.extent().1 > height, "wrapped");
        let Layout::Lines(lines) = &narrow.layout else {
            panic!("left-to-right text is laid out from words");
        };
        assert!(
            lines.row_lengths().all(|glyphs| glyphs != 1),
            "no line holds `-` or `>` alone"
        );
    }

    #[test]
    fn a_width_the_lines_fit_in_keeps_the_unwrapped_layout() {
        let mut system = TextSystem::new();
        let mut scene = Scene::new();
        let mut paragraph = system.paragraph("one two", STYLE);
        let (unwrapped, height) = paragraph.extent();
        let before = emitted(&mut system, &paragraph, &mut scene);

        system.set_width(&mut paragraph, Some(unwrapped.ceil()));

        let Layout::Lines(lines) = &paragraph.layout else {
            panic!("left-to-right text is laid out from words");
        };
        assert!(lines.holds_in(unwrapped.ceil()), "not broken again");
        assert_eq!(paragraph.extent(), (unwrapped, height));
        assert_eq!(emitted(&mut system, &paragraph, &mut scene), before);
    }

    #[test]
    fn widening_a_wrapped_paragraph_restores_its_lines() {
        let mut system = TextSystem::new();
        let mut paragraph = system.paragraph("one two three", STYLE);
        let (unwrapped, height) = paragraph.extent();

        system.set_width(&mut paragraph, Some(unwrapped / 2.0));
        assert!(paragraph.extent().1 > height, "wrapped");
        system.set_width(&mut paragraph, Some(unwrapped + 10.0));

        assert_eq!(paragraph.extent(), (unwrapped, height));
    }

    #[test]
    fn new_text_wraps_at_the_width_already_set() {
        let mut system = TextSystem::new();
        let mut paragraph = system.paragraph("one two", STYLE);
        let (pair, height) = paragraph.extent();
        system.set_width(&mut paragraph, Some(pair.ceil()));

        system.set_text(&mut paragraph, "", "one two one two");

        let (width, wrapped) = paragraph.extent();
        assert!(width <= pair.ceil(), "{width} fits in {pair}");
        assert!(wrapped > height, "{wrapped} is more than one line");
    }

    #[test]
    fn a_reset_paragraph_has_the_metrics_of_a_new_one() {
        let mut system = TextSystem::new();
        let mut paragraph = system.paragraph("small\nold label", STYLE);
        system.set_width(&mut paragraph, Some(12.0));
        let style = TextStyle::new(24.0, Rgba::rgb(255, 0, 0));
        system.reset(&mut paragraph, "New label", style);
        let mut fresh = system.paragraph("New label", style);
        assert_eq!(paragraph.color(), style.color);
        assert_eq!(paragraph.extent(), fresh.extent());
        system.set_width(&mut paragraph, Some(12.0));
        system.set_width(&mut fresh, Some(12.0));
        assert_eq!(paragraph.extent(), fresh.extent());
    }

    #[test]
    fn an_empty_replacement_has_no_old_glyphs() {
        let mut system = TextSystem::new();
        let mut paragraph = system.paragraph("old", STYLE);
        system.reset(&mut paragraph, "", STYLE);
        assert_eq!(inks(&mut system, &paragraph, &mut Scene::new()), []);
        assert_eq!(paragraph.extent(), system.paragraph("", STYLE).extent());
    }

    #[test]
    fn longer_text_measures_wider_and_one_line_is_one_line_height() {
        let mut system = TextSystem::new();

        let (short, height) = system.measure("Hi", STYLE, None);
        let (long, _) = system.measure("Hi there, crab", STYLE, None);

        assert!(short > 0.0 && long > short, "{short} then {long}");
        assert_eq!(height, 20.0);
    }

    #[test]
    fn text_wraps_at_the_given_width() {
        let mut system = TextSystem::new();
        let (full, _) = system.measure("one two three four", STYLE, None);

        let (width, height) = system.measure("one two three four", STYLE, Some(full / 2.0));

        assert!(width <= full / 2.0, "{width} of {full}");
        assert!(height >= 40.0, "at least two lines, got {height}");
    }

    #[test]
    fn each_visible_character_becomes_one_glyph_left_to_right() {
        let mut system = TextSystem::new();
        let mut scene = Scene::new();

        let placed = glyphs(&mut system, &mut scene, "a b c");

        assert_eq!(placed.len(), 3, "spaces draw nothing");
        assert!(placed[0].0.x < placed[1].0.x && placed[1].0.x < placed[2].0.x);
        for (rect, _) in &placed {
            assert!(rect.w > 0.0 && rect.h > 0.0);
            assert!(
                rect.y >= 0.0 && rect.y + rect.h <= 20.0,
                "inside the line: {rect:?}"
            );
        }
        assert!(scene.atlas.is_dirty());
    }

    #[test]
    fn a_repeated_glyph_is_rasterized_once() {
        let mut system = TextSystem::new();
        let mut scene = Scene::new();

        let placed = glyphs(&mut system, &mut scene, "aa");
        scene.atlas.take_dirty();
        let again = glyphs(&mut system, &mut scene, "a");

        assert_eq!(placed[0].1.atlas, placed[1].1.atlas);
        assert_eq!(again[0].1.atlas, placed[0].1.atlas);
        assert!(!scene.atlas.is_dirty(), "nothing new to rasterize");
    }

    #[test]
    fn a_paragraph_is_measured_and_rewritten_without_starting_over() {
        let mut system = TextSystem::new();
        let mut scene = Scene::new();
        let mut paragraph = system.paragraph("12", STYLE);
        let (two_digits, _) = paragraph.extent();

        system.set_text(&mut paragraph, "", "123");
        let (three_digits, height) = paragraph.extent();
        let inks = inks(&mut system, &paragraph, &mut scene);

        assert!(three_digits > two_digits);
        assert_eq!(height, 20.0);
        assert_eq!(inks.len(), 3);
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn text_the_interface_font_does_not_cover_brings_in_the_other_fonts() {
        let mut system = TextSystem::new();
        let mut scene = Scene::new();
        assert!(!system.every_font, "starts with the interface font alone");

        let latin = glyphs(&mut system, &mut scene, "Aratu");
        assert_eq!(latin.len(), 5);
        assert!(!system.every_font);

        let kanji = glyphs(&mut system, &mut scene, "日本");
        assert!(system.every_font);
        assert_eq!(kanji.len(), 2, "drawn with a font that has them");
    }

    #[test]
    #[ignore = "prints timings: cargo test --release -p aratu-text time_ -- --ignored --nocapture"]
    fn time_the_first_label() {
        use std::time::Instant;

        let start = Instant::now();
        let mut system = TextSystem::new();
        let fonts = start.elapsed();
        let mut scene = Scene::new();
        let shaping = Instant::now();
        let mut paragraph = system.paragraph("Aratu 0 of 180 lit", STYLE);
        let shaped = shaping.elapsed();
        let emitting = Instant::now();
        let mut out = Vec::new();
        system.emit(&paragraph, 0..paragraph.rows(), 2.0, &mut scene, &mut out);
        let emitted = emitting.elapsed();
        let again = Instant::now();
        system.set_text(&mut paragraph, "", "Aratu 1 of 180 lit");
        system.emit(&paragraph, 0..paragraph.rows(), 2.0, &mut scene, &mut out);
        println!(
            "fonts {fonts:?}, first shape {shaped:?}, first emit {emitted:?}, next label {:?}",
            again.elapsed()
        );
    }

    #[test]
    fn a_denser_display_gets_more_texels_for_the_same_logical_size() {
        let mut system = TextSystem::new();
        let mut scene = Scene::new();
        let mut at = |scale: f32| {
            let paragraph = system.paragraph("M", STYLE);
            let (rect, ink) = inks_at(scale, &mut system, &paragraph, &mut scene)[0];
            (rect, mask(ink))
        };

        let (rect_1x, glyph_1x) = at(1.0);
        let (rect_2x, glyph_2x) = at(2.0);

        assert!(glyph_2x.atlas[2] > glyph_1x.atlas[2], "more texels across");
        assert!((rect_2x.w - rect_1x.w).abs() <= 1.0, "about the same width");
    }

    #[cfg(target_vendor = "apple")]
    #[test]
    fn an_emoji_is_a_picture_in_its_own_colors() {
        let mut system = with_pictures();
        let mut scene = Scene::new();
        let paragraph = system.paragraph("a🎉🎉", STYLE);
        let inks = inks(&mut system, &paragraph, &mut scene);

        assert_eq!(inks.len(), 3);
        assert!(matches!(inks[0].1, Ink::Mask(_)));
        let (rect, Ink::Color(party)) = inks[1] else {
            panic!("a color glyph")
        };
        assert_eq!(inks[2].1, inks[1].1, "one image for both");
        assert_eq!(scene.images.len(), 1);
        let (_, image) = scene.images.slot(party.image).expect("the emoji's image");
        assert_eq!([image.width(), image.height()], [32, 32], "16 points at 2x");
        assert_eq!([rect.w, rect.h], [16.0, 16.0]);
        assert!(
            image
                .pixels()
                .chunks_exact(4)
                .all(|texel| texel[..3].iter().all(|channel| *channel <= texel[3])),
            "premultiplied"
        );
        assert!(image.pixels().chunks_exact(4).any(|texel| texel[3] == 255));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_located_font_spares_loading_every_font() {
        fn emoji(_: &str) -> Vec<PathBuf> {
            vec![PathBuf::from("/System/Library/Fonts/Apple Color Emoji.ttc")]
        }
        let mut system = with_pictures().with_locator(emoji);
        let paragraph = system.paragraph("go 🎉", STYLE);
        let inks = inks(&mut system, &paragraph, &mut Scene::new());

        assert!(!system.every_font);
        assert_eq!(inks.len(), 3);
        assert!(matches!(inks[2].1, Ink::Color(_)));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_locator_that_names_nothing_leaves_every_font_to_cover_it() {
        fn nothing(_: &str) -> Vec<PathBuf> {
            Vec::new()
        }
        let mut system = TextSystem::new().with_locator(nothing);
        let mut scene = Scene::new();

        let kanji = glyphs(&mut system, &mut scene, "日本");

        assert!(system.every_font);
        assert_eq!(kanji.len(), 2);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_platform_draws_a_color_glyph_of_a_font_that_keeps_colors() {
        fn draw(file: &Path, face: u32, glyph: u16, size: f32) -> Option<(Image, [i32; 2])> {
            assert!(file.ends_with("Apple Color Emoji.ttc"), "{file:?}");
            assert_eq!((face, size), (0, 32.0));
            assert_ne!(glyph, 0);
            Some((Image::new(4, 2, vec![255; 32])?, [-1, 3]))
        }
        let mut system = TextSystem::new();
        let paragraph = system.paragraph("a🎉", STYLE);
        let Layout::Lines(lines) = &paragraph.layout else {
            panic!("left-to-right text is laid out from words")
        };
        let mut keys = Vec::new();
        let words = &system.words;
        lines.place(
            0..1,
            paragraph.across(),
            20.0,
            2.0,
            words,
            |_, _, key, _, _| keys.push(key.key),
        );
        let (latin, emoji) = (keys[0], keys[1]);

        assert!(system.rasters.colors(&mut system.fonts, latin) == Colors::None);
        assert!(system.rasters.colors(&mut system.fonts, emoji) == Colors::Pictures);

        let mut images = Images::default();
        let raster = drawn(draw, &system.fonts, emoji, &mut images).expect("a picture");
        assert_eq!((raster.size, raster.left, raster.top), ([4, 2], -1, 3));
        assert_eq!(images.len(), 1);
    }
}
