//! Signals that change by themselves as time passes.

pub(crate) mod control;
pub(crate) mod less;
pub(crate) mod pace;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::time::{Duration, Instant};

use aratu_reactive::{Signal, batch, effect, signal, untrack};

#[cfg(feature = "hosted")]
use crate::apps::Kept;
use crate::element::source::Source;
use crate::host::another_item::is_of_another_item;
use crate::host::layout_animation::SpringStart;
use crate::host::{baking, less_motion};
use crate::spring::{Response, Responses};
use crate::{Curve, IntoProp, Spring, clock};
use control::{Animation, End, animate};

const REST_FRACTION: f64 = 1.0 / 4096.0;

#[derive(Clone, Copy)]
enum Motion {
    Timed { seconds: f32, curve: Curve },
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
        self.seconds_of_a_turn().is_some()
    }

    pub(crate) fn seconds_of_a_turn(&self) -> Option<f64> {
        match self.motion {
            Motion::Loop { seconds } => Some(f64::from(seconds)),
            Motion::Timed { .. } | Motion::Ease { .. } | Motion::Spring { .. } => None,
        }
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
            Motion::Timed { seconds, curve } if elapsed < f64::from(seconds) => {
                let seconds = f64::from(seconds);
                let [done, speed] = curve.place_and_speed(elapsed / seconds);
                (distance * (1.0 - done), -distance * speed / seconds, false)
            }
            Motion::Ease { seconds } if elapsed < f64::from(seconds) => {
                let left = 1.0 - elapsed / f64::from(seconds);
                (
                    distance * left.powi(3),
                    -3.0 * distance * left.powi(2) / f64::from(seconds),
                    false,
                )
            }
            Motion::Timed { .. } | Motion::Ease { .. } => (0.0, 0.0, true),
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
// A track that is a piece of an animation is replaced this long before it ends, so that it never stops.
pub(crate) const PIECE_MARGIN: Duration = Duration::from_millis(200);

#[derive(Clone, Copy)]
struct BakedSpan {
    start: Instant,
    duration: Duration,
    goes_on: bool,
}

type WhenOver = Box<dyn FnOnce(End)>;

// Whether its time passes. One that rests is a loop, for a user who asked for less motion.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Hold {
    No,
    Paused,
    Rests,
}

struct Running {
    number: u64,
    signal: Signal<f32>,
    written: f32,
    course: Trajectory,
    updated_at: Instant,
    elapsed: f64,
    velocity: f64,
    hold: Hold,
    is_thrown: bool,
    is_essential: bool,
    is_judged: bool,
    source: Source,
    baked: Option<BakedSpan>,
    when_over: Option<WhenOver>,
}

impl Running {
    fn new(signal: Signal<f32>, to: f32, motion: Motion, velocity: f64) -> Self {
        let from = signal.get_untracked();
        Self {
            number: next_number(),
            signal,
            written: from,
            course: Trajectory { from, to, motion },
            updated_at: clock::now(),
            elapsed: 0.0,
            velocity: match motion {
                Motion::Spring { velocity, .. } => velocity,
                Motion::Timed { .. } | Motion::Ease { .. } | Motion::Loop { .. } => velocity,
            },
            hold: Hold::No,
            is_thrown: false,
            is_essential: false,
            is_judged: false,
            source: Source::default(),
            baked: None,
            when_over: None,
        }
    }

    fn is_followed(&self) -> bool {
        self.signal.is_alive() && self.signal.get_untracked() == self.written
    }

    fn follow_again(&mut self) {
        if self.signal.is_alive() {
            self.written = self.signal.get_untracked();
        }
    }

    // Returns whether the signal had the value that the animation gave it last. It runs in each frame, and
    // is inlined as long as nothing else calls it.
    fn move_to(&mut self, value: f32) -> bool {
        let before = std::mem::replace(&mut self.written, value);
        let mut is_followed = false;
        self.signal.maybe_update(|now| {
            is_followed = *now == before;
            let changes = is_followed && *now != value;
            if changes {
                *now = value;
            }
            changes
        });
        is_followed
    }

