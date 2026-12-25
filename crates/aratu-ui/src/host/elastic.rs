//! The elastic overscroll of iOS and its spring.

use super::travel::Travel;
use crate::Spring;

const RESISTANCE: f64 = 0.55;
const RETURN_HZ: f32 = 3.0;
const REST_OFFSET: f64 = 0.25;
const REST_SPEED: f64 = 1.0;

#[derive(Clone, Default)]
pub(super) struct Elastic {
    pull: f64,
    offset: f64,
    velocity: f64,
    viewport: f64,
}

impl Elastic {
    pub(super) fn offset(&self) -> f64 {
        self.offset
    }

    pub(super) fn hold(&mut self, offset: f64) {
        *self = Self {
            offset,
            ..Self::default()
        };
    }

    pub(super) fn reset(&mut self) -> bool {
        let moved = self.offset != 0.0;
        *self = Self::default();
        moved
    }

    pub(super) fn drag(&mut self, position: f64, delta: f32, travel: Travel, viewport: f32) -> f64 {
        let delta = if delta.is_finite() {
            f64::from(delta)
        } else {
            0.0
        };
        if !viewport.is_finite() || viewport <= 0.0 {
            self.reset();
            return travel.clamp(position + delta);
        }

        let desired = position + self.pull + delta;
        let clamped = travel.clamp(desired);
        self.pull = desired - clamped;
        self.viewport = f64::from(viewport);
        self.offset = compress(self.pull, self.viewport);
        self.velocity = 0.0;
        clamped
    }

    pub(super) fn release(&mut self, speed: f32, viewport: f32) -> bool {
        if !viewport.is_finite() || viewport <= 0.0 || self.offset == 0.0 {
            self.reset();
            return false;
        }
        self.viewport = f64::from(viewport);
        self.offset = compress(self.pull, self.viewport);
        let remaining = (self.viewport - self.offset.abs()) / self.viewport;
        let velocity = if speed.is_finite() {
            f64::from(speed) * RESISTANCE * remaining.powi(2)
        } else {
            0.0
        };
        let direction = self.offset.signum();
        let outward_limit =
            f64::from(RETURN_HZ) * std::f64::consts::TAU * self.viewport * remaining;
        self.velocity = (velocity * direction).min(outward_limit) * direction;
        true
    }

    pub(super) fn advance(&mut self, dt: f32) -> bool {
        if self.offset == 0.0 {
            return false;
        }
        if !dt.is_finite() || dt <= 0.0 {
            return true;
        }

        let spring = Spring::new(RETURN_HZ, 1.0);
        let (offset, velocity) = spring.sample(self.offset, self.velocity, f64::from(dt));
        if offset * self.offset <= 0.0
            || (offset.abs() <= REST_OFFSET && velocity.abs() <= REST_SPEED)
        {
            self.reset();
            return false;
        }
        self.offset = offset;
        self.velocity = velocity;
        self.pull = expand(self.offset, self.viewport);
        true
    }
}

pub(super) fn compress(distance: f64, viewport: f64) -> f64 {
    let resisted = distance * RESISTANCE;
    resisted / (1.0 + resisted.abs() / viewport)
}

fn expand(offset: f64, viewport: f64) -> f64 {
    let remaining = (1.0 - offset.abs() / viewport).max(f64::EPSILON);
    offset / (RESISTANCE * remaining)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TRAVEL: Travel = Travel {
        least: 0.0,
        most: 200.0,
    };

    #[test]
    fn pulling_farther_gives_diminishing_displacement() {
        let mut elastic = Elastic::default();
        assert_eq!(elastic.drag(0.0, -40.0, TRAVEL, 100.0), 0.0);
        let first = elastic.offset();
        assert_eq!(elastic.drag(0.0, -40.0, TRAVEL, 100.0), 0.0);
        let second = elastic.offset() - first;
        assert!(second.abs() < first.abs());
        elastic.drag(0.0, -1.0e6, TRAVEL, 100.0);
        assert!(elastic.offset() > -100.0);
    }

    #[test]
    fn reversing_the_finger_distance_recovers_the_bound() {
        let mut elastic = Elastic::default();
        assert_eq!(elastic.drag(190.0, 50.0, TRAVEL, 100.0), 200.0);
        assert!(elastic.offset() > 0.0);
        assert_eq!(elastic.drag(200.0, -40.0, TRAVEL, 100.0), 200.0);
        assert_eq!(elastic.offset(), 0.0);
        assert_eq!(elastic.drag(200.0, -10.0, TRAVEL, 100.0), 190.0);
    }

    #[test]
    fn the_return_settles_without_crossing_the_bound() {
        for speed in [-8_000.0, 0.0, 8_000.0] {
            let mut elastic = Elastic::default();
            elastic.drag(0.0, -60.0, TRAVEL, 100.0);
            assert!(elastic.release(speed, 100.0));
            for _ in 0..120 {
                if !elastic.advance(1.0 / 120.0) {
                    break;
                }
                assert!(elastic.offset() < 0.0);
            }
            assert_eq!(elastic.offset(), 0.0);
        }
    }

    #[test]
    fn a_shrinking_viewport_keeps_the_pull_finite() {
        let mut elastic = Elastic::default();
        elastic.drag(0.0, -120.0, TRAVEL, 100.0);
        assert_eq!(elastic.drag(0.0, 0.0, TRAVEL, 12.0), 0.0);
        assert!((-12.0..0.0).contains(&elastic.offset()));
        assert_eq!(elastic.drag(0.0, 5.0, TRAVEL, 0.0), 5.0);
        assert_eq!(elastic.offset(), 0.0);
    }
}
