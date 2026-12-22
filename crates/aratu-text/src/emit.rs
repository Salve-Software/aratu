//! Places the glyphs of a paragraph in the scene.

use std::ops::Range;

use aratu_scene::{AtlasChange, GlyphStyle, ImageStyle, Rect, Rgba, Scene};

use crate::fonts::Fonts;
use crate::glyph_cache::{AtlasFull, GlyphCache};
use crate::lines::placement::PlacedGlyph;
use crate::paragraph::Paragraph;
use crate::spans::Decoration;
use crate::style::TextStyle;
use crate::system::TextSystem;

/// How a glyph is drawn: a mask tinted with the color of the text, or an image in its own colors.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ink {
    Mask(GlyphStyle),
    Color(ImageStyle),
}

/// A glyph to draw, with its rectangle relative to the corner of the paragraph.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EmittedGlyph {
    pub row: u32,
    pub rect: Rect,
    pub ink: Ink,
}

struct Emitter<'a> {
    fonts: &'a Fonts,
    glyphs: &'a mut GlyphCache,
    scene: &'a mut Scene,
    scale: f32,
    out: &'a mut Vec<EmittedGlyph>,
    result: Result<(), AtlasFull>,
}

impl<'a> Emitter<'a> {
    fn new(
        fonts: &'a Fonts,
        glyphs: &'a mut GlyphCache,
        scene: &'a mut Scene,
        scale: f32,
        out: &'a mut Vec<EmittedGlyph>,
    ) -> Self {
        Self {
            fonts,
            glyphs,
            scene,
            scale,
            out,
            result: Ok(()),
        }
    }

    #[expect(clippy::inline_always, reason = "it runs once per glyph")]
    #[inline(always)]
    fn add(&mut self, placed: PlacedGlyph, color: Rgba) {
        if self.result.is_err() && !self.glyphs.contains(&placed.key) {
            return;
        }
        match self.glyphs.get(self.fonts, placed.key, self.scene) {
            Ok(Some(raster)) => {
                let [width, height] = raster.size;
                let rect = Rect::new(
                    (placed.left + raster.left) as f32 / self.scale,
                    (placed.baseline + placed.down - raster.top) as f32 / self.scale,
                    f32::from(width) / self.scale,
                    f32::from(height) / self.scale,
                );
                self.out.push(EmittedGlyph {
                    row: placed.row as u32,
                    rect,
                    ink: raster.ink(color),
                });
            }
            Ok(None) => {}
            Err(full) => self.result = Err(full),
        }
    }
}

impl TextSystem {
    /// Replaces `out` with the visible glyphs of some rows.
    pub fn emit(
        &mut self,
        paragraph: &Paragraph,
        rows: Range<usize>,
        scale: f32,
        scene: &mut Scene,
        out: &mut Vec<EmittedGlyph>,
    ) {
        self.glyphs.free_unused_colors(scene);
        loop {
            out.clear();
            let Err(AtlasFull(size)) = self.emit_rows(paragraph, rows.clone(), scale, scene, out)
            else {
                return;
            };
            let placed = out.iter().filter_map(|glyph| match glyph.ink {
                Ink::Mask(style) => Some(style.atlas),
                Ink::Color(_) => None,
            });
            match scene.make_room(size, placed) {
                Some(AtlasChange::Grown) => {}
                Some(AtlasChange::Packed(moves)) => self.glyphs.move_regions(&moves),
                None => return,
            }
        }
    }

    fn emit_rows(
        &mut self,
        paragraph: &Paragraph,
        rows: Range<usize>,
        scale: f32,
        scene: &mut Scene,
        out: &mut Vec<EmittedGlyph>,
    ) -> Result<(), AtlasFull> {
        if paragraph.has_spans() {
            return self.emit_spans(paragraph, rows, scale, scene, out);
        }
        let (lines, style) = (&paragraph.lines, &paragraph.style);
        let mut emitter = Emitter::new(&self.fonts, &mut self.glyphs, scene, scale, out);
        let (across, height) = (paragraph.alignment(), style.line_height);
        lines.place_rows(rows, across, height, scale, &self.fonts, |placed| {
            emitter.add(placed, style.color);
        });
        emitter.result
    }

    fn emit_spans(
        &mut self,
        paragraph: &Paragraph,
        rows: Range<usize>,
        scale: f32,
        scene: &mut Scene,
        out: &mut Vec<EmittedGlyph>,
    ) -> Result<(), AtlasFull> {
        let (lines, style) = (&paragraph.lines, &paragraph.style);
        let mut emitter = Emitter::new(&self.fonts, &mut self.glyphs, scene, scale, out);
        let (across, height) = (paragraph.alignment(), style.line_height);
        let mut bars = Vec::new();
        lines.place_rows(rows, across, height, scale, &self.fonts, |placed| {
            let span = paragraph.spans.at_glyph(placed.glyph);
            let span = span.copied().unwrap_or_default();
            let color = span.color.unwrap_or(style.color);
            placed.add_decorations(&span, color, &mut bars);
            emitter.add(placed, color);
        });
        emitter.result?;
        self.emit_decorations(&bars, *style, scale, scene, out)
    }

    fn emit_decorations(
        &mut self,
        bars: &[Decoration],
        style: TextStyle,
        scale: f32,
        scene: &mut Scene,
        out: &mut Vec<EmittedGlyph>,
    ) -> Result<(), AtlasFull> {
        if bars.is_empty() {
            return Ok(());
        }
        let number = self.font_style(style);
        let font = self.styles[usize::from(number)].fonts[0];
        let measures = self
            .fonts
            .decoration_metrics(font)
            .map(|bar| bar.map(|side| side * style.size * scale));
        for bar in bars {
            let [top, thick] = measures[usize::from(bar.is_strike)];
            let thick = (thick.round() as u16).max(1);
            let piece = self.glyphs.solid_region(thick, scene)?;
            let top = bar.baseline - top.round() as i32;
            let [mut left, right] = [bar.from, bar.to].map(|side| (side * scale).round() as i32);
            while left < right {
                let wide = (right - left).min(i32::from(piece[2]));
                let [x, y, ..] = piece;
                let [left_at, top_at] = [left, top].map(|side| side as f32 / scale);
                out.push(EmittedGlyph {
                    row: bar.row as u32,
                    rect: Rect::new(
                        left_at,
                        top_at,
                        wide as f32 / scale,
                        f32::from(thick) / scale,
                    ),
                    ink: Ink::Mask(GlyphStyle::new(x, y, wide as u16, thick, bar.color)),
                });
                left += wide;
            }
        }
        Ok(())
    }
}
