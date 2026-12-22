#![cfg_attr(
    target_os = "android",
    allow(
        clippy::missing_const_for_thread_local,
        reason = "the macro expands to it where thread locals are not native"
    )
)]

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use aratu_reactive::{Signal, batch};

use crate::Spring;
use crate::clock;
use crate::host::{self, Aside};
use crate::spring::{Response, Responses};

/// The part of its way a spring may have left when it comes to rest: a tenth of a point in 400.
const SETTLED: f64 = 1.0 / 4096.0;

#[derive(Clone, Copy)]
enum Motion {
    Ease { seconds: f32 },
    Spring { model: Spring, velocity: f64 },
}

/// A way from one value to another, told by the time since it began.
#[derive(Clone, Copy)]
pub(crate) struct Course {
    from: f32,
    to: f32,
    motion: Motion,
}

/// Where a course is at some time, in a second its value goes `velocity` further.
#[derive(Clone, Copy)]
pub(crate) struct Moment {
    pub(crate) value: f32,
    velocity: f64,
    pub(crate) over: bool,
}

impl Course {
    pub(crate) fn at(&self, elapsed: f64) -> Moment {
        self.answer(elapsed, |model| model.response(elapsed))
    }

    /// As `at`, for many courses at the same time.
    pub(crate) fn at_among(&self, elapsed: f64, responses: &mut Responses) -> Moment {
        self.answer(elapsed, |model| responses.of(model, elapsed))
    }

    fn answer(&self, elapsed: f64, respond: impl FnOnce(Spring) -> Response) -> Moment {
        let distance = f64::from(self.from) - f64::from(self.to);
        let (left, velocity, over) = match self.motion {
            Motion::Ease { seconds } if elapsed < f64::from(seconds) => {
                let left = 1.0 - elapsed / f64::from(seconds);
                (
                    distance * left.powi(3),
                    -3.0 * distance * left.powi(2) / f64::from(seconds),
                    false,
                )
            }
            Motion::Ease { .. } => (0.0, 0.0, true),
            Motion::Spring { model, velocity } => {
                let (x, v) = respond(model).from(distance, velocity);
                let unseen = (distance.abs() * SETTLED).max(0.0001);
                (x, v, x.abs() < unseen && v.abs() < 10.0 * unseen)
            }
        };
        Moment {
            value: match over {
                true => self.to,
                false => (f64::from(self.to) + left) as f32,
            },
            velocity,
            over,
        }
    }
}

/// How long what waits for the end of a course may wait for others, so that the app wakes once.
const TOGETHER: Duration = Duration::from_millis(250);

/// When the scene was told of a course, and how long after that the course is over.
#[derive(Clone, Copy)]
struct Told {
    since: Instant,
    lasts: Duration,
}

/// A signal on its course, `elapsed` along it `as_of` an instant, or `baked` into the scene.
struct Animation {
    signal: Signal<f32>,
    course: Course,
    as_of: Instant,
    elapsed: f64,
    velocity: f64,
    baked: Option<Told>,
    done: Option<Box<dyn FnOnce()>>,
}

impl Animation {
    /// A signal about to go where its course takes it from where it is, `velocity` as it sets off.
    fn new(signal: Signal<f32>, to: f32, motion: Motion, velocity: f64) -> Self {
        let from = signal.get_untracked();
        Self {
            signal,
            course: Course { from, to, motion },
            as_of: clock::now(),
            elapsed: 0.0,
            velocity: match motion {
                Motion::Spring { velocity, .. } => velocity,
                Motion::Ease { .. } => velocity,
            },
            baked: None,
            done: None,
        }
    }

    fn elapsed_at(&self, now: Instant) -> f64 {
        let baked = self.baked.map_or(Duration::ZERO, |told| {
            now.saturating_duration_since(told.since)
        });
        self.elapsed + baked.as_secs_f64()
    }
}

thread_local! {
    static RUNNING: RefCell<Vec<Animation>> = const { RefCell::new(Vec::new()) };
}

/// Takes `signal` to `to` in `seconds`, slowing to a stop, in place of what was moving it.
pub fn animate(signal: Signal<f32>, to: f32, seconds: f32) {
    start(signal, to, |_| Motion::Ease { seconds }, None);
}

/// Retarget a signal without losing the velocity of its current animation.
pub fn spring(signal: Signal<f32>, to: f32, model: Spring) {
    start(
        signal,
        to,
        |velocity| Motion::Spring { model, velocity },
        None,
    );
}

/// As `spring`, setting off at `speed` a second in place of the speed the signal had.
pub fn spring_from(signal: Signal<f32>, to: f32, speed: f32, model: Spring) {
    let velocity = f64::from(speed);
    start(signal, to, |_| Motion::Spring { model, velocity }, None);
}

/// As `spring`, calling `done` once the signal rests, unless something else moves it before.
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

/// Leave the signal at its current value and return whether it was moving.
pub fn stop_animation(signal: Signal<f32>) -> bool {
    host::thaw();
    RUNNING.with_borrow_mut(|running| {
        let before = running.len();
        running.retain(|animation| animation.signal != signal);
        before != running.len()
    })
}

/// Puts signals aside by some distance, and has each spring to zero, on from the speed it had.
pub(crate) fn spring_back(aside: &[Aside]) {
    host::thaw();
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
    host::thaw();
    RUNNING.with_borrow_mut(|running| {
        let previous = running
            .iter()
            .position(|animation| animation.signal == signal);
        let velocity = previous.map_or(0.0, |index| running.swap_remove(index).velocity);
        let motion = motion(velocity);
        running.push(Animation {
            done,
            ..Animation::new(signal, to, motion, velocity)
        });
    });
}

