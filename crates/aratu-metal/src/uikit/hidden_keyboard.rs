//! A keyboard that the app hides while its field goes on being edited. UIKit slides it away only as
//! a field is left, so the hidden one lets go of the focus, and takes it again without a keyboard.

use std::cell::{Cell, OnceCell};

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};

use super::{VIEW, editor};
#[cfg(hosted)]
use crate::host::turns::Kept;

#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Shown,
    Leaving,
    Hidden,
}

thread_local! {
    static STAGE: Cell<Stage> = const { Cell::new(Stage::Shown) };
    static IS_QUIET: Cell<bool> = const { Cell::new(false) };
    static NOTHING: OnceCell<Retained<AnyObject>> = const { OnceCell::new() };
}

#[cfg(hosted)]
pub(super) fn keep_per_app(kept: &mut Kept) {
    kept.cell(&STAGE, Stage::Shown);
    kept.cell(&IS_QUIET, false);
}

/// Hides the keyboard, and the field goes on being edited. Must run on the main thread.
pub fn hide_keyboard() {
    if STAGE.get() != Stage::Shown || !editor::is_editing() {
        return;
    }
    let view = VIEW.with_borrow(Clone::clone);
    if view.is_some_and(|view| view.is_keyboard_shown()) {
        STAGE.set(Stage::Leaving);
        quietly(editor::let_go_of_focus);
    } else {
        STAGE.set(Stage::Hidden);
        quietly(editor::take_focus);
    }
}

/// Shows the keyboard that `hide_keyboard` hid. Must run on the main thread.
pub fn show_keyboard() {
    if STAGE.replace(Stage::Shown) != Stage::Shown {
        quietly(editor::take_focus);
    }
}

pub(super) fn keyboard_left() {
    if STAGE.get() == Stage::Leaving {
        STAGE.set(Stage::Hidden);
        quietly(editor::take_focus);
        editor::report_changes();
    }
}

pub(super) fn end() {
    STAGE.set(Stage::Shown);
}

pub(super) fn is_leaving() -> bool {
    STAGE.get() == Stage::Leaving
}

pub(super) fn is_quiet() -> bool {
    IS_QUIET.get()
}

pub(super) fn is_gone() -> bool {
    STAGE.get() != Stage::Shown
}

pub(super) fn view_instead() -> Option<Retained<AnyObject>> {
    // SAFETY: `UIView` has `new`, and UIKit asks for this view on the main thread.
    let empty = || unsafe { msg_send![class!(UIView), new] };
    is_gone().then(|| NOTHING.with(|nothing| nothing.get_or_init(empty).clone()))
}

pub(super) fn quietly(change_focus: impl FnOnce()) {
    let was_quiet = IS_QUIET.replace(true);
    change_focus();
    IS_QUIET.set(was_quiet);
}
