//! Lays texts out, with the fonts opened and the words shaped so far.

use aratu_fonts::{FontFamily, Platform};
use aratu_scene::Image;
use unicode_segmentation::UnicodeSegmentation;

use crate::fonts::{Asked, Fonts};
use crate::icons::Icon;
use crate::lines;
use crate::lines::Row;
use crate::paragraph::{Change, Paragraph};
use crate::rasters::Rasters;
use crate::spans::{Span, Spans};
use crate::style::{FontStyle, TextStyle};
use crate::words::{Glyph, Setting, Shaper, Words};

/// The fonts opened so far, the words already shaped and the glyphs already drawn.
pub struct TextSystem {
    family: Option<&'static FontFamily>,
    pub(crate) fonts: Fonts,
    pub(crate) styles: Vec<FontStyle>,
    pub(crate) words: Words,
    rows: Vec<Row>,
    pub(crate) rasters: Rasters,
}

/// Decodes the PNG of a color glyph, no larger than it takes to show it so wide and so tall.
pub type PictureDecoder = fn(&[u8], [u32; 2]) -> Option<Image>;

impl Default for TextSystem {
    fn default() -> Self {
        Self::new()
    }
}

/// Bytes of a text from which finding what changed in it costs less than laying out all of it.
const LONG: usize = 512;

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
        (paragraph.icon, paragraph.spans) = (None, Spans::default());
        self.shape(paragraph, text);
    }

    /// Has a paragraph hold a text of several spans, each told with the byte it ends before.
    pub fn set_spans(
        &mut self,
        paragraph: &mut Paragraph,
        text: &str,
        spans: Vec<(usize, Span)>,
        style: TextStyle,
    ) {
        (paragraph.style, paragraph.width) = (style, None);
        (paragraph.icon, paragraph.spans.all) = (None, spans);
        self.shape(paragraph, text);
        let ends = paragraph.spans.all.iter().map(|(end, _)| *end);
        paragraph.spans.ends = paragraph.lines.glyphs_before(ends);
    }

    /// Has an icon be all there is in a paragraph, as wide and as tall as the text would be large.
    pub fn set_icon(&mut self, paragraph: &mut Paragraph, icon: Icon, style: TextStyle) {
        (paragraph.style, paragraph.width) = (style, None);
        paragraph.style.line_height = style.size;
        (paragraph.icon, paragraph.spans) = (Some(icon), Spans::default());
        let glyph = Glyph::square(self.fonts.icon(icon), 0);
        paragraph.lines.hold(glyph, style.size);
        paragraph.change = Change::All;
        paragraph.wrap();
    }

    /// Lays what a paragraph has out again in another style: its icon, or its `text` and spans.
    pub fn restyle(&mut self, paragraph: &mut Paragraph, text: &str, style: TextStyle) {
        let spans = std::mem::take(&mut paragraph.spans.all);
        match paragraph.icon {
            Some(icon) => self.set_icon(paragraph, icon, style),
            None if spans.is_empty() => self.reset(paragraph, text, style),
            None => self.set_spans(paragraph, text, spans, style),
        }
    }

    /// Gives a paragraph whose text was `old` another; of a long one, lays out only what changed.
    pub fn set_text(&mut self, paragraph: &mut Paragraph, old: &str, text: &str) {
        (paragraph.icon, paragraph.spans) = (None, Spans::default());
        if old.len() < LONG || !self.shape_change(paragraph, old, text) {
            self.shape(paragraph, text);
        }
    }

    /// Lays out the lines of a text that are not as in `old`; `false` when that is not enough.
    pub(crate) fn shape_change(
        &mut self,
        paragraph: &mut Paragraph,
        old: &str,
        text: &str,
    ) -> bool {
        let number = self.style_of(paragraph.style);
        let shaper = &mut self.shaper(paragraph.style, number, &[]);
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
        let settings = self.settings_of(&paragraph.spans, style);
        let mut fill = |system: &mut Self| {
            let shaper = &mut system.shaper(style, number, &settings);
            (paragraph.lines).fill(text, style.size, style.max_lines, shaper);
            paragraph.lines.misses_glyphs()
        };
        if fill(self) {
            let mut from = 0;
            for Setting { until, number, .. } in &settings {
                self.widen(&text[from..*until], *number);
                from = *until;
            }
            if settings.is_empty() {
                self.widen(text, number);
            }
            fill(self);
        }
        paragraph.change = Change::All;
        paragraph.wrap();
    }

    /// The styles of the spans in a text of one, with those that go on in the same as one.
    fn settings_of(&mut self, spans: &Spans, style: TextStyle) -> Vec<Setting> {
        let mut settings: Vec<Setting> = Vec::with_capacity(spans.all.len());
        for (until, span) in &spans.all {
            let next = Setting {
                until: *until,
                number: self.style_of(span.in_text(style)),
                icon: span.icon.map(|icon| self.fonts.icon(icon)),
            };
            let goes_on = |last: &&mut Setting| {
                last.number == next.number && last.icon.is_none() && next.icon.is_none()
            };
            match settings.last_mut().filter(goes_on) {
                Some(last) => last.until = next.until,
                None => settings.push(next),
            }
        }
        settings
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

    pub(crate) fn style_of(&mut self, style: TextStyle) -> u16 {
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

    fn shaper<'a>(
        &'a mut self,
        style: TextStyle,
        number: u16,
        settings: &'a [Setting],
    ) -> Shaper<'a> {
        let font = &self.styles[usize::from(number)];
        Shaper {
            tracking: self.fonts.tracking(font.cuts[0], style.size) + style.spread(),
            fonts: &mut self.fonts,
            words: &mut self.words,
            styles: &self.styles,
            settings,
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
        lines::placing::baseline_in(style.line_height, extremes)
    }

    /// Width and height the text takes up, wrapping lines at `max_width` when given.
    pub fn measure(&mut self, text: &str, style: TextStyle, max_width: Option<f32>) -> (f32, f32) {
        let mut paragraph = self.paragraph(text, style);
        self.set_width(&mut paragraph, max_width);
        paragraph.extent()
    }
}
