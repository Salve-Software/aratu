// Where thread locals are not native, the macro's own expansion trips this lint on an
// initializer that is already `const`.
#![cfg_attr(target_os = "android", allow(clippy::missing_const_for_thread_local))]

use std::cell::RefCell;
use std::time::Instant;

use aratu_reactive::{Signal, batch, untrack};

use crate::Spring;

enum Motion {
    Ease { seconds: f32 },
    Spring { model: Spring, velocity: f64 },
}

struct Animation {
    signal: Signal<f32>,
    from: f32,
    to: f32,
    started: Instant,
    elapsed: f64,
    velocity: f64,
    motion: Motion,
}

/// The part of its way a spring may have left when it comes to rest: a tenth of a point in 400.
const SETTLED: f64 = 1.0 / 4096.0;

thread_local! {
    static RUNNING: RefCell<Vec<Animation>> = const { RefCell::new(Vec::new()) };
}

/// Takes `signal` from the value it has to `to` in `seconds`, fast at first and slowing to a
/// stop. An animation already running on the signal gives way to this one.
pub fn animate(signal: Signal<f32>, to: f32, seconds: f32) {
    start(signal, to, |_| Motion::Ease { seconds });
}

/// Retarget a signal without losing the velocity of its current animation.
pub fn spring(signal: Signal<f32>, to: f32, model: Spring) {
    start(signal, to, |velocity| Motion::Spring { model, velocity });
}

/// As `spring`, setting off at `speed` a second in place of the speed the signal had.
pub fn spring_from(signal: Signal<f32>, to: f32, speed: f32, model: Spring) {
    start(signal, to, |_| Motion::Spring {
        model,
        velocity: f64::from(speed),
    });
}

/// Leave the signal at its current value and return whether it was moving.
pub fn stop_animation(signal: Signal<f32>) -> bool {
    RUNNING.with_borrow_mut(|running| {
        let before = running.len();
        running.retain(|animation| animation.signal != signal);
        before != running.len()
    })
}

fn start(signal: Signal<f32>, to: f32, motion: impl FnOnce(f64) -> Motion) {
    let from = untrack(|| signal.get());
    RUNNING.with_borrow_mut(|running| {
        let previous = running
            .iter()
            .position(|animation| animation.signal == signal);
        let velocity = previous.map_or(0.0, |index| running.swap_remove(index).velocity);
        running.push(Animation {
            signal,
            from,
            to,
            started: Instant::now(),
            elapsed: 0.0,
            velocity,
            motion: motion(velocity),
        });
    });
}

impl Animation {
    fn step(&mut self, dt: f32) -> bool {
        if !self.signal.is_alive() {
            return false;
        }
        self.elapsed += f64::from(dt);
        let distance = f64::from(self.from) - f64::from(self.to);
        let (remaining, velocity, done) = match self.motion {
            Motion::Ease { seconds } if self.elapsed < f64::from(seconds) => {
                let left = 1.0 - self.elapsed / f64::from(seconds);
                (
                    distance * left.powi(3),
                    -3.0 * distance * left.powi(2) / f64::from(seconds),
                    false,
                )
            }
            Motion::Ease { .. } => (0.0, 0.0, true),
            Motion::Spring { model, velocity } => {
                let (x, v) = model.sample(distance, velocity, self.elapsed);
                let unseen = (distance.abs() * SETTLED).max(0.0001);
                (x, v, x.abs() < unseen && v.abs() < 10.0 * unseen)
            }
        };
        self.velocity = velocity;
        self.signal.set(if done {
            self.to
        } else {
            (f64::from(self.to) + remaining) as f32
        });
        !done
    }
}

pub(crate) fn running() -> bool {
    RUNNING.with_borrow(|running| !running.is_empty())
}

/// Publish one frame after releasing the queue so effects can schedule the next frame.
pub(crate) fn advance_frame(dt: f32) {
    if running() {
        advance_at(dt, Some(Instant::now()));
    }
}

fn advance_at(dt: f32, now: Option<Instant>) {
    batch(|| {
        RUNNING.with_borrow_mut(|running| {
            running.retain_mut(|animation| {
                let step = match now {
                    Some(now) if animation.elapsed == 0.0 => dt.min(
                        now.saturating_duration_since(animation.started)
                            .as_secs_f32(),
                    ),
                    _ => dt,
                };
                animation.step(step)
            });
        })
    });
}

