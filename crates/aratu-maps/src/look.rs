//! What a map shows: the point in its middle, how near it is, and which way is up.

use std::ops::RangeInclusive;

use crate::mercator::{Point, width_at, zoom_of_width};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Look {
    pub(crate) middle: Point,
    pub(crate) zoom: f64,
    pub(crate) bearing: f64,
}

fn turned([x, y]: [f64; 2], radians: f64) -> [f64; 2] {
    if radians == 0.0 {
        return [x, y];
    }
    let (sin, cos) = radians.sin_cos();
    [x * cos - y * sin, x * sin + y * cos]
}

impl Look {
    pub(crate) fn on_screen(self, point: Point) -> [f64; 2] {
        let width = width_at(self.zoom);
        turned(
            point.away_from(self.middle).map(|side| side * width),
            -self.bearing,
        )
    }

    pub(crate) fn at(self, on_screen: [f64; 2]) -> Point {
        let width = width_at(self.zoom);
        self.middle
            .moved(turned(on_screen, self.bearing).map(|side| side / width))
    }

    pub(crate) fn dragged(self, [across, down]: [f64; 2]) -> Self {
        Self {
            middle: self.at([-across, -down]),
            ..self
        }
    }

    pub(crate) fn turned_about(self, on_screen: [f64; 2], zoom: f64, bearing: f64) -> Self {
        let there = self.at(on_screen);
        let now = Self {
            middle: there,
            zoom,
            bearing,
        };
        now.dragged(on_screen)
    }

    pub(crate) fn reach(self, room: [f32; 2]) -> [f64; 2] {
        let (sin, cos) = self.bearing.sin_cos();
        let [across, down] = room.map(|side| f64::from(side) / 2.0 / width_at(self.zoom));
        [
            across * cos.abs() + down * sin.abs(),
            across * sin.abs() + down * cos.abs(),
        ]
    }

    pub(crate) fn within(self, zooms: &RangeInclusive<f64>, room: [f32; 2]) -> Self {
        let [_, half] = Self { zoom: 0.0, ..self }.reach(room);
        let least = zoom_of_width(width_at(0.0) * 2.0 * half).max(*zooms.start());
        let now = Self {
            zoom: self.zoom.min(*zooms.end()).max(least),
            ..self
        };
        let [_, half] = now.reach(room);
        let half = half.min(0.5);
        let middle = Point {
            y: now.middle.y.clamp(half, 1.0 - half),
            ..now.middle
        };
        Self { middle, ..now }
    }
}

#[cfg(test)]
mod tests {
    use std::f64::consts::{FRAC_PI_2, PI};

    use super::*;

    const ROOM: [f32; 2] = [400.0, 800.0];

    fn near(one: [f64; 2], other: [f64; 2]) -> bool {
        one.iter()
            .zip(other)
            .all(|(one, other)| (one - other).abs() < 1e-6)
    }

    fn look(bearing: f64) -> Look {
        Look {
            middle: Point { x: 0.4, y: 0.6 },
            zoom: 12.5,
            bearing,
        }
    }

    #[test]
    fn what_is_in_the_east_is_up_as_the_east_is() {
        let east = Point { x: 0.4001, y: 0.6 };
        let [x, y] = look(0.0).on_screen(east);
        assert!(x > 100.0 && y == 0.0, "{x}, {y}");
        assert!(near(look(FRAC_PI_2).on_screen(east), [0.0, -x]));
        assert!(near(look(PI).on_screen(east), [-x, 0.0]));
    }

    #[test]
    fn a_place_on_the_screen_and_its_point_are_the_same() {
        for bearing in [0.0, 0.7, -2.0] {
            let look = look(bearing);
            let point = look.at([120.0, -340.0]);
            assert!(near(look.on_screen(point), [120.0, -340.0]));
        }
    }

    #[test]
    fn what_is_under_a_finger_goes_with_it() {
        let before = look(0.7);
        let point = before.at([50.0, 90.0]);
        assert!(near(
            before.dragged([30.0, -20.0]).on_screen(point),
            [80.0, 70.0]
        ));
        let nearer = before.turned_about([50.0, 90.0], 14.0, -0.3);
        assert!(near(nearer.on_screen(point), [50.0, 90.0]));
        assert_eq!((nearer.zoom, nearer.bearing), (14.0, -0.3));
    }

    #[test]
    fn nothing_is_seen_past_the_poles() {
        let far = Look {
            middle: Point { x: 3.0, y: 0.01 },
            zoom: 0.0,
            bearing: 0.0,
        };
        let kept = far.within(&(0.0..=20.0), ROOM);
        assert!(
            (width_at(kept.zoom) - 800.0).abs() < 1e-6,
            "as high as the map"
        );
        assert_eq!((kept.middle.x, kept.middle.y), (3.0, 0.5));
        let near_the_pole = Look { zoom: 4.0, ..far };
        let kept = near_the_pole.within(&(0.0..=20.0), ROOM);
        let [_, top] = kept.on_screen(Point { x: 3.0, y: 0.0 });
        assert!((top - -400.0).abs() < 1e-6, "{top}");
        assert_eq!(
            Look { zoom: 30.0, ..far }.within(&(0.0..=20.0), ROOM).zoom,
            20.0
        );
    }
}
