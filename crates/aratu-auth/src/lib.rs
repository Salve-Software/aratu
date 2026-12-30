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

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use aratu_ui::{Headless, Written, address_without_values, ask_outside_as, step};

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
    step(|| link_after(url, scheme)).await
}

async fn link_after(url: &str, scheme: &str) -> Option<String> {
    if Headless::is_asked() {
        let responder = RESPONDER.with_borrow(Clone::clone)?;
        return responder(url);
    }
    let written = Written {
        write: |link: &Option<String>| {
            let link = link.as_deref().map(address_without_values);
            link.unwrap_or_default().into_bytes()
        },
        read: |told| {
            let link = String::from_utf8(told.to_vec()).ok()?;
            Some(Some(link).filter(|link| !link.is_empty()))
        },
    };
    let page = Cell::new(None);
    let link = ask_outside_as("sign in", written, |sender| {
        page.set(Some(platform::open(url, scheme, sender)));
    });
    link.await.flatten()
}

#[cfg(test)]
mod tests {
    use aratu_ui::{column, signal, spawn};

    use super::*;

    fn link_of(responder: Option<fn(&str) -> Option<String>>) -> Option<String> {
        RESPONDER.set(None);
        if let Some(responder) = responder {
            sign_in_with(responder);
        }
        let link = signal(Some("nothing yet".to_owned()));
        let mut app = Headless::new(100.0, 100.0, 1.0, move || {
            spawn(async move { link.set(sign_in("https://a.example/login", "app").await) });
            column()
        });
        app.settle();
        link.get()
    }

    #[test]
    fn a_test_decides_how_the_page_ends() {
        assert_eq!(link_of(None), None, "nobody signs in by default");
        assert_eq!(link_of(Some(|_| None)), None, "the user left");
        let link = link_of(Some(|url| Some(url.replace("https", "app"))));
        assert_eq!(link.as_deref(), Some("app://a.example/login"));
    }
}