    fn advance(&mut self, dt: f32, now: Option<Instant>) -> Option<End> {
        if self.hold != Hold::No {
            return (!self.is_followed()).then_some(End::Interrupted);
        }
        let elapsed = match (now, self.baked) {
            (Some(now), Some(_)) => self.elapsed_at(now),
            (Some(now), None) => {
                let waited = now.saturating_duration_since(self.updated_at);
                self.elapsed + f64::from(dt).min(waited.as_secs_f64())
            }
            _ => self.elapsed + f64::from(dt),
        };
        let moment = self.course.sample(elapsed);
        let is_followed = if self.baked.is_some() {
            self.is_followed()
        } else {
            self.elapsed = elapsed;
            self.updated_at = now.unwrap_or(self.updated_at);
            self.velocity = moment.velocity;
            self.move_to(moment.value)
        };
        if !is_followed {
            return Some(End::Interrupted);
        }
        if moment.is_over && self.baked.is_some() {
            self.signal.update(|value| *value = moment.value);
        }
        moment.is_over.then_some(End::Finished)
    }

    fn end(self, how: End) {
        if let Some(when_over) = self.when_over {
            when_over(how);
        }
    }

    fn needs_frames(&self) -> bool {
        self.baked.is_none() && self.hold == Hold::No
    }

    fn elapsed_at(&self, now: Instant) -> f64 {
        let baked = self.baked.map_or(Duration::ZERO, |baked| {
            now.saturating_duration_since(baked.start)
        });
        self.elapsed + baked.as_secs_f64()
    }

    fn wake_at(&self) -> Option<Instant> {
        let BakedSpan {
            start,
            duration,
            goes_on,
        } = self.baked?;
        let margin = if goes_on {
            PIECE_MARGIN
        } else {
            Duration::ZERO
        };
        Some(start + duration.saturating_sub(margin))
    }
}

thread_local! {
    static RUNNING: RefCell<Vec<Running>> = const { RefCell::new(Vec::new()) };
    static NEWEST: Cell<u64> = const { Cell::new(0) };
}

fn next_number() -> u64 {
    NEWEST.set(NEWEST.get() + 1);
    NEWEST.get()
}

/// Animates a signal from its current value to another at a constant speed, over and over. It ends
/// with the signal or with `stop_animation`.
#[cfg_attr(debug_assertions, track_caller)]
pub fn repeat(signal: Signal<f32>, to: f32, seconds: f32) -> Animation {
    let source = Source::of_caller();
    let animation = start(signal, to, |_| Motion::Loop { seconds });
    if cfg!(debug_assertions) {
        animation.change(|running| running.source = source);
    }
    animation
}

/// Animates a signal with a spring, starting at the speed it already has. One that is there and rests
/// stays as it is, and one of a row that is given another item is there at once.
pub fn spring(signal: Signal<f32>, to: f32, model: Spring) {
    if is_of_another_item(signal) {
        stop_animation(signal);
        signal.set(to);
    } else if signal.get_untracked() != to || is_moving(signal) {
        animate(signal, to, model);
    }
}

fn is_moving(signal: Signal<f32>) -> bool {
    RUNNING.with_borrow(|running| running.iter().any(|animation| animation.signal == signal))
}

/// Returns a signal that is where `target` is at first, and follows it with a spring from then on. A
/// state turns into movement this way: `.rotation(sprung(move || angle_of(state.get()), MOTION))`.
pub fn sprung<Kind>(target: impl IntoProp<f32, Kind>, model: Spring) -> Signal<f32> {
    let target = target.into_reader();
    let value = signal(untrack(&target));
    effect(move || spring(value, target(), model));
    value
}

/// Like `spring`, starting at `speed`, in units per second.
pub fn spring_from(signal: Signal<f32>, to: f32, speed: f32, model: Spring) {
    animate(signal, to, model).from_speed(speed);
}

