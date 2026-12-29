//! A question in the middle of the window.

mod answers;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use aratu_ui::{
    Element, HitTest, Ignorable, Insets, Rgba, Shadow, Signal, Spring, TextAlign, column, effect,
    hide_keyboard, memo, on_back, overlay, prefers_reduced_motion, row, scroll, show_keyboard,
    signal, spring, untrack, window_safe_area, window_size,
};

use crate::button::{ButtonKind, button};
use crate::sheet::{SCRIM, SCRIM_OPACITY, keyboard_height};
use crate::text::{caption, heading};
use crate::theme;
use answers::Answers;

const MOTION: Spring = Spring::new(4.0, 1.0);
const MARGIN: f32 = 16.0;
const NEARLY_CLOSED: f32 = 0.05;

type Handler = Rc<RefCell<dyn FnMut()>>;

/// A dialog that is being described. It becomes an element when it is given to a parent.
#[must_use]
pub struct Dialog {
    is_open: Signal<bool>,
    title: String,
    message: Option<String>,
    actions: Vec<(String, ButtonKind, Handler)>,
}

/// A dialog over the app while `is_open` is true. Any of its actions closes it, and a keyboard that it
/// covered comes back. It can be anywhere in the tree, where it takes no space.
pub fn dialog(is_open: Signal<bool>, title: impl Into<String>) -> Dialog {
    Dialog {
        is_open,
        title: title.into(),
        message: None,
        actions: Vec::new(),
    }
}

impl Dialog {
    pub fn message(mut self, message: impl Into<String>) -> Self {
        self.message = Some(message.into());
        self
    }

    /// Adds a button. The last one is the one that is expected to be tapped.
    pub fn action<R: Ignorable>(
        mut self,
        label: impl Into<String>,
        kind: ButtonKind,
        mut on_tap: impl FnMut() -> R + 'static,
    ) -> Self {
        let handler: Handler = Rc::new(RefCell::new(move || {
            on_tap();
        }));
        self.actions.push((label.into(), kind, handler));
        self
    }
}

impl From<Dialog> for Element {
    #[track_caller]
    fn from(dialog: Dialog) -> Self {
        let is_open = dialog.is_open;
        let shown = signal(if is_open.get_untracked() { 1.0 } else { 0.0 });
        let covers_keyboard = Cell::new(false);
        effect(move || {
            if is_open.get() {
                covers_keyboard.set(untrack(keyboard_height) > 0.0);
                hide_keyboard();
                spring(shown, 1.0, MOTION);
            } else {
                if covers_keyboard.take() {
                    show_keyboard();
                }
                spring(shown, 0.0, MOTION);
            }
        });
        let is_mounted = memo(move || is_open.get() || shown.get() > 0.0);
        overlay(
            move || is_mounted.get(),
            move || open_dialog(&dialog, shown),
        )
    }
}

fn open_dialog(dialog: &Dialog, shown: Signal<f32>) -> Element {
    let is_open = dialog.is_open;
    on_back(move || is_open.get(), move || is_open.set(false));
    let opacity = move || shown.get().clamp(0.0, 1.0);
    let scrim = row()
        .absolute()
        .inset(0.0)
        .background(SCRIM)
        .opacity(move || opacity() * SCRIM_OPACITY)
        .on_tap(|| {})
        .accessibility_hidden();

    let buttons = dialog.actions.iter().map(|(label, kind, handler)| {
        let handler = Rc::clone(handler);
        let action = button(label.clone()).kind(*kind).on_tap(move || {
            if is_open.get_untracked() {
                is_open.set(false);
                (handler.borrow_mut())();
            }
        });
        Element::from(action)
    });
    let actions = column()
        .shrink(0.0)
        .arrange(Rc::new(Answers))
        .children(buttons);
    let message = dialog.message.as_ref().map(|message| {
        let message = caption(message.clone()).font_size(15.0);
        message.text_align(TextAlign::Center)
    });
    let title = heading(dialog.title.clone()).text_align(TextAlign::Center);
    let texts = column().gap(10.0).child(title).children(message);
    let card = column()
        .flex(1.0)
        .max_width(340.0)
        .max_height(|| window_size()[1] - area().top - area().bottom)
        .padding(22.0)
        .gap(10.0)
        .radius(24.0)
        .background(theme::surface)
        .shadow(Shadow {
            color: Rgba::new(0, 0, 0, 60),
            blur: 32.0,
            offset: [0.0, 8.0],
            spread: 0.0,
        })
        .opacity(opacity)
        .child(scroll().child(texts))
        .child(row().height(6.0).shrink(0.0))
        .child(actions);
    let card = theme::outlined_for_contrast(card);
    let card = if untrack(prefers_reduced_motion) {
        card
    } else {
        card.scale(move || 0.94 + 0.06 * shown.get())
    };
    let is_seen = memo(move || is_open.get() || shown.get() > NEARLY_CLOSED);
    column()
        .absolute()
        .inset(0.0)
        .hit_test(move || {
            if is_seen.get() {
                HitTest::Boxes
            } else {
                HitTest::Nothing
            }
        })
        .accessibility_modal()
        .child(scrim)
        .child(
            row()
                .absolute()
                .inset(0.0)
                .center()
                .padding_edges(area)
                .child(card),
        )
}

fn area() -> Insets {
    window_safe_area() + Insets::horizontal(2.0 * MARGIN) + Insets::vertical(MARGIN)
}

#[cfg(test)]
mod tests {
    use aratu_ui::{Headless, text};

    use super::*;

    #[test]
    fn a_dialog_that_is_closed_at_once_does_not_stay() {
        let is_open = signal(false);
        let mut app = Headless::new(400.0, 800.0, 1.0, move || {
            column().fill().child(dialog(is_open, "Delete the note?"))
        });
        is_open.set(true);
        is_open.set(false);
        app.settle();
        assert!(app.find("Delete the note?").is_none());
    }

    #[test]
    fn an_action_runs_and_closes_the_dialog() {
        let (is_open, deleted) = (signal(true), signal(0));
        let mut app = Headless::new(400.0, 800.0, 1.0, move || {
            let question = dialog(is_open, "Delete the note?")
                .message("It cannot be undone.")
                .action("Keep", ButtonKind::Secondary, || {})
                .action("Delete", ButtonKind::Danger, move || {
                    deleted.update(|deleted| *deleted += 1);
                });
            column().fill().child(text("Notes")).child(question)
        });
        app.settle();
        let expected = ["Delete the note?", "It cannot be undone.", "Keep", "Delete"];
        assert_eq!(app.read(), expected);

        app.tap("Delete");
        app.settle();
        assert_eq!((is_open.get(), deleted.get()), (false, 1));
        assert_eq!(app.read(), ["Notes"]);
    }
}
