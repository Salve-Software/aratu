//! From what the data counts to points of the screen, and back.

use aratu_ui::Rect;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Scales {
    pub(crate) plot: Rect,
    pub(crate) reach: [f64; 2],
    pub(crate) range: [f64; 2],
    pub(crate) is_mirrored: bool,
}

fn between(from: f64, to: f64, part: f64) -> f64 {
    from + (to - from) * part
}

impl Scales {
    pub(crate) fn x(&self, at: f64) -> f32 {
        let [first, last] = self.reach;
        let part = (at - first) / (last - first);
        let part = if self.is_mirrored { 1.0 - part } else { part };
        self.plot.x + (part * f64::from(self.plot.w)) as f32
    }

    pub(crate) fn y(&self, value: f64) -> f32 {
        let [low, high] = self.range;
        let part = (high - value) / (high - low);
        self.plot.y + (part * f64::from(self.plot.h)) as f32
    }

    pub(crate) fn place_at(&self, x: f32) -> f64 {
        let part = f64::from((x - self.plot.x) / self.plot.w.max(1.0));
        let part = if self.is_mirrored { 1.0 - part } else { part };
        let [first, last] = self.reach;
        between(first, last, part)
    }

    pub(crate) fn width_of(&self, length: f64) -> f32 {
        let [first, last] = self.reach;
        (length / (last - first) * f64::from(self.plot.w)) as f32
    }

    pub(crate) fn length_of(&self, points: f32) -> f64 {
        let [first, last] = self.reach;
        (last - first) * f64::from(points / self.plot.w)
    }

    // Where a bar that has no height is: at zero, or at the end of the scale that is nearer to it.
    pub(crate) fn ground(&self) -> f64 {
        let [low, high] = self.range;
        0.0_f64.clamp(low, high)
    }

    pub(crate) fn on_the_way(self, to: Self, part: f64) -> Self {
        let both =
            |from: [f64; 2], to: [f64; 2]| [0, 1].map(|end| between(from[end], to[end], part));
        Self {
            reach: both(self.reach, to.reach),
            range: both(self.range, to.range),
            ..to
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCALES: Scales = Scales {
        plot: Rect {
            x: 40.0,
            y: 10.0,
            w: 200.0,
            h: 100.0,
        },
        reach: [0.0, 4.0],
        range: [-50.0, 50.0],
        is_mirrored: false,
    };

    #[test]
    fn a_place_goes_to_a_point_and_back() {
        assert_eq!([0.0, 1.0, 4.0].map(|at| SCALES.x(at)), [40.0, 90.0, 240.0]);
        assert_eq!(
            [50.0, 0.0, -50.0].map(|value| SCALES.y(value)),
            [10.0, 60.0, 110.0]
        );
        assert_eq!((SCALES.place_at(90.0), SCALES.width_of(1.0)), (1.0, 50.0));
        let mirrored = Scales {
            is_mirrored: true,
            ..SCALES
        };
        assert_eq!(
            [0.0, 1.0, 4.0].map(|at| mirrored.x(at)),
            [240.0, 190.0, 40.0]
        );
        assert_eq!(mirrored.place_at(190.0), 1.0);
    }

    #[test]
    fn a_scale_moves_to_another() {
        let to = Scales {
            reach: [2.0, 6.0],
            range: [0.0, 100.0],
            ..SCALES
        };
        let half = SCALES.on_the_way(to, 0.5);
        assert_eq!((half.reach, half.range), ([1.0, 5.0], [-25.0, 75.0]));
        assert_eq!(SCALES.on_the_way(to, 1.0), to);
        assert_eq!([SCALES, to].map(|scales| scales.ground()), [0.0, 0.0]);
    }
}
