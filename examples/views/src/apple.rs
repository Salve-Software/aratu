//! Widgets of UIKit and AppKit.
#![expect(unsafe_code, reason = "UIKit and AppKit are Objective-C")]

use aratu::NativeView;
#[cfg(target_os = "ios")]
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use objc2_foundation::{NSArray, NSString};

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

pub(crate) fn field(hint: &'static str) -> NativeView {
    NativeView::new(move |_| {
        let hint = NSString::from_str(hint);
        // SAFETY: both are views with a hint, made on the main thread.
        unsafe {
            if cfg!(target_os = "ios") {
                let field: Retained<AnyObject> = msg_send![class!(UITextField), new];
                let _: () = msg_send![&*field, setPlaceholder: &*hint];
                field
            } else {
                let field: Retained<AnyObject> = msg_send![class!(NSTextField), new];
                let _: () = msg_send![&*field, setPlaceholderString: &*hint];
                field
            }
        }
    })
}

#[cfg(target_os = "ios")]
pub(crate) fn menu(options: &'static [&'static str]) -> NativeView {
    const SYSTEM_BUTTON: isize = 1;
    NativeView::new(move |_| {
        let on_choice = RcBlock::new(|_action: *mut AnyObject| {});
        // SAFETY: the menu copies its actions, and they the block, which takes an action. The
        // button is a view, and this is the main thread.
        unsafe {
            let actions = options.iter().map(|option| -> Retained<AnyObject> {
                msg_send![
                    class!(UIAction),
                    actionWithTitle: &*NSString::from_str(option),
                    image: None::<&AnyObject>,
                    identifier: None::<&NSString>,
                    handler: &*on_choice
                ]
            });
            let actions = NSArray::from_retained_slice(&actions.collect::<Vec<_>>());
            let menu: Retained<AnyObject> = msg_send![class!(UIMenu), menuWithChildren: &*actions];
            let button: Retained<AnyObject> =
                msg_send![class!(UIButton), buttonWithType: SYSTEM_BUTTON];
            let _: () = msg_send![&*button, setMenu: &*menu];
            let _: () = msg_send![&*button, setShowsMenuAsPrimaryAction: true];
            let _: () = msg_send![&*button, setChangesSelectionAsPrimaryAction: true];
            button
        }
    })
}

#[cfg(target_os = "macos")]
pub(crate) fn menu(options: &'static [&'static str]) -> NativeView {
    NativeView::new(move |_| -> Retained<AnyObject> {
        let titles: Vec<_> = options
            .iter()
            .map(|title| NSString::from_str(title))
            .collect();
        // SAFETY: `NSPopUpButton` is a view with this method, made on the main thread.
        unsafe {
            let button: Retained<AnyObject> = msg_send![class!(NSPopUpButton), new];
            let _: () =
                msg_send![&*button, addItemsWithTitles: &*NSArray::from_retained_slice(&titles)];
            button
        }
    })
}
