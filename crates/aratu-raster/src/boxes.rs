//! Boxes with a border, a gradient or round corners. As in the shaders, the edges come from how far
//! a pixel is from them.

mod hole;
mod turned;
mod upright;

use aratu_scene::{Image, QuadKind, QuadStyle, RampRow, Rect, Rgba};

use crate::arcs::Arcs;
use crate::blend::{self, Color, mix, pack, premultiplied, unpacked};
use crate::canvas::{Area, Canvas};
use crate::mapping::{Mapping, whole_pixels_between};
use crate::ramps::Ramp;
use crate::shadows::{self, ShadowMasks};
use hole::Hole;
use turned::each_turned_row;
use upright::Upright;

const REACH_PAST_EDGE: f32 = 0.499;
// Square corners are round by less than a pixel, so there is one way to compute both.
const SQUARE_RADIUS: f32 = 0.5;

// Lengths are in pixels, and points are about the center of the box.
#[derive(Clone, Copy)]
pub(crate) struct Look<'a> {
    center_in_layer: [f32; 2],
    pub(crate) arcs: Arcs,
    paint: Paint<'a>,
    fill: Color,
    end: Color,
}

#[derive(Clone, Copy)]
enum Paint<'a> {
    Fill,
    Border { width: f32 },
    Gradient { change_per_pixel: [f32; 2] },
    Ramp(Ramp<'a>),
    Shadow { deviation: f32 },
    InnerShadow(Hole),
}

impl<'a> Look<'a> {
    pub(crate) fn new(
        rect: Rect,
        style: &QuadStyle,
        mapping: Mapping,
        ramps: Option<&'a Image>,
    ) -> Option<Self> {
        let rect = mapping.stretched(rect);
        if rect.w <= 0.0 || rect.h <= 0.0 || style.is_transparent() {
            return None;
        }
        let in_pixels = |points: f32| points / mapping.points_per_pixel;
        let half_size = mapping.evened([rect.w, rect.h]);
        let half_size = half_size.map(|side| in_pixels(side / 2.0));
        let radii = style.radii().within([rect.w, rect.h]);
        let radii = radii.map(|radius| in_pixels(radius).max(SQUARE_RADIUS));
        let arcs = Arcs::new(half_size, radii);
        let deviation_of = |blur: f32| (in_pixels(blur) / 2.0).max(0.25);
        let shown = |color: Rgba| unpacked(pack(premultiplied(color, mapping.opacity)));
        let (fill, end) = (shown(style.fill), shown(style.border_color));
        let border = in_pixels(style.border_width());
        let (paint, end) = match style.kind() {
            QuadKind::Gradient { radians } => {
                let way = mapping.unevened([radians.sin(), -radians.cos()]);
                let length = half_size[0] * way[0].abs() + half_size[1] * way[1].abs();
                let change_per_pixel = way.map(|side| side * -0.5 / length);
                (Paint::Gradient { change_per_pixel }, end)
            }
            QuadKind::Ramp { number } => {
                let row = RampRow::of(ramps?, number)?;
                let ramp = Ramp::new(row, [rect.w, rect.h], mapping)?;
                (Paint::Ramp(ramp), end)
            }
            QuadKind::Image { .. } => return None,
            QuadKind::Shadow { blur } => {
                let deviation = deviation_of(blur);
                (Paint::Shadow { deviation }, fill)
            }
            QuadKind::InnerShadow {
                blur,
                offset,
                spread,
            } => {
                let middle = mapping.evened(offset).map(in_pixels);
                let spread = in_pixels(spread);
                let hole = Hole::new(&arcs, middle, spread, deviation_of(blur));
                (Paint::InnerShadow(hole), fill)
            }
            QuadKind::Box if border > 0.0 => {
                let through = 1.0 - f32::from(style.border_color.0[3]) / 255.0;
                let line = [0, 1, 2, 3].map(|channel| end[channel] + fill[channel] * through);
                (Paint::Border { width: border }, unpacked(pack(line)))
            }
            QuadKind::Box => (Paint::Fill, fill),
        };
        Some(Self {
            center_in_layer: [rect.x + rect.w / 2.0, rect.y + rect.h / 2.0],
            arcs,
            paint,
            fill,
            end,
        })
    }

