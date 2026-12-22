//! Input for benchmarks, which run without a user.

use std::time::Duration;

use aratu_ui::{Signal, Tick, after, fling};

const FLING_DELAY: Duration = Duration::from_millis(500);
const FLING_INTERVAL: Duration = Duration::from_secs(4);

/// Scrolls by `step` points per frame, and turns back at each end.
pub fn scroll(position: Signal<f64>, mut step: f64) -> impl FnMut(Tick) -> bool {
    let mut previous = f64::NAN;
    move |_| {
        let current = position.get();
        if current == previous {
            step = -step;
        }
        previous = current;
        position.set(current + step);
        true
    }
}

/// Flings down and then up, over and over, at `speed` points per second.
pub fn fling_repeatedly(position: Signal<f64>, speed: f32) {
    after(FLING_DELAY, move || fling_and_repeat(position, speed));
}

fn fling_and_repeat(position: Signal<f64>, speed: f32) {
    fling(position, speed);
    after(FLING_INTERVAL, move || fling_and_repeat(position, -speed));
}

/// Calls `step` with a growing count, at a fixed interval.
pub fn every(interval: Duration, step: impl Fn(usize) + 'static) {
    fn schedule(interval: Duration, count: usize, step: impl Fn(usize) + 'static) {
        after(interval, move || {
            step(count);
            schedule(interval, count + 1, step);
        });
    }
    schedule(interval, 0, step);
}
