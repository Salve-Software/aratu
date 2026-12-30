//! The button that pastes with no question to the user, which only UIKit draws.

use std::cell::RefCell;
use std::sync::Arc;

use aratu_scene::Rgba;
use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyObject, NSObject};
use objc2::{
    ClassType, DefinedClass, MainThreadMarker, MainThreadOnly, class, define_class, msg_send,
};
use objc2_core_foundation::{CGFloat, CGRect};
use objc2_foundation::{NSArray, NSError, NSString};

use super::{Responder, View, app_of};
use crate::materials::system::color;
use crate::native_views::FLEXIBLE_SIZE;

const ONLY_ICON: usize = 1;
const ONLY_WORDS: usize = 2;
const CORNERS_AS_TOLD: isize = -1;

type OnPaste = Arc<dyn Fn(String) + Send + Sync>;

/// The colors of the word or icon and behind it, the radius of the corners, and whether it is on.
pub type PasteLook = ([Rgba; 2], f32, bool);

struct Shown {
    look: PasteLook,
    button: Retained<AnyObject>,
}

struct PasteIvars {
    on_paste: OnPaste,
    is_icon: bool,
    shown: RefCell<Option<Shown>>,
}

define_class!(
    // SAFETY: `UIView` may be subclassed, and `PasteView` has no `Drop`.
    #[unsafe(super(View, Responder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "AratuPasteView"]
    #[ivars = PasteIvars]
    struct PasteView;

    impl PasteView {
        #[unsafe(method(pasteItemProviders:))]
        fn paste(&self, items: &NSArray<AnyObject>) {
            let is_text = |item: &Retained<AnyObject>| -> bool {
                // SAFETY: the items are `NSItemProvider`s, which have this method.
                unsafe { msg_send![&**item, canLoadObjectOfClass: NSString::class()] }
            };
            if let Some(item) = items.iter().find(is_text) {
                self.hand_over(&item);
            }
        }
    }
);

impl PasteView {
    fn hand_over(&self, item: &AnyObject) {
        let (app, on_paste) = (app_of(self), Arc::clone(&self.ivars().on_paste));
        let loaded = RcBlock::new(move |text: *mut NSString, _error: *mut NSError| {
            // SAFETY: it is nil, or lives as long as this call.
            let Some(text) = (unsafe { text.as_ref() }) else {
                return;
            };
            let (text, on_paste) = (text.to_string(), Arc::clone(&on_paste));
            DispatchQueue::main().exec_async(move || app.run_soon(move || on_paste(text)));
        });
        // SAFETY: the item copies the block, and calls it once from a queue of its own with what it was
        // asked for, or with an error.
        let _: Retained<AnyObject> = unsafe {
            msg_send![item, loadObjectOfClass: NSString::class(), completionHandler: &*loaded]
        };
    }
}

/// A view with the button in it, which gets what the button pastes.
#[derive(Clone)]
pub struct PasteButton(Retained<PasteView>);

impl PasteButton {
    /// Makes one with an icon, or else with a word.
    pub fn new(
        main: MainThreadMarker,
        is_icon: bool,
        on_paste: impl Fn(String) + Send + Sync + 'static,
    ) -> Self {
        let view = PasteView::alloc(main).set_ivars(PasteIvars {
            on_paste: Arc::new(on_paste),
            is_icon,
            shown: RefCell::default(),
        });
        // SAFETY: UIKit methods with these signatures, called on the main thread.
        unsafe {
            let view: Retained<PasteView> = msg_send![super(view), initWithFrame: CGRect::ZERO];
            let texts: Allocated<AnyObject> = msg_send![class!(UIPasteConfiguration), alloc];
            let texts: Retained<AnyObject> =
                msg_send![texts, initWithTypeIdentifiersForAcceptingClass: NSString::class()];
            let _: () = msg_send![&*view, setPasteConfiguration: &*texts];
            Self(view)
        }
    }

    pub fn view(&self) -> Retained<AnyObject> {
        self.0.clone().into()
    }

    /// Sets how it looks. UIKit takes that only for a new button.
    pub fn set_look(&self, look: PasteLook) {
        let mut shown = self.0.ivars().shown.borrow_mut();
        if shown.as_ref().is_some_and(|shown| shown.look == look) {
            return;
        }
        let button = self.button(look);
        // SAFETY: both are views, and this is the main thread.
        let _: () = unsafe { msg_send![&*self.0, addSubview: &*button] };
        if let Some(before) = shown.replace(Shown { look, button }) {
            // SAFETY: as above.
            let _: () = unsafe { msg_send![&*before.button, removeFromSuperview] };
        }
    }

    fn button(&self, ([ink, ground], radius, is_enabled): PasteLook) -> Retained<AnyObject> {
        let shows = if self.0.ivars().is_icon {
            ONLY_ICON
        } else {
            ONLY_WORDS
        };
        // SAFETY: UIKit has these since iOS 16, with these signatures.
        unsafe {
            let look: Retained<AnyObject> = msg_send![class!(UIPasteControlConfiguration), new];
            let _: () = msg_send![&*look, setDisplayMode: shows];
            let _: () = msg_send![&*look, setCornerStyle: CORNERS_AS_TOLD];
            let _: () = msg_send![&*look, setCornerRadius: CGFloat::from(radius)];
            let _: () = msg_send![&*look, setBaseForegroundColor: &*color(ink)];
            let _: () = msg_send![&*look, setBaseBackgroundColor: &*color(ground)];
            let button: Allocated<AnyObject> = msg_send![class!(UIPasteControl), alloc];
            let button: Retained<AnyObject> = msg_send![button, initWithConfiguration: &*look];
            let whole: CGRect = msg_send![&*self.0, bounds];
            let _: () = msg_send![&*button, setFrame: whole];
            let _: () = msg_send![&*button, setAutoresizingMask: FLEXIBLE_SIZE];
            let _: () = msg_send![&*button, setTarget: &*self.0];
            let _: () = msg_send![&*button, setEnabled: is_enabled];
            button
        }
    }
}

impl std::fmt::Debug for PasteButton {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PasteButton")
    }
}
