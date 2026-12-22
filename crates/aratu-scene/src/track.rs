//! Where layers are drawn, and the paths they go through without being told each frame.

use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::{Rect, Transform};

/// Where a layer is drawn: its offset and what is done to it then, and the clip that stays put.
/// By its stretch, every box and picture in it is so much wider and taller than it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub offset: [f32; 2],
    pub stretch: [f32; 2],
    pub transform: Transform,
    pub opacity: f32,
    pub clip: Option<Rect>,
}

impl Default for Placement {
    fn default() -> Self {
        Self {
            offset: [0.0, 0.0],
            stretch: [0.0, 0.0],
            transform: Transform::IDENTITY,
            opacity: 1.0,
            clip: None,
        }
    }
}

impl Placement {
    /// The placement a part `by` of the way to `next`.
    fn toward(&self, next: &Self, by: f32) -> Self {
        let mix = |from: f32, to: f32| from + (to - from) * by;
        let point = |from: [f32; 2], to: [f32; 2]| [mix(from[0], to[0]), mix(from[1], to[1])];
        let (from, to) = (self.transform.matrix, next.transform.matrix);
        Self {
            offset: point(self.offset, next.offset),
            stretch: point(self.stretch, next.stretch),
            transform: Transform {
                matrix: [0, 1, 2, 3].map(|at| mix(from[at], to[at])),
                translate: point(self.transform.translate, next.transform.translate),
            },
            opacity: mix(self.opacity, next.opacity),
            clip: match (self.clip, next.clip) {
                (Some(from), Some(to)) => Some(Rect::new(
                    mix(from.x, to.x),
                    mix(from.y, to.y),
                    mix(from.w, to.w),
                    mix(from.h, to.h),
                )),
                _ => self.clip,
            },
        }
    }
}

/// Placements a layer goes through by itself, a step apart, from an instant on.
#[derive(Clone, Debug)]
pub struct Track {
    start: Instant,
    step: Duration,
    places: Arc<[Placement]>,
}

impl Track {
    /// Whether both are the same track, not only through the same places.
    pub fn is(&self, other: &Self) -> bool {
        let timed = (self.start, self.step) == (other.start, other.step);
        timed && Arc::ptr_eq(&self.places, &other.places)
    }

    /// A track needs a step longer than nothing and somewhere to be.
    pub fn new(start: Instant, step: Duration, places: impl Into<Arc<[Placement]>>) -> Self {
        let places = places.into();
        assert!(!step.is_zero() && !places.is_empty(), "a track goes places");
        Self {
            start,
            step,
            places,
        }
    }

    pub fn start(&self) -> Instant {
        self.start
    }

    pub fn step(&self) -> Duration {
        self.step
    }

    pub fn places(&self) -> &[Placement] {
        &self.places
    }

    /// The placement the layer is at or past at an instant, and all it still goes to.
    pub(crate) fn places_from(&self, now: Instant) -> &[Placement] {
        let gone = now.saturating_duration_since(self.start).as_secs_f64();
        let steps = (gone / self.step.as_secs_f64()) as usize;
        &self.places[steps.min(self.places.len() - 1)..]
    }

    pub fn last(&self) -> Placement {
        self.places[self.places.len() - 1]
    }

    /// When the last placement is reached.
    pub fn end(&self) -> Instant {
        self.start + self.step * (self.places.len() as u32 - 1)
    }

    /// Where the layer is at an instant, between the two placements around it.
    pub fn at(&self, now: Instant) -> Placement {
        let gone = now.saturating_duration_since(self.start).as_secs_f64();
        let steps = gone / self.step.as_secs_f64();
        let before = steps as usize;
        match (self.places.get(before), self.places.get(before + 1)) {
            (Some(from), Some(to)) => from.toward(to, steps.fract() as f32),
            _ => self.last(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STEP: Duration = Duration::from_millis(10);

    fn at(x: f32, opacity: f32) -> Placement {
        Placement {
            offset: [x, 0.0],
            stretch: [0.0, 2.0 * x],
            opacity,
            clip: Some(Rect::new(x, 0.0, 10.0, 10.0)),
            ..Placement::default()
        }
    }

    #[test]
    fn a_track_passes_between_its_placements_and_stays_at_the_last() {
        let start = Instant::now();
        let track = Track::new(
            start,
            STEP,
            vec![at(0.0, 0.0), at(10.0, 0.5), at(30.0, 1.0)],
        );

        assert_eq!(track.end(), start + 2 * STEP);
        assert_eq!(track.at(start), at(0.0, 0.0));
        let between = track.at(start + STEP * 3 / 2);
        assert!((between.offset[0] - 20.0).abs() < 0.001, "{between:?}");
        assert!((between.stretch[1] - 40.0).abs() < 0.001, "{between:?}");
        assert!((between.opacity - 0.75).abs() < 0.001, "{between:?}");
        assert!((between.clip.unwrap().x - 20.0).abs() < 0.001);
        assert_eq!(track.at(start + STEP * 9), at(30.0, 1.0));
    }

    #[test]
    fn a_track_that_has_not_started_is_at_its_first_placement() {
        let start = Instant::now() + Duration::from_secs(5);
        let track = Track::new(start, STEP, vec![at(3.0, 1.0), at(9.0, 1.0)]);
        assert_eq!(track.at(Instant::now()), at(3.0, 1.0));
    }
}
