//! A simulator has no `BGTaskScheduler`, and wakes an app in the way of iPhones before there was one.

use aratu_metal::uikit::add_to_delegate;
use block2::DynBlock;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{ClassType, define_class, sel};

use crate::{Wake, apple};

const NEW_DATA: usize = 0;

define_class!(
    // SAFETY: `NSObject` has no requirements for subclasses, and `Methods` has no `Drop`.
    #[unsafe(super(NSObject))]
    #[name = "AratuRefreshMethodsOfSimulator"]
    struct Methods;

    impl Methods {
        #[unsafe(method(application:performFetchWithCompletionHandler:))]
        fn fetch(&self, _app: &AnyObject, done: &DynBlock<dyn Fn(usize)>) {
            let done = done.copy();
            apple::begin(Wake::default(), move || done.call((NEW_DATA,)));
        }
    }
);

// That of `aratu-push`, which also has what a server said, is there first.
pub(crate) fn prepare() {
    // SAFETY: the method uses nothing of its object.
    unsafe {
        let methods = [sel!(application:performFetchWithCompletionHandler:)];
        add_to_delegate(Methods::class(), &methods);
    }
}
