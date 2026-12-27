//! `ASWebAuthenticationSession`.

use std::cell::RefCell;

use aratu_system::load_framework;
use aratu_ui::{ReplySender, reply};
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol};
use objc2::{MainThreadMarker, MainThreadOnly, class, define_class, msg_send};
use objc2_foundation::{NSError, NSString, NSURL};

define_class!(
    // SAFETY: `NSObject` has no requirements for subclasses, and `Anchor` has no `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "AratuSignInAnchor"]
    struct Anchor;

    // SAFETY: the protocol has no requirements.
    unsafe impl NSObjectProtocol for Anchor {}

    impl Anchor {
        #[unsafe(method_id(presentationAnchorForWebAuthenticationSession:))]
        fn window(&self, _session: &AnyObject) -> Option<Retained<AnyObject>> {
            key_window()
        }
    }
);

// A session does not keep its anchor.
struct OpenPage {
    session: Retained<AnyObject>,
    _anchor: Retained<Anchor>,
}

impl Drop for OpenPage {
    fn drop(&mut self) {
        // SAFETY: the class has this method, which does nothing once the session has ended.
        let _: () = unsafe { msg_send![&*self.session, cancel] };
    }
}

#[cfg(target_os = "ios")]
use aratu_system::key_window;

#[cfg(target_os = "macos")]
fn key_window() -> Option<Retained<AnyObject>> {
    // SAFETY: the shared application exists while the app runs.
    unsafe {
        let application: Retained<AnyObject> = msg_send![class!(NSApplication), sharedApplication];
        msg_send![&*application, keyWindow]
    }
}

pub(crate) async fn sign_in(url: &str, scheme: &str) -> Option<String> {
    let (sender, link) = reply();
    let _page = open(url, scheme, sender)?;
    link.await.flatten()
}

fn open(url: &str, scheme: &str, sender: ReplySender<Option<String>>) -> Option<OpenPage> {
    let main_thread = MainThreadMarker::new()?;
    load_framework("AuthenticationServices");
    let url = NSURL::URLWithString(&NSString::from_str(url))?;
    let sender = RefCell::new(Some(sender));
    let on_done = RcBlock::new(move |link: *mut NSURL, _error: *mut NSError| {
        // SAFETY: it is a URL that lives during the call, or null.
        let link = unsafe { link.as_ref() }.and_then(NSURL::absoluteString);
        if let Some(sender) = sender.take() {
            sender.send(link.map(|link| link.to_string()));
        }
    });
    let scheme = NSString::from_str(scheme);
    // SAFETY: the objects have these methods, and this is the main thread, where the block is called.
    unsafe {
        let anchor: Retained<Anchor> = msg_send![Anchor::alloc(main_thread), init];
        let session: Retained<AnyObject> = msg_send![
            msg_send![class!(ASWebAuthenticationSession), alloc],
            initWithURL: &*url,
            callbackURLScheme: &*scheme,
            completionHandler: &*on_done
        ];
        let _: () = msg_send![&*session, setPresentationContextProvider: &*anchor];
        let is_started: bool = msg_send![&*session, start];
        is_started.then_some(OpenPage {
            session,
            _anchor: anchor,
        })
    }
}

#[cfg(test)]
mod tests {
    use objc2::runtime::AnyClass;

    use super::*;

    #[test]
    fn the_class_for_a_page_comes_with_the_first_one_that_opens() {
        let class = || AnyClass::get(c"ASWebAuthenticationSession");
        assert!(class().is_none(), "each app would load it as it starts");
        load_framework("AuthenticationServices");
        assert!(class().is_some());
    }
}
