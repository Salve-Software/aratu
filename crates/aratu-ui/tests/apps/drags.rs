//! Which drags are for the app, and which for what another app has around it.

use aratu_shell::{Input, Pointer};
use aratu_ui::{
    Element, PanAxis, Stack, StackTransition, Transition, column, horizontal_scroll, row, scroll,
    stack, text,
};

use super::phone::{MIDDLE, Phone};

const LEFT: [f32; 2] = [-9.0, 1.0];
const RIGHT: [f32; 2] = [9.0, 1.0];
const UP: [f32; 2] = [1.0, -9.0];
const DOWN: [f32; 2] = [1.0, 9.0];

fn takes_after(scrolled: f32, root: impl FnOnce() -> Element + 'static) -> [bool; 4] {
    let mut phone = Phone::default();
    let screen = phone.open(root);
    let [x, y] = MIDDLE;
    let (dx, dy) = (0.0, -scrolled);
    phone.input(screen, Input::Scroll { x, y, dx, dy });
    [LEFT, RIGHT, UP, DOWN].map(|travel| phone.takes_drag(screen, travel))
}

fn takes(root: impl FnOnce() -> Element + 'static) -> [bool; 4] {
    takes_after(0.0, root)
}

#[test]
fn a_screen_that_moves_nothing_leaves_all_drags() {
    assert_eq!(takes(|| column().fill().child(text("Hello"))), [false; 4]);
    assert_eq!(takes(|| column().fill().on_tap(|| {})), [false; 4]);
}

#[test]
fn a_list_takes_the_drags_for_which_it_has_a_way_left() {
    let rows = |count| {
        move || {
            scroll()
                .fill()
                .children((0..count).map(|_| row().height(100.0)))
        }
    };
    assert_eq!(takes(rows(1)), [false; 4], "all of it is in sight");
    assert_eq!(takes(rows(9)), [false, false, true, false], "at its top");
    assert_eq!(takes_after(50.0, rows(9)), [false, false, true, true]);
    assert_eq!(takes_after(5_000.0, rows(9)), [false, false, false, true]);
    let across = || {
        let tiles = (0..9).map(|_| row().size(100.0, 300.0));
        horizontal_scroll().fill().children(tiles)
    };
    assert_eq!(takes(across), [true, false, false, false]);
}

#[test]
fn an_element_that_is_dragged_takes_the_drags_along_its_axis() {
    let slider = || column().fill().on_pan(PanAxis::Horizontal, |_| {});
    assert_eq!(takes(slider), [true, true, false, false]);
}

#[test]
fn a_stack_takes_the_swipe_back_once_it_has_a_screen_to_go_back_to() {
    let still = || StackTransition::new(Transition::still(), Transition::still());
    let screens = Stack::new(0).transition(still()).swipe_back(true);
    let root = move || {
        stack(screens, move |number| {
            column().fill().on_tap(move || screens.push(number + 1))
        })
    };
    let mut phone = Phone::default();
    let screen = phone.open(root);
    assert!(!phone.takes_drag(screen, RIGHT));
    phone.tap(screen);
    assert!(phone.takes_drag(screen, RIGHT));
    phone.input(screen, Input::Back);
    assert!(!phone.takes_drag(screen, RIGHT));
    phone.tap(screen);
    let _ = screens.swipe_back(false);
    assert!(!phone.takes_drag(screen, RIGHT));
}

#[test]
fn a_finger_that_draws_is_not_let_go() {
    let mut phone = Phone::default();
    let screen = phone.open(|| column().fill().on_touch(|_| {}));
    assert!(!phone.takes_drag(screen, DOWN));
    let ([x, y], pointer) = (MIDDLE, Pointer::Touch(0));
    phone.input(screen, Input::Down { x, y, pointer });
    assert!(phone.takes_drag(screen, DOWN));
    phone.input(screen, Input::Up { x, y, pointer });
    assert!(!phone.takes_drag(screen, DOWN));
}
