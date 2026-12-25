//! The fling curve of Android's `OverScroller`, in points.

const INFLECTION: f64 = 0.35;
const DECELERATION_RATE: f64 = 2.358_201_815_425_945;
const RESISTANCE: f64 = 9.80665 * 39.37 * 160.0 * 0.84 * 0.015;
const SAMPLES: usize = 100;
const DISTANCE: [f64; SAMPLES + 1] = distance_samples();

#[derive(Clone, Debug)]
pub(super) struct Fling {
    duration: f64,
    distance: f64,
    elapsed: f64,
    traveled: f64,
}

impl Fling {
    pub(super) fn new(velocity: f32, speed: f32) -> Option<Self> {
        if !(velocity.is_finite() && speed.is_finite()) || velocity == 0.0 {
            return None;
        }

        let (velocity, speed) = (f64::from(velocity), f64::from(speed));
        let duration = (INFLECTION * speed / RESISTANCE).powf(1.0 / (DECELERATION_RATE - 1.0));
        let distance = INFLECTION * velocity * duration;
        if distance.abs() > f64::from(f32::MAX) {
            return None;
        }

        Some(Self {
            duration,
            distance,
            elapsed: 0.0,
            traveled: 0.0,
        })
    }

    pub(super) fn advance(&mut self, dt: f32) -> (f32, f32, bool) {
        if dt.is_finite() && dt > 0.0 {
            self.elapsed = (self.elapsed + f64::from(dt)).min(self.duration);
        }
        let running = self.elapsed < self.duration;
        let (traveled, velocity) = if running {
            let sample = self.elapsed / self.duration * SAMPLES as f64;
            let index = (sample as usize).min(SAMPLES - 1);
            let start = DISTANCE[index];
            let slope = DISTANCE[index + 1] - start;
            let fraction = start + (sample - index as f64) * slope;
            let velocity = slope * SAMPLES as f64 * self.distance / self.duration;
            (fraction * self.distance, velocity)
        } else {
            (self.distance, 0.0)
        };
        let delta = traveled - self.traveled;
        self.traveled = traveled;
        (delta as f32, velocity as f32, running)
    }
}

const fn cubic(t: f64, first: f64, second: f64) -> f64 {
    let u = 1.0 - t;
    t * t * t + 3.0 * t * u * (u * first + t * second)
}

const fn distance_samples() -> [f64; SAMPLES + 1] {
    let mut samples = [0.0; SAMPLES + 1];
    samples[SAMPLES] = 1.0;
    let mut index = 1;
    while index < SAMPLES {
        let time = index as f64 / SAMPLES as f64;
        let (mut low, mut high) = (0.0, 1.0);
        let mut iteration = 0;
        while iteration < 32 {
            let t = (low + high) * 0.5;
            if cubic(t, INFLECTION * 0.5, INFLECTION) < time {
                low = t;
            } else {
                high = t;
            }
            iteration += 1;
        }
        samples[index] = cubic((low + high) * 0.5, 0.5, 1.0);
        index += 1;
    }
    samples
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thousand_point_fling_runs_for_the_expected_duration() {
        let fling = Fling::new(1000.0, 1000.0).expect("finite fling");
        assert!((fling.duration - 0.55518).abs() < 1e-5);
        assert!((fling.distance - 194.314).abs() < 1e-3);
    }

    #[test]
    fn a_dropped_frame_reaches_the_same_position_as_small_steps() {
        let mut single = Fling::new(2200.0, 2200.0).expect("finite fling");
        let (direct, velocity, running) = single.advance(0.25);
        let mut stepped = Fling::new(2200.0, 2200.0).expect("finite fling");
        let traveled: f32 = (0..16)
            .map(|_| {
                let (delta, _, moving) = stepped.advance(1.0 / 64.0);
                assert!(moving);
                delta
            })
            .sum();
        assert!(running);
        assert!(velocity < 2200.0 && velocity > 0.0);
        assert!((traveled - direct).abs() < 1e-3);
    }

    #[test]
    fn a_fling_both_ways_goes_on_in_its_direction() {
        let [across, down] = [600.0_f32, 800.0].map(|part| Fling::new(part, 1000.0));
        let (mut across, mut down) = (across.expect("a fling"), down.expect("a fling"));
        assert_eq!(across.duration, down.duration);
        assert!((across.distance.hypot(down.distance) - 194.314).abs() < 1e-3);
        for _ in 0..40 {
            let [(x, ..), (y, ..)] = [&mut across, &mut down].map(|part| part.advance(1.0 / 60.0));
            assert!((x * 4.0 - y * 3.0).abs() < 1e-3, "{x} {y}");
        }
    }

    #[test]
    fn a_negative_fling_has_the_mirrored_trajectory_and_stops_at_its_target() {
        let mut forward = Fling::new(1000.0, 1000.0).expect("finite fling");
        let mut backward = Fling::new(-1000.0, 1000.0).expect("finite reverse fling");
        let (delta, velocity, running) = forward.advance(0.2);
        assert_eq!(backward.advance(0.2), (-delta, -velocity, running));
        let (last, speed, running) = backward.advance(1.0);
        assert!(!running);
        assert_eq!(speed, 0.0);
        assert!((last - delta + 194.314).abs() < 1e-3);
        assert_eq!(backward.advance(1.0), (0.0, 0.0, false));
    }
}