// Calls `done` only if the signal gets there.
pub(crate) fn spring_then(
    signal: Signal<f32>,
    to: f32,
    speed: Option<f32>,
    model: Spring,
    done: impl FnOnce() + 'static,
) {
    let animation = animate(signal, to, model).then(done);
    if let Some(speed) = speed {
        animation.from_speed(speed);
    }
}

/// Stops the animation of a signal, which keeps its current value. Returns whether there was one.
pub fn stop_animation(signal: Signal<f32>) -> bool {
    baking::unbake();
    let Some(stopped) = take_running(signal) else {
        return false;
    };
    stopped.end(End::Interrupted);
    true
}

fn take_running(signal: Signal<f32>) -> Option<Running> {
    RUNNING.with_borrow_mut(|running| {
        let own = running
            .iter()
            .position(|animation| animation.signal == signal)?;
        Some(running.swap_remove(own))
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
        Running::new(*signal, 0.0, motion, velocity)
    });
    RUNNING.with_borrow_mut(|running| running.extend(back));
}

fn start(signal: Signal<f32>, to: f32, motion: impl FnOnce(f64) -> Motion) -> Animation {
    baking::unbake();
    let before = take_running(signal);
    let followed = before.as_ref().filter(|before| before.is_followed());
    let (velocity, is_thrown) =
        followed.map_or((0.0, false), |before| (before.velocity, before.is_thrown));
    let mut running = Running::new(signal, to, motion(velocity), velocity);
    running.is_thrown = is_thrown;
    let animation = Animation(running.number);
    RUNNING.with_borrow_mut(|all| all.push(running));
    less_motion::note_started();
    if let Some(before) = before {
        before.end(End::Interrupted);
    }
    animation
}

pub(crate) fn needs_frames() -> bool {
    RUNNING.with_borrow(|running| running.iter().any(Running::needs_frames))
}

pub(crate) fn is_any_ending() -> bool {
    RUNNING.with_borrow(|running| {
        let mut running = running.iter();
        running.any(|animation| !(animation.course.repeats() || animation.hold != Hold::No))
    })
}

pub(crate) fn has_baked() -> bool {
    RUNNING.with_borrow(|running| running.iter().any(|animation| animation.baked.is_some()))
}

pub(crate) fn trajectories() -> Vec<(Signal<f32>, Trajectory, f64)> {
    RUNNING.with_borrow(|running| {
        let moving = running.iter().filter(|animation| animation.needs_frames());
        let moving = moving.filter(|animation| animation.signal.is_alive());
        moving
            .map(|animation| (animation.signal, animation.course, animation.elapsed))
            .collect()
    })
}

pub(crate) struct BakedCourse {
    pub(crate) signal: Signal<f32>,
    pub(crate) duration: Duration,
    pub(crate) goes_on: bool,
}

