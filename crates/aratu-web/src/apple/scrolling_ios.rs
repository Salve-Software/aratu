//! How far a page is scrolled and how large it is, as its scroll view tells it.

use std::ffi::c_void;

use objc2::encode::{Encode, Encoding};
use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_core_foundation::{CGFloat, CGPoint, CGRect, CGSize};
use objc2_foundation::NSString;

use super::Observer;
use crate::event::{PageEvent, Scrolled};

const OBSERVED_KEYS: [&str; 2] = ["scrollView.contentOffset", "scrollView.contentSize"];
const TELL_NOW_TOO: usize = 4;

#[repr(C)]
struct EdgeInsets {
    top: CGFloat,
    left: CGFloat,
    bottom: CGFloat,
    right: CGFloat,
}

// SAFETY: `UIEdgeInsets` is a C struct of four `CGFloat` in this order.
unsafe impl Encode for EdgeInsets {
    const ENCODING: Encoding = Encoding::Struct("UIEdgeInsets", &[CGFloat::ENCODING; 4]);
}

pub(super) fn follow(web_view: &AnyObject, observer: &Observer) {
    for key in OBSERVED_KEYS {
        // SAFETY: a `WKWebView` has a scroll view for as long as it lives, and `leave` ends this.
        unsafe {
            let () = msg_send![
                web_view,
                addObserver: observer,
                forKeyPath: &*NSString::from_str(key),
                options: TELL_NOW_TOO,
                context: std::ptr::null_mut::<c_void>()
            ];
        }
    }
}

pub(super) fn leave(web_view: &AnyObject, observer: &Observer) {
    for key in OBSERVED_KEYS {
        // SAFETY: `follow` added the observer for this key.
        unsafe {
            let () = msg_send![
                web_view,
                removeObserver: observer,
                forKeyPath: &*NSString::from_str(key)
            ];
        }
    }
}

pub(super) fn event_of(key: &NSString, web_view: &AnyObject) -> Option<PageEvent> {
    if !OBSERVED_KEYS.contains(&&*key.to_string()) {
        return None;
    }
    // SAFETY: the object is a `WKWebView`, on the main thread, and has a `UIScrollView`.
    let (offset, content, bounds, inset): (CGPoint, CGSize, CGRect, EdgeInsets) = unsafe {
        let scroll_view: Retained<AnyObject> = msg_send![web_view, scrollView];
        (
            msg_send![&*scroll_view, contentOffset],
            msg_send![&*scroll_view, contentSize],
            msg_send![&*scroll_view, bounds],
            msg_send![&*scroll_view, adjustedContentInset],
        )
    };
    let shown = [
        bounds.size.width - inset.left - inset.right,
        bounds.size.height - inset.top - inset.bottom,
    ];
    Some(PageEvent::Scrolled(Scrolled {
        offset: [offset.x + inset.left, offset.y + inset.top].map(|side| side as f32),
        content: [content.width, content.height].map(|side| side as f32),
        shown: shown.map(|side| side as f32),
    }))
}

pub(super) fn event_in(_message: &AnyObject) -> Option<PageEvent> {
    None
}
