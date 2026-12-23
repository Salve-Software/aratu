//! Widgets of UIKit and AppKit.
#![expect(unsafe_code, reason = "UIKit and AppKit are Objective-C")]

use aratu::NativeView;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use objc2_foundation::NSString;

pub(crate) fn slider() -> NativeView {
    NativeView::new(|_| -> Retained<AnyObject> {
        let class = if cfg!(target_os = "ios") {
            class!(UISlider)
        } else {
            class!(NSSlider)
        };
        // SAFETY: both are views, made with `new` on the main thread.
        unsafe { msg_send![class, new] }
    })
}

#[cfg(target_os = "ios")]
pub(crate) fn label(text: &'static str) -> NativeView {
    NativeView::new(move |_| {
        // SAFETY: `UILabel` is a view with a text, made on the main thread.
        unsafe {
            let label: Retained<AnyObject> = msg_send![class!(UILabel), new];
            let _: () = msg_send![&*label, setText: &*NSString::from_str(text)];
            label
        }
    })
}

#[cfg(target_os = "macos")]
pub(crate) fn label(text: &'static str) -> NativeView {
    NativeView::new(move |_| -> Retained<AnyObject> {
        let text = NSString::from_str(text);
        // SAFETY: `NSTextField` has this method, which returns a view, on the main thread.
        unsafe { msg_send![class!(NSTextField), labelWithString: &*text] }
    })
}
