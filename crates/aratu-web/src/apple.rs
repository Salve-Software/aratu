//! `WKWebView`, on iOS and macOS.

mod delegate;
mod dialog;
#[cfg(target_os = "macos")]
mod files;
mod layout;
mod messages;
#[cfg_attr(target_os = "macos", path = "apple/scrolling_macos.rs")]
#[cfg_attr(not(target_os = "macos"), path = "apple/scrolling_ios.rs")]
mod scrolling;

use std::cell::{Cell, OnceCell, RefCell};
use std::ffi::c_void;
use std::rc::Rc;

use aratu_system::load_system_framework;
use aratu_ui::net::{Method, Request};
use aratu_ui::{NativeView, ReplySender, Sender, on_cleanup};
use block2::RcBlock;
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyObject, NSObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, class, define_class, msg_send};
use objc2_core_foundation::CGRect;
use objc2_foundation::{NSArray, NSData, NSError, NSString, NSURL};

use crate::controller::{Command, Controller, Execute, Listener};
use crate::event::{PageEvent, PageState};
use crate::rules::Rules;
use crate::script::{parse_result, script_to, wrap_script};
use crate::source::Source;
use crate::{Error, LoadError};
use delegate::Delegate;

const OBSERVED_KEYS: [&str; 6] = [
    "URL",
    "title",
    "estimatedProgress",
    "loading",
    "canGoBack",
    "canGoForward",
];
const BAD_ADDRESS: i32 = -1000;

pub(crate) fn native_view(
    controller: Rc<RefCell<Controller>>,
    events: Sender<PageEvent>,
) -> NativeView {
    NativeView::new(move |main| {
        load_system_framework("WebKit");
        let web_view = {
            let controller = controller.borrow();
            let store = controller.store.as_ref().map(Store::get);
            WebView::new(main, events, controller.rules.clone(), store)
        };
        let view = web_view.view.clone();
        controller.borrow_mut().attach(web_view);
        on_cleanup(move || controller.borrow_mut().detach());
        view
    })
}

// It is in memory only, and has to live as long as its page, which gets a new view each time that it is shown.
#[derive(Default)]
pub(crate) struct Store(OnceCell<Retained<AnyObject>>);

impl Store {
    fn get(&self) -> &AnyObject {
        self.0.get_or_init(|| {
            // SAFETY: this returns a new `WKWebsiteDataStore`, on the main thread.
            unsafe { msg_send![class!(WKWebsiteDataStore), nonPersistentDataStore] }
        })
    }
}

struct Heard {
    events: Sender<PageEvent>,
    listeners: RefCell<Vec<Listener>>,
    follows_scroll: Cell<bool>,
    #[cfg(target_os = "ios")]
    told: scrolling::Told,
}

define_class!(
    // SAFETY: `NSObject` has no requirements for subclasses, and `Observer` has no `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "AratuPageObserver"]
    #[ivars = Heard]
    struct Observer;

    impl Observer {
        #[unsafe(method(observeValueForKeyPath:ofObject:change:context:))]
        fn value_changed(
            &self,
            key: Option<&NSString>,
            web_view: Option<&AnyObject>,
            _change: Option<&AnyObject>,
            _context: *mut c_void,
        ) {
            let (Some(key), Some(web_view)) = (key, web_view) else {
                return;
            };
            if scrolling::is_followed(key) {
                return scrolling::tell(self, key, web_view);
            }
            let state = state_of(web_view);
            self.ivars().events.send(PageEvent::Changed(state));
        }

        #[cfg(target_os = "ios")]
        #[unsafe(method(tellSize:))]
        fn tell_size(&self, web_view: &AnyObject) {
            scrolling::tell_size(self, web_view);
        }

        #[unsafe(method(userContentController:didReceiveScriptMessage:))]
        fn told_by_the_page(&self, _controller: &AnyObject, message: &AnyObject) {
            let Heard {
                events, listeners, ..
            } = self.ivars();
            let said = messages::event_in(message, &listeners.borrow());
            if let Some(event) = said.or_else(|| scrolling::event_in(message)) {
                events.send(event);
            }
        }
    }
);

fn state_of(web_view: &AnyObject) -> PageState {
    // SAFETY: the object is a `WKWebView`, on the main thread, and has these properties.
    unsafe {
        let url: Option<Retained<NSURL>> = msg_send![web_view, URL];
        let title: Option<Retained<NSString>> = msg_send![web_view, title];
        let progress: f64 = msg_send![web_view, estimatedProgress];
        let url = url.and_then(|url| url.absoluteString());
        PageState {
            url: url.map_or_else(String::new, |url| url.to_string()),
            title: title.map_or_else(String::new, |title| title.to_string()),
            progress: progress as f32,
            is_loading: msg_send![web_view, isLoading],
            can_go_back: msg_send![web_view, canGoBack],
            can_go_forward: msg_send![web_view, canGoForward],
        }
    }
}

