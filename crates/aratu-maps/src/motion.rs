//! How a map goes from one place to another: thrown by a finger, or on a way of its own.

use crate::look::Look;
use crate::mercator::{Point, width_at};

const SLOWS_DOWN_IN: f64 = 0.35;
const SPEED_AT_REST: f64 = 8.0;
// By J. J. van Wijk and W. A. A. Nuij: how much a way goes up for what it goes across, and how many
// times what is seen it goes in a second.
const CURVE: f64 = 1.42;
const SPEED: f64 = 1.6;
const SHORTEST: f64 = 0.35;
const LONGEST: f64 = 2.5;
const NOWHERE: f64 = 1e-6;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Motion {
    Thrown { from: Look, speed: [f64; 2] },
    Way(Way),
}

impl Motion {
    pub(crate) fn thrown(from: Look, speed: [f32; 2]) -> Option<Self> {
        let speed = speed.map(f64::from);
        let motion = Self::Thrown { from, speed };
        (motion.seconds() > 0.0).then_some(motion)
    }

    pub(crate) fn seconds(self) -> f64 {
        match self {
            Self::Thrown { speed: [x, y], .. } => {
                SLOWS_DOWN_IN * (x.hypot(y) / SPEED_AT_REST).max(1.0).ln()
            }
            Self::Way(way) => way.seconds,
        }
    }

