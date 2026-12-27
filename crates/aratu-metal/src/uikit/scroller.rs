//! The scroll elements of the screen, for assistive technologies and tools that test apps: each is an
//! empty `UIScrollView` that holds its elements, scrolls nothing and takes no touch.

use std::cell::{Cell, RefCell};

use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyObject, NSObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_core_foundation::{CGFloat, CGPoint, CGRect, CGSize};
use objc2_foundation::NSArray;

use super::access::scroll_from;
use super::view::AratuView;
use super::{Responder, ScrollView, VIEW, View, app_of};
use crate::host::{ScrollRange, with_host};

const LIST: isize = 2;
const NEVER: isize = 2;

#[derive(Default)]
pub(super) struct ScrollerState {
    id: Cell<u64>,
    index: Cell<usize>,
    is_horizontal: Cell<bool>,
    end_at_left: Cell<Option<f64>>,
    is_set_up: Cell<bool>,
    elements: RefCell<Retained<NSArray<AnyObject>>>,
}

define_class!(
    // SAFETY: `UIScrollView` may be subclassed, and `Scroller` has no `Drop`.
    #[unsafe(super(ScrollView, View, Responder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "AratuScroller"]
    #[ivars = ScrollerState]
    pub(super) struct Scroller;

    impl Scroller {
        #[unsafe(method_id(initWithFrame:))]
        fn init_with_frame(this: Allocated<Self>, frame: CGRect) -> Option<Retained<Self>> {
            let this = this.set_ivars(ScrollerState::default());
            // SAFETY: `initWithFrame:` is the designated initializer of `UIScrollView`.
            unsafe { msg_send![super(this), initWithFrame: frame] }
        }

        #[unsafe(method_id(hitTest:withEvent:))]
        fn hit_test(&self, _: CGPoint, _: Option<&AnyObject>) -> Option<Retained<View>> {
            None
        }

        #[unsafe(method(setContentOffset:))]
        fn set_content_offset(&self, to: CGPoint) {
            // SAFETY: `UIScrollView` has this setter.
            let _: () = unsafe { msg_send![super(self), setContentOffset: to] };
            let state = self.ivars();
            if state.is_set_up.get()
                && let Some(_turn) = app_of(self).begin_turn()
            {
                let place = if state.is_horizontal.get() { to.x } else { to.y };
                let place = state.end_at_left.get().map_or(place, |end| end - place);
                with_host(|host| host.access_scrolled_to(state.id.get(), place));
            }
        }

        #[unsafe(method(setContentOffset:animated:))]
        fn move_content_offset(&self, to: CGPoint, _animated: bool) {
            // SAFETY: the method above.
            unsafe { msg_send![self, setContentOffset: to] }
        }

        #[unsafe(method(accessibilityScroll:))]
        fn scroll(&self, direction: isize) -> bool {
            let turn = app_of(self).begin_turn();
            turn.is_some_and(|_turn| scroll_from(self.ivars().index.get(), direction))
        }

        #[unsafe(method_id(accessibilityElements))]
        fn accessibility_elements(&self) -> Retained<NSArray<AnyObject>> {
            if let Some(_turn) = app_of(self).begin_turn()
                && let Some(view) = VIEW.with_borrow(Clone::clone)
            {
                view.current_elements();
            }
            self.ivars().elements.borrow().clone()
        }
    }
);

impl Scroller {
    pub(super) fn new(view: &AratuView) -> Option<Retained<Self>> {
        let main = MainThreadMarker::from(view);
        // SAFETY: UIKit methods with these signatures, called on the main thread.
        unsafe {
            let this: Option<Retained<Self>> =
                msg_send![Self::alloc(main), initWithFrame: CGRect::default()];
            let this = this?;
            let _: () = msg_send![&*this, setScrollsToTop: false];
            let _: () = msg_send![&*this, setShowsVerticalScrollIndicator: false];
            let _: () = msg_send![&*this, setShowsHorizontalScrollIndicator: false];
            let _: () = msg_send![&*this, setContentInsetAdjustmentBehavior: NEVER];
            let _: () = msg_send![view, insertSubview: &*this, atIndex: 0_isize];
            Some(this)
        }
    }

    pub(super) fn update(&self, id: u64, index: usize, frame: [f32; 4], range: ScrollRange) {
        let state = self.ivars();
        state.id.set(id);
        state.index.set(index);
        state.is_horizontal.set(range.horizontal);
        let end_at_left = Some(range.extent).filter(|_| range.horizontal && range.is_mirrored);
        state.end_at_left.set(end_at_left);
        let scrolled = end_at_left.map_or(range.scrolled, |end| end - range.scrolled);
        state.is_set_up.set(false);
        let [x, y, width, height] = frame.map(CGFloat::from);
        let on = |axis: bool, value: f64| if range.horizontal == axis { value } else { 0.0 };
        let content = CGSize {
            width: width + on(true, range.extent),
            height: height + on(false, range.extent),
        };
        let offset = CGPoint {
            x: on(true, scrolled),
            y: on(false, scrolled),
        };
        let frame = CGRect {
            origin: CGPoint { x, y },
            size: CGSize { width, height },
        };
        let kind = if range.is_list { LIST } else { 0 };
        // SAFETY: UIKit methods with these signatures, called on the main thread.
        unsafe {
            let _: () = msg_send![self, setFrame: frame];
            let _: () = msg_send![self, setContentSize: content];
            let _: () = msg_send![self, setContentOffset: offset];
            let _: () = msg_send![self, setAccessibilityContainerType: kind];
        }
        state.is_set_up.set(true);
    }

    pub(super) fn hold(&self, elements: &[Retained<AnyObject>]) {
        self.ivars()
            .elements
            .replace(NSArray::from_retained_slice(elements));
    }

    pub(super) fn leave(&self) {
        // SAFETY: a UIKit method with this signature, called on the main thread.
        unsafe { msg_send![self, removeFromSuperview] }
    }
}
