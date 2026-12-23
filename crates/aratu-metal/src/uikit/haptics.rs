//! The feedback generators.

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};

pub fn selection_changed() {
    // SAFETY: the generator has this method, and this is the main thread.
    unsafe {
        let generator: Retained<AnyObject> = msg_send![class!(UISelectionFeedbackGenerator), new];
        let _: () = msg_send![&*generator, selectionChanged];
    }
}

/// Plays an impact with a `UIImpactFeedbackStyle`.
pub fn impact(style: isize) {
    // SAFETY: the generator has these methods, and this is the main thread.
    unsafe {
        let generator: Retained<AnyObject> = msg_send![
            msg_send![class!(UIImpactFeedbackGenerator), alloc],
            initWithStyle: style
        ];
        let _: () = msg_send![&*generator, impactOccurred];
    }
}

/// Plays a `UINotificationFeedbackType`.
pub fn notification(kind: isize) {
    // SAFETY: the generator has this method, and this is the main thread.
    unsafe {
        let generator: Retained<AnyObject> =
            msg_send![class!(UINotificationFeedbackGenerator), new];
        let _: () = msg_send![&*generator, notificationOccurred: kind];
    }
}
