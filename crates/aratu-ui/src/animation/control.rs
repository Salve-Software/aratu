//! Animations that whoever began them can hold, and hears the end of.

use aratu_reactive::{Ignorable, MayBeIgnored, Signal};

use super::{Hold, Motion, RUNNING, Running, WhenOver, start};
use crate::host::{baking, less_motion};
use crate::{IntoPace, Pace, clock};

/// An animation that `animate` began. It goes on when nobody holds this, which does nothing once
/// it is over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Animation(pub(super) u64);

/// How an animation ended: where it was going, or before that. Another one of the same signal
/// interrupts it, and so do `stop` and a `set` of the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Finished,
    Interrupted,
}

/// Takes a signal to a value in seconds, `0.3`, along a curve, `(0.3, Curve::EASE_OUT)`, or with a
/// spring, which goes on at the speed it has. A `set` ends it there, and another one replaces it.
pub fn animate(signal: Signal<f32>, to: f32, pace: impl IntoPace) -> Animation {
    let pace = pace.into_pace();
    start(signal, to, |velocity| match pace {
        Pace::Spring(model) => Motion::Spring { model, velocity },
        Pace::Eased { seconds } => Motion::Ease { seconds },
        Pace::Timed { seconds, curve } => Motion::Timed { seconds, curve },
    })
}

impl MayBeIgnored for Animation {}

impl Animation {
    /// Has a spring begin at this speed, in units a second, as that of a finger that threw it. Set it
    /// right after `animate`.
    pub fn from_speed(self, speed: f32) -> Self {
        self.change(|running| {
            running.is_thrown = true;
            if let Motion::Spring { velocity, .. } = &mut running.course.motion {
                *velocity = f64::from(speed);
                running.velocity = *velocity;
            }
        });
        self
    }

    pub(crate) fn thrown(self) -> Self {
        self.change(|running| running.is_thrown = true);
        self
    }

    /// Has it play also for a user who asked for less motion. Without this, what moves in under a second
    /// is there at once and a loop that moves rests; what fades, loads or tells the time still plays.
    pub fn essential(self) -> Self {
        self.change(|running| running.is_essential = true);
        self
    }

    /// Calls `done` once the signal is where it was going, and not if something interrupts it. Set it
    /// right after `animate`.
    pub fn then<R: Ignorable>(self, done: impl FnOnce() -> R + 'static) -> Self {
        self.on_end(move |end| {
            if end == End::Finished {
                done();
            }
        })
    }

    /// Calls `done` once, after the last value is in place. Set it right after `animate`.
    pub fn on_end<R: Ignorable>(self, done: impl FnOnce(End) -> R + 'static) -> Self {
        let done: WhenOver = Box::new(move |end| {
            done(end);
        });
        let too_late = RUNNING.with_borrow_mut(|all| {
            let Some(running) = all.iter_mut().find(|running| running.number == self.0) else {
                return Some(done);
            };
            running.when_over = Some(match running.when_over.take() {
                Some(before) => Box::new(move |end| {
                    before(end);
                    done(end);
                }),
                None => done,
            });
            None
        });
        if let Some(done) = too_late {
            done(End::Interrupted);
        }
        self
    }

    /// Holds the signal where it is until `resume`.
    pub fn pause(self) {
        baking::unbake();
        self.change(|running| running.hold = Hold::Paused);
    }

    pub fn resume(self) {
        self.change(|running| {
            if running.hold == Hold::Paused {
                running.go_on(clock::now());
            }
        });
    }

    /// Ends it with the signal where it is.
    pub fn stop(self) {
        baking::unbake();
        if let Some(running) = self.take() {
            running.end(End::Interrupted);
        }
    }

    /// Ends it with the signal where it was going.
    pub fn finish(self) {
        baking::unbake();
        if let Some(running) = self.take() {
            running.signal.set(running.course.to);
            running.end(End::Finished);
        }
    }

    /// Returns whether it is not over yet, also while it is paused.
    pub fn is_running(self) -> bool {
        RUNNING.with_borrow(|all| all.iter().any(|running| running.number == self.0))
    }

    pub(super) fn change(self, change: impl FnOnce(&mut Running)) {
        RUNNING.with_borrow_mut(|all| {
            if let Some(running) = all.iter_mut().find(|running| running.number == self.0) {
                change(running);
            }
        });
        less_motion::note_started();
    }

    fn take(self) -> Option<Running> {
        RUNNING.with_borrow_mut(|all| {
            let own = all.iter().position(|running| running.number == self.0)?;
            Some(all.remove(own))
        })
    }
}
