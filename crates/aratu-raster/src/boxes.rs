//! Boxes with a border, a gradient or round corners. As in the shaders, the edges come from how far
//! a pixel is from them.

mod turned;
mod upright;

use aratu_scene::{Corners, QuadKind, QuadStyle, Rect, Rgba};

use crate::blend::{self, Color, mix, pack, premultiplied, unpacked};
use crate::canvas::{Area, Canvas};
use crate::mapping::{Mapping, whole_pixels_between};
use crate::shadows::{self, ShadowMasks};
use turned::each_turned_row;
use upright::Upright;

const REACH_PAST_EDGE: f32 = 0.499;
// Square corners are round by less than a pixel, so there is one way to compute both.
const SQUARE_RADIUS: f32 = 0.5;

// Lengths are in pixels, and points are about the center of the box.
#[derive(Clone, Copy)]
pub(crate) struct Look {
    center_in_layer: [f32; 2],
    pub(crate) half_size: [f32; 2],
    pub(crate) radius: f32,
    pub(crate) rounded: Corners,
    paint: Paint,
    fill: Color,
    end: Color,
}

#[derive(Clone, Copy)]
enum Paint {
    Fill,
    Border { width: f32 },
    Gradient { change_per_pixel: [f32; 2] },
    Shadow { deviation: f32 },
}

impl Look {
    pub(crate) fn new(rect: Rect, style: &QuadStyle, mapping: Mapping) -> Option<Self> {
        let rect = mapping.stretched(rect);
        if rect.w <= 0.0 || rect.h <= 0.0 || style.is_transparent() {
            return None;
        }
        let in_pixels = |points: f32| points / mapping.points_per_pixel;
        let half_size = [rect.w, rect.h].map(|side| in_pixels(side / 2.0));
        let round = in_pixels(style.corner_radius());
        let shown = |color: Rgba| unpacked(pack(premultiplied(color, mapping.opacity)));
        let (fill, end) = (shown(style.fill), shown(style.border_color));
        let border = in_pixels(style.border_width());
        let (paint, end) = match style.kind() {
            QuadKind::Gradient { radians } => {
                let way = [radians.sin(), -radians.cos()];
                let length = half_size[0] * way[0].abs() + half_size[1] * way[1].abs();
                let change_per_pixel = way.map(|side| side * -0.5 / length);
                (Paint::Gradient { change_per_pixel }, end)
            }
            QuadKind::Shadow { blur } => {
                let deviation = (in_pixels(blur) / 2.0).max(0.25);
                (Paint::Shadow { deviation }, fill)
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
            half_size,
            radius: round.min(half_size[0].min(half_size[1])).max(SQUARE_RADIUS),
            rounded: style.rounded(),
            paint,
            fill,
            end,
        })
    }

    pub(crate) fn with_corners(&self, rounded: Corners) -> Self {
        Self { rounded, ..*self }
    }

    fn reach(&self) -> [f32; 2] {
        let past = match self.paint {
            Paint::Shadow { deviation } => REACH_PAST_EDGE + shadows::reach(deviation),
            _ => REACH_PAST_EDGE,
        };
        self.half_size.map(|side| side + past)
    }

    fn radius_near(&self, [x, y]: [f32; 2]) -> f32 {
        let corner = match (x < 0.0, y < 0.0) {
            (true, true) => Corners::TOP_LEFT,
            (false, true) => Corners::TOP_RIGHT,
            (true, false) => Corners::BOTTOM_LEFT,
            (false, false) => Corners::BOTTOM_RIGHT,
        };
        if self.rounded.contains(corner) {
            self.radius
        } else {
            SQUARE_RADIUS
        }
    }

    fn distance_outside(&self, [x, y]: [f32; 2]) -> f32 {
        let radius = self.radius_near([x, y]);
        let [wide, tall] = self.half_size;
        let past = [x.abs() - wide + radius, y.abs() - tall + radius];
        let around_corner = past[0].max(0.0).hypot(past[1].max(0.0));
        around_corner + past[0].max(past[1]).min(0.0) - radius
    }

    fn color_and_coverage(&self, at: [f32; 2]) -> (Color, f32) {
        if let Paint::Shadow { deviation } = self.paint {
            return (self.fill, shadows::shade(self, deviation, at));
        }
        let distance = self.distance_outside(at);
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
            Paint::Shadow { deviation } if shadows::has_mask(self, deviation) => {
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
    let is_square = style.corner_radius() <= 0.0 || style.rounded() == Corners::NONE;
    if is_square {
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
    let whole = QuadStyle::fill(Rgba::BLACK).radius(style.corner_radius());
    let Some(hole) = Look::new(rect, &whole.corners(style.rounded()), mapping) else {
        return;
    };
    each_turned_row(&hole, clip, mapping, |row| {
        let points = row.across.clone().map(|x| row.point_at(x));
        for (pixel, at) in canvas.row(row.y, &row.across).iter_mut().zip(points) {
            let coverage = (0.5 - hole.distance_outside(at)).clamp(0.0, 1.0);
            blend::erase(pixel, coverage * mapping.opacity);
        }
    });
}

#[cfg(test)]
mod tests;
