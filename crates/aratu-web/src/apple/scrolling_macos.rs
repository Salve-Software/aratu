//! How far a page is scrolled and how large it is, as a script in it tells. A web view on macOS tells it
//! nowhere else. The script is in a world of its own, which those of the page do not see.

use objc2::rc::{Allocated, Retained};
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use objc2_foundation::NSString;

use super::Observer;
use crate::event::{PageEvent, Scrolled};

const NAME: &str = "aratuScroll";
const AT_ITS_START: isize = 0;
const TELL: &str = "{ const tell = () => { const all = document.scrollingElement; \
    if (all) webkit.messageHandlers.aratuScroll.postMessage([scrollX, scrollY, all.scrollWidth, \
    all.scrollHeight, innerWidth, innerHeight].join(' ')); }; \
    addEventListener('scroll', tell, { passive: true }); addEventListener('resize', tell); \
    addEventListener('load', tell); new ResizeObserver(tell).observe(document.documentElement); \
    tell(); } 0";

fn messages_of(web_view: &AnyObject) -> Retained<AnyObject> {
    // SAFETY: a `WKWebView`, on the main thread, whose configuration has a controller.
    unsafe {
        let configuration: Retained<AnyObject> = msg_send![web_view, configuration];
        msg_send![&*configuration, userContentController]
    }
}

pub(super) fn follow(web_view: &AnyObject, observer: &Observer) {
    let script = NSString::from_str(TELL);
    let messages = messages_of(web_view);
    // SAFETY: these are public methods of WebKit, on the main thread. The controller keeps the
    // observer, which has the method that it calls.
    unsafe {
        let world: Retained<AnyObject> = msg_send![class!(WKContentWorld), defaultClientWorld];
        let () = msg_send![
            &*messages,
            addScriptMessageHandler: observer,
            contentWorld: &*world,
            name: &*NSString::from_str(NAME)
        ];
        let in_each_page: Allocated<AnyObject> = msg_send![class!(WKUserScript), alloc];
        let in_each_page: Retained<AnyObject> = msg_send![
            in_each_page,
            initWithSource: &*script,
            injectionTime: AT_ITS_START,
            forMainFrameOnly: true,
            inContentWorld: &*world
        ];
        let () = msg_send![&*messages, addUserScript: &*in_each_page];
        let in_all_of_it: Option<&AnyObject> = None;
        let on_done: Option<&block2::DynBlock<dyn Fn(*mut AnyObject, *mut AnyObject)>> = None;
        let () = msg_send![
            web_view,
            evaluateJavaScript: &*script,
            inFrame: in_all_of_it,
            inContentWorld: &*world,
            completionHandler: on_done
        ];
    }
}

pub(super) fn leave(web_view: &AnyObject, _observer: &Observer) {
    // SAFETY: a public method of `WKUserContentController`, on the main thread.
    unsafe {
        let world: Retained<AnyObject> = msg_send![class!(WKContentWorld), defaultClientWorld];
        let () = msg_send![
            &*messages_of(web_view),
            removeScriptMessageHandlerForName: &*NSString::from_str(NAME),
            contentWorld: &*world
        ];
    }
}

pub(super) fn event_of(_key: &NSString, _web_view: &AnyObject) -> Option<PageEvent> {
    None
}

pub(super) fn event_in(message: &AnyObject) -> Option<PageEvent> {
    // SAFETY: a `WKScriptMessage`, on the main thread.
    let body: Retained<AnyObject> = unsafe { msg_send![message, body] };
    let body = body.downcast::<NSString>().ok()?.to_string();
    scrolled_in(&body).map(PageEvent::Scrolled)
}

fn scrolled_in(told: &str) -> Option<Scrolled> {
    let sides: Vec<f32> = told
        .split(' ')
        .map(str::parse)
        .collect::<Result<_, _>>()
        .ok()?;
    let [across, down, width, height, shown_width, shown_height] = sides[..] else {
        return None;
    };
    Some(Scrolled {
        offset: [across, down],
        content: [width, height],
        shown: [shown_width, shown_height],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_script_tells_is_read_or_left() {
        let told = scrolled_in("0 12.5 320 900 320 480").expect("six numbers");
        assert_eq!(told.offset, [0.0, 12.5]);
        assert_eq!((told.content, told.shown), ([320.0, 900.0], [320.0, 480.0]));
        for odd in ["", "0 12.5", "0 1 2 3 4 five", "0 1 2 3 4 5 6"] {
            assert_eq!(scrolled_in(odd), None, "{odd}");
        }
    }
}
