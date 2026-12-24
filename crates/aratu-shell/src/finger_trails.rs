//! The points that fingers go through, kept from when they come until a frame begins.
//!
//! The system samples a finger at a rate of its own. One that moves something is placed where it was
//! at a moment that a frame chooses, between two samples or a little past the last one, so that what
//! it moves goes evenly. One that is followed closely gives all of its points.

use std::time::{Duration, Instant};

use crate::{Pointer, TracePoint};

const SHORTEST_STEP: Duration = Duration::from_millis(2);
const LONGEST_STEP: Duration = Duration::from_millis(20);

#[derive(Debug)]
struct Trail {
    pointer: Pointer,
    is_followed_closely: bool,
    points: Vec<TracePoint>,
    given: TracePoint,
}

impl Trail {
    fn new(pointer: Pointer, from: TracePoint) -> Self {
        Self {
            pointer,
            is_followed_closely: false,
            points: vec![from],
            given: from,
        }
    }

    fn place_at(&mut self, time: Instant) -> TracePoint {
        let time = time.max(self.given.time);
        let passed = self.points.partition_point(|point| point.time <= time);
        self.points.drain(..passed.saturating_sub(2));
        let (passed, coming) = self.points.split_at(passed.min(2));
        let at = match (passed, coming.first()) {
            ([.., last], Some(next)) => between(*last, *next, time),
            ([before, last], None) => past(*before, *last, time),
            ([.., last], None) => last.at,
            ([], _) => self.given.at,
        };
        TracePoint { at, time }
    }

    fn is_behind(&self) -> bool {
        let last = self.points.last();
        last.is_some_and(|last| last.at != self.given.at)
    }
}

fn between(from: TracePoint, to: TracePoint, time: Instant) -> [f32; 2] {
    let step = to.time - from.time;
    let part = (time - from.time).as_secs_f32() / step.as_secs_f32();
    along(from.at, to.at, part)
}

fn past(before: TracePoint, last: TracePoint, time: Instant) -> [f32; 2] {
    let (step, since) = (last.time - before.time, time - last.time);
    if !(SHORTEST_STEP..=LONGEST_STEP).contains(&step) || since > LONGEST_STEP {
        return last.at;
    }
    let part = 1.0 + since.min(step).as_secs_f32() / step.as_secs_f32();
    along(before.at, last.at, part)
}

fn along(from: [f32; 2], to: [f32; 2], part: f32) -> [f32; 2] {
    [0, 1].map(|side| from[side] + (to[side] - from[side]) * part)
}

#[derive(Debug, Default)]
pub(crate) struct FingerTrails {
    trails: Vec<Trail>,
    spare: Vec<TracePoint>,
}

impl FingerTrails {
    pub(crate) fn begin(&mut self, pointer: Pointer, from: TracePoint) {
        self.trails.retain(|trail| trail.pointer != pointer);
        self.trails.push(Trail::new(pointer, from));
    }

    pub(crate) fn follow_closely(&mut self, pointer: Pointer) {
        if let Some(trail) = self.trail_of(pointer) {
            trail.is_followed_closely = true;
            trail.points.clear();
        }
    }

    pub(crate) fn add(&mut self, pointer: Pointer, point: TracePoint) {
        match self.trail_of(pointer) {
            Some(trail) => trail.points.push(point),
            None => self.trails.push(Trail::new(pointer, point)),
        }
    }

    fn trail_of(&mut self, pointer: Pointer) -> Option<&mut Trail> {
        let mut trails = self.trails.iter_mut();
        trails.find(|trail| trail.pointer == pointer)
    }

    pub(crate) fn is_any_followed_closely(&self) -> bool {
        self.trails.iter().any(|trail| trail.is_followed_closely)
    }

    pub(crate) fn is_behind(&self) -> bool {
        self.trails.iter().any(Trail::is_behind)
    }

