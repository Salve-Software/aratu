//! How a control looks and behaves while it is disabled.

use std::rc::Rc;

use aratu_ui::{Element, HitTest, Rgba, Signal, animate, effect, row, signal, untrack};

use crate::badge::Badge;
use crate::theme;

const FADED: f32 = 0.45;
const FADED_WORDS: f32 = 0.6;
const FADE_SECONDS: f32 = 0.2;

pub(crate) type Condition = Box<dyn Fn() -> bool>;

#[derive(Clone)]
struct State {
    is_disabled: Rc<dyn Fn() -> bool>,
    shown: Signal<f32>,
}

#[derive(Clone)]
pub(crate) struct Disabled(Option<State>);

impl Disabled {
    pub(crate) fn when(condition: Option<Condition>) -> Self {
        Self(condition.map(|condition| {
            let is_disabled: Rc<dyn Fn() -> bool> = condition.into();
            let shown = signal(degree(untrack(&*is_disabled)));
            let now = Rc::clone(&is_disabled);
            effect(move || {
                let target = degree(now());
                if shown.get_untracked() != target {
                    animate(shown, target, FADE_SECONDS);
                }
            });
            State { is_disabled, shown }
        }))
    }

    pub(crate) fn condition(&self) -> Option<Condition> {
        let State { is_disabled, .. } = self.0.clone()?;
        Some(Box::new(move || is_disabled()))
    }

    pub(crate) fn holds(&self) -> bool {
        let state = self.0.as_ref();
        state.is_some_and(|state| (state.is_disabled)())
    }

    pub(crate) fn is_now(&self) -> bool {
        untrack(|| self.holds())
    }

    pub(crate) fn opacity(&self) -> f32 {
        let shown = self.0.as_ref().map_or(0.0, |state| state.shown.get());
        1.0 - (1.0 - FADED) * shown
    }

    // A knob covers its track, which would show through one that is faded.
    pub(crate) fn knob(&self, knob: Element) -> Element {
        self.change(knob.background(Rgba::WHITE), |knob, _| {
            let disabled = self.clone();
            let faded = move || 1.0 - disabled.opacity();
            knob.background(move || Rgba::WHITE.mix(theme::surface(), faded()))
        })
    }

    pub(crate) fn guard<A>(&self, mut handler: impl FnMut(A) + 'static) -> impl FnMut(A) + 'static {
        let disabled = self.clone();
        move |argument| {
            if !disabled.is_now() {
                handler(argument);
            }
        }
    }

    pub(crate) fn end_focus(&self, is_focused: Signal<bool>) {
        if let Some(State { is_disabled, .. }) = self.0.clone() {
            effect(move || {
                if is_disabled() && is_focused.get() {
                    is_focused.set(false);
                }
            });
        }
    }

    pub(crate) fn tell(&self, element: Element) -> Element {
        self.change(element, |element, State { is_disabled, .. }| {
            element.accessibility_disabled(move || is_disabled())
        })
    }

    pub(crate) fn fade(&self, element: Element) -> Element {
        self.change(element, |element, _| {
            let disabled = self.clone();
            element.opacity(move || disabled.opacity())
        })
    }

    pub(crate) fn mute(
        &self,
        text: Element,
        usual: fn() -> Rgba,
        off: impl Fn() -> Rgba + 'static,
    ) -> Element {
        self.change(text, |text, State { shown, .. }| {
            text.color(move || usual().mix(off(), shown.get()))
        })
    }

    pub(crate) fn mute_badge(&self, badge: Badge) -> Badge {
        match self.0.clone() {
            Some(State { shown, .. }) => {
                badge.color(move || theme::danger().mix(theme::muted_text(), shown.get()))
            }
            None => badge,
        }
    }

    pub(crate) fn fill(&self, element: Element, usual: fn() -> Rgba, off: fn() -> Rgba) -> Element {
        self.change(element, |element, State { shown, .. }| {
            element.background(move || usual().mix(off(), shown.get()))
        })
    }

    pub(crate) fn turn_off(&self, element: Element) -> Element {
        self.change(element, |element, State { shown, .. }| {
            let element = self.keep_fingers_out(row().center().child(element));
            element.opacity(move || 1.0 - (1.0 - FADED_WORDS) * shown.get())
        })
    }

    pub(crate) fn keep_fingers_out(&self, element: Element) -> Element {
        self.change(element, |element, State { is_disabled, .. }| {
            element.hit_test(move || {
                if is_disabled() {
                    HitTest::Nothing
                } else {
                    HitTest::Boxes
                }
            })
        })
    }

    fn change(&self, element: Element, change: impl FnOnce(Element, State) -> Element) -> Element {
        match self.0.clone() {
            Some(state) => change(element, state),
            None => element,
        }
    }
}

fn degree(is_disabled: bool) -> f32 {
    if is_disabled { 1.0 } else { 0.0 }
}
