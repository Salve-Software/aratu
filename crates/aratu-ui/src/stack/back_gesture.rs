//! The system's back gesture over a stack whose look the app decides, from its start to its end.

use std::rc::Rc;

use aratu_reactive::{Signal, batch, signal, untrack};
use aratu_shell::BackEdge;

use super::back_look::{AppLook, BackGesture, BackLook, ScreenLook};
use crate::animation::animate_then;
use crate::{Curve, stop_animation};

const SECONDS_TO_SETTLE: f32 = 0.18;
const CURVE_TO_SETTLE: Curve = Curve::new(0.1, 0.1, 0.0, 1.0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Followed,
    Released,
    Cancelled,
}

#[derive(Clone, Copy, PartialEq)]
struct Held {
    gesture: BackGesture,
    phase: Phase,
}

#[derive(Clone, Copy)]
pub(super) struct BackLooks {
    look: Signal<Option<Rc<AppLook>>>,
    top: Signal<Option<f32>>,
    held: Signal<Option<Held>>,
    settled: Signal<f32>,
}

impl Held {
    fn gesture_at(self, settled: f32) -> BackGesture {
        let BackGesture { progress, by, .. } = self.gesture;
        match self.phase {
            Phase::Followed => self.gesture,
            Phase::Released => BackGesture {
                completion: settled,
                ..self.gesture
            },
            Phase::Cancelled => BackGesture {
                progress: progress * (1.0 - settled),
                by: by * (1.0 - settled),
                ..self.gesture
            },
        }
    }
}

impl BackLooks {
    pub(super) fn none() -> Self {
        Self {
            look: signal(None),
            top: signal(None),
            held: signal(None),
            settled: signal(0.0),
        }
    }

    pub(super) fn set(self, look: AppLook) {
        self.look.update(|known| *known = Some(Rc::new(look)));
    }

    pub(super) fn if_set(self) -> Option<Self> {
        self.look.with_untracked(Option::is_some).then_some(self)
    }

    pub(super) fn begin(self, top: f32, edge: BackEdge, size: [f32; 2]) {
        self.look
            .with_untracked(|look| look.iter().for_each(|look| look.forget()));
        let gesture = BackGesture {
            progress: 0.0,
            completion: 0.0,
            edge,
            by: 0.0,
            size,
        };
        batch(|| {
            self.top.set(Some(top));
            self.held.set(Some(Held {
                gesture,
                phase: Phase::Followed,
            }));
        });
    }

    fn followed(self) -> Option<BackGesture> {
        let held = self.held.get_untracked()?;
        (held.phase == Phase::Followed).then_some(held.gesture)
    }

    pub(super) fn follow(self, progress: f32, by: f32) {
        if let Some(before) = self.followed() {
            self.held.set(Some(Held {
                gesture: BackGesture {
                    progress,
                    by,
                    ..before
                },
                phase: Phase::Followed,
            }));
        }
    }

    // Returns whether there is a look for the rest of the way, after which it calls `done`.
    pub(super) fn release(self, done: impl FnOnce() + 'static) -> bool {
        let gesture = self.followed();
        let gesture = gesture.filter(|_| untrack(|| self.now()).is_some());
        if let Some(gesture) = gesture {
            self.settle(gesture, Phase::Released, done);
        }
        gesture.is_some()
    }

    pub(super) fn cancel(self) {
        let Some(gesture) = self.followed() else {
            return;
        };
        let is_at_rest = (gesture.progress, gesture.by) == (0.0, 0.0);
        if is_at_rest || untrack(|| self.now()).is_none() {
            self.end();
        } else {
            self.settle(gesture, Phase::Cancelled, move || {
                self.end();
            });
        }
    }

    fn settle(self, gesture: BackGesture, phase: Phase, done: impl FnOnce() + 'static) {
        self.held.set(Some(Held { gesture, phase }));
        let pace = (SECONDS_TO_SETTLE, CURVE_TO_SETTLE);
        animate_then(self.settled, 1.0, pace, done);
    }

    // Returns whether the finger had let go, so that the screen has to close.
    pub(super) fn end(self) -> bool {
        let Some(held) = self.held.get_untracked() else {
            return false;
        };
        stop_animation(self.settled);
        batch(|| {
            self.top.set(None);
            self.held.set(None);
            self.settled.set(0.0);
        });
        held.phase == Phase::Released
    }

    fn now(self) -> Option<BackLook> {
        let held = self.held.get()?;
        let gesture = held.gesture_at(self.settled.get());
        self.look.with_untracked(|look| look.as_ref()?.at(gesture))
    }

    fn part<Part>(
        self,
        at: f32,
        of_leaving: impl FnOnce(BackLook) -> Part,
        of_below: impl FnOnce(BackLook) -> Part,
    ) -> Option<Part> {
        let top = self.top.get()?;
        if at == top {
            self.now().map(of_leaving)
        } else if at == top - 1.0 {
            self.now().map(of_below)
        } else {
            None
        }
    }

    pub(super) fn screen(self, at: f32) -> Option<ScreenLook> {
        self.part(at, |look| look.leaving, |look| look.below)
    }

    pub(super) fn black_behind(self, at: f32) -> Option<f32> {
        self.part(at, |look| look.shade, |look| look.backdrop)
    }
}