    pub(crate) fn next_move(&mut self, time: Instant) -> Option<(Pointer, TracePoint)> {
        let mut trails = self.trails.iter_mut();
        trails.find_map(|trail| {
            if trail.is_followed_closely {
                return None;
            }
            let place = trail.place_at(time);
            let before = std::mem::replace(&mut trail.given, place);
            (place.at != before.at).then_some((trail.pointer, place))
        })
    }

    pub(crate) fn next_path(&mut self) -> Option<(Pointer, Vec<TracePoint>)> {
        let mut trails = self.trails.iter_mut();
        let trail = trails.find(|trail| trail.is_followed_closely && !trail.points.is_empty())?;
        let path = std::mem::replace(&mut trail.points, std::mem::take(&mut self.spare));
        trail.given = *path.last()?;
        Some((trail.pointer, path))
    }

    pub(crate) fn recycle(&mut self, mut path: Vec<TracePoint>) {
        path.clear();
        self.spare = path;
    }

    pub(crate) fn lift(&mut self, pointer: Pointer) -> Option<TracePoint> {
        let mut trails = self.trails.iter();
        let index = trails.position(|trail| trail.pointer == pointer)?;
        let trail = self.trails.swap_remove(index);
        let last = trail.points.last().filter(|_| trail.is_behind())?;
        Some(TracePoint {
            at: last.at,
            time: last.time.max(trail.given.time),
        })
    }

