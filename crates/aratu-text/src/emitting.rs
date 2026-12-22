//! Puts the glyphs of a text where they are drawn.

use std::ops::Range;

use aratu_scene::{AtlasChange, GlyphStyle, ImageStyle, Rect, Rgba, Scene};

use crate::fonts::Fonts;
use crate::lines::placing::Placed;
use crate::paragraph::Paragraph;
use crate::rasters::{AtlasFull, Rasters};
use crate::spans::Bar;
use crate::style::TextStyle;
use crate::system::TextSystem;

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

/// Glyphs on their way to a scene, up to one that the atlas has no room for.
struct Drawn<'a> {
    fonts: &'a Fonts,
    rasters: &'a mut Rasters,
    scene: &'a mut Scene,
    scale: f32,
    out: &'a mut Vec<Emitted>,
    full: Result<(), AtlasFull>,
}

impl<'a> Drawn<'a> {
    fn new(
        fonts: &'a Fonts,
        rasters: &'a mut Rasters,
        scene: &'a mut Scene,
        scale: f32,
        out: &'a mut Vec<Emitted>,
    ) -> Self {
        Self {
            fonts,
            rasters,
            scene,
            scale,
            out,
            full: Ok(()),
        }
    }

    /// Adds a glyph where it was placed; after one with no room, only the ones that are known.
    #[inline(always)]
    fn add(&mut self, placed: Placed, color: Rgba) {
        if self.full.is_err() && !self.rasters.has(&placed.key) {
            return;
        }
        match self.rasters.get(self.fonts, placed.key, self.scene) {
            Ok(Some(raster)) => {
                let [width, height] = raster.size;
                let rect = Rect::new(
                    (placed.left + raster.left) as f32 / self.scale,
                    (placed.baseline + placed.down - raster.top) as f32 / self.scale,
                    f32::from(width) / self.scale,
                    f32::from(height) / self.scale,
                );
                self.out.push(Emitted {
                    row: placed.row as u32,
                    rect,
                    ink: raster.ink(color),
                });
            }
            Ok(None) => {}
            Err(no_room) => self.full = Err(no_room),
        }
    }
}

impl TextSystem {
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
                Some(AtlasChange::Grown) => {}
                Some(AtlasChange::Packed(moves)) => self.rasters.follow(&moves),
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
        if paragraph.has_spans() {
            return self.place_spans(paragraph, rows, scale, scene, out);
        }
        let (lines, style) = (&paragraph.lines, &paragraph.style);
        let mut drawn = Drawn::new(&self.fonts, &mut self.rasters, scene, scale, out);
        let (across, height) = (paragraph.across(), style.line_height);
        lines.place(rows, across, height, scale, &self.fonts, |placed| {
            drawn.add(placed, style.color);
        });
        drawn.full
    }

    /// As `place`, for a text of several parts, with the lines under and through them.
    fn place_spans(
        &mut self,
        paragraph: &Paragraph,
        rows: Range<usize>,
        scale: f32,
        scene: &mut Scene,
        out: &mut Vec<Emitted>,
    ) -> Result<(), AtlasFull> {
        let (lines, style) = (&paragraph.lines, &paragraph.style);
        let mut drawn = Drawn::new(&self.fonts, &mut self.rasters, scene, scale, out);
        let (across, height) = (paragraph.across(), style.line_height);
        let mut bars = Vec::new();
        lines.place(rows, across, height, scale, &self.fonts, |placed| {
            let span = paragraph.spans.of(placed.glyph);
            let span = span.copied().unwrap_or_default();
            let color = span.color.unwrap_or(style.color);
            placed.draw_bars(&span, color, &mut bars);
            drawn.add(placed, color);
        });
        drawn.full?;
        self.place_bars(&bars, *style, scale, scene, out)
    }

    /// Puts lines under and through letters, of pieces that are glyphs as any other.
    fn place_bars(
        &mut self,
        bars: &[Bar],
        style: TextStyle,
        scale: f32,
        scene: &mut Scene,
        out: &mut Vec<Emitted>,
    ) -> Result<(), AtlasFull> {
        if bars.is_empty() {
            return Ok(());
        }
        let number = self.style_of(style);
        let cut = self.styles[usize::from(number)].cuts[0];
        let measures = self
            .fonts
            .bars(cut)
            .map(|bar| bar.map(|side| side * style.size * scale));
        for bar in bars {
            let [top, thick] = measures[usize::from(bar.strikes)];
            let thick = (thick.round() as u16).max(1);
            let piece = self.rasters.bar(thick, scene)?;
            let top = bar.baseline - top.round() as i32;
            let [mut left, right] = [bar.from, bar.to].map(|side| (side * scale).round() as i32);
            while left < right {
                let wide = (right - left).min(i32::from(piece[2]));
                let [x, y, ..] = piece;
                let [left_at, top_at] = [left, top].map(|side| side as f32 / scale);
                out.push(Emitted {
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
