use std::ops::Range;

use aratu_fonts::{FontFamily, Platform};
use aratu_scene::{Image, Rect};
use unicode_segmentation::UnicodeSegmentation;

use crate::fonts::{FontRequest, Fonts};
use crate::glyph_cache::GlyphCache;
use crate::icons::Icon;
use crate::lines;
use crate::lines::Row;
use crate::paragraph::{Change, Paragraph, Position};
use crate::spans::{Span, Spans};
use crate::style::{FontStyle, TextStyle};
use crate::words::{Glyph, Shaper, StyleRun, WordCache};

/// Lays out text. Holds the open fonts, the shaped words and the drawn glyphs.
pub struct TextSystem {
    family: Option<&'static FontFamily>,
    pub(crate) fonts: Fonts,
    pub(crate) styles: Vec<FontStyle>,
    pub(crate) words: WordCache,
    rows: Vec<Row>,
    pub(crate) glyphs: GlyphCache,
}

/// Decodes a PNG to the size, in pixels, at which it is shown.
pub type PictureDecoder = fn(&[u8], [u32; 2]) -> Option<Image>;

impl Default for TextSystem {
    fn default() -> Self {
        Self::new()
    }
}

// Shorter texts are shaped again as a whole, which takes less than comparing them.
const MIN_INCREMENTAL_BYTES: usize = 512;

impl TextSystem {
    /// Creates a system that has only the interface font.
    pub fn new() -> Self {
        Self {
            family: None,
            fonts: Fonts::new(),
            styles: Vec::new(),
            words: WordCache::default(),
            rows: Vec::new(),
            glyphs: GlyphCache::new(),
        }
    }

    /// Sets the platform that provides fallback fonts and the glyphs Aratu cannot draw.
    pub fn with_platform(mut self, platform: Platform) -> Self {
        self.fonts.platform = platform;
        self
    }

    /// Sets the default family of what is shaped from now on; `None` is the interface font.
    pub fn set_family(&mut self, family: Option<&'static FontFamily>) {
        self.family = family;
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
        paragraph.text = text.into();
        (paragraph.style, paragraph.width) = (style, None);
        (paragraph.icon, paragraph.spans.all) = (None, spans);
        self.shape(paragraph);
        let ends = paragraph.spans.all.iter().map(|(end, _)| *end);
        paragraph.spans.ends = paragraph.lines.glyphs_before(ends);
    }

    /// Replaces the content of a paragraph with an icon.
    pub fn set_icon(&mut self, paragraph: &mut Paragraph, icon: Icon, style: TextStyle) {
        paragraph.text.clear();
        (paragraph.style, paragraph.width) = (style, None);
        paragraph.style.line_height = style.size;
        (paragraph.icon, paragraph.spans) = (Some(icon), Spans::default());
        let glyph = Glyph::em_wide(self.fonts.icon_glyph(icon), 0);
        paragraph.lines.set_single_glyph(glyph, style.size);
        paragraph.change = Change::All;
        paragraph.wrap();
    }

    /// Changes the style of a paragraph and removes its width limit.
    pub fn restyle(&mut self, paragraph: &mut Paragraph, style: TextStyle) {
        if let Some(icon) = paragraph.icon {
            return self.set_icon(paragraph, icon, style);
        }
        let text = std::mem::take(&mut paragraph.text);
        let spans = std::mem::take(&mut paragraph.spans.all);
        self.set_spans(paragraph, text, spans, style);
    }

    /// Replaces the text of a paragraph. In a long one, only the lines that changed are shaped
    /// again.
    pub fn set_text(&mut self, paragraph: &mut Paragraph, text: impl Into<String>) {
        paragraph.icon = None;
        let spans = std::mem::take(&mut paragraph.spans.all);
        let old = std::mem::replace(&mut paragraph.text, text.into());
        let may_keep_lines = spans.is_empty() && old.len() >= MIN_INCREMENTAL_BYTES;
        if !may_keep_lines || !self.shape_changes(paragraph, &old) {
            self.shape(paragraph);
        }
    }

    fn shape_changes(&mut self, paragraph: &mut Paragraph, old: &str) -> bool {
        let style_index = self.font_style(paragraph.style);
        let shaper = &mut self.shaper(paragraph.style, style_index, &[]);
        let Some(change) = (paragraph.lines).update(old, &paragraph.text, shaper) else {
            return false;
        };
        paragraph.change.merge(change);
        paragraph.wrap();
        true
    }

    fn shape(&mut self, paragraph: &mut Paragraph) {
        let (style, text) = (paragraph.style, paragraph.text.as_str());
        let style_index = self.font_style(style);
        let runs = self.style_runs(&paragraph.spans, style);
        let mut fill = |system: &mut Self| {
            let shaper = &mut system.shaper(style, style_index, &runs);
            (paragraph.lines).build(text, style.size, style.max_lines, shaper);
            paragraph.lines.misses_glyphs()
        };
        if fill(self) {
            let mut from = 0;
            for StyleRun {
                end,
                style: style_index,
                ..
            } in &runs
            {
                self.load_fallbacks(&text[from..*end], *style_index);
                from = *end;
            }
            if runs.is_empty() {
                self.load_fallbacks(text, style_index);
            }
            fill(self);
        }
        paragraph.change = Change::All;
        paragraph.wrap();
    }

