//! Animations that a backend plays without the app.

use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::{Clip, Rect, ShapeTracks, Transform, shapes};

/// Where and how a layer is drawn. The clip does not move with the offset, and `stretch` enlarges
/// every quad and picture in the layer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub offset: [f32; 2],
    pub stretch: [f32; 2],
    pub transform: Transform,
    pub opacity: f32,
    pub clip: Option<Clip>,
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
    /// Returns the box of the clip, without its corners.
    pub fn clip_rect(&self) -> Option<Rect> {
        self.clip.map(|clip| clip.rect)
    }

    /// Returns whether the clip has a corner that is round.
    pub fn has_round_clip(&self) -> bool {
        self.clip.is_some_and(|clip| clip.is_round())
    }

    /// Returns the bounds of what is seen of a box; `None` when nothing is.
    pub fn visible_bounds(&self, rect: Rect) -> Option<Rect> {
        let ([dx, dy], [wider, taller]) = (self.offset, self.stretch);
        let there = Rect::new(rect.x + dx, rect.y + dy, rect.w + wider, rect.h + taller);
        let there = self.transform.bounds(there);
        let seen = there.intersection(self.clip_rect().unwrap_or(there));
        seen.filter(|_| self.opacity > 0.0)
    }

    fn lerp(&self, next: &Self, by: f32) -> Self {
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
                (Some(from), Some(to)) => Some(from.between(&to, by)),
                _ => self.clip,
            },
        }
    }
}

/// The placements of a layer at regular intervals, starting at an instant.
#[derive(Clone, Debug)]
pub struct Track {
    start: Instant,
    step: Duration,
    places: Arc<[Placement]>,
    repeats: bool,
    cuts: Option<Arc<[u32]>>,
    shapes: Option<Arc<ShapeTracks>>,
}

impl Track {
    /// Returns whether both are the same track, and not just equal ones.
    pub fn is_same(&self, other: &Self) -> bool {
        let timed = |track: &Self| (track.start, track.step, track.repeats);
        timed(self) == timed(other) && Arc::ptr_eq(&self.places, &other.places)
    }

    /// Creates a track; panics when `step` is zero or `places` is empty.
    pub fn new(start: Instant, step: Duration, places: impl Into<Arc<[Placement]>>) -> Self {
        let places = places.into();
        assert!(!step.is_zero() && !places.is_empty(), "a track goes places");
        Self {
            start,
            step,
            places,
            repeats: false,
            cuts: None,
            shapes: None,
        }
    }

    /// Has it stay at each of these placements until it is at the one after it, and not pass between the
    /// two. They come by their places among all, in order.
    #[must_use]
    pub fn cut_after(mut self, places: impl Into<Arc<[u32]>>) -> Self {
        self.cuts = Some(places.into()).filter(|cuts| !cuts.is_empty());
        self
    }

    /// Shows shapes in the place of the pictures of the layer while it plays, each with a step for every
    /// placement. Only for a backend that draws them, as `aratu_shell::draws_shapes` says.
    #[must_use]
    pub fn with_shapes(mut self, shapes: ShapeTracks) -> Self {
        shapes::note_some();
        self.shapes = Some(Arc::new(shapes));
        self
    }

    pub fn shapes(&self) -> Option<&ShapeTracks> {
        self.shapes.as_deref().filter(|_| shapes::are_any())
    }

    pub fn cuts(&self) -> &[u32] {
        self.cuts.as_deref().unwrap_or_default()
    }

    /// Creates a track that never ends: whenever it is at the last of its placements, it is at the first
    /// one again. The two differ where a loop jumps back.
    pub fn repeating(start: Instant, step: Duration, places: impl Into<Arc<[Placement]>>) -> Self {
        let turn = Self::new(start, step, places);
        assert!(turn.places.len() > 1, "a turn has a start and an end");
        Self {
            repeats: true,
            ..turn
        }
    }

