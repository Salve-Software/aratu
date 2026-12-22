//! Turns words into glyphs, and glyphs into outlines.

use std::ops::Range;

use aratu_vector::{Affine, Rasterizer, Stroke, TOLERANCE, stroke_path};
use harfrust::{Direction, Feature, Script, ShapeOptions, ShapePlan, ShapePlanKey, ShaperFont};
use read_fonts::model::glyph::outline::{DrawMemory, DrawOptions};
use read_fonts::types::GlyphId;

use super::outline::Outline;
use super::{Cut, Fonts};

/// How much thicker the lines of a font with no bold are made for one, in ems, as on Android.
const THICKER: f32 = 1.0 / 34.0;

/// The lightest of the bold weights, and how much lighter than one asked for a font has to be.
pub(super) const BOLD: f32 = 600.0;

pub(super) const LIGHTER: f32 = 200.0;

/// The largest size a font of the system is asked for, past which its shapes stay.
pub(super) const LARGEST_ASKED: f32 = 256.0;

/// The part of the space around one of Apple's emoji that is before it.
const BESIDE_EMOJI: f32 = 0.4;

/// Part of a word: letters of one script, set in one cut.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Run {
    pub bytes: Range<usize>,
    pub cut: u16,
    pub script: Option<Script>,
}

/// A glyph as shaped, with advance and offsets in ems, and the byte its cluster starts at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Shaped {
    pub id: u16,
    pub cut: u16,
    pub start: usize,
    pub advance: f32,
    pub offset: [f32; 2],
}

impl Fonts {
    /// The top above the baseline and the thickness, in ems, of a line under letters and of one
    /// through them, as the font has them.
    pub(crate) fn bars(&self, cut: u16) -> [[f32; 2]; 2] {
        let font = &self.cut(cut).font;
        let (metrics, em) = (font.style_metrics(), f32::from(font.units_per_em().max(1)));
        let bars = [
            (metrics.underline, [-0.1, 0.05]),
            (metrics.strike_through, [0.3, 0.05]),
        ];
        bars.map(|(bar, unless)| {
            let told = bar.map(|bar| [bar.position, bar.thickness].map(|side| side.to_f32() / em));
            told.filter(|[_, thick]| *thick > 0.0).unwrap_or(unless)
        })
    }

    /// The size in points a glyph is drawn at in text of another.
    pub(crate) fn drawn_size(&self, cut: u16, size: f32) -> f32 {
        self.emoji_at(cut, size).map_or(size, |[drawn, _]| drawn)
    }

    /// How large the platform draws a font with its emoji, and how far under the baseline.
    fn emoji_at(&self, cut: u16, size: f32) -> Option<[f32; 2]> {
        let emoji = (self.platform.emoji_metrics).filter(|_| self.cut(cut).is_apple_emoji)?;
        Some(emoji(size))
    }

    /// How a font sets a glyph in text of a size in points: its advance and its offset, in ems.
    pub(crate) fn set(&self, cut: u16, advance: f32, [right, up]: [f32; 2], size: f32) -> [f32; 3] {
        let tracking = if advance > 0.0 {
            self.tracking(cut, size)
        } else {
            0.0
        };
        let Some([drawn, sunk]) = self.emoji_at(cut, size) else {
            return [advance + tracking, right, up];
        };
        [
            ((advance + tracking) * drawn).round() / size,
            right + BESIDE_EMOJI * tracking * drawn / size,
            up - sunk / size,
        ]
    }

    /// Sets a run of a word, whose glyphs come in the order of the text; tells if any is missing.
    pub(crate) fn shape(
        &mut self,
        word: &str,
        run: &Run,
        rtl: bool,
        features: &[Feature],
        out: &mut Vec<Shaped>,
    ) -> bool {
        let direction = match rtl {
            true => Direction::RightToLeft,
            false => Direction::LeftToRight,
        };
        let buffer = &mut self.buffer;
        buffer.clear();
        buffer.push_str(&word[run.bytes.clone()]);
        buffer.set_pre_context(&word[..run.bytes.start]);
        buffer.set_post_context(&word[run.bytes.end..]);
        buffer.set_direction(direction);
        buffer.set_script(run.script);
        let Cut { font, plans, .. } = &mut self.cuts[usize::from(run.cut)];
        let key = ShapePlanKey::new(font, run.script, direction).features(features);
        let plan = plans.iter().position(|plan| key.matches(plan));
        let plan = plan.unwrap_or_else(|| {
            let plan = ShapePlan::new(font, direction, run.script, None, features);
            plans.push(plan);
            plans.len() - 1
        });
        let options = ShapeOptions::new()
            .plan(Some(&plans[plan]))
            .features(features);
        if harfrust::shape(&ShaperFont::new(font), buffer, options).is_err() {
            return true;
        }
        let em = f32::from(font.units_per_em());
        let ems = |units: i32| units as f32 / em;
        let glyphs = buffer.glyph_infos().iter().zip(buffer.glyph_positions());
        let mut misses = false;
        let shaped = glyphs.map(|(glyph, at)| {
            let id = u16::try_from(glyph.glyph_id).unwrap_or(0);
            misses |= id == 0;
            Shaped {
                id,
                cut: run.cut,
                start: run.bytes.start + glyph.cluster as usize,
                advance: ems(at.x_advance),
                offset: [ems(at.x_offset), ems(at.y_offset)],
            }
        });
        match rtl {
            true => out.extend(shaped.rev()),
            false => out.extend(shaped),
        }
        misses
    }

    /// Draws the outline of a glyph at a size in pixels; what the font alone cannot, the platform.
    pub(crate) fn draw(&self, cut: u16, glyph: u16, size: f32, map: Affine, pen: &mut Rasterizer) {
        if self.is_of_icons(cut) {
            let [across, _] = map.apply([0.0; 2]);
            return self.icons.draw(glyph, size, across, pen);
        }
        let cut = self.cut(cut);
        let width = if cut.thickened { size * THICKER } else { 0.0 };
        pen.begin(map.after(&Affine::translate([width / 2.0; 2])));
        if let Some(outline) = cut.font.outline_glyphs().get(GlyphId::from(glyph)) {
            let options = DrawOptions::new().with_ppem(Some(size));
            let kept = cut.thickened.then(Vec::new);
            let mut told = Outline { pen, kept };
            let drawn = outline.draw(&options, DrawMemory::Scratch, &mut told);
            let Outline { pen, kept } = told;
            if drawn.is_err() {
                pen.begin(map);
            } else if let Some(steps) = kept {
                let around = Stroke {
                    width,
                    ..Stroke::default()
                };
                pen.end(false, 1.0);
                stroke_path(&steps, around, TOLERANCE, &mut |step| pen.push(step));
                pen.end(false, 1.0);
            }
        } else if let Some(outline) = self.platform.outline {
            pen.begin(map.after(&Affine::scale(size)));
            outline(&cut.source, glyph, &mut |step| pen.push(step));
        }
    }
}
