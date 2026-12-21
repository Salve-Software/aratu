//! Text: shapes the lines and rasterizes each glyph once into the scene's atlas.

mod color;
mod lines;
mod words;

use aratu_scene::{Atlas, GlyphStyle, Image, ImageStyle, Images, Rect, Rgba};
use std::ops::Range;
use std::path::{Path, PathBuf};

use cosmic_text::{
    Attrs, AttrsList, Buffer, CacheKey, Cursor, Ellipsize, EllipsizeHeightLimit, FontSystem,
    Metrics, Shaping, SubpixelBin, SwashCache, SwashContent, SwashImage, fontdb,
};
use rustc_hash::FxHashMap;
use unicode_bidi::BidiClass;

use lines::Lines;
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

/// Font size and line height in logical pixels, color, weight, slant, alignment and the most
/// lines shown: the last one shown ends with an ellipsis when text is left out. An `editable`
/// paragraph keeps where each glyph came from in the text, for carets and selections.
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

/// The attributes cosmic-text shapes a weight and slant with.
struct FontStyle {
    weight: Weight,
    italic: bool,
    attrs: Attrs<'static>,
    list: AttrsList,
}

impl FontStyle {
    fn new(weight: Weight, italic: bool) -> Self {
        let slant = match italic {
            true => fontdb::Style::Italic,
            false => fontdb::Style::Normal,
        };
        let attrs = Attrs::new().weight(fontdb::Weight(weight.0)).style(slant);
        Self {
            weight,
            italic,
            list: AttrsList::new(&attrs),
            attrs,
        }
    }
}

/// What a glyph is drawn with: a coverage mask in the atlas, tinted by the text's color, or a
/// picture in its own colors, as emoji are.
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
    Color { image: u32, size: [u16; 2] },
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
                image,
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

