//! Places the glyphs of a paragraph in the scene.

use std::ops::Range;

use aratu_scene::{AtlasChange, GlyphStyle, ImageStyle, Rect, Rgba, Scene};

use crate::fonts::Fonts;
use crate::glyph_cache::{AtlasFull, GlyphCache};
use crate::lines::placement::PlacedGlyph;
use crate::paragraph::Paragraph;
use crate::spans::{Decoration, span_at};
use crate::system::TextSystem;
use crate::tones::Tone;
use crate::typesetter::Typesetter;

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
    glyphs: &'a mut GlyphCache,
    scene: &'a mut Scene,
    scale: f32,
    out: &'a mut Vec<EmittedGlyph>,
    result: Result<(), AtlasFull>,
}

impl Emitter<'_> {
    #[expect(clippy::inline_always, reason = "it runs once per glyph")]
    #[inline(always)]
    fn add(&mut self, fonts: &Fonts, placed: PlacedGlyph, (color, tone): (Rgba, Tone)) {
        if placed.key.is_blank() {
            return;
        }
        let key = placed.key.in_tone(tone);
        let rasterized;
        let known = match self.glyphs.find(&key) {
            Some(known) => known,
            None if self.result.is_err() => return,
            None => match self.glyphs.rasterize(fonts, key, self.scene) {
                Ok(raster) => {
                    rasterized = raster;
                    &rasterized
                }
                Err(full) => {
                    self.result = Err(full);
                    return;
                }
            },
        };
        let Some(raster) = known else {
            return;
        };
        let [width, height] = raster.size.map(i32::from);
        let left = placed.left + raster.left;
        let top = placed.baseline + placed.down - raster.top;
        let [x, y, w, h] = [left, top, width, height].map(|side| side as f32 / self.scale);
        let rect = Rect::new(x, y, w, h);
        self.out.push(EmittedGlyph {
            row: placed.row as u32,
            rect,
            ink: raster.ink(color),
        });
    }
}

impl TextSystem {
    /// Replaces `out` with the visible glyphs of some rows, one row after the other.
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

    /// Puts a mask that is no glyph in the atlas, in rows from the top. It stays there until the
    /// generation of the atlas changes. `None` if there is no room for it.
    pub fn place_mask(
        &mut self,
        size: [u32; 2],
        coverage: &[u8],
        scene: &mut Scene,
    ) -> Option<[u16; 4]> {
        loop {
            if let Some(region) = scene.atlas.allocate(size[0], size[1]) {
                scene.atlas.write(region, coverage);
                return Some(region);
            }
            if let AtlasChange::Packed(moves) = scene.make_room(size, [])? {
                self.glyphs.move_regions(&moves);
            }
        }
    }

    pub(crate) fn emit_rows(
        &mut self,
        paragraph: &Paragraph,
        rows: Range<usize>,
        scale: f32,
        scene: &mut Scene,
        out: &mut Vec<EmittedGlyph>,
    ) -> Result<(), AtlasFull> {
        if let Some(lines) = &paragraph.styled {
            return lines.emit(self, rows, (scale, scene, out));
        }
        let first = out.len();
        let mut emitter = Emitter {
            glyphs: &mut self.glyphs,
            scene,
            scale,
            out,
            result: Ok(()),
        };
        let typesetter = self.typesetter.get_mut();
        let style = paragraph.style();
        let spans = &paragraph.content.spans;
        if spans.is_empty() {
            let ink = (style.color, emitter.glyphs.tone_of(style.color));
            place_rows(typesetter, paragraph, rows, scale, |fonts, placed| {
                emitter.add(fonts, placed, ink);
            });
            return emitter.result;
        }
        let mut bars = Vec::new();
        place_rows(typesetter, paragraph, rows, scale, |fonts, placed| {
            let span = span_at(spans, placed.byte).copied().unwrap_or_default();
            let color = span.color.unwrap_or(style.color);
            placed.add_decorations(&span, color, &mut bars);
            let tone = emitter.glyphs.tone_of(color);
            emitter.add(fonts, placed, (color, tone));
        });
        emitter.result?;
        if !bars.is_empty() {
            self.emit_decorations(&bars, paragraph, scale, scene, out)?;
            out[first..].sort_by_key(|glyph| glyph.row);
        }
        Ok(())
    }

    fn emit_decorations(
        &mut self,
        bars: &[Decoration],
        paragraph: &Paragraph,
        scale: f32,
        scene: &mut Scene,
        out: &mut Vec<EmittedGlyph>,
    ) -> Result<(), AtlasFull> {
        let size = paragraph.font_size();
        let typesetter = self.typesetter.get_mut();
        let font = typesetter.first_font(&paragraph.content);
        let measures = (typesetter.fonts)
            .decoration_metrics(font)
            .map(|bar| bar.map(|side| side * size * scale));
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

pub(crate) fn place_rows(
    typesetter: &mut Typesetter,
    paragraph: &Paragraph,
    rows: Range<usize>,
    scale: f32,
    mut place: impl FnMut(&Fonts, PlacedGlyph),
) {
    let lines = &paragraph.lines;
    let across = paragraph.alignment();
    let (mut shaper, shaped) = typesetter.shaper(&paragraph.content);
    for row in rows {
        lines.shape_row(lines.row(row), across, &mut shaper, shaped);
        let fonts = &*shaper.fonts;
        let place_in = (paragraph.row_box, scale);
        lines.place_row(row, shaped, place_in, fonts, |placed| {
            place(fonts, placed);
        });
    }
}
