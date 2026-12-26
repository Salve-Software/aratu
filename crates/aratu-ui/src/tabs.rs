//! Screens side by side, of which one is visible.

use std::rc::Rc;

use aratu_reactive::{Signal, context, effect, provide, signal};

use crate::back::{Visibility, on_back};
use crate::host::text_input;
use crate::{Element, column, show};

/// Shows one of `count` screens. Each is mounted when it is first selected, and stays mounted to
/// keep its state. Going back from another screen selects the first one.
#[track_caller]
pub fn tabs(
    selected: Signal<usize>,
    count: usize,
    screen: impl Fn(usize) -> Element + 'static,
) -> Element {
    on_back(move || selected.get() != 0, move || selected.set(0));
    let mut previous = selected.get_untracked();
    effect(move || {
        if std::mem::replace(&mut previous, selected.get()) != previous {
            text_input::leave_field();
        }
    });
    let screen = Rc::new(screen);
    let screens = (0..count).map(|index| {
        let screen = Rc::clone(&screen);
        tab(selected, index, move || screen(index))
    });
    column().fill().children(screens)
}

fn tab(selected: Signal<usize>, index: usize, screen: impl Fn() -> Element + 'static) -> Element {
    let is_selected = move || selected.get() == index;
    let is_mounted = signal(false);
    effect(move || {
        if is_selected() {
            is_mounted.set(true);
        }
    });
    let content = move || {
        let around = context::<Visibility>();
        provide(Visibility(Box::new(move || {
            is_selected() && around.as_ref().is_none_or(|around| (around.0)())
        })));
        column()
            .absolute()
            .inset(0.0)
            .opacity(move || if is_selected() { 1.0 } else { 0.0 })
            .child(screen().filling_screen())
    };
    show(move || is_mounted.get(), content)
        .absolute()
        .inset(0.0)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;
    use crate::{Headless, row, text};

    #[test]
    fn a_screen_is_mounted_once_and_keeps_its_state() {
        let selected = signal(0);
        let mounted = Rc::new(RefCell::new(Vec::new()));
        let log = Rc::clone(&mounted);
        let mut app = Headless::new(400.0, 800.0, 1.0, move || {
            tabs(selected, 3, move |index| {
                log.borrow_mut().push(index);
                let taps = signal(0);
                row()
                    .on_tap(move || taps.update(|taps| *taps += 1))
                    .child(text(move || format!("{index}: {}", taps.get())))
            })
        });
        app.tap("0: 0");
        assert_eq!(app.read(), ["0: 1"]);

        selected.set(2);
        app.settle();
        assert_eq!(app.read(), ["2: 0"]);
        assert_eq!(*mounted.borrow(), [0, 2]);

        assert!(app.go_back());
        app.settle();
        assert_eq!(app.read(), ["0: 1"]);
        assert_eq!(*mounted.borrow(), [0, 2]);
        assert!(!app.go_back());
    }

    #[test]
    fn only_the_visible_screen_handles_back() {
        let (selected, handled) = (signal(0), signal(0));
        let mut app = Headless::new(400.0, 800.0, 1.0, move || {
            tabs(selected, 2, move |index| {
                on_back(|| true, move || handled.set(index + 1));
                text(format!("Tab {index}"))
            })
        });
        selected.set(1);
        app.settle();
        selected.set(0);
        app.settle();
        app.go_back();
        assert_eq!(handled.get(), 1);
    }
}
