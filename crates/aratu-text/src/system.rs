use std::borrow::Cow;
use std::cell::RefCell;
use std::ops::Range;

use aratu_fonts::{FontFamily, Platform};
use aratu_scene::{Image, Rect};

use crate::glyph_cache::GlyphCache;
use crate::icons::Icon;
use crate::lines;
use crate::lines::Row;
use crate::paragraph::{Change, Paragraph, Position};
use crate::spans::Span;
use crate::style::TextStyle;
use crate::typesetter::Typesetter;

/// Lays out text. Holds the open fonts, the shaped words and the drawn glyphs.
pub struct TextSystem {
    pub(crate) typesetter: RefCell<Typesetter>,
    pub(crate) glyphs: GlyphCache,
    rows: Vec<Row>,
}

/// Decodes a PNG to the size, in pixels, at which it is shown.
pub type PictureDecoder = fn(&[u8], [u32; 2]) -> Option<Image>;

impl Default for TextSystem {
    fn default() -> Self {
        Self::new()
    }
}

// Shorter texts are laid out again as a whole, which takes less than comparing them.
const MIN_INCREMENTAL_BYTES: usize = 512;
const OBJECT: &str = "\u{fffc}";

impl TextSystem {
    /// Creates a system that has only the interface font.
    pub fn new() -> Self {
        Self {
            typesetter: RefCell::new(Typesetter::new()),
            glyphs: GlyphCache::new(),
            rows: Vec::new(),
        }
    }

    /// Sets the platform that provides fallback fonts and the glyphs Aratu cannot draw.
    pub fn with_platform(mut self, platform: Platform) -> Self {
        self.typesetter.get_mut().fonts.platform = platform;
        self
    }

    /// Sets the default family of what is laid out from now on; `None` is the interface font.
    pub fn set_family(&mut self, family: Option<&'static FontFamily>) {
        self.typesetter.get_mut().family = family;
    }

    /// Forgets the drawn glyphs, which are in the scene that `emit` got, to go on with another.
    pub fn leave_scene(&mut self) {
        self.glyphs.clear();
    }

    /// Sets the decoder for fonts that store their color glyphs as PNG.
    pub fn with_picture_decoder(mut self, decode: PictureDecoder) -> Self {
        self.glyphs.decode = Some(decode);
        self
    }

    /// Creates a paragraph with no width limit.
    pub fn paragraph(&mut self, text: impl Into<String>, style: TextStyle) -> Paragraph {
        let mut paragraph = Paragraph::new(style);
        self.reset(&mut paragraph, text, style);
        paragraph
    }

    /// Replaces the text and the style of a paragraph and removes its width limit.
    pub fn reset(&mut self, paragraph: &mut Paragraph, text: impl Into<String>, style: TextStyle) {
        self.set_spans(paragraph, text, Vec::new(), style);
    }

    /// Replaces the content of a paragraph with styled spans, each with the byte offset where it
    /// ends.
    pub fn set_spans(
        &mut self,
        paragraph: &mut Paragraph,
        text: impl Into<String>,
        spans: Vec<(usize, Span)>,
        style: TextStyle,
    ) {
        paragraph.content.text = Cow::Owned(text.into());
        paragraph.content.icon = None;
        paragraph.content.spans = spans;
        self.set_style(paragraph, style);
    }

    /// Replaces the content of a paragraph with an icon.
    pub fn set_icon(&mut self, paragraph: &mut Paragraph, icon: Icon, style: TextStyle) {
        paragraph.content.text = Cow::Borrowed(OBJECT);
        paragraph.content.icon = Some(icon);
        paragraph.content.spans.clear();
        let line_height = style.size;
        self.set_style(
            paragraph,
            TextStyle {
                line_height,
                ..style
            },
        );
    }

    /// Changes the style of a paragraph and removes its width limit.
    pub fn restyle(&mut self, paragraph: &mut Paragraph, style: TextStyle) {
        match paragraph.content.icon {
            Some(icon) => self.set_icon(paragraph, icon, style),
            None => self.set_style(paragraph, style),
        }
    }

    fn set_style(&mut self, paragraph: &mut Paragraph, style: TextStyle) {
        paragraph.content.style = style;
        paragraph.width = None;
        self.lay_out(paragraph);
    }

    /// Replaces the text of a paragraph. In a long one, only the lines that changed are laid out
    /// again.
    pub fn set_text(&mut self, paragraph: &mut Paragraph, text: impl Into<String>) {
        let content = &mut paragraph.content;
        let was_plain = content.icon.is_none() && content.spans.is_empty();
        content.icon = None;
        content.spans.clear();
        let old = std::mem::replace(&mut content.text, Cow::Owned(text.into()));
        let may_keep_lines = was_plain && old.len() >= MIN_INCREMENTAL_BYTES;
        if !may_keep_lines || !self.lay_out_changes(paragraph, &old) {
            self.lay_out(paragraph);
        }
    }

