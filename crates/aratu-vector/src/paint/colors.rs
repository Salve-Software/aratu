//! The colors of a gradient in rows of pixels.

use crate::raster::Mask;
use crate::{Affine, Color, ColorStops, Point, Shader};

const STEPS: usize = 1_023;
const LEAST_FOR_A_RAMP: usize = 1 << 14;
const TOO_LITTLE_TO_SEE: f32 = 1.0 / 4_096.0;

struct Ramp<'a> {
    line: &'a ColorStops,
    texels: Vec<[u8; 4]>,
}

impl<'a> Ramp<'a> {
    fn new(line: &'a ColorStops) -> Self {
        let colors = (0..=STEPS).map(|at| line.color_at(at as f32 / STEPS as f32));
        let texels = colors.map(to_texel).collect();
        Self { line, texels }
    }

    fn texel_at(&self, at: f32) -> [u8; 4] {
        self.texels[(self.line.spread(at) * STEPS as f32 + 0.5) as usize]
    }
}

pub(super) struct ColorRows<'a> {
    shader: &'a Shader,
    back: Affine,
    left: f32,
    changes_along: bool,
    changes_down: bool,
    ramp: Option<Ramp<'a>>,
    row: Vec<[u8; 4]>,
    is_first: bool,
}

fn to_texel(color: Color) -> [u8; 4] {
    color.map(|channel| (channel * 255.0 + 0.5) as u8)
}

impl<'a> ColorRows<'a> {
    pub(super) fn new(shader: &'a Shader, back: Affine, mask: &Mask) -> Self {
        let size = [mask.width as f32, mask.height as f32];
        let slope = shader.slope_through(&back);
        let changes = |side: usize| {
            slope.is_none_or(|slope| (slope[side] * size[side]).abs() > TOO_LITTLE_TO_SEE)
        };
        let (changes_along, changes_down) = (changes(0), changes(1));
        let is_large = mask.texels.len() >= LEAST_FOR_A_RAMP;
        let has_ramp = changes_along && changes_down && is_large;
        Self {
            shader,
            back,
            left: mask.left as f32 + 0.5,
            changes_along,
            changes_down,
            ramp: shader.line().filter(|_| has_ramp).map(Ramp::new),
            row: vec![[0; 4]; mask.width as usize],
            is_first: true,
        }
    }

    pub(super) fn at(&mut self, row: i32) -> &[[u8; 4]] {
        if self.changes_down || self.is_first {
            self.is_first = false;
            self.compute(row as f32 + 0.5);
        }
        &self.row
    }

    fn compute(&mut self, y: f32) {
        if !self.changes_along {
            let texel = self.texel_at([self.left, y]);
            return self.row.fill(texel);
        }
        let mut row = std::mem::take(&mut self.row);
        for (column, texel) in row.iter_mut().enumerate() {
            *texel = self.texel_at([self.left + column as f32, y]);
        }
        self.row = row;
    }

    fn texel_at(&self, at: Point) -> [u8; 4] {
        let place = self.back.apply(at);
        match &self.ramp {
            None => to_texel(self.shader.color_at(place)),
            Some(ramp) => {
                let at = self.shader.position_at(place);
                at.map_or([0; 4], |at| ramp.texel_at(at))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Spread;

    const SIDE: usize = 160;
    static COVERS: [u8; SIDE * SIDE] = [255; SIDE * SIDE];

    fn line(spread: Spread) -> ColorStops {
        let stops = vec![
            (0.0, [0.8, 0.2, 0.0, 1.0]),
            (0.3, [0.0, 0.5, 0.1, 0.5]),
            (1.0, [0.0, 0.0, 0.9, 1.0]),
        ];
        ColorStops { stops, spread }
    }

    fn linear(to: Point, spread: Spread) -> Shader {
        Shader::linear([0.0; 2], to, line(spread)).expect("two points")
    }

    fn rows_of(shader: &Shader) -> ColorRows<'_> {
        let mask = Mask {
            left: -7,
            top: 3,
            width: SIDE as u32,
            height: SIDE as u32,
            texels: &COVERS,
        };
        ColorRows::new(shader, Affine::scale(1.0), &mask)
    }

    #[test]
    fn a_large_gradient_has_the_colors_of_each_of_its_points() {
        let circles = [([60.0, 80.0], 10.0), ([70.0, 80.0], 90.0)];
        let shaders = [
            linear([0.0, 150.0], Spread::Pad),
            linear([150.0, 0.0], Spread::Pad),
            linear([90.0, 40.0], Spread::Pad),
            linear([20.0, 30.0], Spread::Repeat),
            linear([20.0, 30.0], Spread::Reflect),
            Shader::Radial {
                circles,
                line: line(Spread::Pad),
            },
        ];
        for shader in &shaders {
            let mut rows = rows_of(shader);
            for row in 3..3 + SIDE as i32 {
                for (column, texel) in rows.at(row).iter().enumerate() {
                    let at = [column as f32 - 6.5, row as f32 + 0.5];
                    let exact = shader.color_at(at).map(|channel| channel * 255.0);
                    let off = exact
                        .iter()
                        .zip(texel)
                        .map(|(a, b)| (a - f32::from(*b)).abs());
                    let most = off.fold(0.0, f32::max);
                    let jumps =
                        matches!(shader.line(), Some(line) if line.spread == Spread::Repeat);
                    assert!(most < 1.5 || jumps, "{shader:?} at {at:?}: {most}");
                }
            }
        }
    }

    #[test]
    fn a_gradient_straight_down_or_across_computes_no_color_twice() {
        let down = linear([0.0, 150.0], Spread::Pad);
        let across = linear([150.0, 0.0], Spread::Pad);
        let slanted = linear([150.0, 150.0], Spread::Pad);
        let found = [&down, &across, &slanted].map(|shader| {
            let rows = rows_of(shader);
            (rows.changes_along, rows.changes_down, rows.ramp.is_some())
        });
        let wanted = [
            (false, true, false),
            (true, false, false),
            (true, true, true),
        ];
        assert_eq!(found, wanted);
    }
}
