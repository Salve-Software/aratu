//! Text: shapes the lines and rasterizes each glyph once into the scene's atlas.

mod lines;
mod words;

use aratu_scene::{Atlas, GlyphStyle, Rect, Rgba};
use cosmic_text::{
    Attrs, AttrsList, Buffer, CacheKey, FontSystem, Metrics, Shaping, SwashCache, SwashContent,
    fontdb,
};
use rustc_hash::FxHashMap;
use unicode_bidi::BidiClass;

use lines::Lines;
use words::Words;

/// Where each system keeps its interface font.
const INTERFACE_FONTS: &[&str] = &[
    "/System/Library/Fonts/SFNS.ttf",
    "/System/Library/Fonts/CoreUI/SFUI.ttf",
    "/System/Library/Fonts/Core/SFUI.ttf",
    "/system/fonts/Roboto-Regular.ttf",
];

/// Font size and line height in logical pixels, and the color.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextStyle {
    pub size: f32,
    pub line_height: f32,
    pub color: Rgba,
}

impl TextStyle {
    pub fn new(size: f32, color: Rgba) -> Self {
        Self {
            size,
            line_height: (size * 1.25).round(),
            color,
        }
    }
}

#[derive(Clone, Copy)]
struct Raster {
    atlas: [u16; 4],
    left: i32,
    top: i32,
}

/// Glyph images already in the atlas, by what was drawn; `None` for one that draws nothing.
struct Rasters {
    rasterizer: SwashCache,
    known: FxHashMap<CacheKey, Option<Raster>>,
}

impl Rasters {
    fn new() -> Self {
        Self {
            rasterizer: SwashCache::new(),
            known: FxHashMap::default(),
        }
    }

    fn get(&mut self, fonts: &mut FontSystem, key: CacheKey, atlas: &mut Atlas) -> Option<Raster> {
        if let Some(known) = self.known.get(&key) {
            return *known;
        }
        let raster = self
            .rasterizer
            .get_image_uncached(fonts, key)
            .filter(|image| image.content == SwashContent::Mask)
            .and_then(|image| {
                let region = atlas.allocate(image.placement.width, image.placement.height)?;
                atlas.write(region, &image.data);
                Some(Raster {
                    atlas: region,
                    left: image.placement.left,
                    top: image.placement.top,
                })
            });
        self.known.insert(key, raster);
        raster
    }
}

