//! `ASWebAuthenticationSession`.

use std::cell::RefCell;

use aratu_ui::{ReplySender, reply};
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol};
use objc2::{MainThreadMarker, MainThreadOnly, class, define_class, msg_send};
use objc2_foundation::{NSError, NSString, NSURL};

#[link(name = "AuthenticationServices", kind = "framework")]
unsafe extern "C" {}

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

type SessionAndAnchor = (Retained<AnyObject>, Retained<Anchor>);

thread_local! {
    // A session ends when it is released, and does not keep its anchor.
    static CURRENT: RefCell<Option<SessionAndAnchor>> = const { RefCell::new(None) };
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
    start(url, scheme, sender);
    let link = link.await.flatten();
    CURRENT.set(None);
    link
}

fn start(url: &str, scheme: &str, sender: ReplySender<Option<String>>) {
    let main_thread = MainThreadMarker::new();
    let url = NSURL::URLWithString(&NSString::from_str(url));
    let (Some(main_thread), Some(url)) = (main_thread, url) else {
        return;
    };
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
        if is_started {
            CURRENT.set(Some((session, anchor)));
        }
    }
}
