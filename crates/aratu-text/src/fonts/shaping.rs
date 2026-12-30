//! Shapes words and draws glyph outlines.

use std::ops::Range;

use aratu_vector::{Affine, PathCommand, Rasterizer, Stroke, TOLERANCE, stroke_path};
use harfrust::{
    Direction, Feature, FontFuncs, Script, ShapeOptions, ShapePlan, ShapePlanKey, ShaperFont,
};
use read_fonts::model::glyph::outline::{DrawMemory, DrawOptions};
use read_fonts::types::GlyphId;

use super::outline::OutlinePen;
use super::plain::PlainWords;
use super::{FontInstance, Fonts, Plan};
use crate::pixel_grid;

// In ems, as on Android.
const FAKE_BOLD_WIDTH: f32 = 1.0 / 34.0;
pub(super) const MIN_BOLD: f32 = 600.0;
pub(super) const MIN_WEIGHT_GAP: f32 = 200.0;

// San Francisco keeps its shapes above this size.
pub(super) const MAX_OPTICAL_SIZE: f32 = 256.0;
const EMOJI_SPACE_BEFORE: f32 = 0.4;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ShapingRun {
    pub bytes: Range<usize>,
    pub font: u16,
    pub script: Option<Script>,
    pub tells_kerning: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ShapedGlyph {
    pub id: u16,
    pub font: u16,
    pub start: u32,
    pub advance: f32,
    pub kerning: f32,
    pub offset: [f32; 2],
}

impl Fonts {
    pub(crate) fn decoration_metrics(&self, cut: u16) -> [[f32; 2]; 2] {
        let font = &self.instance(cut).font;
        let (metrics, em) = (font.style_metrics(), f32::from(font.units_per_em().max(1)));
        let bars = [
            (metrics.underline, [-0.1, 0.05]),
            (metrics.strike_through, [0.3, 0.05]),
        ];
        bars.map(|(bar, default)| {
            let pen = bar.map(|bar| [bar.position, bar.thickness].map(|side| side.to_f32() / em));
            pen.filter(|[_, thick]| *thick > 0.0).unwrap_or(default)
        })
    }

    pub(crate) fn drawn_size(&self, cut: u16, size: f32) -> f32 {
        self.emoji_metrics(cut, size)
            .map_or(size, |[drawn, _]| drawn)
    }

    pub(crate) fn snapped_size(&self, cut: u16, pixels: f32) -> f32 {
        if self.instance(cut).has_whole_sizes {
            pixel_grid::nearest(pixels)
        } else {
            pixels
        }
    }

    fn emoji_metrics(&self, cut: u16, size: f32) -> Option<[f32; 2]> {
        let emoji = (self.platform.emoji_metrics).filter(|_| self.instance(cut).is_apple_emoji)?;
        Some(emoji(size))
    }

    pub(crate) fn position_glyph(
        &self,
        cut: u16,
        advance: f32,
        [right, up]: [f32; 2],
        size: f32,
    ) -> [f32; 3] {
        let tracking = if advance > 0.0 {
            self.tracking(cut, size)
        } else {
            0.0
        };
        let Some([drawn, sunk]) = self.emoji_metrics(cut, size) else {
            return [advance + tracking, right, up];
        };
        [
            ((advance + tracking) * drawn).round() / size,
            right + EMOJI_SPACE_BEFORE * tracking * drawn / size,
            up - sunk / size,
        ]
    }

    pub(crate) fn shape(
        &mut self,
        word: &str,
        run: &ShapingRun,
        rtl: bool,
        features: &[Feature],
        out: &mut Vec<ShapedGlyph>,
    ) -> bool {
        let direction = if rtl {
            Direction::RightToLeft
        } else {
            Direction::LeftToRight
        };
        let instance = &mut self.instances[usize::from(run.font)];
        let FontInstance {
            font,
            plans,
            advances,
            face,
            ..
        } = instance;
        let em = f32::from(font.units_per_em());
        let key = ShapePlanKey::new(font, run.script, direction).features(features);
        let plan = plans.iter().position(|plan| key.matches(&plan.shaping));
        let plan = plan.unwrap_or_else(|| {
            plans.push(Plan {
                shaping: ShapePlan::new(font, direction, run.script, None, features),
                plain_words: PlainWords::default(),
            });
            plans.len() - 1
        });
        let Plan {
            shaping,
            plain_words,
        } = &mut plans[plan];
        let text = &word[run.bytes.clone()];
        if plain_words.compose(text, run, em, out) {
            return false;
        }
        let buffer = &mut self.buffer;
        buffer.clear();
        buffer.push_str(text);
        buffer.set_pre_context(&word[..run.bytes.start]);
        buffer.set_post_context(&word[run.bytes.end..]);
        buffer.set_direction(direction);
        buffer.set_script(run.script);
        let options = ShapeOptions::new().plan(Some(shaping)).features(features);
        let advances = advances.as_ref().map(|all| all as &dyn FontFuncs);
        let shaper = ShaperFont::new(font).with_font_funcs(advances);
        if harfrust::shape(&shaper, buffer, options).is_err() {
            return true;
        }
        let free = self.faces[usize::from(*face)].free_letters(features);
        free.count(text);
        if !rtl && free.are_known() {
            plain_words.learn(text, buffer, &shaper, free);
        }
        let ems = |units: i32| units as f32 / em;
        let kerning = |glyph: u32, advance: i32| match advance {
            0 => 0,
            _ if run.tells_kerning => advance - shaper.glyph_h_advance(glyph.into()),
            _ => 0,
        };
        let glyphs = buffer.glyph_infos().iter().zip(buffer.glyph_positions());
        let mut misses = false;
        let shaped = glyphs.map(|(glyph, at)| {
            let id = u16::try_from(glyph.glyph_id).unwrap_or(0);
            misses |= id == 0;
            ShapedGlyph {
                id,
                font: run.font,
                start: run.bytes.start as u32 + glyph.cluster,
                advance: ems(at.x_advance),
                kerning: ems(kerning(glyph.glyph_id, at.x_advance)),
                offset: [ems(at.x_offset), ems(at.y_offset)],
            }
        });
        if rtl {
            out.extend(shaped.rev());
        } else {
            out.extend(shaped);
        }
        misses
    }

    pub(crate) fn draw_glyph(
        &self,
        cut: u16,
        glyph: u16,
        size: f32,
        map: Affine,
        pen: &mut Rasterizer,
    ) {
        let cut = self.instance(cut);
        let width = if cut.fake_bold {
            size * FAKE_BOLD_WIDTH
        } else {
            0.0
        };
        pen.begin(map.after(&Affine::translate([width / 2.0; 2])));
        if let Some(outline) = cut.font.outline_glyphs().get(GlyphId::from(glyph)) {
            let options = DrawOptions::new().with_ppem(Some(size));
            let commands = cut.fake_bold.then(Vec::new);
            let mut pen = OutlinePen {
                rasterizer: pen,
                commands,
            };
            let drawn = outline.draw(&options, DrawMemory::Scratch, &mut pen);
            let OutlinePen {
                rasterizer: pen,
                commands,
            } = pen;
            if drawn.is_err() {
                pen.begin(map);
            } else if let Some(steps) = commands {
                let around = Stroke {
                    width,
                    ..Stroke::default()
                };
                pen.end(false, 1.0);
                stroke_path(&steps, &around, TOLERANCE, &mut |step| pen.push(step));
                pen.end(false, 1.0);
            }
        } else if let Some(outline) = self.platform.outline {
            pen.begin(map.after(&Affine::scale(size)));
            outline(&cut.source, glyph, &mut |step| pen.push(step));
        }
    }

    pub(crate) fn outline_with_y_up(&self, cut: u16, glyph: u16, size: f32) -> Vec<PathCommand> {
        let cut = self.instance(cut);
        if let Some(outline) = cut.font.outline_glyphs().get(GlyphId::from(glyph)) {
            let mut unused = Rasterizer::default();
            let mut pen = OutlinePen {
                rasterizer: &mut unused,
                commands: Some(Vec::new()),
            };
            let options = DrawOptions::new().with_ppem(Some(size));
            let drawn = outline.draw(&options, DrawMemory::Scratch, &mut pen);
            return drawn.ok().and(pen.commands).unwrap_or_default();
        }
        let mut steps = Vec::new();
        if let Some(outline) = self.platform.outline {
            let to_pixels = Affine::scale(size);
            outline(&cut.source, glyph, &mut |step| {
                steps.push(step.through(&to_pixels));
            });
        }
        steps
    }
}
