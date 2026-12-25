use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use aratu_reactive::{Signal, batch};

use crate::host::baking;
use crate::host::layout_animation::SpringStart;
use crate::spring::{Response, Responses};
use crate::{Spring, clock};

const REST_FRACTION: f64 = 1.0 / 4096.0;

#[derive(Clone, Copy)]
enum Motion {
    Steady { seconds: f32 },
    Ease { seconds: f32 },
    Loop { seconds: f32 },
    Spring { model: Spring, velocity: f64 },
}

#[derive(Clone, Copy)]
pub(crate) struct Trajectory {
    from: f32,
    to: f32,
    motion: Motion,
}

#[derive(Clone, Copy)]
pub(crate) struct Sample {
    pub(crate) value: f32,
    velocity: f64,
    pub(crate) is_over: bool,
}

impl Trajectory {
    pub(crate) fn repeats(&self) -> bool {
        matches!(self.motion, Motion::Loop { .. })
    }

    pub(crate) fn sample(&self, elapsed: f64) -> Sample {
        self.sample_with(elapsed, |model| model.response(elapsed))
    }

    pub(crate) fn sample_shared(&self, elapsed: f64, responses: &mut Responses) -> Sample {
        self.sample_with(elapsed, |model| responses.of(model, elapsed))
    }

    fn sample_with(&self, elapsed: f64, respond: impl FnOnce(Spring) -> Response) -> Sample {
        let distance = f64::from(self.from) - f64::from(self.to);
        let (left, velocity, over) = match self.motion {
            Motion::Steady { seconds } if elapsed < f64::from(seconds) => {
                let seconds = f64::from(seconds);
                let left = 1.0 - elapsed / seconds;
                (distance * left, -distance / seconds, false)
            }
            Motion::Ease { seconds } if elapsed < f64::from(seconds) => {
                let left = 1.0 - elapsed / f64::from(seconds);
                (
                    distance * left.powi(3),
                    -3.0 * distance * left.powi(2) / f64::from(seconds),
                    false,
                )
            }
            Motion::Steady { .. } | Motion::Ease { .. } => (0.0, 0.0, true),
            Motion::Loop { seconds } => {
                let turns = elapsed / f64::from(seconds);
                let left = 1.0 - turns.fract();
                (distance * left, -distance / f64::from(seconds), false)
            }
            Motion::Spring { model, velocity } => {
                let (x, v) = respond(model).from(distance, velocity);
                let unseen = (distance.abs() * REST_FRACTION).max(0.0001);
                (x, v, x.abs() < unseen && v.abs() < 10.0 * unseen)
            }
        };
        Sample {
            value: if over {
                self.to
            } else {
                (f64::from(self.to) + left) as f32
            },
            velocity,
            is_over: over,
        }
    }
}

const WAKE_SLACK: Duration = Duration::from_millis(250);
// A track of a repeated animation is replaced this long before it ends, so that it never stops.
const LOOP_MARGIN: Duration = Duration::from_millis(200);

#[derive(Clone, Copy)]
struct BakedSpan {
    start: Instant,
    duration: Duration,
}

struct Animation {
    signal: Signal<f32>,
    course: Trajectory,
    updated_at: Instant,
    elapsed: f64,
    velocity: f64,
    baked: Option<BakedSpan>,
    on_rest: Option<Box<dyn FnOnce()>>,
}

impl Animation {
    fn new(signal: Signal<f32>, to: f32, motion: Motion, velocity: f64) -> Self {
        let from = signal.get_untracked();
        Self {
            signal,
            course: Trajectory { from, to, motion },
            updated_at: clock::now(),
            elapsed: 0.0,
            velocity: match motion {
                Motion::Spring { velocity, .. } => velocity,
                Motion::Steady { .. } | Motion::Ease { .. } | Motion::Loop { .. } => velocity,
            },
            baked: None,
            on_rest: None,
        }
    }

    fn elapsed_at(&self, now: Instant) -> f64 {
        let baked = self.baked.map_or(Duration::ZERO, |baked| {
            now.saturating_duration_since(baked.start)
        });
        self.elapsed + baked.as_secs_f64()
    }
}

impl Animation {
    fn wake_at(&self) -> Option<Instant> {
        let BakedSpan { start, duration } = self.baked?;
        let margin = if self.course.repeats() {
            LOOP_MARGIN
        } else {
            Duration::ZERO
        };
        Some(start + duration.saturating_sub(margin))
    }
}

thread_local! {
    static RUNNING: RefCell<Vec<Animation>> = const { RefCell::new(Vec::new()) };
}

/// Animates a signal to a value in `seconds`, slowing down at the end. Replaces its current
/// animation.
pub fn animate(signal: Signal<f32>, to: f32, seconds: f32) {
    start(signal, to, |_| Motion::Ease { seconds }, None);
}

