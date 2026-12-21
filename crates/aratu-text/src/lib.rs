//! Text: shapes the lines and rasterizes each glyph once into the scene's atlas.

mod color;
mod lines;
mod optical;
mod words;

use aratu_scene::{
    Atlas, GlyphStyle, Image, ImageId, ImageStyle, Images, Moves, Rect, Rgba, Room, Scene,
};
use std::ops::Range;
use std::path::{Path, PathBuf};

use cosmic_text::{
    Attrs, AttrsList, Buffer, CacheKey, CacheKeyFlags, Cursor, Ellipsize, EllipsizeHeightLimit,
    FontSystem, Metrics, Shaping, SubpixelBin, SwashCache, SwashContent, SwashImage, fontdb,
};
use rustc_hash::{FxHashMap, FxHashSet};
use unicode_bidi::BidiClass;

use lines::Lines;
use optical::Optical;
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

/// How a text looks; an `editable` paragraph also keeps where each glyph came from in it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextStyle {
    pub size: f32,
    pub line_height: f32,
    pub color: Rgba,
    pub weight: Weight,
    pub italic: bool,
    pub align: Align,
    pub max_lines: Option<u32>,
    pub editable: bool,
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
            editable: false,
        }
    }
}

/// A weight and slant as cosmic-text takes them, and the cut of the interface font for them.
struct FontStyle {
    weight: Weight,
    italic: bool,
    cut: Option<u16>,
    attrs: Attrs<'static>,
    list: AttrsList,
}

/// What a glyph is known by once drawn: its font, size and place on the pixel, and its cut.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct GlyphKey {
    key: CacheKey,
    cut: Option<u16>,
}

