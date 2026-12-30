//! The iOS host: one full-screen view.

mod access;
mod appearance;
mod bars;
mod drags;
mod editor;
pub mod haptics;
mod hidden_keyboard;
#[cfg(hosted)]
mod hosted;
mod keyboard;
mod keyboard_drag;
mod keyboard_row;
mod loupe;
mod menu;
mod notifications;
mod paste;
mod pen;
mod preferences;
mod scenes;
mod scroller;
mod status_bar;
mod view;

use std::cell::RefCell;

use objc2::rc::Retained;
use objc2::runtime::NSObject;
use objc2::{MainThreadOnly, extern_class};
#[cfg(not(hosted))]
use objc2::{msg_send, runtime::AnyObject};

#[cfg(not(hosted))]
use crate::host::turns::AppId;
#[cfg(hosted)]
use crate::host::turns::Kept;
use crate::host::{after_host, with_host};
#[cfg(hosted)]
use hosted::{app_of, controller_of};
use view::AratuView;

pub use access::{
    access_changed, announce, announce_changes, announce_screen, is_screen_reader_on,
};
pub use appearance::update_appearance;
pub use bars::{set_bars_hidden, set_status_bar};
pub use editor::{FormField, edit, end_form, leave_done_fields, show_form, stop_editing};
pub use hidden_keyboard::{hide_keyboard, show_keyboard};
#[cfg(hosted)]
pub use hosted::{around, open_view};
pub use keyboard::is_keyboard_moving;
pub use loupe::{hide_loupe, show_loupe};
pub use menu::{hide_menu, show_menu};
pub use paste::{PasteButton, PasteLook};
pub use pen::{next_presentation, set_shows_sooner};
#[doc(hidden)]
pub use scenes::add_to_delegate;
pub use scenes::run;

/// How UIKit edits a field: with which `UITextInputTraits`, in how many lines, with which button over a
/// keyboard that has no return key, and with the number of one that it may fill in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FieldTraits {
    pub number: Option<u32>,
    pub content: Option<&'static str>,
    pub keyboard: isize,
    pub button: Option<&'static str>,
    pub capitals: isize,
    pub return_key: isize,
    pub corrects: bool,
    pub secure: bool,
    pub multiline: bool,
    pub read_only: bool,
}

/// A field whose text has styles, which does what UIKit cannot, with what it can take back.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StyledField {
    pub can_undo: bool,
    pub can_redo: bool,
}

impl FieldTraits {
    pub(crate) fn uses_text_view(self) -> bool {
        self.multiline || self.read_only
    }
}

thread_local! {
    static VIEW: RefCell<Option<Retained<AratuView>>> = const { RefCell::new(None) };
}

#[cfg(hosted)]
fn keep_per_app(kept: &mut Kept, view: &Retained<AratuView>) {
    kept.ref_cell(&VIEW, Some(view.clone()));
    access::keep_per_app(kept);
    bars::keep_per_app(kept);
    editor::keep_per_app(kept);
    hidden_keyboard::keep_per_app(kept);
    loupe::keep_per_app(kept);
    menu::keep_per_app(kept);
}

// There is one app, and all of UIKit that calls back is in its view.
#[cfg(not(hosted))]
fn app_of(_: &AnyObject) -> AppId {
    AppId::current()
}

#[cfg(not(hosted))]
fn controller_of(view: &AratuView) -> Option<Retained<AnyObject>> {
    // SAFETY: UIKit has these getters, which may return nil.
    unsafe {
        let window: Option<Retained<AnyObject>> = msg_send![view, window];
        window.and_then(|window| msg_send![&*window, rootViewController])
    }
}

pub(crate) fn glass_left() {
    after_host(|| {
        if let Some(view) = VIEW.with_borrow(Clone::clone) {
            view.cancel_touches_on_glass_that_left();
        }
    });
}

/// Follows the keyboard and calls the host's `refreshed`, for a clock.
pub fn refresh() {
    if let Some(view) = VIEW.with_borrow(Clone::clone) {
        view.follow_keyboard();
    }
    with_host(|host| host.vsync());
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

extern_class!(
    #[unsafe(super(View, Responder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "UIScrollView"]
    struct ScrollView;
);
