use std::borrow::Cow;
use std::cell::RefCell;
use std::ops::Range;
use std::path::PathBuf;

use aratu_fonts::{FontFamily, Platform};
use aratu_scene::{Image, RareVec, Rect, Rgba};

use crate::drawn::Apart;
use crate::glyph_cache::GlyphCache;
use crate::icons::Icon;
use crate::lines::Rows;
use crate::paragraph::{Change, Paragraph, Position};
use crate::spans::Span;
use crate::style::TextStyle;
use crate::styled_lines::StyledLine;
use crate::styled_lines::stack::StyledLines;
use crate::tones::Tones;
use crate::typesetter::Typesetter;

/// Lays out text. Holds the open fonts, the shaped words and the drawn glyphs.
pub struct TextSystem {
    pub(crate) typesetter: RefCell<Typesetter>,
    pub(crate) glyphs: GlyphCache,
    pub(crate) apart: Option<Box<Apart>>,
    rows: Rows,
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
            apart: None,
            rows: Rows::new(),
        }
    }

    /// Sets the platform that provides fallback fonts and the glyphs Aratu cannot draw.
    pub fn with_platform(mut self, platform: Platform) -> Self {
        let typesetter = self.typesetter.get_mut();
        typesetter.change(|own| own.fonts.platform = platform);
        self.glyphs.tones = platform.letter_gamma.map(Tones::new);
        self
    }

    /// Takes another upright and another italic font for the interface font, before a text is laid out: those
    /// of a phone, for what was done on it.
    pub fn with_interface(mut self, files: [PathBuf; 2]) -> Self {
        let typesetter = self.typesetter.get_mut();
        typesetter.change(|own| own.fonts.set_interface(files));
        self
    }

    /// Shows the icons that have another drawing on Android with that, on a computer that plays what was done
    /// there.
    pub fn with_icons_of_android(mut self) -> Self {
        self.typesetter.get_mut().fonts.icons_are_those_of_android = true;
        self
    }

    /// Sets the default family of what is laid out from now on; `None` is the interface font.
    pub fn set_family(&mut self, family: Option<&'static FontFamily>) {
        self.typesetter.get_mut().change(|own| own.family = family);
    }

    /// Sets what the user adds to the weight of every text, for what is laid out from now on.
    pub fn set_added_weight(&mut self, added: i16) {
        let typesetter = self.typesetter.get_mut();
        typesetter.change(|own| own.fonts.added_weight = added);
    }

    /// Sets how many pixels a point has, for what is laid out from now on. Returns whether what was
    /// laid out before has another size than it would have now.
    pub fn set_scale(&mut self, scale: f32) -> bool {
        let typesetter = self.typesetter.get_mut();
        let before = typesetter.scale;
        typesetter.change(|own| own.scale = scale);
        let snaps_letters = || typesetter.styles.iter().any(|style| style.snaps_letters);
        before != scale && (typesetter.fonts.platform.has_whole_pixel_rows || snaps_letters())
    }

    /// Returns the height of a row of a text in this style, in points.
    pub fn line_height(&mut self, style: TextStyle) -> f32 {
        self.typesetter.get_mut().settle(&style).row_box.height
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

    /// Like `reset`, in the memory of the text that the paragraph had.
    pub fn rewrite(&mut self, paragraph: &mut Paragraph, text: &str, style: TextStyle) {
        let mut own = std::mem::take(&mut paragraph.content.text).into_owned();
        own.clear();
        own.push_str(text);
        self.reset(paragraph, own, style);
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
        paragraph.styled = None;
        paragraph.content.spans = spans.into();
        self.restyle(paragraph, style);
    }

    /// Replaces the content of a paragraph with an icon.
    pub fn set_icon(&mut self, paragraph: &mut Paragraph, icon: Icon, style: TextStyle) {
        paragraph.content.text = Cow::Borrowed(OBJECT);
        paragraph.content.icon = Some(icon);
        paragraph.content.spans.clear();
        paragraph.styled = None;
        self.restyle(paragraph, style);
    }

    /// Changes the style of a paragraph and removes its width limit.
    pub fn restyle(&mut self, paragraph: &mut Paragraph, style: TextStyle) {
        paragraph.content.style = style;
        paragraph.width = None;
        match &mut paragraph.styled {
            Some(lines) => {
                lines.restyle(self, style);
                paragraph.change = Change::All;
            }
            None => self.lay_out(paragraph),
        }
    }

    /// Replaces some lines of a paragraph by others, each with a look of its own. A paragraph that had
    /// no such lines has none at first.
    pub fn set_lines(
        &mut self,
        paragraph: &mut Paragraph,
        lines: Range<usize>,
        by: Vec<StyledLine>,
    ) {
        let content = &mut paragraph.content;
        let own = paragraph.styled.get_or_insert_with(|| {
            (content.icon, content.spans) = (None, RareVec::default());
            let lines = StyledLines::new(content.style, paragraph.width, content.is_mirrored);
            Box::new(Box::new(lines))
        });
        if own.count() == 0 {
            content.text = Cow::Borrowed("");
        }
        let (bytes, goes_on) = (own.bytes_of(&lines), lines.end < own.count());
        let mut new = String::new();
        for (at, line) in by.iter().enumerate() {
            if !goes_on && lines.start + at > 0 {
                new.push('\n');
            }
            new.push_str(&line.text);
            if goes_on {
                new.push('\n');
            }
        }
        content.text.to_mut().replace_range(bytes, &new);
        paragraph.change.merge(own.replace(self, lines, by));
    }

    /// Says whether a paragraph stands in what runs from right to left. It starts at the right then, and
    /// an icon that is `directional` points the other way.
    pub fn mirror(&mut self, paragraph: &mut Paragraph, is_mirrored: bool) {
        if paragraph.content.is_mirrored != is_mirrored {
            paragraph.set_mirrored(is_mirrored);
            match &mut paragraph.styled {
                Some(lines) => {
                    lines.mirror(self, is_mirrored);
                    paragraph.change = Change::All;
                }
                None => self.lay_out(paragraph),
            }
        }
    }

    /// Changes the color of a paragraph. Returns whether its glyphs have to be emitted again, as they
    /// are not those of before in another color.
    pub fn recolor(&self, paragraph: &mut Paragraph, color: Rgba) -> bool {
        let before = std::mem::replace(&mut paragraph.content.style.color, color);
        if let Some(lines) = &mut paragraph.styled {
            lines.recolor(color);
        }
        let has_letters = paragraph.icon().is_none();
        let has_other_tone = || self.glyphs.tone_of(before) != self.glyphs.tone_of(color);
        paragraph.has_spans() || has_letters && has_other_tone()
    }

    /// Replaces the text of a paragraph. In a long one, only the lines that changed are laid out
    /// again.
    pub fn set_text(&mut self, paragraph: &mut Paragraph, text: impl Into<String>) {
        let content = &mut paragraph.content;
        let was_plain = content.icon.is_none() && content.spans.is_empty();
        let was_plain = paragraph.styled.take().is_none() && was_plain;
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
        self.fit_rows(paragraph);
        self.wrap(paragraph);
        true
    }

    fn lay_out(&mut self, paragraph: &mut Paragraph) {
        let typesetter = self.typesetter.get_mut();
        typesetter.choose_fonts(&mut paragraph.content);
        let content = &paragraph.content;
        let lines = &mut paragraph.lines;
        let mut misses_glyphs = |typesetter: &mut Typesetter| {
            let scale = typesetter.scale;
            let (mut shaper, _) = typesetter.shaper(content);
            let direction = content.is_mirrored;
            lines.build(&mut shaper, &content.style, (scale, direction));
            shaper.misses_glyphs
        };
        if misses_glyphs(typesetter) {
            typesetter.load_fallbacks(content);
            misses_glyphs(typesetter);
        }
        paragraph.change = Change::All;
        self.fit_rows(paragraph);
        self.wrap(paragraph);
    }

    fn fit_rows(&mut self, paragraph: &mut Paragraph) {
        let typesetter = self.typesetter.get_mut();
        let row_box = typesetter.row_box(&paragraph.content, &paragraph.lines);
        if std::mem::replace(&mut paragraph.row_box, row_box) != row_box {
            paragraph.change = Change::All;
        }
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
            match &mut paragraph.styled {
                Some(lines) => {
                    lines.set_width(self, width);
                    paragraph.change = Change::All;
                }
                None => self.wrap(paragraph),
            }
        }
    }

    /// Returns the width and height the paragraph would have at `width`.
    pub fn size_at(&mut self, paragraph: &mut Paragraph, width: Option<f32>) -> (f32, f32) {
        if paragraph.change == Change::All {
            self.set_width(paragraph, width);
            return paragraph.extent();
        }
        if let Some(lines) = &mut paragraph.styled {
            return lines.size_at(self, width);
        }
        let line_height = paragraph.line_height();
        let (width, rows) = paragraph.lines.known_size_at(width).unwrap_or_else(|| {
            let (mut shaper, _) = self.typesetter.get_mut().shaper(&paragraph.content);
            (paragraph.lines).measure_at(width, &mut shaper, &mut self.rows)
        });
        (width, rows as f32 * line_height)
    }

    /// Returns the x, the top and the height of the caret.
    pub fn caret(&self, paragraph: &Paragraph, at: Position) -> [f32; 3] {
        if let Some(lines) = &paragraph.styled {
            return lines.caret(self, at);
        }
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
        if let Some(lines) = &paragraph.styled {
            return lines.position_at(self, [x, y]);
        }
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
        if let Some(lines) = &paragraph.styled {
            return lines.highlight(self, range).into_iter().for_each(each);
        }
        let (lines, height) = (&paragraph.lines, paragraph.line_height());
        let across = paragraph.alignment();
        let edge = across.width.unwrap_or_else(|| lines.width());
        for row in lines.rows_over(&range) {
            let mut cover = |[from, to]: [f32; 2]| {
                each(Rect::new(from, row as f32 * height, to - from, height));
            };
            if let Some(whole) = lines.whole_row(row, &range, across, edge) {
                cover(whole);
                continue;
            }
            let parts = {
                let mut typesetter = self.typesetter.borrow_mut();
                let (mut shaper, shaped) = typesetter.shaper(&paragraph.content);
                lines.highlight_row(row, &range, (across, edge), &mut shaper, shaped)
            };
            parts.into_iter().for_each(cover);
        }
    }

    /// Returns the width and height of a text wrapped at `max_width`.
    pub fn measure(&mut self, text: &str, style: TextStyle, max_width: Option<f32>) -> (f32, f32) {
        let mut paragraph = self.paragraph(text, style);
        self.set_width(&mut paragraph, max_width);
        paragraph.extent()
    }
}
