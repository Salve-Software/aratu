//! Signing in with a page in the browser of the system, where the user may be signed in already.
//! Linux and Windows have none.
#![cfg_attr(
    target_vendor = "apple",
    expect(unsafe_code, reason = "AuthenticationServices is Objective-C")
)]

#[cfg(target_os = "android")]
mod android;
#[cfg(target_vendor = "apple")]
mod apple;
#[cfg(not(any(target_vendor = "apple", target_os = "android")))]
mod desktop;

use std::cell::RefCell;
use std::rc::Rc;

use aratu_ui::Headless;

#[cfg(target_os = "android")]
use android as platform;
#[cfg(target_vendor = "apple")]
use apple as platform;
#[cfg(not(any(target_vendor = "apple", target_os = "android")))]
use desktop as platform;

type Responder = Rc<dyn Fn(&str) -> Option<String>>;

thread_local! {
    static RESPONDER: RefCell<Option<Responder>> = const { RefCell::new(None) };
}

/// Signs in the user of a headless app, for tests: gets the page, and returns the link it ends with.
/// Without it nobody signs in.
pub fn sign_in_with(responder: impl Fn(&str) -> Option<String> + 'static) {
    RESPONDER.set(Some(Rc::new(responder)));
}

/// Opens a page to sign in. Returns the link with `scheme` that it leads to, or `None` if the user
/// leaves. For Android's older browsers, list `scheme` in the links of the app.
pub async fn sign_in(url: &str, scheme: &str) -> Option<String> {
    if Headless::is_running() {
        let responder = RESPONDER.with_borrow(Clone::clone)?;
        return responder(url);
    }
    platform::sign_in(url, scheme).await
}
