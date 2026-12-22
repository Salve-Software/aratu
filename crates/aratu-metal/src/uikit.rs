//! The iPhone's host: one view for the whole window, and what the system says to it.

mod access;
mod editor;
mod keyboard;
mod loupe;
mod menu;
mod scenes;
mod surface;

use std::cell::RefCell;

use objc2::rc::Retained;
use objc2::runtime::NSObject;
use objc2::{MainThreadOnly, extern_class};

use crate::host::with_host;
use surface::Surface;

pub use access::{access_changed, is_read_aloud, read_again, screen_changed};
pub use editor::{edit, stop_editing};
pub use keyboard::keyboard_moves;
pub use loupe::{hide_loupe, show_loupe};
pub use menu::{hide_menu, show_menu};
pub use scenes::run;

/// How UIKit edits a field: its `UIKeyboardType`, whether it corrects, hides, wraps or keeps text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FieldKind {
    pub keyboard: isize,
    pub corrects: bool,
    pub secure: bool,
    pub multiline: bool,
    pub read_only: bool,
}

impl FieldKind {
    /// Whether a text view edits it: one with lines, or one that only selects, as text views do.
    pub(crate) fn pages(self) -> bool {
        self.multiline || self.read_only
    }
}

thread_local! {
    static VIEW: RefCell<Option<Retained<Surface>>> = const { RefCell::new(None) };
}

/// RegionMoves the safe area to where the keyboard is and calls the host's `refreshed`, for a clock.
pub fn refresh() {
    if let Some(view) = VIEW.with_borrow(Clone::clone) {
        view.follow();
    }
    with_host(|host| host.refreshed());
}

extern_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[derive(Debug, PartialEq, Eq, Hash)]
    #[name = "UIResponder"]
    pub(crate) struct Responder;
);

extern_class!(
    #[unsafe(super(Responder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[derive(Debug, PartialEq, Eq, Hash)]
    #[name = "UIView"]
    pub(crate) struct View;
);
