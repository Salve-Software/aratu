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

use aratu_ui::{Headless, Written, ask_outside_as};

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
    if Headless::is_asked() {
        let responder = RESPONDER.with_borrow(Clone::clone)?;
        return responder(url);
    }
    let written = Written {
        write: |link: &Option<String>| link.as_deref().map(without_values).unwrap_or_default(),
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

// They let somebody in, so the tape of an app has only their names.
fn without_values(link: &str) -> Vec<u8> {
    let (place, values) = link.split_at(link.find(['?', '#']).unwrap_or(link.len()));
    let names = values
        .split_inclusive('&')
        .map(|pair| match pair.split_once('=') {
            Some((name, value)) => format!(
                "{name}=private{}",
                &value[value.trim_end_matches('&').len()..]
            ),
            None => pair.to_owned(),
        });
    (place.to_owned() + &names.collect::<String>()).into_bytes()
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
    fn what_lets_somebody_in_is_not_on_a_tape() {
        let told = |link: &str| String::from_utf8(without_values(link)).expect("a text");
        assert_eq!(
            told("app://done?code=4/0Ab&state=x#id=7"),
            "app://done?code=private&state=private"
        );
        assert_eq!(told("app://done#token=abc"), "app://done#token=private");
        assert_eq!(told("app://left?denied"), "app://left?denied");
    }

    #[test]
    fn a_test_decides_how_the_page_ends() {
        assert_eq!(link_of(None), None, "nobody signs in by default");
        assert_eq!(link_of(Some(|_| None)), None, "the user left");
        let link = link_of(Some(|url| Some(url.replace("https", "app"))));
        assert_eq!(link.as_deref(), Some("app://a.example/login"));
    }
}
