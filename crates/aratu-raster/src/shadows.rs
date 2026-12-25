//! How dark a shadow is at a point: the integral of a normal distribution over its box. Near the
//! corners, four slices of the box stand for all of its rows.

use std::sync::Arc;

use crate::boxes::Look;

const ROWS_AT_A_CORNER: [f32; 4] = [0.125, 0.375, 0.625, 0.875];
// With less blur, a mask for one place between two pixels would not do for the next.
const LEAST_MASKED_DEVIATION: f32 = 1.0;
const PLACES_IN_A_PIXEL: f32 = 64.0;
const MAX_MASKS: usize = 16;

fn normal_below(deviations: f32) -> f32 {
    let a = deviations.abs() * std::f32::consts::FRAC_1_SQRT_2;
    let t = 1.0 + (0.278_393 + (0.230_389 + (0.000_972 + 0.078_108 * a) * a) * a) * a;
    let squared = t * t;
    0.5 + 0.5 * deviations.signum() * (1.0 - 1.0 / (squared * squared))
}

fn normal_between(low: f32, high: f32) -> f32 {
    normal_below(high) - normal_below(low)
}

pub(crate) fn reach(deviation: f32) -> f32 {
    3.0 * deviation
}

pub(crate) fn shade(look: &Look, deviation: f32, [x, y]: [f32; 2]) -> f32 {
    ShadeRow::new(look, deviation, y).at(x)
}

fn shade_between(sides: f32, deviation: f32, at: f32) -> f32 {
    normal_between((at - sides) / deviation, (at + sides) / deviation)
}

pub(crate) struct ShadeRow {
    deviation: f32,
    wide: f32,
    half_way_between_corners: f32,
    shade_between_corners: f32,
    slices: Option<[Slice; 4]>,
}

#[derive(Clone, Copy)]
struct Slice {
    share: f32,
    start: f32,
    end: f32,
}

impl ShadeRow {
    pub(crate) fn new(look: &Look, deviation: f32, y: f32) -> Self {
        let [wide, tall] = look.arcs.half_size;
        let corner = look.arcs.largest + reach(deviation);
        let is_past_corners = y.abs() < tall - corner;
        Self {
            deviation,
            wide,
            half_way_between_corners: wide - corner,
            shade_between_corners: if is_past_corners {
                1.0
            } else {
                shade_between(tall, deviation, y)
            },
            slices: (!is_past_corners).then(|| Slice::near(look, deviation, y)),
        }
    }

    pub(crate) fn at(&self, x: f32) -> f32 {
        if x.abs() < self.half_way_between_corners {
            return self.shade_between_corners;
        }
        let Some(slices) = &self.slices else {
            return shade_between(self.wide, self.deviation, x);
        };
        let shades = slices.iter().map(|slice| {
            let [start, end] = [slice.start, slice.end].map(|edge| (x - edge) / self.deviation);
            slice.share * normal_between(end, start)
        });
        shades.sum()
    }
}

impl Slice {
    fn near(look: &Look, deviation: f32, y: f32) -> [Self; 4] {
        let [wide, tall] = look.arcs.half_size;
        let ends = [-reach(deviation), reach(deviation)];
        let [first, last] = ends.map(|by| (y + by).clamp(-tall, tall));
        let mut slices = ROWS_AT_A_CORNER.map(|part| {
            let row = first + (last - first) * part;
            let [left, right] = look.arcs.cut_from_left_and_right_at(row);
            let away = (row - y) / deviation;
            Self {
                share: (-0.5 * away * away).exp(),
                start: left - wide,
                end: wide - right,
            }
        });
        let weights: f32 = slices.iter().map(|slice| slice.share).sum();
        let down = normal_between((first - y) / deviation, (last - y) / deviation);
        for slice in &mut slices {
            slice.share *= down / weights.max(1e-30);
        }
        slices
    }
}

pub(crate) fn has_mask(look: &Look, deviation: f32) -> bool {
    let is_wide = |side: &f32| side - look.arcs.largest - reach(deviation) > 3.0;
    deviation >= LEAST_MASKED_DEVIATION && look.arcs.half_size.iter().all(is_wide)
}

#[derive(Clone, Copy, PartialEq)]
struct MaskKey {
    radius: f32,
    deviation: f32,
    reached_past: [f32; 2],
}

// From the outermost pixel of a corner to where the shadow changes no more: past the last row and
// column it stays as they are.
pub(crate) struct Mask {
    side: usize,
    levels: Vec<u8>,
}

impl Mask {
    fn new(look: &Look, key: MaskKey) -> Self {
        let MaskKey {
            radius,
            deviation,
            reached_past,
        } = key;
        let past = reached_past[0].max(reached_past[1]);
        let side = (past + radius + reach(deviation)).ceil() as usize + 1;
        let corner = look.with_radius(radius);
        let from_center = |axis: usize, pixel: usize| {
            pixel as f32 + 0.5 - reached_past[axis] - look.arcs.half_size[axis]
        };
        let mut levels = Vec::with_capacity(side * side);
        for down in 0..side {
            let row = ShadeRow::new(&corner, deviation, from_center(1, down));
            let shades = (0..side).map(|across| row.at(from_center(0, across)));
            levels.extend(shades.map(|shade| (shade * 255.0 + 0.5) as u8));
        }
        Self { side, levels }
    }

    pub(crate) fn row(&self, from_edge: usize) -> &[u8] {
        let row = from_edge.min(self.side - 1);
        &self.levels[row * self.side..][..self.side]
    }
}

#[derive(Clone, Default)]
pub(crate) struct ShadowMasks(Vec<(MaskKey, Arc<Mask>)>);

impl ShadowMasks {
    pub(crate) fn corner(
        &mut self,
        look: &Look,
        radius: f32,
        deviation: f32,
        reached_past: [f32; 2],
    ) -> Arc<Mask> {
        let key = MaskKey {
            radius,
            deviation,
            reached_past: reached_past
                .map(|side| (side * PLACES_IN_A_PIXEL).round() / PLACES_IN_A_PIXEL),
        };
        let known = self.0.iter().position(|(known, _)| *known == key);
        let last_used = match known {
            Some(at) => self.0.remove(at),
            None => (key, Arc::new(Mask::new(look, key))),
        };
        if self.0.len() == MAX_MASKS {
            self.0.remove(0);
        }
        let mask = Arc::clone(&last_used.1);
        self.0.push(last_used);
        mask
    }
}
