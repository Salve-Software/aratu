use std::time::{Duration, Instant};

const SHORTEST_REFRESH: Duration = Duration::from_millis(4);

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct KeyboardAnimation {
    pub(crate) from: i32,
    pub(crate) to: i32,
    pub(crate) min_inset: i32,
    pub(crate) start: Instant,
    pub(crate) duration: Duration,
    pub(crate) curve: Vec<f32>,
    pub(crate) is_driven: bool,
}

impl KeyboardAnimation {
    pub(crate) fn progress(&self, when: Instant) -> f32 {
        let gone = when.saturating_duration_since(self.start);
        let gone = if self.is_driven {
            gone.as_secs_f32()
        } else {
            gone.as_millis() as f32 / 1000.0
        };
        if self.duration.is_zero() {
            return 1.0;
        }
        (gone / self.duration.as_secs_f32()).clamp(0.0, 1.0)
    }

    pub(crate) fn height_at(&self, when: Instant) -> i32 {
        let part = self.progress(when);
        let steps = self.curve.len().saturating_sub(1);
        let along = part * steps as f32;
        let step = (along as usize).min(steps.saturating_sub(1));
        let done = match self.curve.get(step..step + 2) {
            Some([before, after]) => before + (after - before) * (along - step as f32),
            _ => part,
        };
        (self.from as f32 + (self.to - self.from) as f32 * done).round() as i32
    }

    pub(crate) fn inset_at(&self, when: Instant) -> i32 {
        self.height_at(when).max(self.min_inset)
    }

    pub(crate) fn delay(&mut self, held: Duration) {
        self.start += held;
    }

    pub(crate) fn is_over(&self, when: Instant) -> bool {
        when >= self.start + self.duration
    }
}

// A display that was slow at rest may get faster while the keyboard is on its way.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct RefreshPeriod {
    length: Duration,
    latest: Option<Instant>,
}

impl RefreshPeriod {
    pub(crate) fn new(length: Duration) -> Self {
        let length = length.max(SHORTEST_REFRESH);
        Self {
            length,
            latest: None,
        }
    }

    pub(crate) fn length(&self) -> Duration {
        self.length
    }

    pub(crate) fn see(&mut self, refresh: Instant) {
        if let Some(before) = self.latest.replace(refresh) {
            let apart = refresh.saturating_duration_since(before);
            if apart >= SHORTEST_REFRESH {
                self.length = self.length.min(apart);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refresh_is_as_short_as_the_display_shows() {
        let began = Instant::now();
        let at = |micros| began + Duration::from_micros(micros);
        let mut period = RefreshPeriod::new(Duration::from_micros(16_667));
        period.see(at(0));
        period.see(at(33_333));
        assert_eq!(
            period.length(),
            Duration::from_micros(16_667),
            "one was lost"
        );
        period.see(at(41_667));
        assert_eq!(
            period.length(),
            Duration::from_micros(8_334),
            "at 120 Hz now"
        );
        period.see(at(41_700));
        assert_eq!(period.length(), Duration::from_micros(8_334), "told twice");
    }

    #[test]
    fn a_keyboard_is_where_its_curve_has_it() {
        let began = Instant::now();
        let after = |millis| began + Duration::from_millis(millis);
        let slide = KeyboardAnimation {
            from: 0,
            to: 800,
            min_inset: 60,
            start: began,
            duration: Duration::from_millis(200),
            curve: vec![0.0, 0.8, 1.0],
            is_driven: false,
        };
        assert_eq!(slide.inset_at(began), 60, "the bar under it");
        assert_eq!(slide.inset_at(after(50)), 320);
        assert_eq!(slide.inset_at(after(100)), 640);
        assert_eq!(slide.inset_at(after(150)), 720);
        assert_eq!(slide.inset_at(after(900)), 800);
        assert!(!slide.is_over(after(199)) && slide.is_over(after(200)));
        assert_eq!(slide.height_at(began), 0, "it comes from under the bar");

        let mut held = slide.clone();
        held.delay(Duration::from_millis(50));
        assert_eq!(held.inset_at(after(100)), 320, "it waited for a frame");

        let between = began + Duration::from_micros(50_900);
        assert_eq!(
            slide.inset_at(between),
            320,
            "the system counts whole milliseconds"
        );
        let led = KeyboardAnimation {
            is_driven: true,
            ..slide.clone()
        };
        assert_eq!(led.inset_at(between), 326);

        let away = KeyboardAnimation {
            from: 800,
            to: 0,
            curve: Vec::new(),
            ..slide
        };
        assert_eq!(away.inset_at(after(100)), 400, "straight, with no curve");
        assert_eq!(away.inset_at(after(200)), 60);
    }
}