pub(crate) struct WebView {
    view: Retained<AnyObject>,
    observer: Retained<Observer>,
    rules: Rules,
    delegate: Retained<Delegate>,
}

impl WebView {
    fn new(
        main: MainThreadMarker,
        events: Sender<PageEvent>,
        rules: Rules,
        store: Option<&AnyObject>,
    ) -> Self {
        let observer = Observer::alloc(main).set_ivars(Heard {
            events: events.clone(),
            listeners: RefCell::default(),
            follows_scroll: Cell::new(false),
            #[cfg(target_os = "ios")]
            told: scrolling::Told::default(),
        });
        // SAFETY: these are the initializers of the two classes, on the main thread.
        let (view, observer) = unsafe {
            let observer: Retained<Observer> = msg_send![super(observer), init];
            let configuration: Retained<AnyObject> = msg_send![class!(WKWebViewConfiguration), new];
            let preferences: Retained<AnyObject> = msg_send![&*configuration, preferences];
            let () = msg_send![&*preferences, setElementFullscreenEnabled: true];
            if let Some(store) = store {
                let () = msg_send![&*configuration, setWebsiteDataStore: store];
            }
            #[cfg(target_os = "ios")]
            let () = msg_send![&*configuration, setAllowsInlineMediaPlayback: true];
            let view: Allocated<AnyObject> = msg_send![class!(WKWebView), alloc];
            let view: Retained<AnyObject> =
                msg_send![view, initWithFrame: CGRect::ZERO, configuration: &*configuration];
            #[cfg(target_os = "ios")]
            {
                let pane: Retained<AnyObject> = msg_send![&*view, scrollView];
                let () = msg_send![&*pane, setScrollsToTop: false];
            }
            (view, observer)
        };
        let delegate = Delegate::new(main, events, rules.clone(), observer.clone());
        // SAFETY: a `WKWebView` does not retain its delegates, and clears them when they go.
        unsafe {
            let () = msg_send![&*view, setUIDelegate: &*delegate];
            let () = msg_send![&*view, setNavigationDelegate: &*delegate];
        }
        for key in OBSERVED_KEYS {
            // SAFETY: the observer outlives the observation, which ends in `drop`.
            unsafe {
                let () = msg_send![
                    &*view,
                    addObserver: &*observer,
                    forKeyPath: &*NSString::from_str(key),
                    options: 0_usize,
                    context: std::ptr::null_mut::<c_void>()
                ];
            }
        }
        Self {
            view,
            observer,
            rules,
            delegate,
        }
    }

    // What WebKit asks about is the address as `NSURL` writes it.
    fn address(&self, url: &str) -> Option<Retained<NSURL>> {
        let address = NSURL::URLWithString(&NSString::from_str(url));
        if let Some(written) = address
            .as_ref()
            .and_then(|address| address.absoluteString())
        {
            self.rules.allow(&written.to_string());
        } else {
            let events = &self.observer.ivars().events;
            events.send(PageEvent::Failed(LoadError {
                url: url.to_owned(),
                message: "it is not an address".into(),
                code: BAD_ADDRESS,
            }));
        }
        address
    }

    fn load(&self, request: &Request) {
        let Some(url) = self.address(&request.url) else {
            return;
        };
        let has_headers = request.method == Method::Get && !request.headers.is_empty();
        self.delegate.expect(&request.url, has_headers);
        let method = NSString::from_str(request.method.name());
        // SAFETY: an `NSMutableURLRequest` of our own, and a `WKWebView`, on the main thread.
        unsafe {
            let asked: Retained<AnyObject> =
                msg_send![class!(NSMutableURLRequest), requestWithURL: &*url];
            let () = msg_send![&*asked, setHTTPMethod: &*method];
            for (name, value) in &request.headers {
                let [name, value] = [name, value].map(|text| NSString::from_str(text));
                let () = msg_send![&*asked, setValue: &*value, forHTTPHeaderField: &*name];
            }
            if !request.body.is_empty() {
                let () = msg_send![&*asked, setHTTPBody: &*NSData::with_bytes(&request.body)];
            }
            let _: Option<Retained<AnyObject>> = msg_send![&*self.view, loadRequest: &*asked];
        }
    }

