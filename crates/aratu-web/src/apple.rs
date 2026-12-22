//! `WKWebView`, which iOS and macOS have alike.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::rc::Rc;

use aratu_ui::{NativeView, Sender, on_cleanup};
use block2::RcBlock;
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyObject, NSObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, class, define_class, msg_send};
use objc2_core_foundation::CGRect;
use objc2_foundation::{NSArray, NSError, NSString, NSURL};

use crate::{Desk, Error, News, Order, Source, outcome};

#[link(name = "WebKit", kind = "framework")]
unsafe extern "C" {}

/// The properties of a browser that tell of its page.
const TELLING: [&str; 6] = [
    "URL",
    "title",
    "estimatedProgress",
    "loading",
    "canGoBack",
    "canGoForward",
];

fn news_of(browser: &AnyObject) -> News {
    // SAFETY: it is a `WKWebView`, which has these, on the main thread.
    unsafe {
        let address: Option<Retained<NSURL>> = msg_send![browser, URL];
        let title: Option<Retained<NSString>> = msg_send![browser, title];
        let progress: f64 = msg_send![browser, estimatedProgress];
        let address = address.and_then(|address| address.absoluteString());
        News {
            address: address.map_or_else(String::new, |address| address.to_string()),
            title: title.map_or_else(String::new, |title| title.to_string()),
            progress: progress as f32,
            loads: msg_send![browser, isLoading],
            goes_back: msg_send![browser, canGoBack],
            goes_forward: msg_send![browser, canGoForward],
        }
    }
}

define_class!(
    // SAFETY: `NSObject` asks nothing of its subclasses, and `Watch` has no `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "AratuPageWatch"]
    #[ivars = Sender<News>]
    struct Watch;

    impl Watch {
        #[unsafe(method(observeValueForKeyPath:ofObject:change:context:))]
        fn changed(
            &self,
            _property: Option<&NSString>,
            browser: Option<&AnyObject>,
            _change: Option<&AnyObject>,
            _context: *mut c_void,
        ) {
            if let Some(browser) = browser {
                self.ivars().send(news_of(browser));
            }
        }
    }
);

/// A `WKWebView`, and who watches its page.
pub(crate) struct Browser {
    view: Retained<AnyObject>,
    watch: Retained<Watch>,
}

impl Browser {
    fn new(main: MainThreadMarker, news: Sender<News>) -> Self {
        let watch = Watch::alloc(main).set_ivars(news);
        // SAFETY: the initializers of `NSObject` and `WKWebView`, on the main thread, and a watch
        // that answers for each property it is given and stays for as long as it has them.
        unsafe {
            let watch: Retained<Watch> = msg_send![super(watch), init];
            let options: Retained<AnyObject> = msg_send![class!(WKWebViewConfiguration), new];
            let view: Allocated<AnyObject> = msg_send![class!(WKWebView), alloc];
            let view: Retained<AnyObject> =
                msg_send![view, initWithFrame: CGRect::ZERO, configuration: &*options];
            for property in TELLING {
                let _: () = msg_send![
                    &*view,
                    addObserver: &*watch,
                    forKeyPath: &*NSString::from_str(property),
                    options: 0_usize,
                    context: std::ptr::null_mut::<c_void>()
                ];
            }
            Self { view, watch }
        }
    }

    pub(crate) fn obey(&self, order: Order) {
        let view = &*self.view;
        // SAFETY: methods of `WKWebView`, with what they take, on the main thread; what the ones
        // that go somewhere return is let go of. A script is answered with what it gave, or with why
        // it gave nothing, and either may be missing.
        unsafe {
            let _: Option<Retained<AnyObject>> = match order {
                Order::Go(Source::Address(address)) => {
                    let Some(address) = NSURL::URLWithString(&NSString::from_str(&address)) else {
                        return;
                    };
                    let request: Retained<AnyObject> =
                        msg_send![class!(NSURLRequest), requestWithURL: &*address];
                    msg_send![view, loadRequest: &*request]
                }
                Order::Go(Source::Html(html)) => {
                    let nowhere: Option<&NSURL> = None;
                    msg_send![view, loadHTMLString: &*NSString::from_str(&html), baseURL: nowhere]
                }
                Order::Back => msg_send![view, goBack],
                Order::Forward => msg_send![view, goForward],
                Order::Reload => msg_send![view, reload],
                Order::Stop => return msg_send![view, stopLoading],
                Order::Run(script, replier) => {
                    let replier = Cell::new(Some(replier));
                    let done = RcBlock::new(move |given: *mut AnyObject, error: *mut NSError| {
                        let answer = answer(given.as_ref(), error.as_ref());
                        if let Some(replier) = replier.take() {
                            replier.send(answer);
                        }
                    });
                    let script = NSString::from_str(&script);
                    return msg_send![
                        view,
                        evaluateJavaScript: &*script,
                        completionHandler: &*done
                    ];
                }
            };
        }
    }
}

impl Drop for Browser {
    fn drop(&mut self) {
        for property in TELLING {
            // SAFETY: the watch was given each of these when the browser was made.
            let _: () = unsafe {
                msg_send![
                    &*self.view,
                    removeObserver: &*self.watch,
                    forKeyPath: &*NSString::from_str(property)
                ]
            };
        }
        // SAFETY: a method of `WKWebView`, on the main thread.
        let _: () = unsafe { msg_send![&*self.view, stopLoading] };
    }
}

/// What a script gave, written in JSON, or why it gave nothing.
fn answer(given: Option<&AnyObject>, error: Option<&NSError>) -> Result<String, Error> {
    if let Some(error) = error {
        return Err(Error::Script(error.localizedDescription().to_string()));
    }
    let Some(given) = given else {
        return Ok("null".into());
    };
    let list = NSArray::from_slice(&[given]);
    // SAFETY: class methods of `NSJSONSerialization` with what they take: a list is written only if
    // all that is in it can be.
    let written: Option<Retained<objc2_foundation::NSData>> = unsafe {
        let class = class!(NSJSONSerialization);
        let can_be: bool = msg_send![class, isValidJSONObject: &*list];
        if !can_be {
            return Err(Error::Script("it gave what JSON has no word for".into()));
        }
        let unwanted: *mut *mut NSError = std::ptr::null_mut();
        msg_send![class, dataWithJSONObject: &*list, options: 0_usize, error: unwanted]
    };
    let written = written.map(|written| written.to_vec()).unwrap_or_default();
    let written = String::from_utf8(written).unwrap_or_default();
    let inside = written
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'));
    outcome(inside.unwrap_or_default().to_owned())
}

/// A browser that takes the orders of a desk while it is on the screen.
pub(crate) fn view(desk: Rc<RefCell<Desk>>, news: Sender<News>) -> NativeView {
    NativeView::new(move |main| {
        let browser = Browser::new(main, news);
        let view = browser.view.clone();
        desk.borrow_mut().open(browser);
        on_cleanup(move || desk.borrow_mut().close());
        view
    })
}