/// Whether some animation needs a frame each time the display takes one.
pub(crate) fn running() -> bool {
    RUNNING.with_borrow(|running| running.iter().any(|animation| animation.baked.is_none()))
}

pub(crate) fn is_baked() -> bool {
    RUNNING.with_borrow(|running| running.iter().any(|animation| animation.baked.is_some()))
}

/// The courses still told frame by frame, with how far along each is.
pub(crate) fn courses() -> Vec<(Signal<f32>, Course, f64)> {
    RUNNING.with_borrow(|running| {
        let told = running.iter().filter(|animation| animation.baked.is_none());
        told.map(|animation| (animation.signal, animation.course, animation.elapsed))
            .collect()
    })
}

/// The scene was told every course from `since` on, in the order of `courses`, for so long each.
pub(crate) fn set_baked(since: Instant, courses: impl Iterator<Item = Duration>) {
    RUNNING.with_borrow_mut(|running| {
        for (animation, lasts) in running.iter_mut().zip(courses) {
            animation.baked = Some(Told { since, lasts });
        }
    });
}

/// Takes the courses back from the scene, with each signal where it is at `now`.
pub(crate) fn take_back(now: Instant) {
    RUNNING.with_borrow_mut(|running| {
        for animation in running
            .iter_mut()
            .filter(|animation| animation.baked.is_some())
        {
            animation.elapsed = animation.elapsed_at(now);
            animation.as_of = now;
            animation.baked = None;
            let moment = animation.course.at(animation.elapsed);
            animation.velocity = moment.velocity;
            if animation.signal.is_alive() {
                animation.signal.set_unseen(moment.value);
            }
        }
    });
}

/// Puts each baked signal where it is now, for whoever reads it next.
pub(crate) fn catch_up(now: Instant) {
    RUNNING.with_borrow(|running| {
        for animation in running.iter().filter(|animation| animation.baked.is_some()) {
            if animation.signal.is_alive() {
                let moment = animation.course.at(animation.elapsed_at(now));
                animation.signal.set_unseen(moment.value);
            }
        }
    });
}

/// When the baked courses are all over, or soon after one is whose end something waits for.
pub(crate) fn baked_until() -> Option<Instant> {
    RUNNING.with_borrow(|running| {
        let told = running.iter().filter_map(|animation| {
            let Told { since, lasts } = animation.baked?;
            Some((since + lasts, animation.done.is_some()))
        });
        let (mut last, mut awaited) = (None, None);
        for (end, is_awaited) in told {
            last = last.max(Some(end));
            if is_awaited {
                let soon = end + TOGETHER;
                awaited = Some(awaited.map_or(soon, |before: Instant| before.min(soon)));
            }
        }
        last.map(|last| awaited.map_or(last, |awaited| awaited.min(last)))
    })
}

/// Publish one frame after releasing the queue so effects can schedule the next frame.
pub(crate) fn advance_frame(dt: f32) {
    if RUNNING.with_borrow(|running| !running.is_empty()) {
        advance_at(dt, Some(clock::now()));
    }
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
                        let waited = now.saturating_duration_since(animation.as_of);
                        animation.elapsed + f64::from(dt).min(waited.as_secs_f64())
                    }
                    _ => animation.elapsed + f64::from(dt),
                };
                let moment = animation.course.at(elapsed);
                if animation.baked.is_none() {
                    animation.elapsed = elapsed;
                    animation.as_of = now.unwrap_or(animation.as_of);
                    animation.velocity = moment.velocity;
                    animation.signal.set(moment.value);
                } else if moment.over {
                    animation.signal.update(|value| *value = moment.value);
                }
                if moment.over {
                    done.extend(animation.done.take());
                }
                !moment.over
            });
        });
    });
    for done in done {
        done();
    }
}

/// Moves every animation by `dt` seconds, whatever the time is.
pub(crate) fn pass(dt: f32) {
    advance_at(dt, None);
}

/// Forgets every animation.
pub(crate) fn reset() {
    RUNNING.take();
}

#[cfg(test)]
pub(crate) fn advance(dt: f32) -> bool {
    pass(dt);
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
        let start = RUNNING.with_borrow(|queue| queue[0].as_of);
        advance_at(30.0, Some(start + std::time::Duration::from_millis(500)));
        assert!(running());
        assert_eq!(value.get(), 87.5);
        stop_animation(value);
    }

    #[test]
    fn courses_that_end_apart_wake_the_app_once() {
        let start = Instant::now();
        let after = |millis| start + Duration::from_millis(millis);
        let told = |awaited: usize| {
            for at in 0..3 {
                match at == awaited {
                    true => spring_then(signal(0.0), 1.0, None, Spring::default(), || {}),
                    false => spring(signal(0.0), 1.0, Spring::default()),
                }
            }
            set_baked(
                start,
                [200, 900, 400].map(Duration::from_millis).into_iter(),
            );
            let until = baked_until();
            reset();
            until
        };
        assert_eq!(baked_until(), None);
        assert_eq!(told(3), Some(after(900)), "when all are over");
        assert_eq!(
            told(0),
            Some(after(450)),
            "soon, when somebody waits for one"
        );
        assert_eq!(told(1), Some(after(900)), "and not later than the last");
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
