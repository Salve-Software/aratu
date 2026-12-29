//! How far a page is scrolled and how large it is, as its scroll view tells it.

use std::cell::Cell;
use std::ffi::c_void;

use objc2::encode::{Encode, Encoding};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, class, msg_send, sel};
use objc2_core_foundation::{CGFloat, CGPoint, CGRect, CGSize};
use objc2_foundation::{NSArray, NSString};

use super::Observer;
use crate::event::{PageEvent, Scrolled};

const OFFSET: &str = "scrollView.contentOffset";
const SIZE: &str = "scrollView.contentSize";
const OBSERVED_KEYS: [&str; 2] = [OFFSET, SIZE];
const TELL_NOW_TOO: usize = 4;
const ALSO_UNDER_A_FINGER: &str = "kCFRunLoopCommonModes";

// WebKit sets the size of a new page first, which moves the scroll view to the end of a shorter one, and then
// goes to its top. So another size is told once all of that has happened.
#[derive(Default)]
pub(super) struct Told {
    content: Cell<[f32; 2]>,
    is_page_new: Cell<bool>,
    is_waiting: Cell<bool>,
}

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

pub(super) fn is_followed(key: &NSString) -> bool {
    OBSERVED_KEYS.contains(&&*key.to_string())
}

pub(super) fn expect_page(observer: &Observer) {
    let told = &observer.ivars().told;
    told.is_page_new.set(true);
    if told.is_waiting.replace(false) {
        // SAFETY: a public class method of `NSObject`, on the main thread.
        unsafe { msg_send![class!(NSObject), cancelPreviousPerformRequestsWithTarget: observer] }
    }
}

pub(super) fn tell(observer: &Observer, key: &NSString, web_view: &AnyObject) {
    let told = &observer.ivars().told;
    let is_page_new = told.is_page_new.get();
    if is_page_new && key.to_string() == OFFSET {
        return;
    }
    let scrolled = measured(web_view);
    if !is_page_new && told.content.get() == scrolled.content {
        observer.ivars().events.send(PageEvent::Scrolled(scrolled));
    } else if !told.is_waiting.replace(true) {
        tell_soon(observer, web_view);
    }
}

fn tell_soon(observer: &Observer, web_view: &AnyObject) {
    let modes = NSArray::from_retained_slice(&[NSString::from_str(ALSO_UNDER_A_FINGER)]);
    // SAFETY: `Observer` has this method, and the run loop keeps both objects until it has called it.
    unsafe {
        let () = msg_send![
            observer,
            performSelector: sel!(tellSize:),
            withObject: web_view,
            afterDelay: 0.0_f64,
            inModes: &*modes
        ];
    }
}

pub(super) fn tell_size(observer: &Observer, web_view: &AnyObject) {
    let scrolled = measured(web_view);
    let told = &observer.ivars().told;
    told.content.set(scrolled.content);
    told.is_page_new.set(false);
    told.is_waiting.set(false);
    observer.ivars().events.send(PageEvent::Scrolled(scrolled));
}

fn measured(web_view: &AnyObject) -> Scrolled {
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
    Scrolled {
        offset: [offset.x + inset.left, offset.y + inset.top].map(|side| side as f32),
        content: [content.width, content.height].map(|side| side as f32),
        shown: shown.map(|side| side as f32),
    }
}

pub(super) fn event_in(_message: &AnyObject) -> Option<PageEvent> {
    None
}
