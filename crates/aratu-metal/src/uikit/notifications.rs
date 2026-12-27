use std::cell::RefCell;
use std::ptr::NonNull;

use block2::Block;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use objc2_foundation::NSString;

thread_local! {
    static OBSERVERS: RefCell<Vec<Retained<AnyObject>>> = const { RefCell::new(Vec::new()) };
}

pub(super) fn observe(name: &NSString, heard: &Block<dyn Fn(NonNull<AnyObject>)>) {
    // SAFETY: `NSNotificationCenter` has this method, and the token is kept while the app runs.
    unsafe {
        let center: Retained<AnyObject> = msg_send![class!(NSNotificationCenter), defaultCenter];
        let main: Retained<AnyObject> = msg_send![class!(NSOperationQueue), mainQueue];
        let token: Retained<AnyObject> = msg_send![
            &*center,
            addObserverForName: name,
            object: Option::<&AnyObject>::None,
            queue: &*main,
            usingBlock: heard
        ];
        OBSERVERS.with_borrow_mut(|observers| observers.push(token));
    }
}