// They come in the order of `trajectories`, which may have been more.
pub(crate) fn set_baked(since: Instant, courses: impl Iterator<Item = BakedCourse>) {
    let mut courses = courses.peekable();
    RUNNING.with_borrow_mut(|running| {
        for animation in running {
            let course = courses.next_if(|course| course.signal == animation.signal);
            if let Some(course) = course {
                animation.follow_again();
                animation.baked = Some(BakedSpan {
                    start: since,
                    duration: course.duration,
                    goes_on: course.goes_on,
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
            if animation.is_followed() {
                animation.written = moment.value;
                animation.signal.set_untracked(moment.value);
            }
        }
    });
}

pub(crate) fn update_baked(now: Instant) {
    RUNNING.with_borrow_mut(|running| {
        let baked = running
            .iter_mut()
            .filter(|animation| animation.baked.is_some());
        for animation in baked.filter(|animation| animation.is_followed()) {
            let moment = animation.course.sample(animation.elapsed_at(now));
            animation.written = moment.value;
            animation.signal.set_untracked(moment.value);
        }
    });
}

pub(crate) fn next_wake() -> Option<Instant> {
    RUNNING.with_borrow(|running| {
        let ends = running.iter().filter_map(|animation| {
            let end = animation.wake_at()?;
            let goes_on = animation.baked.is_some_and(|baked| baked.goes_on);
            let is_awaited = animation.when_over.is_some();
            let soon = goes_on.then_some(end);
            Some((end, soon.or(is_awaited.then(|| end + WAKE_SLACK))))
        });
        let (mut last, mut awaited) = (None, None);
        for (end, soon) in ends {
            last = last.max(Some(end));
            if let Some(soon) = soon {
                awaited = Some(awaited.map_or(soon, |before: Instant| before.min(soon)));
            }
        }
        last.map(|last| awaited.map_or(last, |awaited| awaited.min(last)))
    })
}

// The app is woken a little later, or once all are over.
#[cfg(test)]
pub(crate) fn first_end() -> Option<Instant> {
    RUNNING.with_borrow(|running| running.iter().filter_map(Running::wake_at).min())
}

pub(crate) fn advance_frame(dt: f32) {
    let now = clock::now();
    if has_due_piece(now) {
        baking::unbake();
    }
    if RUNNING.with_borrow(|running| !running.is_empty()) {
        advance_at(dt, Some(now));
    }
}

fn has_due_piece(now: Instant) -> bool {
    RUNNING.with_borrow(|running| {
        let is_piece = |animation: &&Running| animation.baked.is_some_and(|baked| baked.goes_on);
        let mut pieces = running.iter().filter(is_piece);
        pieces.any(|animation| animation.wake_at().is_some_and(|at| at <= now))
    })
}

fn advance_at(dt: f32, now: Option<Instant>) {
    let mut over = Vec::new();
    batch(|| {
        RUNNING.with_borrow_mut(|running| {
            running.retain_mut(|animation| {
                let end = animation.advance(dt, now);
                if end.is_some() {
                    over.extend(animation.when_over.take().zip(end));
                }
                end.is_none()
            });
        });
    });
    for (when_over, end) in over {
        when_over(end);
    }
}

pub(crate) fn advance_by(dt: f32) {
    advance_at(dt, None);
}

#[cfg(feature = "hosted")]
pub(crate) fn keep_per_app(kept: &mut Kept) {
    kept.ref_cell(&RUNNING, Vec::new());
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
            let courses = signals.into_iter().zip([200, 900, 400]);
            let courses = courses.map(|(signal, millis)| BakedCourse {
                signal,
                duration: Duration::from_millis(millis),
                goes_on: false,
            });
            set_baked(start, courses);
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
    fn a_spring_goes_back_from_where_it_was_going_and_rests_where_it_is() {
        let (value, model) = (signal(0.0), Spring::new(3.0, 1.0));
        spring(value, 0.0, model);
        assert!(!needs_frames(), "it is there");
        spring(value, 1.0, model);
        spring(value, 0.0, model);
        while advance(1.0 / 60.0) {}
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
    fn a_value_that_the_app_sets_stays_and_ends_the_animation() {
        let (value, end) = (signal(0.0), signal(None));
        animate(value, 100.0, Spring::default()).on_end(move |how| end.set(Some(how)));
        advance(0.05);
        value.set(7.0);
        assert!(!advance(0.1));
        assert_eq!((value.get(), end.get()), (7.0, Some(End::Interrupted)));
    }

    #[test]
    fn a_spring_begins_at_rest_from_a_value_that_the_app_set() {
        let value = signal(0.0);
        spring(value, 100.0, Spring::new(3.0, 1.0));
        advance(0.05);
        value.set(7.0);
        spring(value, 0.0, Spring::new(3.0, 1.0));
        advance(0.01);
        assert!(value.get() < 7.0, "{} is on its way back", value.get());
    }

    #[test]
    fn a_sprung_value_begins_where_it_should_be_and_follows_from_then_on() {
        let is_open = signal(true);
        let turn = sprung(
            move || if is_open.get() { 1.0 } else { 0.0 },
            Spring::new(3.0, 1.0),
        );
        assert!(!advance(0.1), "it is there");
        is_open.set(false);
        assert!(advance(0.05));
        assert!((0.01..0.99).contains(&turn.get()), "{}", turn.get());
        while advance(1.0 / 60.0) {}
        assert_eq!(turn.get(), 0.0);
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