    fn style_runs(&mut self, spans: &Spans, style: TextStyle) -> Vec<StyleRun> {
        let mut runs: Vec<StyleRun> = Vec::with_capacity(spans.all.len());
        for (end, span) in &spans.all {
            let next = StyleRun {
                end: *end,
                style: self.font_style(span.apply_to(style)),
                icon: span.icon.map(|icon| self.fonts.icon_glyph(icon)),
            };
            let continues = |last: &&mut StyleRun| {
                last.style == next.style && last.icon.is_none() && next.icon.is_none()
            };
            match runs.last_mut().filter(continues) {
                Some(last) => last.end = next.end,
                None => runs.push(next),
            }
        }
        runs
    }

    fn load_fallbacks(&mut self, text: &str, style_index: u16) {
        let style = &mut self.styles[usize::from(style_index)];
        let mut missing: Vec<&str> = Vec::new();
        for letter in text.graphemes(true) {
            let lacks = || self.fonts.font_for(&style.fonts, letter).is_none();
            if !missing.contains(&letter) && lacks() {
                missing.push(letter);
            }
        }
        (self.fonts).find_fallbacks(&missing, text, style.request, &mut style.fonts);
        self.words.forget_incomplete();
    }

    pub(crate) fn font_style(&mut self, style: TextStyle) -> u16 {
        let family = style.family.or(self.family);
        let style = TextStyle { family, ..style };
        let request = FontRequest {
            weight: style.weight.0,
            italic: style.italic,
            size: (self.fonts).optical_size(family, style.italic, style.size),
        };
        let (is_spaced, tabular) = (style.letter_spacing != 0.0, style.tabular);
        let is_same = |known: &FontStyle| {
            let same =
                (known.request, known.is_spaced, known.is_tabular) == (request, is_spaced, tabular);
            same && known.family == family
        };
        let known = self.styles.iter().position(is_same);
        let index = known.unwrap_or_else(|| {
            let own = family.and_then(|family| self.fonts.family_font(family, request));
            let mut fonts: Vec<u16> = own.into_iter().collect();
            fonts.push(self.fonts.interface_font(request));
            fonts.extend(self.fonts.known_fallbacks(request));
            self.styles.push(FontStyle::new(style, request, fonts));
            self.styles.len() - 1
        });
        assert!(index < 1 << 15, "fewer than 32,768 font styles");
        index as u16
    }

    fn shaper<'a>(
        &'a mut self,
        style: TextStyle,
        style_index: u16,
        runs: &'a [StyleRun],
    ) -> Shaper<'a> {
        let font = &self.styles[usize::from(style_index)];
        Shaper {
            tracking: self.fonts.tracking(font.fonts[0], style.size) + style.letter_spacing_ems(),
            fonts: &mut self.fonts,
            words: &mut self.words,
            styles: &self.styles,
            style_runs: runs,
            style_index,
            size: style.size,
            letter_spacing: style.letter_spacing_ems(),
            space: None,
            misses_glyphs: false,
        }
    }

    /// Sets the width at which rows wrap.
    pub fn set_width(&mut self, paragraph: &mut Paragraph, width: Option<f32>) {
        if paragraph.width != width {
            paragraph.width = width;
            paragraph.wrap();
        }
    }

    /// Returns the width and height the paragraph would have at `width`.
    pub fn size_at(&mut self, paragraph: &mut Paragraph, width: Option<f32>) -> (f32, f32) {
        if paragraph.change != Change::All {
            let (width, rows) = paragraph.lines.size_at(width, &mut self.rows);
            return (width, rows as f32 * paragraph.style.line_height);
        }
        self.set_width(paragraph, width);
        paragraph.extent()
    }

    /// Returns the distance from the top to the first baseline at `width`.
    pub fn baseline_at(&mut self, paragraph: &mut Paragraph, width: Option<f32>) -> f32 {
        let style = paragraph.style;
        let first = (paragraph.lines).first_row_extremes(width, &self.fonts, &mut self.rows);
        let extremes = first.unwrap_or_else(|| {
            let style_index = self.font_style(style);
            let font = self
                .fonts
                .instance(self.styles[usize::from(style_index)].fonts[0]);
            (style.size * font.ascent, style.size * font.descent)
        });
        lines::placement::baseline(style.line_height, extremes)
    }

    /// Returns the x, the top and the height of the caret.
    pub fn caret(&self, paragraph: &Paragraph, at: Position) -> [f32; 3] {
        let height = paragraph.style.line_height;
        let (row, x) = (paragraph.lines).caret(&paragraph.text, at, paragraph.alignment());
        [x, row as f32 * height, height]
    }

    /// Returns the caret position nearest to a point.
    pub fn position_at(&self, paragraph: &Paragraph, x: f32, y: f32) -> Position {
        let row = (y / paragraph.style.line_height).max(0.0) as usize;
        (paragraph.lines).position_at(&paragraph.text, row, x, paragraph.alignment())
    }

    /// Calls `each` with the rectangles that cover a range of the text, row by row.
    pub fn highlight(
        &self,
        paragraph: &Paragraph,
        range: Range<usize>,
        mut each: impl FnMut(Rect),
    ) {
        let (across, height) = (paragraph.alignment(), paragraph.style.line_height);
        (paragraph.lines).highlight(&paragraph.text, range, across, |row, from, to| {
            each(Rect::new(from, row as f32 * height, to - from, height));
        });
    }

    /// Returns the width and height of a text wrapped at `max_width`.
    pub fn measure(&mut self, text: &str, style: TextStyle, max_width: Option<f32>) -> (f32, f32) {
        let mut paragraph = self.paragraph(text, style);
        self.set_width(&mut paragraph, max_width);
        paragraph.extent()
    }
}