/// The interface font, the others when a text needs them, the words already shaped and what
/// is already in the atlas.
pub struct TextSystem {
    fonts: FontSystem,
    attrs: AttrsList,
    words: Words,
    rasters: Rasters,
    every_font: bool,
}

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
            db.load_system_fonts();
        }
        Self {
            fonts: font_system(db),
            attrs: AttrsList::new(&Attrs::new()),
            words: Words::default(),
            rasters: Rasters::new(),
            every_font,
        }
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
        if runs_left_to_right(text) {
            self.shape_lines(paragraph, text);
        } else {
            self.shape_buffer(paragraph, text);
        }
        self.wrap(paragraph);
    }

    fn shape_lines(&mut self, paragraph: &mut Paragraph, text: &str) {
        let size = paragraph.style.size;
        let lines = paragraph.layout.lines();
        lines.fill(text, size, &mut self.words, &mut self.fonts, &self.attrs);
        if !self.every_font && lines.has_missing_glyph() {
            self.load_every_font();
            lines.fill(text, size, &mut self.words, &mut self.fonts, &self.attrs);
        }
    }

    fn shape_buffer(&mut self, paragraph: &mut Paragraph, text: &str) {
        let metrics = Metrics::new(paragraph.style.size, paragraph.style.line_height);
        let shaped = paragraph.layout.shaped(&mut self.fonts, metrics);
        let buffer = &mut shaped.buffer;
        buffer.set_size(None, None);
        buffer.set_text(text, &Attrs::new(), Shaping::Advanced, None);
        buffer.shape_until_scroll(&mut self.fonts, false);
        if !self.every_font && has_missing_glyph(buffer) {
            self.load_every_font();
            buffer.set_text(text, &Attrs::new(), Shaping::Advanced, None);
            buffer.shape_until_scroll(&mut self.fonts, false);
        }
        shaped.unwrapped_width = unwrapped_width(buffer);
    }

    fn load_every_font(&mut self) {
        let lean = std::mem::replace(&mut self.fonts, font_system(fontdb::Database::new()));
        let (_, mut db) = lean.into_locale_and_db();
        db.load_system_fonts();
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

    /// Emits one glyph per visible character, relative to the corner of the paragraph.
    pub fn emit(
        &mut self,
        paragraph: &Paragraph,
        scale: f32,
        atlas: &mut Atlas,
        mut emit: impl FnMut(Rect, GlyphStyle),
    ) {
        let color = paragraph.style.color;
        let Self {
            fonts,
            words,
            rasters,
            ..
        } = self;
        let mut place = |baseline: i32, key: CacheKey, left: i32, down: i32| {
            if let Some(raster) = rasters.get(fonts, key, atlas) {
                let [x, y, width, height] = raster.atlas;
                let rect = Rect::new(
                    (left + raster.left) as f32 / scale,
                    (baseline + down - raster.top) as f32 / scale,
                    f32::from(width) / scale,
                    f32::from(height) / scale,
                );
                emit(rect, GlyphStyle::new(x, y, width, height, color));
            }
        };
        match &paragraph.layout {
            Layout::Lines(lines) => {
                lines.place(paragraph.style.line_height, scale, words, place);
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
        emit: impl FnMut(Rect, GlyphStyle),
    ) -> (f32, f32) {
        let mut paragraph = self.paragraph(text, style);
        self.set_width(&mut paragraph, max_width);
        self.emit(&paragraph, scale, atlas, emit);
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
    pub fn color(&self) -> Rgba {
        self.style.color
    }

    /// Applies to the glyphs emitted from now on; those already in the scene do not change.
    pub fn set_color(&mut self, color: Rgba) {
        self.style.color = color;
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

    const STYLE: TextStyle = TextStyle {
        size: 16.0,
        line_height: 20.0,
        color: Rgba::BLACK,
    };

    fn glyphs(system: &mut TextSystem, atlas: &mut Atlas, text: &str) -> Vec<(Rect, GlyphStyle)> {
        let mut out = Vec::new();
        system.lay_out(text, STYLE, None, 1.0, atlas, |rect, glyph| {
            out.push((rect, glyph))
        });
        out
    }

    fn emitted(
        system: &mut TextSystem,
        paragraph: &Paragraph,
        atlas: &mut Atlas,
    ) -> Vec<(Rect, GlyphStyle)> {
        let mut out = Vec::new();
        system.emit(paragraph, 2.0, atlas, |rect, glyph| out.push((rect, glyph)));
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
        for style in [STYLE, TextStyle::new(13.0, Rgba::WHITE)] {
            for text in texts {
                for width in widths {
                    let mut words = system.paragraph(text, style);
                    let mut cosmic = shaped_by_cosmic_text(&mut system, text, style);
                    system.set_width(&mut words, width);
                    system.set_width(&mut cosmic, width);
                    assert!(matches!(words.layout, Layout::Lines(_)), "{text:?}");
                    assert_eq!(words.extent(), cosmic.extent(), "{text:?} at {width:?}");
                    assert_eq!(
                        emitted(&mut system, &words, &mut atlas),
                        emitted(&mut system, &cosmic, &mut atlas),
                        "{text:?} at {width:?}"
                    );
                }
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
        system.emit(&paragraph, 1.0, &mut atlas, |_, _| panic!("stale glyph"));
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
        system.emit(&paragraph, 1.0, &mut atlas, |_, _| emitted += 1);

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
        system.emit(&paragraph, 2.0, &mut atlas, |_, _| {});
        let emitted = emitting.elapsed();
        let again = Instant::now();
        system.set_text(&mut paragraph, "Aratu 1 of 180 lit");
        system.emit(&paragraph, 2.0, &mut atlas, |_, _| {});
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
            system.lay_out("M", STYLE, None, scale, atlas, |rect, glyph| {
                first.get_or_insert((rect, glyph));
            });
            first.expect("one glyph")
        };

        let (rect_1x, glyph_1x) = at(1.0, &mut atlas);
        let (rect_2x, glyph_2x) = at(2.0, &mut atlas);

        assert!(glyph_2x.atlas[2] > glyph_1x.atlas[2], "more texels across");
        assert!((rect_2x.w - rect_1x.w).abs() <= 1.0, "about the same width");
    }
}
