//! Light or dark, as the system is or as the app chose.

use std::cell::Cell;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Appearance {
    #[default]
    Light,
    Dark,
}

thread_local! {
    static CHOSEN: Cell<Option<Appearance>> = const { Cell::new(None) };
}

/// Makes the app light or dark, whatever the system is, along with what the system shows in it: its
/// bars, menus and dialogs. `None` follows the system, as an app does at first.
pub fn set_appearance(choice: Option<Appearance>) {
    CHOSEN.set(choice);
    #[cfg(target_os = "ios")]
    aratu_metal::uikit::update_appearance();
    #[cfg(target_os = "macos")]
    aratu_metal::appkit::update_appearance();
}

#[doc(hidden)]
pub fn chosen_appearance() -> Option<Appearance> {
    CHOSEN.get()
}