/// Animates a signal from its current value to another at a constant speed, over and over. It ends
/// with the signal or with `stop_animation`.
pub fn repeat(signal: Signal<f32>, to: f32, seconds: f32) {
    start(signal, to, |_| Motion::Loop { seconds }, None);
}

/// Animates a signal with a spring, starting at the speed it already has.
pub fn spring(signal: Signal<f32>, to: f32, model: Spring) {
    start(
        signal,
        to,
        |velocity| Motion::Spring { model, velocity },
        None,
    );
}

/// Like `spring`, starting at `speed`, in units per second.
pub fn spring_from(signal: Signal<f32>, to: f32, speed: f32, model: Spring) {
    let velocity = f64::from(speed);
    start(signal, to, |_| Motion::Spring { model, velocity }, None);
}

pub(crate) fn move_steadily_then(
    signal: Signal<f32>,
    to: f32,
    seconds: f32,
    done: impl FnOnce() + 'static,
) {
    let motion = |_| Motion::Steady { seconds };
    start(signal, to, motion, Some(Box::new(done)));
}

pub(crate) fn spring_then(
    signal: Signal<f32>,
    to: f32,
    speed: Option<f32>,
    model: Spring,
    done: impl FnOnce() + 'static,
) {
    let motion = |velocity| Motion::Spring {
        model,
        velocity: speed.map_or(velocity, f64::from),
    };
    start(signal, to, motion, Some(Box::new(done)));
}

/// Stops the animation of a signal, which keeps its current value. Returns whether there was one.
pub fn stop_animation(signal: Signal<f32>) -> bool {
    baking::unbake();
    RUNNING.with_borrow_mut(|running| {
        let before = running.len();
        running.retain(|animation| animation.signal != signal);
        before != running.len()
    })
}

pub(crate) fn spring_to_rest(aside: &[SpringStart]) {
    baking::unbake();
    let mut speeds: HashMap<Signal<f32>, f64> =
        aside.iter().map(|(signal, ..)| (*signal, 0.0)).collect();
    RUNNING.with_borrow_mut(|running| {
        running.retain(|animation| match speeds.get_mut(&animation.signal) {
            Some(speed) => {
                *speed = animation.velocity;
                false
            }
            None => true,
        });
    });
    batch(|| {
        for (signal, by, _) in aside {
            signal.update(|value| *value += by);
        }
    });
    let back = aside.iter().map(|(signal, _, model)| {
        let velocity = speeds[signal];
        let motion = Motion::Spring {
            model: *model,
            velocity,
        };
        Animation::new(*signal, 0.0, motion, velocity)
    });
    RUNNING.with_borrow_mut(|running| running.extend(back));
}

fn start(
    signal: Signal<f32>,
    to: f32,
    motion: impl FnOnce(f64) -> Motion,
    done: Option<Box<dyn FnOnce()>>,
) {
    baking::unbake();
    RUNNING.with_borrow_mut(|running| {
        let previous = running
            .iter()
            .position(|animation| animation.signal == signal);
        let velocity = previous.map_or(0.0, |index| running.swap_remove(index).velocity);
        let motion = motion(velocity);
        running.push(Animation {
            on_rest: done,
            ..Animation::new(signal, to, motion, velocity)
        });
    });
}

pub(crate) fn needs_frames() -> bool {
    RUNNING.with_borrow(|running| running.iter().any(|animation| animation.baked.is_none()))
}

pub(crate) fn is_any_ending() -> bool {
    RUNNING.with_borrow(|running| {
        let mut running = running.iter();
        running.any(|animation| !animation.course.repeats())
    })
}

pub(crate) fn has_baked() -> bool {
    RUNNING.with_borrow(|running| running.iter().any(|animation| animation.baked.is_some()))
}

pub(crate) fn trajectories() -> Vec<(Signal<f32>, Trajectory, f64)> {
    RUNNING.with_borrow(|running| {
        let moving = running.iter().filter(|animation| animation.baked.is_none());
        moving
            .map(|animation| (animation.signal, animation.course, animation.elapsed))
            .collect()
    })
}

// They come in the order of `trajectories`, which may have been more.
pub(crate) fn set_baked(since: Instant, courses: impl Iterator<Item = (Signal<f32>, Duration)>) {
    let mut courses = courses.peekable();
    RUNNING.with_borrow_mut(|running| {
        for animation in running {
            let course = courses.next_if(|(signal, _)| *signal == animation.signal);
            if let Some((_, duration)) = course {
                animation.baked = Some(BakedSpan {
                    start: since,
                    duration,
                });
            }
        }
    });
}

pub(crate) fn unbake(now: Instant) {
    RUNNING.with_borrow_mut(|running| {
        for animation in running
            .iter_mut()
            .filter(|animation| animation.baked.is_some())
        {
            animation.elapsed = animation.elapsed_at(now);
            animation.updated_at = now;
            animation.baked = None;
            let moment = animation.course.sample(animation.elapsed);
            animation.velocity = moment.velocity;
            if animation.signal.is_alive() {
                animation.signal.set_untracked(moment.value);
            }
        }
    });
}

