//! A soft keyboard dragged by the finger that scrolls the content above it. Lengths are in pixels.

use std::time::{Duration, Instant};

use crate::Pointer;

const VELOCITY_WINDOW: Duration = Duration::from_millis(100);
const CURVE_POINTS: u16 = 65;

#[derive(Debug)]
pub(crate) struct KeyboardDrag {
    pub(crate) pointer: Pointer,
    whole: i32,
    top: f32,
    trail: Vec<(Instant, f32)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Release {
    pub(crate) is_shown: bool,
    pub(crate) speed: f32,
}

impl KeyboardDrag {
    pub(crate) fn new(pointer: Pointer, whole: i32, top: f32) -> Self {
        Self {
            pointer,
            whole,
            top,
            trail: Vec::new(),
        }
    }

    pub(crate) fn follow(&mut self, y: f32, now: Instant) {
        let is_recent =
            |(at, _): &(Instant, f32)| now.saturating_duration_since(*at) <= VELOCITY_WINDOW;
        self.trail.retain(is_recent);
        self.trail.push((now, y));
    }

    pub(crate) fn height(&self) -> i32 {
        let below = self.trail.last().map_or(0.0, |(_, y)| y - self.top);
        (self.whole - below.round() as i32).clamp(0, self.whole)
    }

    fn speed(&self, now: Instant) -> f32 {
        let is_recent =
            |(at, _): &&(Instant, f32)| now.saturating_duration_since(*at) <= VELOCITY_WINDOW;
        let first = self.trail.iter().find(is_recent);
        let (Some((then, from)), Some((last, to))) = (first, self.trail.last()) else {
            return 0.0;
        };
        let seconds = last.saturating_duration_since(*then).as_secs_f32();
        if seconds > 0.0 {
            (to - from) / seconds
        } else {
            0.0
        }
    }

    pub(crate) fn release(&self, now: Instant, slow: f32) -> Release {
        let height = self.height();
        if height == self.whole {
            return Release {
                is_shown: true,
                speed: 0.0,
            };
        }
        let down = self.speed(now);
        let is_shown = if down.abs() > slow {
            down < 0.0
        } else {
            height * 2 > self.whole
        };
        let speed = if is_shown { -down } else { down };
        Release {
            is_shown,
            speed: speed.max(0.0),
        }
    }
}

// A cubic that starts at the speed and ends with none, in at most the longest time.
pub(crate) fn slow_down(distance: i32, speed: f32, longest: Duration) -> (Duration, Vec<f32>) {
    let distance = distance.unsigned_abs() as f32;
    let shortest = 3.0 * distance / speed;
    let duration = longest.min(Duration::from_secs_f32(shortest));
    let slope = speed * duration.as_secs_f32() / distance;
    let point = |at: u16| {
        let part = f32::from(at) / f32::from(CURVE_POINTS - 1);
        let (square, cube) = (part * part, part * part * part);
        slope * (cube - 2.0 * square + part) + 3.0 * square - 2.0 * cube
    };
    (duration, (0..CURVE_POINTS).map(point).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keyboard_animation::KeyboardAnimation;

    const FINGER: Pointer = Pointer::Touch(0);

    fn dragged(steps: &[(u64, f32)]) -> (KeyboardDrag, Instant) {
        let began = Instant::now();
        let mut drag = KeyboardDrag::new(FINGER, 800, 1_000.0);
        for (millis, y) in steps {
            drag.follow(*y, began + Duration::from_millis(*millis));
        }
        let last = steps.last().map_or(0, |(millis, _)| *millis);
        (drag, began + Duration::from_millis(last))
    }

    #[test]
    fn the_keyboard_is_under_the_finger_between_its_ends() {
        let height = |y| dragged(&[(0, 400.0), (8, y)]).0.height();
        assert_eq!(height(900.0), 800, "the finger is still above it");
        assert_eq!(height(1_000.0), 800);
        assert_eq!(height(1_300.4), 500);
        assert_eq!(height(1_900.0), 0);
        let untouched = dragged(&[]).0;
        assert_eq!((untouched.pointer, untouched.height()), (FINGER, 800));
    }

    #[test]
    fn it_goes_the_way_the_finger_was_going() {
        let release = |steps: &[(u64, f32)]| {
            let (drag, now) = dragged(steps);
            drag.release(now, 100.0)
        };
        let down = release(&[(0, 1_000.0), (10, 1_050.0), (20, 1_100.0)]);
        assert_eq!((down.is_shown, down.speed.round()), (false, 5_000.0));
        let up = release(&[(0, 1_700.0), (10, 1_690.0), (20, 1_680.0)]);
        assert_eq!((up.is_shown, up.speed.round()), (true, 1_000.0));
        assert!(release(&[(0, 1_300.0), (900, 1_300.5)]).is_shown);
        assert!(!release(&[(0, 1_500.0), (900, 1_500.5)]).is_shown);
        let above = release(&[(0, 100.0), (10, 900.0)]);
        assert!(above.is_shown, "a fling that never reached it");
    }

    #[test]
    fn a_finger_that_stopped_before_it_left_threw_nothing() {
        let (drag, last) = dragged(&[(0, 1_000.0), (10, 1_100.0), (20, 1_200.0)]);
        let later = last + Duration::from_millis(300);
        let release = drag.release(later, 100.0);
        assert_eq!((release.is_shown, release.speed), (true, 0.0));
    }

    #[test]
    fn a_thrown_keyboard_goes_on_at_the_speed_of_the_finger_and_stops() {
        let longest = Duration::from_millis(285);
        for (distance, speed) in [(-600, 4_000.0), (600, 900.0), (-40, 9_000.0)] {
            let (duration, curve) = slow_down(distance, speed, longest);
            assert!(duration <= longest && !duration.is_zero());
            assert_eq!((curve[0], *curve.last().expect("points")), (0.0, 1.0));
            let steps: Vec<f32> = curve.windows(2).map(|pair| pair[1] - pair[0]).collect();
            assert!(steps.iter().all(|step| *step >= 0.0), "it never turns");
            let step = duration.as_secs_f32() / steps.len() as f32;
            let first = steps[0] * distance.unsigned_abs() as f32 / step;
            assert!((first / speed - 1.0).abs() < 0.1, "{first} of {speed}");
            assert!(steps[steps.len() - 1] < 0.002);
        }
    }

    #[test]
    fn one_that_is_already_there_takes_no_time() {
        let began = Instant::now();
        let slide = KeyboardAnimation {
            from: 0,
            to: 0,
            min_inset: 60,
            start: began,
            duration: Duration::ZERO,
            curve: Vec::new(),
            is_driven: true,
        };
        assert!(slide.is_over(began));
        assert_eq!((slide.progress(began), slide.inset_at(began)), (1.0, 60));
    }
}
