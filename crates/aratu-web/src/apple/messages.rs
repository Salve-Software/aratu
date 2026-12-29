//! What the scripts of a page say to the app. Any frame may say something, so it is asked who does.

use objc2::rc::{Allocated, Retained};
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use objc2_foundation::NSString;

use super::Observer;
use crate::controller::Listener;
use crate::event::PageEvent;

pub(super) const AT_ITS_START: isize = 0;

pub(super) fn messages_of(web_view: &AnyObject) -> Retained<AnyObject> {
    // SAFETY: a `WKWebView`, on the main thread, whose configuration has a controller.
    unsafe {
        let configuration: Retained<AnyObject> = msg_send![web_view, configuration];
        msg_send![&*configuration, userContentController]
    }
}

pub(super) fn expect(web_view: &AnyObject, observer: &Observer, name: &str) {
    let script = format!(
        "window.{name} = {{ postMessage: text => \
         webkit.messageHandlers.{name}.postMessage(String(text)) }}"
    );
    let messages = messages_of(web_view);
    // SAFETY: these are public methods of WebKit, on the main thread. The controller keeps the
    // observer, which has the method that it calls, and no name comes twice.
    unsafe {
        let () = msg_send![
            &*messages,
            addScriptMessageHandler: observer,
            name: &*NSString::from_str(name)
        ];
        let in_each_page: Allocated<AnyObject> = msg_send![class!(WKUserScript), alloc];
        let in_each_page: Retained<AnyObject> = msg_send![
            in_each_page,
            initWithSource: &*NSString::from_str(&script),
            injectionTime: AT_ITS_START,
            forMainFrameOnly: true
        ];
        let () = msg_send![&*messages, addUserScript: &*in_each_page];
    }
}

pub(super) fn text_of(message: &AnyObject, name: &str) -> Option<String> {
    // SAFETY: a `WKScriptMessage`, on the main thread.
    let (own, body): (Retained<NSString>, Retained<AnyObject>) =
        unsafe { (msg_send![message, name], msg_send![message, body]) };
    let text = body.downcast::<NSString>().ok()?;
    (own.to_string() == name).then(|| text.to_string())
}

pub(super) fn event_in(message: &AnyObject, listeners: &[Listener]) -> Option<PageEvent> {
    let texts = listeners
        .iter()
        .map(|listener| Some((listener, text_of(message, &listener.name)?)));
    let (listener, text) = texts.flatten().next()?;
    // SAFETY: a `WKScriptMessage` has the `WKFrameInfo` that it comes from, with its origin.
    let (is_whole_page, scheme, host, port) = unsafe {
        let frame: Retained<AnyObject> = msg_send![message, frameInfo];
        let origin: Retained<AnyObject> = msg_send![&*frame, securityOrigin];
        let scheme: Retained<NSString> = msg_send![&*origin, protocol];
        let host: Retained<NSString> = msg_send![&*origin, host];
        let port: isize = msg_send![&*origin, port];
        let is_whole_page: bool = msg_send![&*frame, isMainFrame];
        (is_whole_page, scheme, host, port)
    };
    let port = if port == 0 {
        String::new()
    } else {
        format!(":{port}")
    };
    let site = format!("{scheme}://{host}{port}");
    let may_speak = is_whole_page && listener.sites.iter().any(|place| place.has(&site));
    may_speak.then_some(PageEvent::Said {
        listener: listener.number,
        text,
    })
}
