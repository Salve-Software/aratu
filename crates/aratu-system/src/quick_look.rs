//! `QLPreviewController`, which shows what the phone can show of a file.

use std::cell::RefCell;
use std::path::Path;

use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, NSObject, NSObjectProtocol};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_foundation::{NSString, NSURL};

use crate::{apple, ios};

define_class!(
    // SAFETY: `NSObject` has no requirements for subclasses, and `Shown` has no `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "AratuPreviewedFile"]
    #[ivars = Retained<NSURL>]
    struct Shown;

    // SAFETY: the protocol has no requirements.
    unsafe impl NSObjectProtocol for Shown {}

    impl Shown {
        #[unsafe(method(numberOfPreviewItemsInPreviewController:))]
        fn count(&self, _controller: &AnyObject) -> isize {
            1
        }

        #[unsafe(method_id(previewController:previewItemAtIndex:))]
        fn item(&self, _controller: &AnyObject, _index: isize) -> Retained<NSURL> {
            self.ivars().clone()
        }

        #[unsafe(method(previewControllerDidDismiss:))]
        fn was_closed(&self, _controller: &AnyObject) {
            SHOWN.set(None);
        }
    }
);

thread_local! {
    // The controller does not keep what it shows.
    static SHOWN: RefCell<Option<Retained<Shown>>> = const { RefCell::new(None) };
}

pub(crate) fn show(path: &Path) -> bool {
    apple::load_system_framework("QuickLook");
    let (Some(class), Some(main_thread)) = (
        AnyClass::get(c"QLPreviewController"),
        MainThreadMarker::new(),
    ) else {
        return false;
    };
    let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
    // SAFETY: the class has this method, and an address is an item for it.
    let is_known: bool = unsafe { msg_send![class, canPreviewItem: &*url] };
    if !is_known || !path.exists() {
        return false;
    }
    let shown = Shown::alloc(main_thread).set_ivars(url);
    // SAFETY: the classes have these initializers and setters, and this is the main thread.
    unsafe {
        let shown: Retained<Shown> = msg_send![super(shown), init];
        let controller: Retained<AnyObject> = msg_send![class, new];
        let _: () = msg_send![&*controller, setDataSource: &*shown];
        let _: () = msg_send![&*controller, setDelegate: &*shown];
        SHOWN.set(Some(shown));
        ios::present(&controller);
    }
    true
}
