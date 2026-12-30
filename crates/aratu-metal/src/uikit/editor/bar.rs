//! A bar with a button over a keyboard of an iPhone that has no return key.

use std::cell::{Cell, RefCell};

use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyObject, NSObject};
use objc2::{
    MainThreadMarker, MainThreadOnly, Message, class, define_class, extern_class, msg_send, sel,
};
use objc2_core_foundation::{CGFloat, CGPoint, CGRect, CGSize};
use objc2_foundation::{NSArray, NSString};

use super::super::view::AratuView;
use super::super::{Responder, VIEW, View, hidden_keyboard};
#[cfg(hosted)]
use crate::host::turns::Kept;
use crate::materials::system::has_glass;

const IPHONE: isize = 0;
const FLEXIBLE_SPACE: isize = 5;
const LIKE_THE_RETURN_KEY: isize = 2;
pub(super) const HEIGHT: CGFloat = 44.0;

extern_class!(
    #[unsafe(super(View, Responder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "UIToolbar"]
    struct Toolbar;
);

define_class!(
    // SAFETY: `UIToolbar` may be subclassed, and `KeyBar` has no `Drop`.
    #[unsafe(super(Toolbar, View, Responder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "AratuKeyBar"]
    struct KeyBar;

    impl KeyBar {
        #[unsafe(method_id(hitTest:withEvent:))]
        fn hit_test(&self, point: CGPoint, event: Option<&AnyObject>) -> Option<Retained<View>> {
            // SAFETY: `UIView` implements `hitTest:withEvent:` with this signature.
            let hit: Option<Retained<View>> =
                unsafe { msg_send![super(self), hitTest: point, withEvent: event] };
            let bar: &View = self;
            let is_clear = has_glass();
            hit.filter(|hit| !(is_clear && std::ptr::eq(&raw const **hit, bar)))
        }
    }
);

struct Bar {
    view: Retained<KeyBar>,
    button: Retained<AnyObject>,
    word: Cell<&'static str>,
}

thread_local! {
    static BAR: RefCell<Option<Bar>> = const { RefCell::new(None) };
}

#[cfg(hosted)]
pub(super) fn keep_per_app(kept: &mut Kept) {
    kept.ref_cell(&BAR, None);
}

pub(super) fn with_button(word: &'static str) -> Option<Retained<AnyObject>> {
    if !may_come() {
        return None;
    }
    let view = VIEW.with_borrow(Clone::clone)?;
    BAR.with_borrow_mut(|bar| {
        let bar = bar.get_or_insert_with(|| Bar::new(&view, word));
        bar.say(word);
        bar.look_as(&view);
        let view: &AnyObject = &bar.view;
        Some(view.retain())
    })
}

// It would be over a page that goes on without it, until UIKit takes it away.
pub(super) fn set_hidden(is_hidden: bool) {
    BAR.with_borrow(|bar| {
        if let Some(bar) = bar {
            // SAFETY: `UIView` has this setter.
            let _: () = unsafe { msg_send![&*bar.view, setHidden: is_hidden] };
        }
    });
}

pub(super) fn is_there() -> bool {
    BAR.with_borrow(|bar| {
        bar.as_ref().is_some_and(|bar| {
            // SAFETY: `UIView` has this getter, which may return nil.
            let window: Option<Retained<AnyObject>> = unsafe { msg_send![&*bar.view, window] };
            window.is_some()
        })
    })
}

// An iPad has the return key beside the digits.
pub(super) fn may_come() -> bool {
    // SAFETY: `UIDevice` has both getters.
    let idiom: isize = unsafe {
        let device: Retained<AnyObject> = msg_send![class!(UIDevice), currentDevice];
        msg_send![&*device, userInterfaceIdiom]
    };
    idiom == IPHONE && !hidden_keyboard::is_gone()
}

impl Bar {
    fn new(view: &AratuView, word: &'static str) -> Self {
        // SAFETY: UIKit methods with these signatures, called on the main thread. The view is there as long
        // as its app, and so is what this is kept in.
        unsafe {
            let bounds: CGRect = msg_send![view, bounds];
            let frame = CGRect {
                origin: CGPoint::default(),
                size: CGSize::new(bounds.size.width, HEIGHT),
            };
            let bar = KeyBar::alloc(MainThreadMarker::from(view));
            let bar: Retained<KeyBar> = msg_send![bar, initWithFrame: frame];
            let item = || -> Allocated<AnyObject> { msg_send![class!(UIBarButtonItem), alloc] };
            let nothing = Option::<&AnyObject>::None;
            let space: Retained<AnyObject> = msg_send![
                item(),
                initWithBarButtonSystemItem: FLEXIBLE_SPACE,
                target: nothing,
                action: Option::<objc2::runtime::Sel>::None
            ];
            let button: Retained<AnyObject> = msg_send![
                item(),
                initWithTitle: &*NSString::from_str(word),
                style: LIKE_THE_RETURN_KEY,
                target: view,
                action: sel!(pressReturn:)
            ];
            let items = NSArray::from_slice(&[&*space, &*button]);
            let _: () = msg_send![&*bar, setItems: &*items];
            Self {
                view: bar,
                button,
                word: Cell::new(word),
            }
        }
    }

    fn say(&self, word: &'static str) {
        if self.word.replace(word) != word {
            // SAFETY: `UIBarItem` has this setter.
            let _: () = unsafe { msg_send![&*self.button, setTitle: &*NSString::from_str(word)] };
        }
    }

    fn look_as(&self, view: &AratuView) {
        // SAFETY: every view has its traits, and these getters and setters since iOS 13.
        unsafe {
            let traits: Retained<AnyObject> = msg_send![view, traitCollection];
            let style: isize = msg_send![&*traits, userInterfaceStyle];
            let _: () = msg_send![&*self.view, setOverrideUserInterfaceStyle: style];
        }
    }
}