pub(crate) fn update_baked(now: Instant) {
    RUNNING.with_borrow(|running| {
        for animation in running.iter().filter(|animation| animation.baked.is_some()) {
            if animation.signal.is_alive() {
                let moment = animation.course.sample(animation.elapsed_at(now));
                animation.signal.set_untracked(moment.value);
            }
        }
    });
}

pub(crate) fn next_wake() -> Option<Instant> {
    RUNNING.with_borrow(|running| {
        let ends = running
            .iter()
            .filter_map(|animation| Some((animation.wake_at()?, animation.on_rest.is_some())));
        let (mut last, mut awaited) = (None, None);
        for (end, is_awaited) in ends {
            last = last.max(Some(end));
            if is_awaited {
                let soon = end + WAKE_SLACK;
                awaited = Some(awaited.map_or(soon, |before: Instant| before.min(soon)));
            }
        }
        last.map(|last| awaited.map_or(last, |awaited| awaited.min(last)))
    })
}

pub(crate) fn advance_frame(dt: f32) {
    let now = clock::now();
    if has_due_loop(now) {
        baking::unbake();
    }
    if RUNNING.with_borrow(|running| !running.is_empty()) {
        advance_at(dt, Some(now));
    }
}

fn has_due_loop(now: Instant) -> bool {
    RUNNING.with_borrow(|running| {
        let mut loops = running
            .iter()
            .filter(|animation| animation.course.repeats());
        loops.any(|animation| animation.wake_at().is_some_and(|at| at <= now))
    })
}

fn advance_at(dt: f32, now: Option<Instant>) {
    let mut done = Vec::new();
    batch(|| {
        RUNNING.with_borrow_mut(|running| {
            running.retain_mut(|animation| {
                if !animation.signal.is_alive() {
                    return false;
                }
                let elapsed = match (now, animation.baked) {
                    (Some(now), Some(_)) => animation.elapsed_at(now),
                    (Some(now), None) => {
                        let waited = now.saturating_duration_since(animation.updated_at);
                        animation.elapsed + f64::from(dt).min(waited.as_secs_f64())
                    }
                    _ => animation.elapsed + f64::from(dt),
                };
                let moment = animation.course.sample(elapsed);
                if animation.baked.is_none() {
                    animation.elapsed = elapsed;
                    animation.updated_at = now.unwrap_or(animation.updated_at);
                    animation.velocity = moment.velocity;
                    animation.signal.set(moment.value);
                } else if moment.is_over {
                    animation.signal.update(|value| *value = moment.value);
                }
                if moment.is_over {
                    done.extend(animation.on_rest.take());
                }
                !moment.is_over
            });
        });
    });
    for done in done {
        done();
    }
}

pub(crate) fn advance_by(dt: f32) {
    advance_at(dt, None);
}

pub(crate) fn reset() {
    RUNNING.take();
}

#[cfg(test)]
pub(crate) fn advance(dt: f32) -> bool {
    advance_by(dt);
    needs_frames()
}

#[cfg(test)]
mod tests {
    use aratu_reactive::signal;

    use super::*;

    #[test]
    fn an_animation_started_after_idle_does_not_consume_the_idle_interval() {
        let value = signal(0.0);
        animate(value, 100.0, 1.0);
        let start = RUNNING.with_borrow(|queue| queue[0].updated_at);
        advance_at(30.0, Some(start + std::time::Duration::from_millis(500)));
        assert!(needs_frames());
        assert_eq!(value.get(), 87.5);
        stop_animation(value);
    }

    #[test]
    fn courses_that_end_apart_wake_the_app_once() {
        let start = Instant::now();
        let after = |millis| start + Duration::from_millis(millis);
        let wake_with = |awaited: usize| {
            let signals = [signal(0.0), signal(0.0), signal(0.0)];
            for (at, value) in signals.into_iter().enumerate() {
                if at == awaited {
                    spring_then(value, 1.0, None, Spring::default(), || {});
                } else {
                    spring(value, 1.0, Spring::default());
                }
            }
            let courses = [200, 900, 400].map(Duration::from_millis);
            set_baked(start, signals.into_iter().zip(courses));
            let until = next_wake();
            reset();
            until
        };
        assert_eq!(next_wake(), None);
        assert_eq!(wake_with(3), Some(after(900)), "when all are over");
        assert_eq!(
            wake_with(0),
            Some(after(450)),
            "soon, when somebody waits for one"
        );
        assert_eq!(
            wake_with(1),
            Some(after(900)),
            "and not later than the last"
        );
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
        assert!(!needs_frames());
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
            halfway > 0.0 && !needs_frames(),
            "one animation ran to its end, not two"
        );
    }
}
