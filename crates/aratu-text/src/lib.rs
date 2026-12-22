//! Text: shapes the lines and rasterizes each glyph once into the scene's atlas.

mod bitmap;
mod breaks;
mod color;
mod fonts;
mod icons;
mod lines;
mod rasters;
#[cfg(test)]
mod tests;
mod words;

use std::ops::Range;

pub use aratu_fonts::FontFamily;
pub use icons::Icon;

use aratu_fonts::Platform;
use aratu_scene::{GlyphStyle, Image, ImageStyle, Rect, Rgba, Room, Scene};
use harfrust::{Feature, Tag};
use unicode_segmentation::UnicodeSegmentation;

use fonts::{Asked, Fonts};
use lines::{Across, Lines, Row};
use rasters::{AtlasFull, GlyphKey, Rasters};
use words::{Glyph, Shaper, Words};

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

/// How a text looks. With no `family` it is set in the one of the text system, if it has any.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextStyle {
    pub family: Option<&'static FontFamily>,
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
            family: None,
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
}

/// What a style asks of fonts, and the ones it is set in: that of its family first, if it has one,
/// and then the interface font.
struct FontStyle {
    family: Option<&'static FontFamily>,
    asked: Asked,
    apart: bool,
    tabular: bool,
    cuts: Vec<u16>,
    features: Vec<Feature>,
}

/// What every font is told: this crate spreads the glyphs itself.
const UNTRACKED: (&[u8; 4], u32) = (b"trak", 0);
/// What a font is told for letters kept apart, which make no ligatures, and for digits of one width.
const APART: [(&[u8; 4], u32); 2] = [(b"liga", 0), (b"clig", 0)];
const TABULAR: (&[u8; 4], u32) = (b"tnum", 1);

