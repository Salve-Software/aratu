//! Whether the window is light or dark, with the keyboard, the menus and the bars over it.

use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;

use super::VIEW;
use crate::host::{after_host, with_host};

const AS_THE_SYSTEM: isize = 0;
const LIGHT: isize = 1;
const DARK: isize = 2;

// A window, or the controller of a view in the window of another app.
pub(super) fn dress(dressed: &AnyObject) {
    let mut forced = None;
    with_host(|host| forced = host.forced_dark());
    let style = match forced {
        None => AS_THE_SYSTEM,
        Some(false) => LIGHT,
        Some(true) => DARK,
    };
    // SAFETY: a window and a view controller have the setter, and this is the main thread.
    unsafe { msg_send![dressed, setOverrideUserInterfaceStyle: style] }
}

/// Asks the host again whether it is light or dark.
pub fn update_appearance() {
    after_host(|| {
        let Some(view) = VIEW.with_borrow(Clone::clone) else {
            return;
        };
        #[cfg(not(hosted))]
        // SAFETY: the view is a `UIView`, whose window may be nil.
        let dressed: Option<Retained<AnyObject>> = unsafe { msg_send![&*view, window] };
        #[cfg(hosted)]
        let dressed: Option<Retained<AnyObject>> = super::controller_of(&view);
        if let Some(dressed) = dressed {
            dress(&dressed);
        }
    });
}
