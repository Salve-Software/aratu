//! What the user set for all apps. A notification tells of a change while the app is in sight. One that
//! was asleep reads all of them as it comes back.

use std::ptr::NonNull;

use block2::RcBlock;
use objc2::DefinedClass;
use objc2::msg_send;
use objc2::runtime::{AnyObject, Bool};
use objc2_foundation::NSString;

use super::VIEW;
use super::notifications::observe;
use crate::host::turns::each_app;
use crate::host::{Preferences, after_host};

#[link(name = "UIKit", kind = "framework")]
unsafe extern "C" {
    fn UIAccessibilityIsReduceMotionEnabled() -> Bool;
    fn UIAccessibilityPrefersCrossFadeTransitions() -> Bool;
    fn UIAccessibilityIsBoldTextEnabled() -> Bool;
    fn UIAccessibilityDarkerSystemColorsEnabled() -> Bool;
    fn UIAccessibilityIsReduceTransparencyEnabled() -> Bool;
    static UIAccessibilityReduceMotionStatusDidChangeNotification: &'static NSString;
    static UIAccessibilityPrefersCrossFadeTransitionsStatusDidChangeNotification: &'static NSString;
    static UIAccessibilityBoldTextStatusDidChangeNotification: &'static NSString;
    static UIAccessibilityDarkerSystemColorsStatusDidChangeNotification: &'static NSString;
    static UIAccessibilityReduceTransparencyStatusDidChangeNotification: &'static NSString;
}

fn preferences() -> Preferences {
    // SAFETY: UIKit has these since iOS 14, and they are called on the main thread.
    let [reduces_motion, prefers_fades, bold_text, contrast, opaque] = unsafe {
        [
            UIAccessibilityIsReduceMotionEnabled(),
            UIAccessibilityPrefersCrossFadeTransitions(),
            UIAccessibilityIsBoldTextEnabled(),
            UIAccessibilityDarkerSystemColorsEnabled(),
            UIAccessibilityIsReduceTransparencyEnabled(),
        ]
    }
    .map(Bool::as_bool);
    Preferences {
        reduced_motion: reduces_motion || prefers_fades,
        bold_text,
        more_contrast: contrast,
        reduced_transparency: opaque,
    }
}

pub(super) fn observe_preferences() {
    update_preferences();
    let changed = RcBlock::new(|_: NonNull<AnyObject>| {
        each_app(|| after_host(update_preferences));
    });
    // SAFETY: UIKit has these names since iOS 14.
    let names = unsafe {
        [
            UIAccessibilityReduceMotionStatusDidChangeNotification,
            UIAccessibilityPrefersCrossFadeTransitionsStatusDidChangeNotification,
            UIAccessibilityBoldTextStatusDidChangeNotification,
            UIAccessibilityDarkerSystemColorsStatusDidChangeNotification,
            UIAccessibilityReduceTransparencyStatusDidChangeNotification,
        ]
    };
    for name in names {
        observe(name, &changed);
    }
}

pub(super) fn update_preferences() {
    let Some(view) = VIEW.with_borrow(Clone::clone) else {
        return;
    };
    let now = preferences();
    if view.ivars().preferences.replace(now) != now {
        // SAFETY: `UIView` has `setNeedsLayout`, which takes nothing.
        let _: () = unsafe { msg_send![&*view, setNeedsLayout] };
    }
}
