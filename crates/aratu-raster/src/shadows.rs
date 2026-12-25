//! How dark a shadow is at a point: the integral of a normal distribution over its box.

use std::sync::Arc;

use aratu_scene::Corners;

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
    let [wide, tall] = look.half_size;
    let near = |side: f32| side - look.radius - reach(deviation);
    match [x.abs() < near(wide), y.abs() < near(tall)] {
        [true, true] => 1.0,
        [false, false] => shade_at_corner(look, deviation, [x, y]),
        _ => {
            let across = normal_between((x - wide) / deviation, (x + wide) / deviation);
            across * normal_between((y - tall) / deviation, (y + tall) / deviation)
        }
    }
}

fn shade_at_corner(look: &Look, deviation: f32, [x, y]: [f32; 2]) -> f32 {
    let [wide, tall] = look.half_size;
    let radius_of = |corner: Corners| {
        if look.rounded.contains(corner) {
            look.radius
        } else {
            0.0
        }
    };
    let [start, end] = [-reach(deviation), reach(deviation)].map(|by| (y + by).clamp(-tall, tall));
    let (mut sum, mut weights) = (0.0, 0.0);
    for part in ROWS_AT_A_CORNER {
        let row = start + (end - start) * part;
        let corners = if row < 0.0 {
            [Corners::TOP_LEFT, Corners::TOP_RIGHT]
        } else {
            [Corners::BOTTOM_LEFT, Corners::BOTTOM_RIGHT]
        };
        let [left, right] = corners.map(|corner| {
            let radius = radius_of(corner);
            let into_corner = (row.abs() - tall + radius).max(0.0);
            wide - radius
                + (radius * radius - into_corner * into_corner)
                    .max(0.0)
                    .sqrt()
        });
        let away = (row - y) / deviation;
        let weight = (-0.5 * away * away).exp();
        sum += weight * normal_between((x - right) / deviation, (x + left) / deviation);
        weights += weight;
    }
    let down = normal_between((start - y) / deviation, (end - y) / deviation);
    sum / weights.max(1e-30) * down
}

pub(crate) fn has_mask(look: &Look, deviation: f32) -> bool {
    let is_wide = |side: &f32| side - look.radius - reach(deviation) > 3.0;
    deviation >= LEAST_MASKED_DEVIATION && look.half_size.iter().all(is_wide)
}

#[derive(Clone, Copy, PartialEq)]
struct MaskKey {
    radius: f32,
    deviation: f32,
    reached_past: [f32; 2],
    is_round: bool,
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
            deviation,
            reached_past,
            ..
        } = key;
        let past = reached_past[0].max(reached_past[1]);
        let side = (past + look.radius + reach(deviation)).ceil() as usize + 1;
        let corner = look.with_corners(if key.is_round {
            Corners::ALL
        } else {
            Corners::NONE
        });
        let from_center = |axis: usize, pixel: usize| {
            pixel as f32 + 0.5 - reached_past[axis] - look.half_size[axis]
        };
        let level = |down: usize, across: usize| {
            let at = [from_center(0, across), from_center(1, down)];
            (shade(&corner, deviation, at) * 255.0 + 0.5) as u8
        };
        let levels = (0..side).flat_map(|down| (0..side).map(move |across| (down, across)));
        Self {
            side,
            levels: levels.map(|(down, across)| level(down, across)).collect(),
        }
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
        is_round: bool,
        deviation: f32,
        reached_past: [f32; 2],
    ) -> Arc<Mask> {
        let key = MaskKey {
            radius: look.radius,
            deviation,
            reached_past: reached_past
                .map(|side| (side * PLACES_IN_A_PIXEL).round() / PLACES_IN_A_PIXEL),
            is_round,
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