/// Puts an image the text system rasterized into the atlas or among the scene's images.
fn stored(image: &SwashImage, atlas: &mut Atlas, images: &mut Images) -> Option<Raster> {
    let (width, height) = (image.placement.width, image.placement.height);
    let pixels = match image.content {
        SwashContent::Mask => {
            let region = atlas.allocate(width, height)?;
            atlas.write(region, &image.data);
            Pixels::Mask(region)
        }
        SwashContent::Color => colored(
            Image::new(width, height, premultiplied(&image.data))?,
            images,
        )?,
        SwashContent::SubpixelMask => return None,
    };
    Some(Raster {
        pixels,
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
        image: images.insert(image).slot(),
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

/// Glyph images already in the atlas or among the scene's images, by what was drawn; `None` for
/// one that draws nothing. A color glyph's image stays for as long as the text system, and serves
/// every subpixel offset of it: a picture is placed on whole pixels.
struct Rasters {
    rasterizer: SwashCache,
    known: FxHashMap<CacheKey, Option<Raster>>,
    draw: Option<ColorRasterizer>,
    colors: FxHashMap<fontdb::ID, Colors>,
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
        }
    }

    fn get(
        &mut self,
        fonts: &mut FontSystem,
        key: CacheKey,
        atlas: &mut Atlas,
        images: &mut Images,
    ) -> Option<Raster> {
        if let Some(known) = self.known.get(&key) {
            return *known;
        }
        let upright = CacheKey {
            x_bin: SubpixelBin::Zero,
            y_bin: SubpixelBin::Zero,
            ..key
        };
        if let Some(Some(raster)) = self.known.get(&upright)
            && matches!(raster.pixels, Pixels::Color { .. })
        {
            let raster = *raster;
            self.known.insert(key, Some(raster));
            return Some(raster);
        }
        let image = self.rasterizer.get_image_uncached(fonts, key);
        let read = image
            .as_ref()
            .is_some_and(|image| image.content == SwashContent::Color);
        let colored = match self.colors(fonts, key) {
            _ if read => None,
            Colors::None => None,
            Colors::Layers => painted(fonts, key, images),
            Colors::Drawings => self.draw.and_then(|draw| drawn(draw, fonts, key, images)),
        };
        let raster = colored.or_else(|| stored(&image?, atlas, images));
        if let Some(color) = raster.filter(|raster| matches!(raster.pixels, Pixels::Color { .. })) {
            self.known.insert(upright, Some(color));
        }
        self.known.insert(key, raster);
        raster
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

/// The interface font, the others when a text needs them, the words already shaped and what
/// is already in the atlas.
pub struct TextSystem {
    fonts: FontSystem,
    styles: Vec<FontStyle>,
    words: Words,
    rasters: Rasters,
    every_font: bool,
    locate: Option<FontLocator>,
    located: Vec<PathBuf>,
}

/// Names the files of installed fonts that draw a text the system font does not, as the
/// platform's own fallback would.
pub type FontLocator = fn(&str) -> Vec<PathBuf>;

/// Draws a color glyph in a format the text system does not read, from its font's file, its
/// face there, its glyph and its size in pixels: a premultiplied image, and its left edge from
/// the pen and top edge from the baseline.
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
        Self {
            fonts: font_system(db),
            styles: vec![FontStyle::new(Weight::REGULAR, false)],
            words: Words::default(),
            rasters: Rasters::new(),
            every_font,
            locate: None,
            located: Vec::new(),
        }
    }

    /// Draws with `draw` the color glyphs whose bitmaps the text system does not read, as the
    /// emoji of iOS.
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

    /// Shapes and lays out without a width limit, then wraps at the paragraph's width if the
    /// lines do not fit in it.
    fn shape(&mut self, paragraph: &mut Paragraph, text: &str) {
        if !paragraph.style.editable && runs_left_to_right(text) {
            self.shape_lines(paragraph, text);
        } else {
            self.shape_buffer(paragraph, text);
        }
        self.wrap(paragraph);
    }

    fn style_of(&mut self, weight: Weight, italic: bool) -> u16 {
        let known = |style: &FontStyle| style.weight == weight && style.italic == italic;
        let index = match self.styles.iter().position(known) {
            Some(index) => index,
            None => {
                self.styles.push(FontStyle::new(weight, italic));
                self.styles.len() - 1
            }
        };
        u16::try_from(index).expect("fewer than 65,536 font styles")
    }

    fn shape_lines(&mut self, paragraph: &mut Paragraph, text: &str) {
        let style = paragraph.style;
        let index = self.style_of(style.weight, style.italic);
        let lines = paragraph.layout.lines();
        let mut located = false;
        loop {
            let mut shaper = Shaper {
                fonts: &mut self.fonts,
                words: &mut self.words,
                attrs: &self.styles[usize::from(index)].list,
                style: index,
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
        let index = usize::from(self.style_of(style.weight, style.italic));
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
        let attrs = &self.styles[index].attrs;
        buffer.set_text(text, attrs, Shaping::Advanced, align);
        buffer.shape_until_scroll(&mut self.fonts, false);
        let mut located = false;
        while !self.every_font && has_missing_glyph(buffer) {
            self.widen(text, &mut located);
            let attrs = &self.styles[index].attrs;
            buffer.set_text(text, attrs, Shaping::Advanced, align);
            buffer.shape_until_scroll(&mut self.fonts, false);
        }
        shaped.unwrapped_width = match style.align {
            Align::Start => unwrapped_width(buffer),
            Align::Center | Align::End => None,
        };
    }

    /// Loads more fonts for text the loaded ones miss: first the ones the locator names, once,
    /// then every font.
    fn widen(&mut self, text: &str, located: &mut bool) {
        if !std::mem::replace(located, true) && self.load_located(text) {
            return;
        }
        self.load_every_font();
    }

    /// Loads the files the locator names for `text` that are not loaded yet; `false` when there
    /// were none.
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

    /// Emits one glyph per visible character, relative to the corner of the paragraph. Masks go
    /// into `atlas` and color glyphs into `images`, each once.
    pub fn emit(
        &mut self,
        paragraph: &Paragraph,
        scale: f32,
        atlas: &mut Atlas,
        images: &mut Images,
        mut emit: impl FnMut(Rect, Ink),
    ) {
        let color = paragraph.style.color;
        let Self {
            fonts,
            words,
            rasters,
            ..
        } = self;
        let mut place = |baseline: i32, key: CacheKey, left: i32, down: i32| {
            if let Some(raster) = rasters.get(fonts, key, atlas, images) {
                let [width, height] = raster.size();
                let rect = Rect::new(
                    (left + raster.left) as f32 / scale,
                    (baseline + down - raster.top) as f32 / scale,
                    f32::from(width) / scale,
                    f32::from(height) / scale,
                );
                emit(rect, raster.ink(color));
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
                        let physical = glyph.physical((0.0, 0.0), scale);
                        place(baseline, physical.cache_key, physical.x, physical.y);
                    }
                }
            }
        }
    }

    /// Width and height the text takes up, wrapping lines at `max_width` when given.
    pub fn measure(&mut self, text: &str, style: TextStyle, max_width: Option<f32>) -> (f32, f32) {
        let mut paragraph = self.paragraph(text, style);
        self.set_width(&mut paragraph, max_width);
        paragraph.extent()
    }

    /// Shapes, wraps and emits in one go, for text that will not change.
    pub fn lay_out(
        &mut self,
        text: &str,
        style: TextStyle,
        max_width: Option<f32>,
        scale: f32,
        atlas: &mut Atlas,
        images: &mut Images,
        emit: impl FnMut(Rect, Ink),
    ) -> (f32, f32) {
        let mut paragraph = self.paragraph(text, style);
        self.set_width(&mut paragraph, max_width);
        self.emit(&paragraph, scale, atlas, images, emit);
        paragraph.extent()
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

/// Whether every character runs left to right or takes the direction around it, with no
/// direction controls, tabs or separators inside a line.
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

/// The widest line, when every line runs left to right: those keep their glyph positions at
/// any width that fits them.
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

/// Left-to-right text is laid out from cached words; text with right-to-left runs, by
/// cosmic-text.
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

    /// Where a caret before byte `index` stands: its x, and the top and height of its line.
    /// `None` unless the paragraph is editable.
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

    /// The byte nearest to a point of the paragraph, for a caret put there; `None` unless the
    /// paragraph is editable.
    pub fn index_at(&self, x: f32, y: f32) -> Option<usize> {
        let Layout::Shaped(shaped) = &self.layout else {
            return None;
        };
        shaped.buffer.hit(x, y).map(|cursor| cursor.index)
    }

    /// Calls `each` with a rectangle per line covering the text between two bytes; nothing
    /// unless the paragraph is editable.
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

    fn glyphs(system: &mut TextSystem, atlas: &mut Atlas, text: &str) -> Vec<(Rect, GlyphStyle)> {
        let mut out = Vec::new();
        system.lay_out(
            text,
            STYLE,
            None,
            1.0,
            atlas,
            &mut Images::default(),
            |rect, ink| out.push((rect, mask(ink))),
        );
        out
    }

    fn emitted(
        system: &mut TextSystem,
        paragraph: &Paragraph,
        atlas: &mut Atlas,
    ) -> Vec<(Rect, GlyphStyle)> {
        let mut out = Vec::new();
        system.emit(
            paragraph,
            2.0,
            atlas,
            &mut Images::default(),
            |rect, ink| out.push((rect, mask(ink))),
        );
        out
    }

    fn inks(system: &mut TextSystem, paragraph: &Paragraph, atlas: &mut Atlas) -> Vec<(Rect, Ink)> {
        let mut out = Vec::new();
        system.emit(
            paragraph,
            2.0,
            atlas,
            &mut Images::default(),
            |rect, ink| out.push((rect, ink)),
        );
        out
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
        let mut atlas = Atlas::new(1024, 1024);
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
                        inks(&mut system, &words, &mut atlas),
                        inks(&mut system, &cosmic, &mut atlas),
                        "{text:?} at {width:?}"
                    );
                }
            }
        }
    }

    fn first_glyph_x(system: &mut TextSystem, paragraph: &Paragraph) -> f32 {
        let mut atlas = Atlas::new(256, 256);
        emitted(system, paragraph, &mut atlas)
            .first()
            .expect("a visible glyph")
            .0
            .x
    }

    #[test]
    fn bold_text_is_wider_and_has_rasters_of_its_own() {
        let mut system = TextSystem::new();
        let mut atlas = Atlas::new(512, 512);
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
        let regular = emitted(&mut system, &regular, &mut atlas);
        let bold = emitted(&mut system, &bold, &mut atlas);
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
        let mut atlas = Atlas::new(512, 512);
        let style = TextStyle {
            max_lines: Some(1),
            ..STYLE
        };
        let mut paragraph = system.paragraph("abcdefghij", style);
        let (unwrapped, _) = paragraph.extent();

        system.set_width(&mut paragraph, Some(unwrapped / 2.0));

        let glyphs = emitted(&mut system, &paragraph, &mut atlas);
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

        system.paragraph("crab", TextStyle::new(30.0, Rgba::BLACK));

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
        let mut atlas = Atlas::new(256, 256);
        let mut paragraph = system.paragraph("one two", STYLE);
        let (unwrapped, height) = paragraph.extent();
        let before = emitted(&mut system, &paragraph, &mut atlas);

        system.set_width(&mut paragraph, Some(unwrapped.ceil()));

        let Layout::Lines(lines) = &paragraph.layout else {
            panic!("left-to-right text is laid out from words");
        };
        assert_eq!(lines.limit(), None, "not broken again");
        assert_eq!(paragraph.extent(), (unwrapped, height));
        assert_eq!(emitted(&mut system, &paragraph, &mut atlas), before);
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
        let mut atlas = Atlas::new(64, 64);
        system.emit(
            &paragraph,
            1.0,
            &mut atlas,
            &mut Images::default(),
            |_, _| panic!("stale glyph"),
        );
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
        let mut atlas = Atlas::new(256, 256);

        let placed = glyphs(&mut system, &mut atlas, "a b c");

        assert_eq!(placed.len(), 3, "spaces draw nothing");
        assert!(placed[0].0.x < placed[1].0.x && placed[1].0.x < placed[2].0.x);
        for (rect, _) in &placed {
            assert!(rect.w > 0.0 && rect.h > 0.0);
            assert!(
                rect.y >= 0.0 && rect.y + rect.h <= 20.0,
                "inside the line: {rect:?}"
            );
        }
        assert!(atlas.is_dirty());
    }

    #[test]
    fn a_repeated_glyph_is_rasterized_once() {
        let mut system = TextSystem::new();
        let mut atlas = Atlas::new(256, 256);

        let placed = glyphs(&mut system, &mut atlas, "aa");
        atlas.take_dirty();
        let again = glyphs(&mut system, &mut atlas, "a");

        assert_eq!(placed[0].1.atlas, placed[1].1.atlas);
        assert_eq!(again[0].1.atlas, placed[0].1.atlas);
        assert!(!atlas.is_dirty(), "nothing new to rasterize");
    }

    #[test]
    fn a_paragraph_is_measured_and_rewritten_without_starting_over() {
        let mut system = TextSystem::new();
        let mut atlas = Atlas::new(256, 256);
        let mut paragraph = system.paragraph("12", STYLE);
        let (two_digits, _) = paragraph.extent();

        system.set_text(&mut paragraph, "123");
        let (three_digits, height) = paragraph.extent();
        let mut emitted = 0;
        system.emit(
            &paragraph,
            1.0,
            &mut atlas,
            &mut Images::default(),
            |_, _| emitted += 1,
        );

        assert!(three_digits > two_digits);
        assert_eq!(height, 20.0);
        assert_eq!(emitted, 3);
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn text_the_interface_font_does_not_cover_brings_in_the_other_fonts() {
        let mut system = TextSystem::new();
        let mut atlas = Atlas::new(256, 256);
        assert!(!system.every_font, "starts with the interface font alone");

        let latin = glyphs(&mut system, &mut atlas, "Aratu");
        assert_eq!(latin.len(), 5);
        assert!(!system.every_font);

        let kanji = glyphs(&mut system, &mut atlas, "日本");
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
        let mut atlas = Atlas::new(1024, 1024);
        let shaping = Instant::now();
        let mut paragraph = system.paragraph("Aratu 0 of 180 lit", STYLE);
        let shaped = shaping.elapsed();
        let emitting = Instant::now();
        let mut images = Images::default();
        system.emit(&paragraph, 2.0, &mut atlas, &mut images, |_, _| {});
        let emitted = emitting.elapsed();
        let again = Instant::now();
        system.set_text(&mut paragraph, "Aratu 1 of 180 lit");
        system.emit(&paragraph, 2.0, &mut atlas, &mut images, |_, _| {});
        println!(
            "fonts {fonts:?}, first shape {shaped:?}, first emit {emitted:?}, next label {:?}",
            again.elapsed()
        );
    }

    #[test]
    fn a_denser_display_gets_more_texels_for_the_same_logical_size() {
        let mut system = TextSystem::new();
        let mut atlas = Atlas::new(256, 256);
        let mut at = |scale: f32, atlas: &mut Atlas| {
            let mut first = None;
            system.lay_out(
                "M",
                STYLE,
                None,
                scale,
                atlas,
                &mut Images::default(),
                |rect, ink| {
                    first.get_or_insert((rect, mask(ink)));
                },
            );
            first.expect("one glyph")
        };

        let (rect_1x, glyph_1x) = at(1.0, &mut atlas);
        let (rect_2x, glyph_2x) = at(2.0, &mut atlas);

        assert!(glyph_2x.atlas[2] > glyph_1x.atlas[2], "more texels across");
        assert!((rect_2x.w - rect_1x.w).abs() <= 1.0, "about the same width");
    }

    #[cfg(target_vendor = "apple")]
    #[test]
    fn an_emoji_is_a_picture_in_its_own_colors() {
        let mut system = TextSystem::new();
        let mut atlas = Atlas::new(256, 256);
        let mut images = Images::default();
        let paragraph = system.paragraph("a🎉🎉", STYLE);
        let mut inks = Vec::new();
        system.emit(&paragraph, 2.0, &mut atlas, &mut images, |rect, ink| {
            inks.push((rect, ink))
        });

        assert_eq!(inks.len(), 3);
        assert!(matches!(inks[0].1, Ink::Mask(_)));
        let (rect, Ink::Color(party)) = inks[1] else {
            panic!("a color glyph")
        };
        assert_eq!(inks[2].1, inks[1].1, "one image for both");
        assert_eq!(images.len(), 1);
        let (_, image) = images.slot(party.image).expect("the emoji's image");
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
        let mut atlas = Atlas::new(256, 256);
        let mut images = Images::default();
        let paragraph = system.paragraph("go 🎉", STYLE);
        let mut inks = Vec::new();
        system.emit(&paragraph, 2.0, &mut atlas, &mut images, |_, ink| {
            inks.push(ink)
        });

        assert!(!system.every_font);
        assert_eq!(inks.len(), 3);
        assert!(matches!(inks[2], Ink::Color(_)));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_locator_that_names_nothing_leaves_every_font_to_cover_it() {
        fn nothing(_: &str) -> Vec<PathBuf> {
            Vec::new()
        }
        let mut system = TextSystem::new().with_locator(nothing);
        let mut atlas = Atlas::new(256, 256);

        let kanji = glyphs(&mut system, &mut atlas, "日本");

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