    fn load_html(&self, html: &str, address: Option<&str>) {
        let base_url = address.map(|address| self.address(address));
        if base_url.as_ref().is_some_and(Option::is_none) {
            return;
        }
        self.delegate.expect(address.unwrap_or_default(), false);
        let (html, base_url) = (NSString::from_str(html), base_url.flatten());
        // SAFETY: the view is a `WKWebView`, on the main thread.
        let _: Option<Retained<AnyObject>> =
            unsafe { msg_send![&*self.view, loadHTMLString: &*html, baseURL: base_url.as_deref()] };
    }

    fn navigate(&self, navigation: Navigation) {
        // SAFETY: the view is a `WKWebView`, on the main thread.
        let _: Option<Retained<AnyObject>> = unsafe {
            match navigation {
                Navigation::Back => msg_send![&*self.view, goBack],
                Navigation::Forward => msg_send![&*self.view, goForward],
                Navigation::Reload => msg_send![&*self.view, reload],
            }
        };
    }

    fn stop(&self) {
        // SAFETY: the view is a `WKWebView`, on the main thread.
        unsafe { msg_send![&*self.view, stopLoading] }
    }

    fn evaluate(&self, script: &str, reply: Option<ReplySender<Result<String, Error>>>) {
        let reply = Cell::new(reply);
        let completion = RcBlock::new(move |value: *mut AnyObject, error: *mut NSError| {
            // SAFETY: both are null or alive during the call.
            let result = unsafe { script_result(value.as_ref(), error.as_ref()) };
            if let Some(reply) = reply.take() {
                reply.send(result);
            }
        });
        // SAFETY: the view is a `WKWebView`, on the main thread, where it runs the block once.
        unsafe {
            let () = msg_send![
                &*self.view,
                evaluateJavaScript: &*NSString::from_str(script),
                completionHandler: &*completion
            ];
        }
    }
}

impl Execute for WebView {
    fn loses_texts(&self) -> bool {
        true
    }

    fn execute(&self, command: Command) {
        match command {
            Command::Load(Source::Request(request)) => self.load(&request),
            Command::Load(Source::Html { html, address }) => {
                self.load_html(&html, address.as_deref());
            }
            Command::GoTo(address) => self.evaluate(&script_to(&address), None),
            Command::Evaluate(script, reply) => self.evaluate(&wrap_script(&script), Some(reply)),
            Command::Listen(listener) => {
                messages::expect(&self.view, &self.observer, &listener.name);
                self.observer.ivars().listeners.borrow_mut().push(listener);
            }
            Command::Back => self.navigate(Navigation::Back),
            Command::Forward => self.navigate(Navigation::Forward),
            Command::Reload => self.navigate(Navigation::Reload),
            Command::Stop => self.stop(),
            Command::FollowScroll => {
                if !self.observer.ivars().follows_scroll.replace(true) {
                    scrolling::follow(&self.view, &self.observer);
                }
            }
        }
    }
}

enum Navigation {
    Back,
    Forward,
    Reload,
}

impl Drop for WebView {
    fn drop(&mut self) {
        for key in OBSERVED_KEYS {
            // SAFETY: `new` added the observer for each of these keys.
            unsafe {
                let () = msg_send![
                    &*self.view,
                    removeObserver: &*self.observer,
                    forKeyPath: &*NSString::from_str(key)
                ];
            }
        }
        if self.observer.ivars().follows_scroll.replace(false) {
            scrolling::leave(&self.view, &self.observer);
        }
        self.stop();
    }
}

fn script_result(value: Option<&AnyObject>, error: Option<&NSError>) -> Result<String, Error> {
    if let Some(error) = error {
        return Err(Error::Script(error.localizedDescription().to_string()));
    }
    let Some(value) = value else {
        return Ok("null".into());
    };
    let json = to_json(value).ok_or_else(|| Error::Script("the result is not JSON".into()))?;
    parse_result(json)
}

// `NSJSONSerialization` only takes a collection at the top level.
fn to_json(value: &AnyObject) -> Option<String> {
    let array = NSArray::from_slice(&[value]);
    let serialization = class!(NSJSONSerialization);
    // SAFETY: both are class methods of `NSJSONSerialization`, and the first one validates the
    // argument of the second.
    let data: Option<Retained<NSData>> = unsafe {
        let is_valid: bool = msg_send![serialization, isValidJSONObject: &*array];
        if !is_valid {
            return None;
        }
        let error: *mut *mut NSError = std::ptr::null_mut();
        msg_send![serialization, dataWithJSONObject: &*array, options: 0_usize, error: error]
    };
    let json = String::from_utf8(data?.to_vec()).ok()?;
    let value = json.strip_prefix('[')?.strip_suffix(']')?;
    Some(value.to_owned())
}