impl FontStyle {
    fn new(style: TextStyle, asked: Asked, cuts: Vec<u16>) -> Self {
        let (apart, tabular) = (style.letter_spacing != 0.0, style.tabular);
        let apart_from = APART.into_iter().filter(|_| apart);
        let told = std::iter::once(UNTRACKED).chain(apart_from);
        let told = told.chain(tabular.then_some(TABULAR));
        Self {
            family: style.family,
            asked,
            apart,
            tabular,
            cuts,
            features: told
                .map(|(tag, value)| Feature::new(Tag::new(tag), value, ..))
                .collect(),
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

/// The fonts opened so far, the words already shaped and the glyphs already drawn.
pub struct TextSystem {
    family: Option<&'static FontFamily>,
    fonts: Fonts,
    styles: Vec<FontStyle>,
    words: Words,
    rows: Vec<Row>,
    rasters: Rasters,
}

/// Decodes the PNG of a color glyph, no larger than it takes to show it so wide and so tall.
pub type PictureDecoder = fn(&[u8], [u32; 2]) -> Option<Image>;

impl Default for TextSystem {
    fn default() -> Self {
        Self::new()
    }
}

impl TextSystem {
    /// Draws with the interface font alone, and only what it has, until it is told of a platform.
    pub fn new() -> Self {
        Self {
            family: None,
            fonts: Fonts::new(),
            styles: Vec::new(),
            words: Words::default(),
            rows: Vec::new(),
            rasters: Rasters::new(),
        }
    }

    /// Asks a platform for the fonts of what the interface font lacks, and for what they do not tell.
    pub fn with_platform(mut self, platform: Platform) -> Self {
        self.fonts.platform = platform;
        self
    }

    /// Sets the texts that ask for no family in one, or in the interface font.
    pub fn with_family(mut self, family: Option<&'static FontFamily>) -> Self {
        self.family = family;
        self
    }

    /// Shows the color glyphs a font keeps as PNG, which `decode` reads.
    pub fn with_picture_decoder(mut self, decode: PictureDecoder) -> Self {
        self.rasters.decode = Some(decode);
        self
    }

    /// Shapes `text` with no width limit; the paragraph keeps the result to be reused.
    pub fn paragraph(&mut self, text: &str, style: TextStyle) -> Paragraph {
        let mut paragraph = Paragraph::new(style);
        self.shape(&mut paragraph, text);
        paragraph
    }

    /// Reuses a paragraph for a new label, with no width constraint from the previous layout.
    pub fn reset(&mut self, paragraph: &mut Paragraph, text: &str, style: TextStyle) {
        (paragraph.style, paragraph.width) = (style, None);
        paragraph.icon = None;
        self.shape(paragraph, text);
    }

    /// Has an icon be all there is in a paragraph, as wide and as tall as the text would be large.
    pub fn set_icon(&mut self, paragraph: &mut Paragraph, icon: Icon, style: TextStyle) {
        (paragraph.style, paragraph.width) = (style, None);
        paragraph.style.line_height = style.size;
        paragraph.icon = Some(icon);
        let glyph = Glyph::square(self.fonts.icon(icon));
        paragraph.lines.hold(glyph, style.size);
        paragraph.change = Change::All;
        paragraph.wrap();
    }

    /// Lays what a paragraph has out again in another style: its icon, or its `text`.
    pub fn restyle(&mut self, paragraph: &mut Paragraph, text: &str, style: TextStyle) {
        match paragraph.icon {
            Some(icon) => self.set_icon(paragraph, icon, style),
            None => self.reset(paragraph, text, style),
        }
    }

    /// Gives a paragraph whose text was `old` another; of a long one, lays out only what changed.
    pub fn set_text(&mut self, paragraph: &mut Paragraph, old: &str, text: &str) {
        if old.len() < LONG || !self.shape_change(paragraph, old, text) {
            self.shape(paragraph, text);
        }
    }

    /// Lays out the lines of a text that are not as in `old`; `false` when that is not enough.
    fn shape_change(&mut self, paragraph: &mut Paragraph, old: &str, text: &str) -> bool {
        let number = self.style_of(paragraph.style);
        let shaper = &mut self.shaper(paragraph.style, number);
        let Some(change) = paragraph.lines.refill(old, text, shaper) else {
            return false;
        };
        paragraph.change.join(change);
        paragraph.wrap();
        true
    }

    /// Lays out without a width limit, then wraps if the lines do not fit the paragraph's.
    fn shape(&mut self, paragraph: &mut Paragraph, text: &str) {
        let style = paragraph.style;
        let number = self.style_of(style);
        let mut fill = |system: &mut Self| {
            let shaper = &mut system.shaper(style, number);
            (paragraph.lines).fill(text, style.size, style.max_lines, shaper);
            paragraph.lines.misses_glyphs()
        };
        if fill(self) {
            self.widen(text, number);
            fill(self);
        }
        paragraph.change = Change::All;
        paragraph.wrap();
    }

    /// Finds the fonts for what of a text those of a style lack, and has its words shaped again.
    fn widen(&mut self, text: &str, number: u16) {
        let style = &mut self.styles[usize::from(number)];
        let mut letters: Vec<&str> = Vec::new();
        for letter in text.graphemes(true) {
            let lacks = || self.fonts.choose(&style.cuts, letter).is_none();
            if !letters.contains(&letter) && lacks() {
                letters.push(letter);
            }
        }
        (self.fonts).find(&letters, text, style.asked, &mut style.cuts);
        self.words.forget_missed();
    }

    fn style_of(&mut self, style: TextStyle) -> u16 {
        let family = style.family.or(self.family);
        let style = TextStyle { family, ..style };
        let asked = Asked {
            weight: style.weight.0,
            italic: style.italic,
            size: (self.fonts).optical_size(family, style.italic, style.size),
        };
        let (apart, tabular) = (style.letter_spacing != 0.0, style.tabular);
        let alike = |known: &FontStyle| {
            let same = (known.asked, known.apart, known.tabular) == (asked, apart, tabular);
            same && known.family == family
        };
        let known = self.styles.iter().position(alike);
        let index = known.unwrap_or_else(|| {
            let own = family.and_then(|family| self.fonts.of_family(family, asked));
            let mut cuts: Vec<u16> = own.into_iter().collect();
            cuts.push(self.fonts.interface(asked));
            cuts.extend(self.fonts.found(asked));
            self.styles.push(FontStyle::new(style, asked, cuts));
            self.styles.len() - 1
        });
        assert!(index < 1 << 15, "fewer than 32,768 font styles");
        index as u16
    }

    fn shaper(&mut self, style: TextStyle, number: u16) -> Shaper<'_> {
        let font = &self.styles[usize::from(number)];
        Shaper {
            tracking: self.fonts.tracking(font.cuts[0], style.size) + style.spread(),
            fonts: &mut self.fonts,
            words: &mut self.words,
            style: font,
            number,
            size: style.size,
            spread: style.spread(),
            space: None,
            misses: false,
        }
    }

    /// Wraps the lines at `width`; lays out again only if the lines break differently there.
    pub fn set_width(&mut self, paragraph: &mut Paragraph, width: Option<f32>) {
        if paragraph.width != width {
            paragraph.width = width;
            paragraph.wrap();
        }
    }

    /// The width and height the paragraph would have in `width`; a new one is broken there at once.
    pub fn size_in(&mut self, paragraph: &mut Paragraph, width: Option<f32>) -> (f32, f32) {
        if paragraph.change != Change::All {
            let (width, rows) = paragraph.lines.size_in(width, &mut self.rows);
            return (width, rows as f32 * paragraph.style.line_height);
        }
        self.set_width(paragraph, width);
        paragraph.extent()
    }

    /// How far from the top the first row's baseline would be in `width`.
    pub fn baseline_in(&mut self, paragraph: &mut Paragraph, width: Option<f32>) -> f32 {
        let style = paragraph.style;
        let first = (paragraph.lines).first_extremes(width, &self.fonts, &mut self.rows);
        let extremes = first.unwrap_or_else(|| {
            let number = self.style_of(style);
            let cut = self.fonts.cut(self.styles[usize::from(number)].cuts[0]);
            (style.size * cut.ascent, style.size * cut.descent)
        });
        lines::baseline_in(style.line_height, extremes)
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
        let style = &paragraph.style;
        let (fonts, rasters) = (&self.fonts, &mut self.rasters);
        let mut full = Ok(());
        let place = |row: usize, baseline: i32, key: GlyphKey, left: i32, down: i32| {
            if full.is_err() && !rasters.has(&key) {
                return;
            }
            match rasters.get(fonts, key, scene) {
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
                        ink: raster.ink(style.color),
                    });
                }
                Ok(None) => {}
                Err(no_room) => full = Err(no_room),
            }
        };
        let across = paragraph.across();
        (paragraph.lines).place(rows, across, style.line_height, scale, fonts, place);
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

/// An already shaped text, which keeps the lines to measure and emit without shaping again.
pub struct Paragraph {
    style: TextStyle,
    width: Option<f32>,
    icon: Option<Icon>,
    lines: Lines,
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
    /// One with nothing in it, to be given a text or an icon.
    pub fn new(style: TextStyle) -> Self {
        Self {
            style,
            width: None,
            icon: None,
            lines: Lines::default(),
            change: Change::All,
        }
    }