    pub(crate) fn clear(&mut self) {
        self.trails.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FINGER: Pointer = Pointer::Touch(0);
    const REFRESH: Duration = Duration::from_micros(8_333);
    const SPEED: f32 = 2.0;

    fn millis(millis: f32) -> Duration {
        Duration::from_secs_f32(millis / 1000.0)
    }

    struct Touch {
        start: Instant,
        trails: FingerTrails,
    }

    impl Touch {
        fn new() -> Self {
            let start = Instant::now() + Duration::from_secs(1);
            let mut touch = Self {
                start,
                trails: FingerTrails::default(),
            };
            touch.trails.begin(FINGER, touch.point(0.0, 0.0));
            touch
        }

        fn point(&self, after: f32, x: f32) -> TracePoint {
            TracePoint {
                at: [x, 0.0],
                time: self.start + millis(after),
            }
        }

        fn moves(&mut self, after: f32, x: f32) {
            let point = self.point(after, x);
            self.trails.add(FINGER, point);
        }

        fn place(&mut self, refresh: f32) -> Option<f32> {
            self.place_at(refresh - 5.0)
        }

        fn place_at(&mut self, time: f32) -> Option<f32> {
            let (_, place) = self.trails.next_move(self.start + millis(time))?;
            Some((place.at[0] * 1000.0).round() / 1000.0)
        }
    }

    fn steps_of_an_even_finger(
        between_samples: f32,
        heard_after: f32,
        placed_before_frame: f32,
    ) -> Vec<f32> {
        let mut touch = Touch::new();
        let mut places = Vec::new();
        let mut sample = 1;
        for refresh in 1..60 {
            let refresh = refresh as f32 * REFRESH.as_secs_f32() * 1000.0;
            while sample as f32 * between_samples + heard_after <= refresh {
                let time = sample as f32 * between_samples;
                touch.moves(time, time * SPEED);
                sample += 1;
            }
            places.push(touch.place_at(refresh - placed_before_frame));
        }
        let places: Vec<f32> = places.into_iter().skip(6).map(Option::unwrap).collect();
        places.windows(2).map(|two| two[1] - two[0]).collect()
    }

    #[test]
    fn a_finger_that_goes_evenly_is_placed_evenly_whatever_the_rate_of_its_samples() {
        let each = REFRESH.as_secs_f32() * 1000.0 * SPEED;
        for between_samples in [4.17, 5.5, 8.33, 9.1, 11.1, 16.67] {
            for (heard_after, before) in [(0.3, 5.0), (1.0, 5.0), (2.0, 5.0), (1.0, 3.0)] {
                for step in steps_of_an_even_finger(between_samples, heard_after, before) {
                    let is_even = (step - each).abs() < each / 20.0;
                    assert!(is_even, "{step} at every {between_samples} ms");
                }
            }
        }
    }

    #[test]
    fn a_finger_is_placed_between_two_samples() {
        let mut touch = Touch::new();
        touch.moves(8.0, 16.0);
        touch.moves(12.0, 32.0);
        assert_eq!(touch.place(15.0), Some(24.0));
        assert_eq!(touch.place(15.0), None);
    }

    #[test]
    fn a_finger_goes_on_a_little_past_its_last_sample_and_comes_back_if_it_stopped() {
        let mut touch = Touch::new();
        touch.moves(8.0, 16.0);
        assert_eq!(touch.place(15.0), Some(20.0));
        assert_eq!(touch.place(23.0), Some(32.0));
        assert_eq!(touch.place(31.0), None);
        assert!(touch.trails.is_behind());
        assert_eq!(touch.place(39.0), Some(16.0));
        assert!(!touch.trails.is_behind());
    }

    #[test]
    fn a_finger_does_not_go_back_in_time() {
        let mut touch = Touch::new();
        touch.moves(8.0, 16.0);
        touch.moves(16.0, 32.0);
        assert_eq!(touch.place(20.0), Some(30.0));
        assert_eq!(touch.place(14.0), None);
    }

    #[test]
    fn a_sample_after_a_rest_says_nothing_of_the_speed() {
        let mut touch = Touch::new();
        touch.moves(300.0, 40.0);
        assert_eq!(touch.place(307.0), Some(40.0));
    }

    #[test]
    fn lifting_a_finger_gives_its_last_point() {
        let mut touch = Touch::new();
        touch.moves(8.0, 16.0);
        assert_eq!(touch.place(15.0), Some(20.0));
        let last = touch.trails.lift(FINGER).unwrap();
        assert_eq!(last.at, [16.0, 0.0]);
        assert_eq!(last.time, touch.start + millis(10.0));
        assert_eq!(touch.trails.lift(FINGER), None);
    }

    #[test]
    fn a_finger_that_is_followed_closely_gives_each_point_once() {
        let mut touch = Touch::new();
        assert!(!touch.trails.is_any_followed_closely());
        touch.trails.follow_closely(FINGER);
        assert!(touch.trails.is_any_followed_closely());
        assert!(!touch.trails.is_behind());
        touch.moves(4.0, 8.0);
        touch.moves(8.0, 16.0);
        assert!(touch.trails.is_behind());
        assert_eq!(touch.place(20.0), None);
        let (finger, path) = touch.trails.next_path().expect("a path");
        let places: Vec<f32> = path.iter().map(|point| point.at[0]).collect();
        assert_eq!((finger, &places[..]), (FINGER, &[8.0, 16.0][..]));
        touch.trails.recycle(path);
        assert_eq!(touch.trails.next_path(), None);
        assert!(!touch.trails.is_behind());
    }

    #[test]
    fn fingers_do_not_mix() {
        let mut touch = Touch::new();
        let other = Pointer::Touch(1);
        touch.trails.begin(other, touch.point(4.0, 100.0));
        touch.moves(8.0, 16.0);
        touch.trails.add(other, touch.point(12.0, 90.0));
        let time = touch.start + millis(8.0);
        assert_eq!(
            touch.trails.next_move(time),
            Some((FINGER, touch.point(8.0, 16.0)))
        );
        assert_eq!(
            touch.trails.next_move(time),
            Some((other, touch.point(8.0, 95.0)))
        );
        assert_eq!(touch.trails.next_move(time), None);
        touch.moves(16.0, 24.0);
        touch.trails.clear();
        assert!(!touch.trails.is_behind());
        assert_eq!(touch.trails.lift(FINGER), None);
    }
}
