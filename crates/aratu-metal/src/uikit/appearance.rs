//! Whether the window is light or dark, with the keyboard, the menus and the bars over it.

use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;

use super::VIEW;
use crate::host::{after_host, with_host};

const AS_THE_SYSTEM: isize = 0;
const LIGHT: isize = 1;
const DARK: isize = 2;

pub(super) fn dress(window: &AnyObject) {
    let mut forced = None;
    with_host(|host| forced = host.forced_dark());
    let style = match forced {
        None => AS_THE_SYSTEM,
        Some(false) => LIGHT,
        Some(true) => DARK,
    };
    // SAFETY: the object is a `UIWindow`, on the main thread.
    unsafe { msg_send![window, setOverrideUserInterfaceStyle: style] }
}

/// Asks the host again whether it is light or dark.
pub fn update_appearance() {
    after_host(|| {
        let Some(view) = VIEW.with_borrow(Clone::clone) else {
            return;
        };
        // SAFETY: the view is a `UIView`, whose window may be nil.
        let window: Option<Retained<AnyObject>> = unsafe { msg_send![&*view, window] };
        if let Some(window) = window {
            dress(&window);
        }
    });
}
