//! A short message over the bottom of the window.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use aratu_ui::{
    Align, Element, Ignorable, Insets, Justify, Pan, PanAxis, PanPhase, Rgba, Shadow, Signal,
    Spring, TextAlign, Transition, Weight, after, announce, effect, is_screen_reader_on, overlay,
    row, signal, spring_from, text, window_safe_area,
};

use crate::beside::Beside;
use crate::button::{PRESSED_SHADE, show_press};
use crate::navigation::tab_bar_height;
use crate::theme;

const ABOVE_TABS: f32 = 20.0;
const COMES_FROM: f32 = 24.0;
const TIME_TO_READ: Duration = Duration::from_secs(3);
const TIME_TO_ACT: Duration = Duration::from_secs(6);
const TIME_TO_GET_THERE: Duration = Duration::from_mins(1);
const FAR_ENOUGH: f32 = 20.0;
const FAST_ENOUGH: f32 = 400.0;
const MOTION: Spring = Spring::new(3.5, 0.9);

type Handler = Rc<Cell<Option<Box<dyn FnOnce()>>>>;

/// What a toast says, and what it offers to do about it.
#[derive(Clone)]
#[must_use]
pub struct Toast {
    text: String,
    action: Option<(String, Handler)>,
    duration: Option<Duration>,
}

impl Toast {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            action: None,
            duration: None,
        }
    }

    /// Adds a button, such as one that takes back what was done. A tap on it closes the toast.
    pub fn action<R: Ignorable>(
        mut self,
        label: impl Into<String>,
        on_tap: impl FnOnce() -> R + 'static,
    ) -> Self {
        let handler = move || {
            on_tap();
        };
        let handler: Handler = Rc::new(Cell::new(Some(Box::new(handler))));
        self.action = Some((label.into(), handler));
        self
    }

    /// Sets how long it stays, which is three seconds if not set, and six with an action. With an action it
    /// stays a minute at least while a screen reader is on, whose user has to get to the button first.
    pub fn duration(mut self, duration: Duration) -> Self {
        self.duration = Some(duration);
        self
    }

    fn time(&self) -> Duration {
        if self.action.is_none() {
            return self.duration.unwrap_or(TIME_TO_READ);
        }
        let time = self.duration.unwrap_or(TIME_TO_ACT);
        if is_screen_reader_on() {
            time.max(TIME_TO_GET_THERE)
        } else {
            time
        }
    }

    fn said(&self) -> String {
        match &self.action {
            Some((label, _)) => format!("{}, {label}", self.text),
            None => self.text.clone(),
        }
    }
}

// Each action is one of its own, so that a second "Deleted" is another toast.
impl PartialEq for Toast {
    fn eq(&self, other: &Self) -> bool {
        let is_same_action = match (&self.action, &other.action) {
            (Some((_, one)), Some((_, other))) => Rc::ptr_eq(one, other),
            (one, other) => one.is_none() && other.is_none(),
        };
        is_same_action && self.text == other.text && self.duration == other.duration
    }
}

impl From<String> for Toast {
    fn from(text: String) -> Self {
        Self::new(text)
    }
}

impl From<&str> for Toast {
    fn from(text: &str) -> Self {
        Self::new(text)
    }
}

/// Shows a message for a while each time `message` is set, and then clears it: a text, or a `Toast`
/// with a button. A new one takes the place of the last. One `toast` in the app is enough, anywhere.
#[track_caller]
pub fn toast<T>(message: Signal<Option<T>>) -> Element
where
    T: Into<Toast> + Clone + PartialEq + 'static,
{
    let last: Signal<Option<(u64, Toast)>> = signal(None);
    let is_held = signal(false);
    let count = Cell::new(0);
    effect(move || {
        if let Some(new) = message.get() {
            let toast: Toast = new.into();
            announce(toast.said());
            count.set(count.get() + 1);
            is_held.set(false);
            last.set(Some((count.get(), toast)));
        }
    });
    effect(move || {
        let time = last.with(|last| last.as_ref().map(|(_, toast)| toast.time()));
        let is_waiting = message.with(Option::is_some) && !is_held.get();
        if let Some(time) = time.filter(|_| is_waiting) {
            after(time, move || message.set(None));
        }
    });
    let transition = Transition::fade().offset([0.0, COMES_FROM]).spring(MOTION);
    overlay(
        move || message.with(Option::is_some),
        move || {
            let numbers =
                move || last.with(|last| last.iter().map(|(number, _)| *number).collect());
            let show = move |_| {
                let toast = last.with_untracked(|last| last.as_ref().map(|(_, it)| it.clone()));
                let toast = toast.expect("a toast with a number");
                bubble(toast, is_held, move || message.set(None)).transition(transition)
            };
            row()
                .absolute()
                .left(20.0)
                .right(20.0)
                .bottom(|| window_safe_area().bottom + tab_bar_height() + ABOVE_TABS)
                .justify(Justify::Center)
                .transition(transition)
                .each_value(numbers, show)
        },
    )
}