    pub(crate) fn at(self, part: f64) -> Look {
        match self {
            Self::Thrown { from, speed } => {
                let time = part * self.seconds();
                let gone = SLOWS_DOWN_IN * (1.0 - (-time / SLOWS_DOWN_IN).exp());
                from.dragged(speed.map(|speed| speed * gone))
            }
            Self::Way(way) => way.at(part),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Way {
    from: Look,
    to: Look,
    seen: [f64; 2],
    distance: f64,
    rise: f64,
    length: f64,
    seconds: f64,
}

fn eased(part: f64) -> f64 {
    let part = part.clamp(0.0, 1.0);
    part * part * (3.0 - 2.0 * part)
}

fn shortest_turn(from: f64, to: f64) -> f64 {
    let turn = (to - from).rem_euclid(std::f64::consts::TAU);
    if turn > std::f64::consts::PI {
        turn - std::f64::consts::TAU
    } else {
        turn
    }
}

impl Way {
    pub(crate) fn new(from: Look, to: Look, room: [f32; 2]) -> Self {
        let to = Look {
            middle: to.middle.nearest_to(from.middle),
            bearing: from.bearing + shortest_turn(from.bearing, to.bearing),
            ..to
        };
        let [across, down] = to.middle.away_from(from.middle);
        let distance = across.hypot(down) * width_at(from.zoom);
        let wide = f64::from(room[0].max(room[1])).max(1.0);
        let seen = [wide, wide / (to.zoom - from.zoom).exp2()];
        let curve = CURVE * CURVE;
        let rise_at = |end: usize| {
            let sign = if end == 0 { 1.0 } else { -1.0 };
            let b =
                seen[1] * seen[1] - seen[0] * seen[0] + sign * curve * curve * distance * distance;
            let b = b / (2.0 * seen[end] * curve * distance);
            ((b * b + 1.0).sqrt() - b).ln()
        };
        let (mut rise, mut length) = (0.0, (seen[1] / seen[0]).ln().abs() / CURVE);
        if distance > NOWHERE {
            rise = rise_at(0);
            length = (rise_at(1) - rise) / CURVE;
        }
        let turn = (to.bearing - from.bearing).abs() / CURVE;
        let seconds = (length.max(turn) / SPEED).clamp(SHORTEST, LONGEST);
        Self {
            from,
            to,
            seen,
            distance,
            rise,
            length,
            seconds,
        }
    }

    fn at(self, part: f64) -> Look {
        if part >= 1.0 {
            return self.to;
        }
        let eased = eased(part);
        let gone = eased * self.length;
        let (seen, part) = if self.distance > NOWHERE {
            let end = self.rise + CURVE * gone;
            let across = self.rise.cosh() * end.tanh() - self.rise.sinh();
            let across = self.seen[0] * across / (CURVE * CURVE);
            (self.rise.cosh() / end.cosh(), across / self.distance)
        } else {
            let goes_up = if self.seen[1] < self.seen[0] {
                -1.0
            } else {
                1.0
            };
            ((goes_up * CURVE * gone).exp(), 0.0)
        };
        let (from, to) = (self.from, self.to);
        let [across, down] = to.middle.away_from(from.middle).map(|side| side * part);
        let middle: Point = from.middle.moved([across, down]);
        Look {
            middle,
            zoom: from.zoom - seen.log2(),
            bearing: from.bearing + (to.bearing - from.bearing) * eased,
        }
    }
}

#[cfg(test)]
mod tests {
    use aratu_geo::Place;

    use super::*;

    const ROOM: [f32; 2] = [390.0, 700.0];

    fn look(latitude: f64, longitude: f64, zoom: f64) -> Look {
        Look {
            middle: Place::new(latitude, longitude).into(),
            zoom,
            bearing: 0.0,
        }
    }

    #[test]
    fn a_way_goes_up_to_see_both_ends_and_down_again() {
        let (island, city) = (look(-27.6, -48.5, 13.0), look(-23.5, -46.6, 14.0));
        let way = Way::new(island, city, ROOM);
        let near = |one: Look, other: Look| {
            let [across, down] = one.middle.away_from(other.middle);
            across.hypot(down) * width_at(13.0) < 0.5 && (one.zoom - other.zoom).abs() < 1e-3
        };
        assert!(near(way.at(0.0), island), "{:?}", way.at(0.0));
        assert!(near(way.at(0.999_999), city), "{:?}", way.at(0.999_999));
        assert_eq!(way.at(1.0), city);
        let lowest = (1..100).map(|part| way.at(f64::from(part) / 100.0).zoom);
        let lowest = lowest.fold(f64::MAX, f64::min);
        assert!(
            (5.0..8.5).contains(&lowest),
            "both are in sight at {lowest}"
        );
        assert!((1.0..=LONGEST).contains(&way.seconds), "{}", way.seconds);
    }

    #[test]
    fn a_way_to_the_same_place_only_goes_nearer() {
        let (far, near) = (look(-27.6, -48.5, 10.0), look(-27.6, -48.5, 12.0));
        let way = Way::new(far, near, ROOM);
        let mut before = far.zoom;
        for part in 1..=20 {
            let now = way.at(f64::from(part) / 20.0);
            assert_eq!(now.middle, far.middle);
            assert!(now.zoom > before, "{} after {before}", now.zoom);
            before = now.zoom;
        }
        assert_eq!(before, 12.0);
        let there = Way::new(far, far, ROOM);
        assert_eq!(there.at(0.5), far);
    }

    #[test]
    fn a_map_turns_the_short_way_around() {
        let from = Look {
            bearing: 0.2,
            ..look(0.0, 0.0, 5.0)
        };
        let to = Look {
            bearing: std::f64::consts::TAU - 0.2,
            ..from
        };
        let way = Way::new(from, to, ROOM);
        assert!((way.at(1.0).bearing - -0.2).abs() < 1e-9);
        assert!((way.at(0.5).bearing).abs() < 1e-9);
    }

    #[test]
    fn a_map_that_is_thrown_slows_down_to_a_rest() {
        let from = look(-27.6, -48.5, 13.0);
        let motion = Motion::thrown(from, [0.0, 2_000.0]).expect("a movement");
        let gone = |part: f64| {
            let [_, down] = motion.at(part).middle.away_from(from.middle);
            -down * width_at(13.0)
        };
        assert!((gone(1.0) - 700.0).abs() < 5.0, "{}", gone(1.0));
        let [first, last] = [gone(0.1), gone(1.0) - gone(0.9)];
        assert!(first > 200.0 && last < 3.0, "{first} and {last}");
        assert_eq!(Motion::thrown(from, [2.0, 3.0]), None);
    }
}
