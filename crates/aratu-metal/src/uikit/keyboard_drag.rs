//! A finger that scrolls content into the keyboard takes it along. UIKit does it for the pans of its
//! scroll views, so a hidden one shares the touches of the view.

use std::cell::Cell;

use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyObject, NSObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_core_foundation::{CGFloat, CGPoint, CGRect};

use super::view::AratuView;
use super::{Responder, ScrollView, VIEW, View, app_of};
use crate::host::ask_host;

const INTERACTIVE: isize = 2;

define_class!(
    // SAFETY: `UIScrollView` may be subclassed, and `KeyboardDragger` has no `Drop`.
    #[unsafe(super(ScrollView, View, Responder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "AratuKeyboardDragger"]
    #[ivars = Cell<usize>]
    struct KeyboardDragger;

    impl KeyboardDragger {
        #[unsafe(method_id(initWithFrame:))]
        fn init_with_frame(this: Allocated<Self>, frame: CGRect) -> Option<Retained<Self>> {
            let this = this.set_ivars(Cell::new(0));
            // SAFETY: `initWithFrame:` is the designated initializer of `UIScrollView`.
            unsafe { msg_send![super(this), initWithFrame: frame] }
        }

        #[unsafe(method(gestureRecognizer:shouldReceiveTouch:))]
        fn should_receive(&self, _pan: &AnyObject, touch: &AnyObject) -> bool {
            self.ivars().set(std::ptr::from_ref(touch).addr());
            true
        }

        #[unsafe(method(gestureRecognizerShouldBegin:))]
        fn should_begin(&self, pan: &AnyObject) -> bool {
            let turn = app_of(self).begin_turn();
            turn.is_some_and(|_turn| self.take_keyboard(pan).is_some())
        }
    }
);

impl KeyboardDragger {
    fn take_keyboard(&self, pan: &AnyObject) -> Option<()> {
        let view = VIEW.with_borrow(Clone::clone)?;
        // SAFETY: a `UIPanGestureRecognizer`, which has `locationInView:`.
        let at: CGPoint = unsafe { msg_send![pan, locationInView: &*view] };
        let to = [at.x, at.y].map(|at| at as f32);
        let finger = view.finger_of(self.ivars().get())?;
        let reach = ask_host(|host| host.keyboard_reach(finger, to))??;
        view.take_keyboard_from(CGFloat::from(reach));
        Some(())
    }
}

pub(super) fn add_dragger(view: &AratuView) {
    let main = MainThreadMarker::from(view);
    // SAFETY: UIKit methods with these signatures. The view retains the scroll view, and the scroll
    // view its recognizer.
    unsafe {
        let bounds: CGRect = msg_send![view, bounds];
        let dragger: Option<Retained<KeyboardDragger>> =
            msg_send![KeyboardDragger::alloc(main), initWithFrame: bounds];
        let Some(dragger) = dragger else { return };
        let _: () = msg_send![&*dragger, setHidden: true];
        let _: () = msg_send![&*dragger, setScrollsToTop: false];
        let _: () = msg_send![&*dragger, setAlwaysBounceVertical: true];
        let _: () = msg_send![&*dragger, setKeyboardDismissMode: INTERACTIVE];
        let _: () = msg_send![view, addSubview: &*dragger];
        let pan: Retained<AnyObject> = msg_send![&*dragger, panGestureRecognizer];
        let _: () = msg_send![&*pan, setCancelsTouchesInView: false];
        let _: () = msg_send![&*pan, setDelaysTouchesEnded: false];
        let _: () = msg_send![&*pan, setMaximumNumberOfTouches: 1_usize];
        let _: () = msg_send![view, addGestureRecognizer: &*pan];
    }
}
