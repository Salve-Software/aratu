//! Texto: forma as linhas e rasteriza cada glifo uma vez no atlas da cena.

use std::collections::HashMap;

use aratu_scene::{Atlas, GlyphStyle, Rect, Rgba};
use cosmic_text::{
    Attrs, Buffer, CacheKey, FontSystem, Metrics, Shaping, SwashCache, SwashContent, fontdb,
};

/// Onde cada sistema guarda a sua fonte de interface.
const INTERFACE_FONTS: &[&str] = &[
    "/System/Library/Fonts/SFNS.ttf",
    "/System/Library/Fonts/CoreUI/SFUI.ttf",
    "/System/Library/Fonts/Core/SFUI.ttf",
];

/// Tamanho da fonte e altura da linha em pixels lógicos, e a cor.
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

/// A fonte de interface, as outras quando um texto precisa delas, e o que já está no atlas.
pub struct TextSystem {
    fonts: FontSystem,
    rasterizer: SwashCache,
    rasters: HashMap<CacheKey, Option<Raster>>,
    every_font: bool,
}

impl Default for TextSystem {
    fn default() -> Self {
        Self::new()
    }
}

impl TextSystem {
    /// Lê só a fonte de interface; as demais ficam para o primeiro texto que ela não cobre.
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
            rasterizer: SwashCache::new(),
            rasters: HashMap::new(),
            every_font,
        }
    }

    /// Forma `text` sem limite de largura; o parágrafo guarda o resultado para ser reusado.
    pub fn paragraph(&mut self, text: &str, style: TextStyle) -> Paragraph {
        let metrics = Metrics::new(style.size, style.line_height);
        let mut buffer = Buffer::new(&mut self.fonts, metrics);
        self.shape(&mut buffer, text);
        Paragraph {
            buffer,
            style,
            width: None,
        }
    }

    pub fn set_text(&mut self, paragraph: &mut Paragraph, text: &str) {
        self.shape(&mut paragraph.buffer, text);
    }

    fn shape(&mut self, buffer: &mut Buffer, text: &str) {
        buffer.set_text(text, &Attrs::new(), Shaping::Advanced, None);
        buffer.shape_until_scroll(&mut self.fonts, false);
        if !self.every_font && has_missing_glyph(buffer) {
            self.load_every_font();
            buffer.set_text(text, &Attrs::new(), Shaping::Advanced, None);
            buffer.shape_until_scroll(&mut self.fonts, false);
        }
    }

    fn load_every_font(&mut self) {
        let lean = std::mem::replace(&mut self.fonts, font_system(fontdb::Database::new()));
        let (_, mut db) = lean.into_locale_and_db();
        db.load_system_fonts();
        self.fonts = font_system(db);
        self.every_font = true;
    }

    /// Quebra as linhas em `width`; não faz nada se a largura já é essa.
    pub fn set_width(&mut self, paragraph: &mut Paragraph, width: Option<f32>) {
        if paragraph.width != width {
            paragraph.width = width;
            paragraph.buffer.set_size(width, None);
            paragraph.buffer.shape_until_scroll(&mut self.fonts, false);
        }
    }

    /// Emite um glifo por caractere visível, relativo ao canto do parágrafo.
    pub fn emit(
        &mut self,
        paragraph: &Paragraph,
        scale: f32,
        atlas: &mut Atlas,
        mut emit: impl FnMut(Rect, GlyphStyle),
    ) {
        for run in paragraph.buffer.layout_runs() {
            let baseline = (run.line_y * scale).round() as i32;
            for glyph in run.glyphs {
                let physical = glyph.physical((0.0, 0.0), scale);
                let Some(raster) = self.raster(physical.cache_key, atlas) else {
                    continue;
                };
                let [x, y, width, height] = raster.atlas;
                let rect = Rect::new(
                    (physical.x + raster.left) as f32 / scale,
                    (baseline + physical.y - raster.top) as f32 / scale,
                    f32::from(width) / scale,
                    f32::from(height) / scale,
                );
                let color = paragraph.style.color;
                emit(rect, GlyphStyle::new(x, y, width, height, color));
            }
        }
    }

    /// Largura e altura que o texto ocupa, quebrando linha em `max_width` quando dado.
    pub fn measure(&mut self, text: &str, style: TextStyle, max_width: Option<f32>) -> (f32, f32) {
        let mut paragraph = self.paragraph(text, style);
        self.set_width(&mut paragraph, max_width);
        paragraph.extent()
    }

    /// Forma, quebra e emite de uma vez, para texto que não vai mudar.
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

    fn raster(&mut self, key: CacheKey, atlas: &mut Atlas) -> Option<Raster> {
        if let Some(known) = self.rasters.get(&key) {
            return *known;
        }
        let raster = self
            .rasterizer
            .get_image_uncached(&mut self.fonts, key)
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
        self.rasters.insert(key, raster);
        raster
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

fn has_missing_glyph(buffer: &Buffer) -> bool {
    buffer
        .layout_runs()
        .any(|run| run.glyphs.iter().any(|glyph| glyph.glyph_id == 0))
}

/// Um texto já formado, que guarda as linhas para medir e emitir sem formar de novo.
pub struct Paragraph {
    buffer: Buffer,
    style: TextStyle,
    width: Option<f32>,
}

impl Paragraph {
    pub fn color(&self) -> Rgba {
        self.style.color
    }

    /// Vale para os glifos emitidos daqui em diante; os que já estão na cena não mudam.
    pub fn set_color(&mut self, color: Rgba) {
        self.style.color = color;
    }

    pub fn extent(&self) -> (f32, f32) {
        self.buffer
            .layout_runs()
            .fold((0.0, 0.0), |(width, _), run| {
                (f32::max(width, run.line_w), run.line_top + run.line_height)
            })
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
        let mut paragraph = system.paragraph("Aratu 0 de 180 acesos", STYLE);
        let shaped = shaping.elapsed();
        let emitting = Instant::now();
        system.emit(&paragraph, 2.0, &mut atlas, |_, _| {});
        let emitted = emitting.elapsed();
        let again = Instant::now();
        system.set_text(&mut paragraph, "Aratu 1 de 180 acesos");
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