/// Moves every animation by `dt` seconds, however long ago it started.
#[cfg(test)]
pub(crate) fn advance(dt: f32) -> bool {
    advance_at(dt, None);
    running()
}

#[cfg(test)]
mod tests {
    use aratu_reactive::signal;

    use super::*;

    #[test]
    fn an_animation_started_after_idle_does_not_consume_the_idle_interval() {
        let value = signal(0.0);
        animate(value, 100.0, 1.0);
        let start = RUNNING.with_borrow(|queue| queue[0].started);
        advance_at(30.0, Some(start + std::time::Duration::from_millis(500)));
        assert!(running());
        assert_eq!(value.get(), 87.5);
        stop_animation(value);
    }

    #[test]
    fn a_spring_reverses_without_a_velocity_jump() {
        let value = signal(0.0);
        spring(value, 100.0, Spring::default());
        advance(0.03);
        let at_turn = value.get();
        spring(value, 0.0, Spring::default());
        assert!(advance(0.001));
        assert!(value.get() > at_turn, "momentum carries the value forward");
        assert!(!advance(5.0));
        assert_eq!(value.get(), 0.0);
    }

    #[test]
    fn stopping_a_spring_preserves_the_last_value() {
        let value = signal(1.0);
        spring(value, 0.0, Spring::new(3.0, 1.0));
        advance(0.1);
        let stopped = value.get();
        assert!(stop_animation(value));
        assert!(!stop_animation(value));
        assert!(!advance(1.0));
        assert_eq!(value.get(), stopped);
    }

    #[test]
    fn an_effect_sees_one_complete_frame_and_can_start_another_animation() {
        let first = signal(0.0);
        let second = signal(0.0);
        let next = signal(0.0);
        aratu_reactive::effect(move || {
            let pair = (first.get(), second.get());
            assert_eq!(pair.0, pair.1, "no intermediate frame");
            if pair.0 == 1.0 {
                animate(next, 1.0, 0.5);
            }
        });
        animate(first, 1.0, 0.5);
        animate(second, 1.0, 0.5);
        assert!(advance(0.5));
        assert_eq!(next.get(), 0.0);
        assert!(!advance(0.5));
        assert_eq!(next.get(), 1.0);
    }

    #[test]
    fn unmounting_a_subtree_stops_its_animations() {
        let (owner, value) = aratu_reactive::scope(|| signal(0.0));
        animate(value, 10.0, 2.0);
        owner.dispose();
        assert!(!advance(0.1));
    }

    #[test]
    fn one_write_can_dispose_a_later_target_in_the_same_frame() {
        let first = signal(0.0);
        let (owner, second) = aratu_reactive::scope(|| signal(0.0));
        aratu_reactive::effect(move || {
            if first.get() > 0.0 {
                owner.dispose();
            }
        });
        animate(first, 1.0, 0.1);
        animate(second, 1.0, 0.1);
        assert!(!advance(0.1));
        assert!(!second.is_alive());
    }

    #[test]
    fn an_animation_slows_into_its_target_and_ends_on_it() {
        let value = signal(10.0_f32);
        animate(value, 110.0, 1.0);
        assert_eq!(value.get(), 10.0, "nothing moves before a frame");

        assert!(advance(0.5));
        assert_eq!(
            value.get(),
            97.5,
            "seven eighths of the way at half the time"
        );
        assert!(advance(0.25));
        let near = value.get();
        assert!(near > 97.5 && near < 110.0);

        assert!(!advance(0.5), "past its time, it is over");
        assert_eq!(value.get(), 110.0);
        assert!(!running());
    }

    #[test]
    fn a_new_animation_on_a_signal_takes_over_from_where_it_is() {
        let value = signal(0.0_f32);
        animate(value, 100.0, 1.0);
        advance(0.5);
        let halfway = value.get();

        animate(value, 0.0, 1.0);
        advance(1.0);

        assert_eq!(value.get(), 0.0);
        assert!(
            halfway > 0.0 && !running(),
            "one animation ran to its end, not two"
        );
    }
}
