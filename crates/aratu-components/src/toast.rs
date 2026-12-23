//! A short message over the bottom of the window.

use std::time::Duration;

use aratu_ui::{
    Element, Insets, Justify, Rgba, Shadow, Signal, Spring, after, effect, memo, overlay, row,
    signal, spring, text, untrack, window_safe_area,
};

use crate::theme;

const VISIBLE: Duration = Duration::from_secs(3);
const MOTION: Spring = Spring::new(3.5, 0.9);

/// Shows a message for three seconds each time `message` is set, and then clears it. One in the
/// app is enough, and it can be anywhere in the tree.
#[track_caller]
pub fn toast(message: Signal<Option<String>>) -> Element {
    let shown = signal(0.0);
    let last = signal(String::new());
    effect(move || {
        let Some(new) = message.get() else {
            if untrack(|| shown.get()) != 0.0 {
                spring(shown, 0.0, MOTION);
            }
            return;
        };
        last.set(new);
        spring(shown, 1.0, MOTION);
        after(VISIBLE, move || message.set(None));
    });
    let is_mounted = memo(move || message.with(Option::is_some) || shown.get() > 0.0);
    overlay(
        move || is_mounted.get(),
        move || {
            let label = text(move || last.get())
                .font_size(15.0)
                .color(theme::background);
            let bubble = row()
                .max_width(480.0)
                .padding_edges(Insets::horizontal(18.0) + Insets::vertical(13.0))
                .radius(theme::radius())
                .background(theme::text)
                .shadow(Shadow {
                    color: Rgba::new(0, 0, 0, 60),
                    blur: 18.0,
                    offset: [0.0, 4.0],
                    spread: 0.0,
                })
                .opacity(move || shown.get().clamp(0.0, 1.0))
                .offset(move || [0.0, 24.0 * (1.0 - shown.get())])
                .child(label);
            row()
                .absolute()
                .left(20.0)
                .right(20.0)
                .bottom(|| window_safe_area().bottom + 76.0)
                .justify(Justify::Center)
                .child(bubble)
        },
    )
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