    /// The icon that is all there is in it, if one is.
    pub fn icon(&self) -> Option<Icon> {
        self.icon
    }

    /// What changed in its rows since this was last asked, but for a new width to place them in.
    pub fn take_change(&mut self) -> Change {
        std::mem::take(&mut self.change)
    }

    /// Breaks the lines at its width, if they are not broken into the same rows already.
    fn wrap(&mut self) {
        if self.lines.wrap(self.width) {
            self.change = Change::All;
        }
    }

    /// The width its rows are placed across, when that is not just from the left.
    pub fn placed_across(&self) -> Option<f32> {
        let from_left = self.style.align == Align::Start && !self.lines.has_rtl();
        self.width.filter(|_| !from_left)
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
        self.lines.rows()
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
        let (row, x) = self.lines.caret(text, at, self.across());
        [x, row as f32 * height, height]
    }

    /// The place in the paragraph's `text` nearest to a point, for a caret put there.
    pub fn position_at(&self, text: &str, x: f32, y: f32) -> Position {
        let row = (y / self.style.line_height).max(0.0) as usize;
        self.lines.position_at(text, row, x, self.across())
    }

    /// Calls `each` with the rectangles of each row that has some of a range of the `text`.
    pub fn highlight(&self, text: &str, range: Range<usize>, mut each: impl FnMut(Rect)) {
        let height = self.style.line_height;
        (self.lines).highlight(text, range, self.across(), |row, from, to| {
            each(Rect::new(from, row as f32 * height, to - from, height));
        });
    }

    /// The narrowest the paragraph gets without breaking a word: its widest word.
    pub fn min_width(&self) -> f32 {
        self.lines.widest_word()
    }

    pub fn extent(&self) -> (f32, f32) {
        let height = self.lines.rows() as f32 * self.style.line_height;
        (self.lines.width(), height)
    }
}
