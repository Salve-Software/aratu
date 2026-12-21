use std::time::{Duration, Instant};

/// The way the keyboard goes, told as it sets off: how many pixels it covers at the window's foot.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Slide {
    pub(crate) from: i32,
    pub(crate) to: i32,
    pub(crate) least: i32,
    pub(crate) began: Instant,
    pub(crate) lasts: Duration,
    pub(crate) curve: Vec<f32>,
    pub(crate) led: bool,
}

impl Slide {
    /// The part of the time that is gone at an instant; the system counts whole milliseconds.
    pub(crate) fn part(&self, when: Instant) -> f32 {
        let gone = when.saturating_duration_since(self.began);
        let gone = match self.led {
            true => gone.as_secs_f32(),
            false => gone.as_millis() as f32 / 1000.0,
        };
        (gone / self.lasts.as_secs_f32()).clamp(0.0, 1.0)
    }

    /// How much the keyboard covers at an instant.
    pub(crate) fn keyboard_at(&self, when: Instant) -> i32 {
        let part = self.part(when);
        let steps = self.curve.len().saturating_sub(1);
        let along = part * steps as f32;
        let step = (along as usize).min(steps.saturating_sub(1));
        let done = match self.curve.get(step..step + 2) {
            Some([before, after]) => before + (after - before) * (along - step as f32),
            _ => part,
        };
        (self.from as f32 + (self.to - self.from) as f32 * done).round() as i32
    }

    /// How much is covered at an instant; what the system bars cover stays so.
    pub(crate) fn at(&self, when: Instant) -> i32 {
        self.keyboard_at(when).max(self.least)
    }

    /// Has a slide the app leads stand still while it could not draw, and not skip that time.
    pub(crate) fn hold(&mut self, held: Duration) {
        self.began += held;
    }

    pub(crate) fn is_over(&self, when: Instant) -> bool {
        when >= self.began + self.lasts
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_keyboard_is_where_its_curve_has_it() {
        let began = Instant::now();
        let after = |millis| began + Duration::from_millis(millis);
        let slide = Slide {
            from: 0,
            to: 800,
            least: 60,
            began,
            lasts: Duration::from_millis(200),
            curve: vec![0.0, 0.8, 1.0],
            led: false,
        };
        assert_eq!(slide.at(began), 60, "the bar under it");
        assert_eq!(slide.at(after(50)), 320);
        assert_eq!(slide.at(after(100)), 640);
        assert_eq!(slide.at(after(150)), 720);
        assert_eq!(slide.at(after(900)), 800);
        assert!(!slide.is_over(after(199)) && slide.is_over(after(200)));
        assert_eq!(slide.keyboard_at(began), 0, "it comes from under the bar");

        let mut held = slide.clone();
        held.hold(Duration::from_millis(50));
        assert_eq!(held.at(after(100)), 320, "it waited for a frame");

        let between = began + Duration::from_micros(50_900);
        assert_eq!(
            slide.at(between),
            320,
            "the system counts whole milliseconds"
        );
        let led = Slide {
            led: true,
            ..slide.clone()
        };
        assert_eq!(led.at(between), 326);

        let away = Slide {
            from: 800,
            to: 0,
            curve: Vec::new(),
            ..slide
        };
        assert_eq!(away.at(after(100)), 400, "straight, with no curve");
        assert_eq!(away.at(after(200)), 60);
    }
}