    fn reach(&self) -> [f32; 2] {
        let past = match self.paint {
            Paint::Shadow { deviation } => REACH_PAST_EDGE + shadows::reach(deviation),
            _ => REACH_PAST_EDGE,
        };
        self.arcs.half_size.map(|side| side + past)
    }

    fn coverage(&self, at: [f32; 2]) -> f32 {
        (0.5 - self.arcs.distance_past(at)).clamp(0.0, 1.0)
    }

    fn color_and_coverage(&self, at: [f32; 2]) -> (Color, f32) {
        if let Paint::Shadow { deviation } = self.paint {
            return (self.fill, shadows::shade(&self.arcs, deviation, at));
        }
        let distance = self.arcs.distance_past(at);
        let color = match self.paint {
            Paint::Border { width } => {
                let inside = (0.5 - distance - width).clamp(0.0, 1.0);
                mix(self.end, self.fill, inside)
            }
            Paint::Gradient {
                change_per_pixel: [x, y],
            } => {
                let part = 0.5 + at[0] * x + at[1] * y;
                mix(self.end, self.fill, part.clamp(0.0, 1.0))
            }
            Paint::Ramp(ramp) => unpacked(ramp.color_at(at)),
            Paint::InnerShadow(hole) => {
                let shade = hole.row(at[1]).shade_at(at[0]);
                self.fill.map(|channel| channel * shade)
            }
            Paint::Fill | Paint::Shadow { .. } => self.fill,
        };
        (color, (0.5 - distance).clamp(0.0, 1.0))
    }

    pub(crate) fn paint(
        &self,
        canvas: &mut Canvas<'_>,
        clip: &Area,
        mapping: Mapping,
        hidden: Area,
        masks: &mut ShadowMasks,
    ) {
        if !mapping.is_upright() {
            return self.paint_turned(canvas, clip, mapping);
        }
        let place = Upright::new(self, clip, mapping, hidden);
        match self.paint {
            _ if self.is_made_of_whole_pixels(&place) => self.paint_strips(canvas, &place),
            Paint::Shadow { deviation } if shadows::has_mask(&self.arcs, deviation) => {
                self.paint_shadow(canvas, &place, deviation, masks);
            }
            _ => self.paint_rows(canvas, &place),
        }
    }
}

pub(crate) fn pixels_hidden_by(rect: Rect, style: &QuadStyle, mapping: Mapping) -> Area {
    let opaque = style.opaque_rect(mapping.stretched(rect));
    let opaque = opaque.filter(|_| mapping.opacity >= 1.0);
    opaque.map_or(Area::EMPTY, |rect| pixels_inside(rect, mapping))
}

pub(crate) fn pixels_filled_if_square(rect: Rect, style: &QuadStyle, mapping: Mapping) -> Area {
    if style.radii().are_none() {
        pixels_inside(mapping.stretched(rect), mapping)
    } else {
        Area::EMPTY
    }
}

fn pixels_inside(Rect { x, y, w, h }: Rect, mapping: Mapping) -> Area {
    if !mapping.is_upright() {
        return Area::EMPTY;
    }
    let ([left, top], [right, bottom]) =
        (mapping.to_pixels([x, y]), mapping.to_pixels([x + w, y + h]));
    Area {
        across: whole_pixels_between(left, right),
        down: whole_pixels_between(top, bottom),
    }
}

pub(crate) fn erase(
    canvas: &mut Canvas<'_>,
    clip: &Area,
    mapping: Mapping,
    rect: Rect,
    style: &QuadStyle,
) {
    let whole = QuadStyle::fill(Rgba::BLACK).with_radii(style.radii());
    let Some(hole) = Look::new(rect, &whole, mapping, None) else {
        return;
    };
    each_turned_row(&hole, clip, mapping, |row| {
        let points = row.across.clone().map(|x| row.point_at(x));
        for (pixel, at) in canvas.row(row.y, &row.across).iter_mut().zip(points) {
            let coverage = (0.5 - hole.arcs.distance_past(at)).clamp(0.0, 1.0);
            blend::erase(pixel, coverage * mapping.opacity);
        }
    });
}

#[cfg(test)]
mod tests;
