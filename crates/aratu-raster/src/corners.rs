//! The round corners of a clip. A layer is drawn over them, and then what they cut is put back as it
//! was, so that nothing else that draws has to know of them.

use std::ops::Range;

use aratu_scene::{Clip, Corners, RoundCorner};

use crate::blend::mixed;
use crate::canvas::{Area, Canvas};
use crate::mapping::first_pixel_past;

pub(crate) struct Kept {
    corners: Vec<(RoundCorner, Area)>,
    pixels: Vec<u32>,
}

/// Returns the pixels that the round corners of a clip may cut.
pub fn areas_cut_by(clip: Clip, scale: f32) -> impl Iterator<Item = Area> {
    corners_in(clip, scale).map(|(_, area)| area)
}

fn corners_in(clip: Clip, scale: f32) -> impl Iterator<Item = (RoundCorner, Area)> {
    let clip = clip.in_pixels(scale);
    let corners: Vec<_> = clip.round_corners().collect();
    corners.into_iter().map(|corner| {
        let ([x, y], radius) = (corner.center, corner.radius);
        let beyond = |center: f32, is_after: bool| -> Range<i32> {
            if is_after {
                center.floor() as i32..(center + radius).ceil() as i32
            } else {
                (center - radius).floor() as i32..center.ceil() as i32
            }
        };
        let area = Area {
            across: beyond(x, Corners::RIGHT.contains(corner.corner)),
            down: beyond(y, Corners::BOTTOM.contains(corner.corner)),
        };
        (corner, area)
    })
}

impl Kept {
    // `corner` is where the canvas starts, and `area` what of it is drawn.
    pub(crate) fn from(
        canvas: &mut Canvas<'_>,
        clip: Option<Clip>,
        scale: f32,
        (corner, area): ([i32; 2], &Area),
    ) -> Option<Self> {
        let clip = clip.filter(Clip::is_round)?;
        let [left, top] = corner;
        let (mut corners, mut pixels) = (Vec::new(), Vec::new());
        for (round, cut) in corners_in(clip, scale) {
            let cut = cut.within(area);
            if cut.is_empty() {
                continue;
            }
            let there = cut.moved([-left, -top]);
            for y in there.down.clone() {
                pixels.extend_from_slice(canvas.row(y, &there.across));
            }
            corners.push((round, cut));
        }
        (!corners.is_empty()).then_some(Self { corners, pixels })
    }

    pub(crate) fn put_back(self, canvas: &mut Canvas<'_>, [left, top]: [i32; 2]) {
        let mut kept = self.pixels.as_slice();
        for (round, cut) in self.corners {
            let there = cut.moved([-left, -top]);
            for (y, row) in cut.down.clone().zip(there.down) {
                let (before, after) = kept.split_at(there.across.len());
                kept = after;
                let drawn = canvas.row(row, &there.across);
                put_back_row(drawn, before, (&round, cut.across.start, y));
            }
        }
    }
}

fn put_back_row(drawn: &mut [u32], before: &[u32], (round, first, y): (&RoundCorner, i32, i32)) {
    let (is_after, middle) = (Corners::RIGHT.contains(round.corner), y as f32 + 0.5);
    let end = first + drawn.len() as i32;
    let within = |past: f32| {
        let reach = round.reach_at(middle, past);
        let pixels = match (reach, is_after) {
            (None, true) => first..first,
            (None, false) => end..end,
            (Some(reach), true) => first..first_pixel_past(round.center[0] + reach),
            (Some(reach), false) => first_pixel_past(round.center[0] - reach)..end,
        };
        let [start, end] = [pixels.start, pixels.end].map(|x| x.clamp(first, end) - first);
        start as usize..end as usize
    };
    let (whole, some) = (within(-0.5), within(0.5));
    for cut in [0..some.start, some.end..drawn.len()] {
        drawn[cut.clone()].copy_from_slice(&before[cut]);
    }
    for at in (some.start..whole.start).chain(whole.end..some.end) {
        let past = round.past([first as f32 + at as f32 + 0.5, middle]);
        let kept = ((0.5 - past).clamp(0.0, 1.0) * 255.0).round() as u32;
        drawn[at] = mixed(before[at], drawn[at], kept);
    }
}

#[cfg(test)]
mod tests {
    use aratu_scene::{Radii, Rect};

    use super::*;

    const BEFORE: u32 = 0xff10_2030;
    const DRAWN: u32 = 0xffe0_d0c0;

    fn pixel(round: &RoundCorner, [x, y]: [i32; 2]) -> u32 {
        let past = round.past([x as f32 + 0.5, y as f32 + 0.5]);
        let kept = ((0.5 - past).clamp(0.0, 1.0) * 255.0).round() as u32;
        mixed(BEFORE, DRAWN, kept)
    }

    #[test]
    fn each_pixel_that_a_corner_cuts_is_put_back() {
        for radius in [0.6, 3.0, 7.3, 20.0, 41.7] {
            for place in [0.0, 0.31, 0.5, -60.2] {
                let rect = Rect::new(5.0 + place, 9.0 - place, 90.0, 85.0);
                let clip = Clip::rounded(rect, Radii::all(radius));
                for (round, area) in corners_in(clip, 1.0) {
                    let before = vec![BEFORE; area.across.len()];
                    for y in area.down.clone() {
                        let mut drawn = vec![DRAWN; area.across.len()];
                        put_back_row(&mut drawn, &before, (&round, area.across.start, y));
                        let expected = area.across.clone().map(|x| pixel(&round, [x, y]));
                        let expected: Vec<u32> = expected.collect();
                        assert_eq!(drawn, expected, "{radius} {place} {:?} {y}", round.corner);
                    }
                }
            }
        }
    }
}
