//! A damped spring in closed form.

use std::f64::consts::TAU;

/// A spring, given by its frequency and its damping ratio, which are 3 Hz and 0.8 by default. Below a
/// ratio of 1 it overshoots.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spring {
    omega: f64,
    ratio: f64,
}

impl Default for Spring {
    fn default() -> Self {
        Self::new(3.0, 0.8)
    }
}

impl Spring {
    /// Creates a spring from its frequency in hertz and its damping ratio, both positive and
    /// finite.
    pub const fn new(frequency_hz: f32, damping_ratio: f32) -> Self {
        assert!(
            frequency_hz.is_finite() && frequency_hz > 0.0,
            "frequency must be finite and positive"
        );
        assert!(
            damping_ratio.is_finite() && damping_ratio > 0.0,
            "damping must be finite and positive"
        );
        Self {
            omega: TAU * frequency_hz as f64,
            ratio: damping_ratio as f64,
        }
    }

    pub(crate) fn without_bounce(self) -> Self {
        Self {
            ratio: self.ratio.max(1.0),
            ..self
        }
    }

    pub(crate) fn sample(self, x: f64, v: f64, time: f64) -> (f64, f64) {
        self.response(time).from(x, v)
    }

    pub(crate) fn response(self, time: f64) -> Response {
        let decay = self.ratio * self.omega;
        let (cosine, sine) = if self.ratio < 1.0 {
            let rate = self.omega * (1.0 - self.ratio * self.ratio).sqrt();
            let envelope = (-decay * time).exp();
            let (sin, cos) = (rate * time).sin_cos();
            (envelope * cos, envelope * sin / rate)
        } else if self.ratio > 1.0 {
            let rate = self.omega * (self.ratio * self.ratio - 1.0).sqrt();
            let fast = decay + rate;
            let slow = self.omega * self.omega / fast;
            let a = (-slow * time).exp();
            let b = (-fast * time).exp();
            ((a + b) * 0.5, (a - b) / (2.0 * rate))
        } else {
            let envelope = (-decay * time).exp();
            (envelope, time * envelope)
        };
        Response {
            cosine,
            sine,
            decay,
            pull: self.omega * self.omega,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Response {
    cosine: f64,
    sine: f64,
    decay: f64,
    pull: f64,
}

impl Response {
    pub(crate) fn from(self, x: f64, v: f64) -> (f64, f64) {
        (
            x * self.cosine + (v + self.decay * x) * self.sine,
            v * self.cosine - (self.decay * v + self.pull * x) * self.sine,
        )
    }
}

#[derive(Default)]
pub(crate) struct Responses {
    known: [Option<(Spring, f64, Response)>; 4],
    next: usize,
}

impl Responses {
    pub(crate) fn of(&mut self, model: Spring, time: f64) -> Response {
        let mut known = self.known.iter().flatten();
        if let Some((.., response)) = known.find(|known| (known.0, known.1) == (model, time)) {
            return *response;
        }
        let response = model.response(time);
        self.known[self.next] = Some((model, time, response));
        self.next = (self.next + 1) % self.known.len();
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dropped_frame_has_the_same_endpoint_as_small_steps() {
        for damping in [0.4, 1.0, 1.5] {
            let motion = Spring::new(2.0, damping);
            let (mut x, mut v) = (12.0, -7.0);
            let expected = motion.sample(x, v, 0.25);
            for _ in 0..30 {
                (x, v) = motion.sample(x, v, 1.0 / 120.0);
            }
            assert!((x - expected.0).abs() < 1e-10);
            assert!((v - expected.1).abs() < 1e-10);
        }
    }

    #[test]
    fn only_an_underdamped_spring_overshoots_from_rest() {
        for damping in [0.5, 1.0, 2.0] {
            let motion = Spring::new(2.0, damping);
            assert_eq!(motion.sample(1.0, 0.0, 0.25).0 < 0.0, damping < 1.0);
            assert_eq!(motion.sample(1.0, 0.0, 1e6), (0.0, 0.0));
        }
    }

    #[test]
    #[should_panic(expected = "damping must be finite and positive")]
    fn an_undamped_spring_would_never_stop() {
        Spring::new(1.0, 0.0);
    }
}