    fn lay_out_changes(&mut self, paragraph: &mut Paragraph, old: &str) -> bool {
        let (mut shaper, _) = self.typesetter.get_mut().shaper(&paragraph.content);
        let Some(change) = paragraph.lines.update(old, &mut shaper) else {
            return false;
        };
        paragraph.change.merge(change);
        self.wrap(paragraph);
        true
    }

    fn lay_out(&mut self, paragraph: &mut Paragraph) {
        let typesetter = self.typesetter.get_mut();
        typesetter.choose_fonts(&mut paragraph.content);
        let content = &paragraph.content;
        let lines = &mut paragraph.lines;
        let mut misses_glyphs = |typesetter: &mut Typesetter| {
            let (mut shaper, _) = typesetter.shaper(content);
            lines.build(&mut shaper, content.style.max_lines);
            shaper.misses_glyphs
        };
        if misses_glyphs(typesetter) {
            typesetter.load_fallbacks(content);
            misses_glyphs(typesetter);
        }
        paragraph.change = Change::All;
        self.wrap(paragraph);
    }

    fn wrap(&mut self, paragraph: &mut Paragraph) {
        if !paragraph.lines.keeps_rows_at(paragraph.width) {
            let (mut shaper, _) = self.typesetter.get_mut().shaper(&paragraph.content);
            paragraph.lines.wrap(&mut shaper);
            paragraph.change = Change::All;
        }
    }

    /// Sets the width at which rows wrap.
    pub fn set_width(&mut self, paragraph: &mut Paragraph, width: Option<f32>) {
        if paragraph.width != width {
            paragraph.width = width;
            self.wrap(paragraph);
        }
    }

    /// Returns the width and height the paragraph would have at `width`.
    pub fn size_at(&mut self, paragraph: &mut Paragraph, width: Option<f32>) -> (f32, f32) {
        if paragraph.change == Change::All {
            self.set_width(paragraph, width);
            return paragraph.extent();
        }
        let line_height = paragraph.line_height();
        let (width, rows) = paragraph.lines.known_size_at(width).unwrap_or_else(|| {
            let (mut shaper, _) = self.typesetter.get_mut().shaper(&paragraph.content);
            (paragraph.lines).measure_at(width, &mut shaper, &mut self.rows)
        });
        (width, rows as f32 * line_height)
    }

    /// Returns the distance from the top to the first baseline at `width`.
    pub fn baseline_at(&mut self, paragraph: &Paragraph, width: Option<f32>) -> f32 {
        let size = paragraph.content.style.size;
        let typesetter = self.typesetter.get_mut();
        let font = typesetter.first_font(&paragraph.content);
        let (mut shaper, shaped) = typesetter.shaper(&paragraph.content);
        let row = (paragraph.lines).first_row_at(width, &mut shaper, &mut self.rows);
        let extremes = match row {
            Some(row) if !row.is_empty() => {
                paragraph.lines.shape_row(&row, &mut shaper, shaped);
                shaped.extremes(size, shaper.fonts)
            }
            _ => {
                let font = shaper.fonts.instance(font);
                (size * font.ascent, size * font.descent)
            }
        };
        lines::placement::baseline(paragraph.line_height(), extremes)
    }

    /// Returns the x, the top and the height of the caret.
    pub fn caret(&self, paragraph: &Paragraph, at: Position) -> [f32; 3] {
        let mut typesetter = self.typesetter.borrow_mut();
        let (mut shaper, shaped) = typesetter.shaper(&paragraph.content);
        let row = paragraph.lines.row_at(at);
        let across = paragraph.alignment();
        let x = (paragraph.lines).caret(row, at, across, &mut shaper, shaped);
        let height = paragraph.line_height();
        [x, row as f32 * height, height]
    }

    /// Returns the caret position nearest to a point.
    pub fn position_at(&self, paragraph: &Paragraph, x: f32, y: f32) -> Position {
        let mut typesetter = self.typesetter.borrow_mut();
        let (mut shaper, shaped) = typesetter.shaper(&paragraph.content);
        let row = (y / paragraph.line_height()).max(0.0) as usize;
        let across = paragraph.alignment();
        (paragraph.lines).position_at(row, x, across, &mut shaper, shaped)
    }

    /// Calls `each` with the rectangles that cover a range of the text, row by row.
    pub fn highlight(
        &self,
        paragraph: &Paragraph,
        range: Range<usize>,
        mut each: impl FnMut(Rect),
    ) {
        let height = paragraph.line_height();
        let across = paragraph.alignment();
        for row in paragraph.lines.rows_over(&range) {
            let parts = {
                let mut typesetter = self.typesetter.borrow_mut();
                let (mut shaper, shaped) = typesetter.shaper(&paragraph.content);
                (paragraph.lines).highlight_row(row, &range, across, &mut shaper, shaped)
            };
            for [from, to] in parts {
                each(Rect::new(from, row as f32 * height, to - from, height));
            }
        }
    }

    /// Returns the width and height of a text wrapped at `max_width`.
    pub fn measure(&mut self, text: &str, style: TextStyle, max_width: Option<f32>) -> (f32, f32) {
        let mut paragraph = self.paragraph(text, style);
        self.set_width(&mut paragraph, max_width);
        paragraph.extent()
    }
}