impl FontStyle {
    fn new(weight: Weight, italic: bool, cut: Option<u16>) -> Self {
        let slant = match italic {
            true => fontdb::Style::Italic,
            false => fontdb::Style::Normal,
        };
        let attrs = Attrs::new().weight(fontdb::Weight(weight.0)).style(slant);
        Self {
            weight,
            italic,
            cut,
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

#[derive(Clone, Copy)]
struct Raster {
    pixels: Pixels,
    left: i32,
    top: i32,
}

#[derive(Clone, Copy)]
enum Pixels {
    Mask([u16; 4]),
    Color { image: ImageId, size: [u16; 2] },
}

impl Raster {
    fn size(&self) -> [u16; 2] {
        match self.pixels {
            Pixels::Mask([_, _, width, height]) => [width, height],
            Pixels::Color { size, .. } => size,
        }
    }

    fn ink(&self, color: Rgba) -> Ink {
        match self.pixels {
            Pixels::Mask([x, y, width, height]) => {
                Ink::Mask(GlyphStyle::new(x, y, width, height, color))
            }
            Pixels::Color {
                image,
                size: [width, height],
            } => Ink::Color(ImageStyle {
                source: [0, 0, width, height],
                image: image.slot(),
                radius: 0.0,
            }),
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

/// Puts a glyph's coverage in the atlas; `None` when it draws nothing or no atlas could hold it.
fn masked(image: &SwashImage, atlas: &mut Atlas) -> Result<Option<Raster>, AtlasFull> {
    let (width, height) = (image.placement.width, image.placement.height);
    if image.content != SwashContent::Mask
        || width.min(height) == 0
        || width.max(height) > Atlas::LARGEST
    {
        return Ok(None);
    }
    let region = atlas
        .allocate(width, height)
        .ok_or(AtlasFull([width, height]))?;
    atlas.write(region, &image.data);
    Ok(Some(Raster {
        pixels: Pixels::Mask(region),
        left: image.placement.left,
        top: image.placement.top,
    }))
}

/// Puts a color glyph the text system rasterized among the scene's images.
fn pictured(image: &SwashImage, images: &mut Images) -> Option<Raster> {
    let (width, height) = (image.placement.width, image.placement.height);
    let picture = Image::new(width, height, premultiplied(&image.data))?;
    Some(Raster {
        pixels: colored(picture, images)?,
        left: image.placement.left,
        top: image.placement.top,
    })
}

/// Paints a color glyph from the layers its font keeps.
fn painted(fonts: &mut FontSystem, key: CacheKey, images: &mut Images) -> Option<Raster> {
    let face = fonts.db().face(key.font_id)?.index;
    let font = fonts.get_font(key.font_id, key.font_weight)?;
    let size = f32::from_bits(key.font_size_bits);
    let glyph = color::paint(font.data(), face, key.glyph_id, size)?;
    let image = Image::new(glyph.width, glyph.height, glyph.texels)?;
    Some(Raster {
        pixels: colored(image, images)?,
        left: glyph.left,
        top: glyph.top,
    })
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
    let (image, [left, top]) = draw(file, face.index, key.glyph_id, size)?;
    Some(Raster {
        pixels: colored(image, images)?,
        left,
        top,
    })
}

fn colored(image: Image, images: &mut Images) -> Option<Pixels> {
    let size = [
        u16::try_from(image.width()).ok()?,
        u16::try_from(image.height()).ok()?,
    ];
    Some(Pixels::Color {
        image: images.insert(image),
        size,
    })
}

/// Straight-alpha RGBA, as color glyphs come, multiplied through by its alpha.
fn premultiplied(straight: &[u8]) -> Vec<u8> {
    let mut texels = straight.to_vec();
    for texel in texels.chunks_exact_mut(4) {
        let alpha = u16::from(texel[3]);
        for channel in &mut texel[..3] {
            *channel = ((u16::from(*channel) * alpha + 127) / 255) as u8;
        }
    }
    texels
}

/// Bytes of color glyphs under which none is dropped.
const COLOR_BUDGET: usize = 4 << 20;

/// Glyphs already in the atlas or among the scene's images; `None` for one that draws nothing.
struct Rasters {
    rasterizer: SwashCache,
    known: FxHashMap<GlyphKey, Option<Raster>>,
    draw: Option<ColorRasterizer>,
    colors: FxHashMap<fontdb::ID, Colors>,
    color_bytes: usize,
    color_budget: usize,
}

/// How a font keeps color glyphs whose bitmaps the rasterizer cannot read.
#[derive(Clone, Copy, PartialEq)]
enum Colors {
    None,
    Layers,
    Drawings,
}

const LAYERS_TABLE: u32 = u32::from_be_bytes(*b"COLR");
/// Tables of color bitmaps or vector drawings, which the platform draws if it can.
const DRAWING_TABLES: [u32; 3] = [
    u32::from_be_bytes(*b"sbix"),
    u32::from_be_bytes(*b"CBDT"),
    u32::from_be_bytes(*b"SVG "),
];

impl Rasters {
    fn new() -> Self {
        Self {
            rasterizer: SwashCache::new(),
            known: FxHashMap::default(),
            draw: None,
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
        if let Some((optical, cut)) = optical.zip(glyph.cut) {
            let size = f32::from_bits(key.font_size_bits);
            let offset = [key.x_bin, key.y_bin].map(|bin| bin.as_float());
            let leaning = key.flags.contains(CacheKeyFlags::FAKE_ITALIC);
            let image = optical.draw(cut, key.glyph_id, size, offset, leaning);
            let raster = match image {
                Some(image) => masked(&image, &mut scene.atlas)?,
                None => None,
            };
            self.known.insert(glyph, raster);
            return Ok(raster);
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
        let (atlas, images) = (&mut scene.atlas, &mut scene.images);
        let image = self.rasterizer.get_image_uncached(fonts, key);
        let read = image
            .as_ref()
            .is_some_and(|image| image.content == SwashContent::Color);
        let colored = match (self.colors(fonts, key), &image) {
            (_, Some(image)) if read => pictured(image, images),
            (Colors::Layers, _) => painted(fonts, key, images),
            (Colors::Drawings, _) => self.draw.and_then(|draw| drawn(draw, fonts, key, images)),
            (Colors::None, _) => None,
        };
        let raster = match (colored, image) {
            (Some(color), _) => {
                let [width, height] = color.size().map(usize::from);
                self.color_bytes += width * height * 4;
                self.known.insert(upright, Some(color));
                Some(color)
            }
            (None, Some(image)) => masked(&image, atlas)?,
            (None, None) => None,
        };
        self.known.insert(glyph, raster);
        Ok(raster)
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
            let Some(font) = fonts.get_font(key.font_id, key.font_weight) else {
                return Colors::None;
            };
            let font = font.as_swash();
            let has = |tag: &u32| font.table(*tag).is_some();
            match has(&LAYERS_TABLE) {
                true => Colors::Layers,
                false if DRAWING_TABLES.iter().any(has) => Colors::Drawings,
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
    rasters: Rasters,
    every_font: bool,
    locate: Option<FontLocator>,
    located: Vec<PathBuf>,
}

/// Names the files of installed fonts for a text, as the platform's own fallback would.
pub type FontLocator = fn(&str) -> Vec<PathBuf>;

/// Draws a glyph from its font file, face, index and size, with its left and top from the pen.
pub type ColorRasterizer = fn(&Path, u32, u16, f32) -> Option<(Image, [i32; 2])>;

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
            rasters: Rasters::new(),
            every_font,
            locate: None,
            located: Vec::new(),
        }
    }

    /// Draws with `draw` the color glyphs whose bitmaps the text system does not read.
    pub fn with_color_rasterizer(mut self, draw: ColorRasterizer) -> Self {
        self.rasters.draw = Some(draw);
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

    pub fn set_text(&mut self, paragraph: &mut Paragraph, text: &str) {
        self.shape(paragraph, text);
    }

    /// Lays out without a width limit, then wraps if the lines do not fit the paragraph's.
    fn shape(&mut self, paragraph: &mut Paragraph, text: &str) {
        if !paragraph.style.editable && runs_left_to_right(text) {
            self.shape_lines(paragraph, text);
        } else {
            self.shape_buffer(paragraph, text);
        }
        self.wrap(paragraph);
    }

    fn style_of(
        &mut self,
        TextStyle {
            weight,
            italic,
            size,
            ..
        }: TextStyle,
    ) -> u16 {
        let optical = self.optical.as_mut();
        let cut = optical.and_then(|optical| optical.cut(weight.0, size));
        let known =
            |style: &FontStyle| (style.weight, style.italic, style.cut) == (weight, italic, cut);
        let index = match self.styles.iter().position(known) {
            Some(index) => index,
            None => {
                self.styles.push(FontStyle::new(weight, italic, cut));
                self.styles.len() - 1
            }
        };
        u16::try_from(index).expect("fewer than 65,536 font styles")
    }

    fn shape_lines(&mut self, paragraph: &mut Paragraph, text: &str) {
        let style = paragraph.style;
        let number = self.style_of(style);
        let tracking = self.optical.as_ref();
        let tracking = tracking.map_or(0.0, |optical| optical.tracking(style.size));
        let lines = paragraph.layout.lines();
        let mut located = false;
        loop {
            let mut shaper = Shaper {
                fonts: &mut self.fonts,
                optical: self.optical.as_mut(),
                words: &mut self.words,
                style: &self.styles[usize::from(number)],
                number,
                tracking,
            };
            lines.fill(text, style.size, style.max_lines, &mut shaper);
            if self.every_font || !lines.has_missing_glyph() {
                break;
            }
            self.widen(text, &mut located);
        }
    }

    fn shape_buffer(&mut self, paragraph: &mut Paragraph, text: &str) {
        let style = paragraph.style;
        let index = usize::from(self.style_of(style));
        let spacing = self.spacing(style.size, index);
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

    /// Loads the fonts the locator names that are not loaded yet; `false` when there were none.
    fn load_located(&mut self, text: &str) -> bool {
        let Some(locate) = self.locate else {
            return false;
        };
        let fresh: Vec<PathBuf> = locate(text)
            .into_iter()
            .filter(|file| !self.located.contains(file))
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
            Layout::Lines(lines) => lines.wrap(width, &self.words),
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

    /// Puts in `out` a glyph per visible character, from the corner of the paragraph.
    pub fn emit(
        &mut self,
        paragraph: &Paragraph,
        scale: f32,
        scene: &mut Scene,
        out: &mut Vec<(Rect, Ink)>,
    ) {
        self.rasters.sweep_colors(scene);
        loop {
            out.clear();
            let Err(AtlasFull(size)) = self.place(paragraph, scale, scene, out) else {
                return;
            };
            let placed = out.iter().filter_map(|(_, ink)| match ink {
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

    /// Places the glyphs of a paragraph; past one the atlas has no room for, only known ones.
    fn place(
        &mut self,
        paragraph: &Paragraph,
        scale: f32,
        scene: &mut Scene,
        out: &mut Vec<(Rect, Ink)>,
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
        let mut place = |baseline: i32, key: GlyphKey, left: i32, down: i32| {
            if full.is_err() && !rasters.known.contains_key(&key) {
                return;
            }
            match rasters.get(fonts, optical.as_ref(), key, scene) {
                Ok(Some(raster)) => {
                    let [width, height] = raster.size();
                    let rect = Rect::new(
                        (left + raster.left) as f32 / scale,
                        (baseline + down - raster.top) as f32 / scale,
                        f32::from(width) / scale,
                        f32::from(height) / scale,
                    );
                    out.push((rect, raster.ink(color)));
                }
                Ok(None) => {}
                Err(no_room) => full = Err(no_room),
            }
        };
        match &paragraph.layout {
            Layout::Lines(lines) => {
                let style = &paragraph.style;
                lines.place(
                    style.align,
                    paragraph.width,
                    style.line_height,
                    scale,
                    words,
                    place,
                );
            }
            Layout::Shaped(shaped) => {
                for run in shaped.buffer.layout_runs() {
                    let baseline = (run.line_y * scale).round() as i32;
                    for glyph in run.glyphs {
                        let x = (glyph.x + glyph.font_size * glyph.x_offset) * scale;
                        let physical = glyph.physical((snapped(x, scale) - x, 0.0), scale);
                        let key = GlyphKey {
                            key: physical.cache_key,
                            cut: None,
                        };
                        place(baseline, key, physical.x, physical.y);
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
}

impl Paragraph {
    /// The size of its font, in points.
    pub fn size(&self) -> f32 {
        self.style.size
    }

    pub fn color(&self) -> Rgba {
        self.style.color
    }

    /// Applies to the glyphs emitted from now on; those already in the scene do not change.
    pub fn set_color(&mut self, color: Rgba) {
        self.style.color = color;
    }

    /// The x, top and height of a caret before byte `index`; `None` unless the text is editable.
    pub fn caret(&self, index: usize) -> Option<[f32; 3]> {
        let Layout::Shaped(shaped) = &self.layout else {
            return None;
        };
        let mut end = None;
        for run in shaped.buffer.layout_runs() {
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

    /// The byte nearest to a point, for a caret put there; `None` unless the text is editable.
    pub fn index_at(&self, x: f32, y: f32) -> Option<usize> {
        let Layout::Shaped(shaped) = &self.layout else {
            return None;
        };
        shaped.buffer.hit(x, y).map(|cursor| cursor.index)
    }

    /// Calls `each` with a rectangle per line between two bytes, if the paragraph is editable.
    pub fn highlight(&self, range: Range<usize>, mut each: impl FnMut(Rect)) {
        let Layout::Shaped(shaped) = &self.layout else {
            return;
        };
        for run in shaped.buffer.layout_runs() {
            let start = Cursor::new(run.line_i, range.start);
            let end = Cursor::new(run.line_i, range.end);
            for (x, width) in run.highlight(start, end) {
                each(Rect::new(x, run.line_top, width, run.line_height));
            }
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
            Layout::Lines(lines) => (lines.width(), lines.height(self.style.line_height)),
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
        editable: false,
    };

    fn inks(system: &mut TextSystem, paragraph: &Paragraph, scene: &mut Scene) -> Vec<(Rect, Ink)> {
        let mut out = Vec::new();
        system.emit(paragraph, 2.0, scene, &mut out);
        out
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
            let mut out = Vec::new();
            system.emit(&paragraph, 3.0, &mut scene, &mut out);
            assert_eq!(out.len(), text.len(), "{size} points, weight {}", weight.0);
            shown(&mut scene, &out);
        }
        let (width, height) = scene.atlas.size();
        assert!(width == 1024 && height > 256, "{width} by {height}");
    }

    #[test]
    fn a_dense_display_takes_two_offsets_of_a_glyph_and_others_four() {
        let text = "iiiiiiiiiiiiiiiiiiiiiiii";
        let offsets = |scale: f32, editable: bool| {
            let mut system = TextSystem::new();
            let style = TextStyle { editable, ..STYLE };
            let paragraph = system.paragraph(text, style);
            let mut out = Vec::new();
            system.emit(&paragraph, scale, &mut Scene::new(), &mut out);
            assert_eq!(out.len(), text.len());
            system.rasters.known.len()
        };

        for editable in [false, true] {
            assert_eq!(offsets(2.0, editable), 4, "editable: {editable}");
            assert_eq!(offsets(2.625, editable), 2, "editable: {editable}");
            assert_eq!(offsets(3.0, editable), 2, "editable: {editable}");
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
                    system.emit(&paragraph, scale, &mut scene, &mut out);
                    spent += start.elapsed();
                    drawn += out.len();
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
        let mut system = TextSystem::new();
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

    const EDITABLE: TextStyle = TextStyle {
        editable: true,
        ..STYLE
    };

    #[test]
    fn a_caret_stands_between_the_glyphs_around_its_byte() {
        let mut system = TextSystem::new();
        let paragraph = system.paragraph("crab", EDITABLE);
        let (width, _) = paragraph.extent();
        let (cr, _) = system.measure("cr", STYLE, None);

        let start = paragraph.caret(0).expect("an editable paragraph");
        let middle = paragraph.caret(2).expect("an editable paragraph");
        let end = paragraph.caret(4).expect("an editable paragraph");

        assert_eq!(start, [0.0, 0.0, 20.0]);
        assert!(
            (middle[0] - cr).abs() < 0.5,
            "{middle:?} against {cr}, give or take the kerning of r and a"
        );
        assert!((end[0] - width).abs() < 0.01, "{end:?} against {width}");
    }

    #[test]
    fn an_empty_editable_paragraph_has_a_caret_at_its_start() {
        let mut system = TextSystem::new();
        let paragraph = system.paragraph("", EDITABLE);
        assert_eq!(paragraph.caret(0), Some([0.0, 0.0, 20.0]));
    }

    #[test]
    fn a_point_maps_to_the_nearest_byte_and_back() {
        let mut system = TextSystem::new();
        let paragraph = system.paragraph("crab", EDITABLE);
        let [x, _, _] = paragraph.caret(2).expect("an editable paragraph");

        assert_eq!(paragraph.index_at(x + 0.5, 10.0), Some(2));
        assert_eq!(paragraph.index_at(-5.0, 10.0), Some(0));
        assert_eq!(paragraph.index_at(500.0, 10.0), Some(4));
    }

    #[test]
    fn a_highlight_covers_the_bytes_between_two_carets() {
        let mut system = TextSystem::new();
        let paragraph = system.paragraph("hello crab", EDITABLE);
        let [from, _, _] = paragraph.caret(6).expect("an editable paragraph");
        let [to, _, _] = paragraph.caret(10).expect("an editable paragraph");
        let mut rects = Vec::new();

        paragraph.highlight(6..10, |rect| rects.push(rect));

        assert_eq!(rects.len(), 1);
        assert!((rects[0].x - from).abs() < 0.01 && (rects[0].x + rects[0].w - to).abs() < 0.01);
        assert_eq!((rects[0].y, rects[0].h), (0.0, 20.0));
    }

    #[test]
    fn a_label_has_no_caret() {
        let mut system = TextSystem::new();
        let label = system.paragraph("crab", STYLE);
        assert_eq!(label.caret(0), None);
        assert_eq!(label.index_at(1.0, 1.0), None);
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
        assert_eq!(lines.limit(), None, "not broken again");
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

        system.set_text(&mut paragraph, "one two one two");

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

        system.set_text(&mut paragraph, "123");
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
        system.emit(&paragraph, 2.0, &mut scene, &mut out);
        let emitted = emitting.elapsed();
        let again = Instant::now();
        system.set_text(&mut paragraph, "Aratu 1 of 180 lit");
        system.emit(&paragraph, 2.0, &mut scene, &mut out);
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
            let mut out = Vec::new();
            system.emit(&paragraph, scale, &mut scene, &mut out);
            let (rect, ink) = out[0];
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
        let mut system = TextSystem::new();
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
        let mut system = TextSystem::new().with_locator(emoji);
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
        fn keys(paragraph: &Paragraph) -> Vec<CacheKey> {
            let Layout::Shaped(shaped) = &paragraph.layout else {
                panic!("shaped by cosmic-text")
            };
            shaped
                .buffer
                .layout_runs()
                .flat_map(|run| run.glyphs.iter())
                .map(|glyph| glyph.physical((0.0, 0.0), 2.0).cache_key)
                .collect()
        }
        let mut system = TextSystem::new();
        let style = TextStyle {
            editable: true,
            ..STYLE
        };
        let paragraph = system.paragraph("a🎉", style);
        let keys = keys(&paragraph);
        let (latin, emoji) = (keys[0], keys[1]);

        assert!(system.rasters.colors(&mut system.fonts, latin) == Colors::None);
        assert!(system.rasters.colors(&mut system.fonts, emoji) == Colors::Drawings);

        let mut images = Images::default();
        let raster = drawn(draw, &system.fonts, emoji, &mut images).expect("a picture");
        assert_eq!((raster.size(), raster.left, raster.top), ([4, 2], -1, 3));
        assert_eq!(images.len(), 1);
    }
}
