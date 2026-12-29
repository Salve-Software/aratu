//! When a page is laid out as it was when it finished. The web view tells of that some time before.

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use objc2_foundation::{NSError, NSString};

const TWO_FRAMES: &str =
    "await new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done)))";

pub(super) fn once_laid_out(web_view: &AnyObject, then: impl Fn() + 'static) {
    let on_answer = RcBlock::new(move |_: *mut AnyObject, _: *mut NSError| then());
    let nothing: Option<&AnyObject> = None;
    // SAFETY: a public method of `WKWebView`, on the main thread, where it runs the block once.
    unsafe {
        let world: Retained<AnyObject> = msg_send![class!(WKContentWorld), defaultClientWorld];
        let () = msg_send![
            web_view,
            callAsyncJavaScript: &*NSString::from_str(TWO_FRAMES),
            arguments: nothing,
            inFrame: nothing,
            inContentWorld: &*world,
            completionHandler: &*on_answer
        ];
    }
}
