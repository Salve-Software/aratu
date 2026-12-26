//! A question in the middle of the window.

use std::cell::RefCell;
use std::rc::Rc;

use aratu_ui::{
    Element, Insets, Rgba, Shadow, Signal, Spring, TextAlign, column, effect, memo, on_back,
    overlay, row, signal, spring,
};

use crate::button::{ButtonKind, button};
use crate::sheet::{SCRIM, SCRIM_OPACITY};
use crate::text::{caption, heading};
use crate::theme;

const MOTION: Spring = Spring::new(4.0, 1.0);

type Handler = Rc<RefCell<dyn FnMut()>>;

/// A dialog that is being described. It becomes an element when it is given to a parent.
#[must_use]
pub struct Dialog {
    is_open: Signal<bool>,
    title: String,
    message: Option<String>,
    actions: Vec<(String, ButtonKind, Handler)>,
}

/// A dialog over the app while `is_open` is true. Any of its actions closes it. It can be anywhere
/// in the tree, where it takes no space.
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
    pub fn action(
        mut self,
        label: impl Into<String>,
        kind: ButtonKind,
        on_tap: impl FnMut() + 'static,
    ) -> Self {
        let handler: Handler = Rc::new(RefCell::new(on_tap));
        self.actions.push((label.into(), kind, handler));
        self
    }
}

impl From<Dialog> for Element {
    #[track_caller]
    fn from(dialog: Dialog) -> Self {
        let is_open = dialog.is_open;
        let shown = signal(if is_open.get_untracked() { 1.0 } else { 0.0 });
        effect(move || {
            let target = if is_open.get() { 1.0 } else { 0.0 };
            spring(shown, target, MOTION);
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
            is_open.set(false);
            (handler.borrow_mut())();
        });
        Element::from(action)
    });
    let buttons: Vec<Element> = buttons.collect();
    let actions = if buttons.len() == 2 {
        let halves = buttons.into_iter().map(|button| button.flex(1.0));
        row().gap(10.0).children(halves)
    } else {
        column().gap(10.0).children(buttons.into_iter().rev())
    };
    let message = dialog.message.as_ref().map(|message| {
        let message = caption(message.clone()).font_size(15.0);
        message.text_align(TextAlign::Center)
    });
    let card = column()
        .flex(1.0)
        .max_width(340.0)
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
        .scale(move || 0.94 + 0.06 * shown.get())
        .opacity(opacity)
        .child(heading(dialog.title.clone()).text_align(TextAlign::Center))
        .children(message)
        .child(row().height(6.0))
        .child(actions);
    column()
        .absolute()
        .inset(0.0)
        .accessibility_modal()
        .child(scrim)
        .child(
            row()
                .absolute()
                .inset(0.0)
                .center()
                .padding_edges(Insets::horizontal(32.0))
                .child(card),
        )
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
