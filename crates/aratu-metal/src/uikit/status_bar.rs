//! A tap on the status bar. UIKit tells it to a scroll view that is not at its top and to nobody
//! else, so there is one that never is, shows nothing and takes no touch.

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
#[cfg(hosted)]
use objc2_foundation::NSArray;

use super::drags::{is_scroll_view, native_views_at};
use super::view::{AratuView, EdgeInsets};
use super::{Responder, ScrollView, VIEW, View, app_of};
use crate::host::notify_host;

const FLEXIBLE_WIDTH_AND_HEIGHT: usize = 1 << 1 | 1 << 4;
const NEVER: isize = 2;
const TALLER_THAN_ANY_SCREEN: f64 = 100_000.0;

define_class!(
    // SAFETY: `UIScrollView` may be subclassed, and `StatusBar` has no `Drop`.
    #[unsafe(super(ScrollView, View, Responder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "AratuStatusBar"]
    struct StatusBar;

    impl StatusBar {
        #[unsafe(method_id(hitTest:withEvent:))]
        fn hit_test(&self, _: CGPoint, _: Option<&AnyObject>) -> Option<Retained<View>> {
            None
        }

        #[unsafe(method(scrollViewShouldScrollToTop:))]
        fn should_scroll_to_top(&self, _: &AnyObject) -> bool {
            if let Some(_turn) = app_of(self).begin_turn()
                && !scroll_native_view()
            {
                notify_host(|host| host.status_bar_tapped());
            }
            false
        }
    }
);

// A web page, or a list of the app's own, in the middle of the screen.
fn scroll_native_view() -> bool {
    let Some(around) = VIEW.with_borrow(Clone::clone) else {
        return false;
    };
    // SAFETY: UIKit methods with these signatures, called on the main thread.
    unsafe {
        let bounds: CGRect = msg_send![&*around, bounds];
        let middle = CGPoint {
            x: bounds.size.width / 2.0,
            y: bounds.size.height / 2.0,
        };
        let Some(view) = native_views_at(&around, middle).find(|view| is_scroll_view(view)) else {
            return false;
        };
        let offset: CGPoint = msg_send![&*view, contentOffset];
        let insets: EdgeInsets = msg_send![&*view, adjustedContentInset];
        let top = CGPoint {
            y: -insets.top,
            ..offset
        };
        let _: () = msg_send![&*view, setContentOffset: top, animated: true];
    }
    true
}

// UIKit tells nobody of a tap if there are two scroll views on the screen that would hear it. This one
// does as long as the view is what the window shows, and nothing around it scrolls.
#[cfg(hosted)]
pub(super) fn share_taps(view: &AratuView) {
    let hears = fills_window(view) && !scrolls_with_something(view);
    // SAFETY: `UIView` has `subviews`, and a scroll view the setter.
    unsafe {
        let subviews: Retained<NSArray<AnyObject>> = msg_send![view, subviews];
        for bar in subviews.iter().flat_map(Retained::downcast::<StatusBar>) {
            let _: () = msg_send![&*bar, setScrollsToTop: hears];
        }
    }
}

#[cfg(hosted)]
fn fills_window(view: &AratuView) -> bool {
    // SAFETY: `UIView` has these methods, and its window may be nil.
    let (place, window): (CGRect, CGRect) = unsafe {
        let window: Option<Retained<View>> = msg_send![view, window];
        let Some(window) = window else { return false };
        let bounds: CGRect = msg_send![view, bounds];
        (
            msg_send![view, convertRect: bounds, toView: &*window],
            msg_send![&*window, bounds],
        )
    };
    let middle = window.size.height / 2.0;
    let has_middle = place.origin.y <= middle && place.origin.y + place.size.height > middle;
    place.size.width >= window.size.width && has_middle
}

#[cfg(hosted)]
fn scrolls_with_something(view: &AratuView) -> bool {
    let superview = |view: &Retained<View>| -> Option<Retained<View>> {
        // SAFETY: `UIView` has `superview`, which may be nil.
        unsafe { msg_send![&**view, superview] }
    };
    // SAFETY: a `UIScrollView` has the getter.
    let hears = |view: &View| -> bool { unsafe { msg_send![view, scrollsToTop] } };
    // SAFETY: as above.
    let first: Option<Retained<View>> = unsafe { msg_send![view, superview] };
    let mut around = std::iter::successors(first, superview);
    around.any(|view| is_scroll_view(&view) && hears(&view))
}

pub(super) fn listen_to_status_bar(view: &AratuView) {
    let main = MainThreadMarker::from(view);
    // SAFETY: UIKit methods with these signatures, called on the main thread. The view retains the
    // scroll view, which has itself as its delegate and does not retain it.
    unsafe {
        let bounds: CGRect = msg_send![view, bounds];
        let bar: Option<Retained<StatusBar>> =
            msg_send![StatusBar::alloc(main), initWithFrame: bounds];
        let Some(bar) = bar else { return };
        let content = CGSize {
            width: 0.0,
            height: TALLER_THAN_ANY_SCREEN,
        };
        let _: () = msg_send![&*bar, setAutoresizingMask: FLEXIBLE_WIDTH_AND_HEIGHT];
        let _: () = msg_send![&*bar, setContentInsetAdjustmentBehavior: NEVER];
        let _: () = msg_send![&*bar, setContentSize: content];
        let _: () = msg_send![&*bar, setContentOffset: CGPoint { x: 0.0, y: 1.0 }];
        let _: () = msg_send![&*bar, setShowsVerticalScrollIndicator: false];
        let _: () = msg_send![&*bar, setDelegate: &*bar];
        let _: () = msg_send![view, insertSubview: &*bar, atIndex: 0_isize];
    }
}