    pub fn repeats(&self) -> bool {
        self.repeats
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

    fn steps_until(&self, now: Instant) -> f64 {
        let gone = now.saturating_duration_since(self.start).as_secs_f64();
        let steps = gone / self.step.as_secs_f64();
        if self.repeats {
            steps % (self.places.len() - 1) as f64
        } else {
            steps
        }
    }

    pub(crate) fn placements_from(&self, now: Instant) -> &[Placement] {
        if self.repeats {
            return &self.places;
        }
        let steps = self.steps_until(now) as usize;
        &self.places[steps.min(self.places.len() - 1)..]
    }

    pub fn last(&self) -> Placement {
        self.places[self.places.len() - 1]
    }

    /// Returns how long it takes to go through the placements once.
    pub fn duration(&self) -> Duration {
        self.step * (self.places.len() as u32 - 1)
    }

    /// Returns whether it is at the last of its placements and stays there.
    pub fn is_over(&self, now: Instant) -> bool {
        !self.repeats && now >= self.start + self.duration()
    }

    /// Returns the placement at a given time, interpolated between the two closest ones if it is not cut
    /// there.
    pub fn at(&self, now: Instant) -> Placement {
        let steps = self.steps_until(now);
        let before = steps as usize;
        let is_cut = || self.cuts().binary_search(&(before as u32)).is_ok();
        match (self.places.get(before), self.places.get(before + 1)) {
            (Some(from), Some(_)) if is_cut() => *from,
            (Some(from), Some(to)) => from.lerp(to, steps.fract() as f32),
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
            clip: Some(Rect::new(x, 0.0, 10.0, 10.0).into()),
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

        assert_eq!(track.duration(), 2 * STEP);
        assert_eq!(
            [1, 2].map(|step| track.is_over(start + step * STEP)),
            [false, true]
        );
        assert_eq!(track.at(start), at(0.0, 0.0));
        let between = track.at(start + STEP * 3 / 2);
        assert!((between.offset[0] - 20.0).abs() < 0.001, "{between:?}");
        assert!((between.stretch[1] - 40.0).abs() < 0.001, "{between:?}");
        assert!((between.opacity - 0.75).abs() < 0.001, "{between:?}");
        assert!((between.clip.unwrap().rect.x - 20.0).abs() < 0.001);
        assert_eq!(track.at(start + STEP * 9), at(30.0, 1.0));
    }

    #[test]
    fn a_track_that_repeats_starts_again_where_it_began() {
        let start = Instant::now();
        let turn = vec![at(0.0, 1.0), at(10.0, 1.0), at(30.0, 1.0), at(0.0, 1.0)];
        let track = Track::repeating(start, STEP, turn);
        for turns in [0, 1, 500] {
            let x_at = |steps: f64| {
                let gone = STEP.mul_f64(f64::from(3 * turns) + steps);
                track.at(start + gone).offset[0]
            };
            for (steps, x) in [(0.0, 0.0), (1.0, 10.0), (1.5, 20.0), (2.5, 15.0)] {
                assert!(
                    (x_at(steps) - x).abs() < 0.01,
                    "{turns} and {steps}: {}",
                    x_at(steps)
                );
            }
        }
        let later = start + 1_000 * STEP;
        assert!(!track.is_over(later));
        assert_eq!(
            track.placements_from(later).len(),
            4,
            "it goes to all of them"
        );
    }

    #[test]
    fn a_track_does_not_pass_between_two_placements_that_are_cut() {
        let start = Instant::now();
        let places = vec![at(0.0, 1.0), at(10.0, 1.0), at(90.0, 1.0), at(100.0, 1.0)];
        let track = Track::new(start, STEP, places).cut_after([1]);
        let x_at = |steps: f64| track.at(start + STEP.mul_f64(steps)).offset[0];
        for (steps, x) in [
            (0.5, 5.0),
            (1.0, 10.0),
            (1.99, 10.0),
            (2.01, 90.1),
            (2.5, 95.0),
        ] {
            assert!((x_at(steps) - x).abs() < 0.01, "{steps}: {}", x_at(steps));
        }
    }

    #[test]
    fn a_track_that_has_not_started_is_at_its_first_placement() {
        let start = Instant::now() + Duration::from_secs(5);
        let track = Track::new(start, STEP, vec![at(3.0, 1.0), at(9.0, 1.0)]);
        assert_eq!(track.at(Instant::now()), at(3.0, 1.0));
    }
}