fn bubble(toast: Toast, is_held: Signal<bool>, close: impl Fn() + Copy + 'static) -> Element {
    let words = text(toast.text)
        .font_size(15.0)
        .color(theme::background)
        .padding_edges(Insets::vertical(13.0));
    let bubble = row()
        .max_width(480.0)
        .radius(theme::radius())
        .background(theme::text)
        .shadow(Shadow {
            color: Rgba::new(0, 0, 0, 60),
            blur: 18.0,
            offset: [0.0, 4.0],
            spread: 0.0,
        });
    let Some((label, handler)) = toast.action else {
        return bubble.padding_edges(Insets::horizontal(18.0)).child(words);
    };
    let (dragged, act) = (signal(0.0), action_button(label, is_held, close, handler));
    let sides = Insets {
        left: 18.0,
        right: 6.0,
        ..Insets::default()
    };
    let beside = Beside {
        gap: 6.0,
        gap_below: 0.0,
        align_below: Align::End,
    };
    let line = row().arrange(Rc::new(beside)).child(words).child(act);
    bubble
        .padding_edges(sides)
        .offset(move || [0.0, dragged.get()])
        .on_pan(PanAxis::Vertical, move |pan| drag(pan, dragged, close))
        .child(line)
}

fn drag(pan: Pan, dragged: Signal<f32>, close: impl Fn()) {
    let (down, speed) = (pan.by[1].max(0.0), pan.speed[1]);
    match pan.phase {
        PanPhase::Moved => dragged.set(down),
        PanPhase::Released if down > FAR_ENOUGH || speed > FAST_ENOUGH => close(),
        PanPhase::Released | PanPhase::Cancelled => spring_from(dragged, 0.0, 0.0, MOTION),
    }
}

fn action_button(
    label: String,
    is_held: Signal<bool>,
    close: impl Fn() + 'static,
    handler: Handler,
) -> Element {
    let press = signal(0.0);
    let label = text(label)
        .font_size(15.0)
        .weight(Weight::SEMIBOLD)
        .text_align(TextAlign::Center)
        .color(theme::accent_on_text);
    row()
        .min_height(44.0)
        .center()
        .padding_edges(Insets::horizontal(12.0) + Insets::vertical(8.0))
        .radius(theme::radius() - 4.0)
        .background(move || theme::background().with_opacity(press.get() * PRESSED_SHADE))
        .on_press(move |is_down| {
            show_press(press, is_down);
            is_held.set(is_down);
        })
        .on_tap(move || {
            close();
            if let Some(handler) = handler.take() {
                handler();
            }
        })
        .child(label)
}

#[cfg(test)]
mod tests {
    use aratu_ui::{Headless, column};

    use super::*;

    #[test]
    fn a_message_leaves_after_three_seconds() {
        let message = signal(None);
        let mut app = Headless::new(400.0, 800.0, 1.0, move || {
            column().fill().child(toast(message))
        });
        message.set(Some("Saved".to_owned()));
        app.advance(1.0);
        assert_eq!(app.read(), ["Saved"]);
        message.set(Some("Sent".to_owned()));
        app.advance(2.5);
        assert_eq!(app.read(), ["Sent"], "the time starts again");
        app.advance(1.5);
        assert!(app.read().is_empty());
        assert_eq!(message.get(), None);
    }
}
