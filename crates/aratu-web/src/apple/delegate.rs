//! What a page asks of the app: dialogs, windows, files, and links to other apps.

use std::cell::{Cell, RefCell};

use aratu_ui::Sender;
use block2::DynBlock;
use objc2::rc::{Retained, Weak};
use objc2::runtime::{AnyObject, Bool, NSObject};
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, Message, class, define_class, msg_send,
};
use objc2_foundation::{NSError, NSString, NSURL};

use super::dialog::{Dialog, Kind, ask};
use super::layout::once_laid_out;
use super::{Observer, scrolling};
use crate::LoadError;
use crate::address::{is_same_page, is_same_site};
use crate::event::PageEvent;
use crate::rules::Rules;

const WEB_SCHEMES: [&str; 7] = [
    "http",
    "https",
    "about",
    "blob",
    "data",
    "file",
    "javascript",
];
const CANCEL: isize = 0;
const ALLOW: isize = 1;
const LINK_TAPPED: isize = 0;
const CANCELLED: isize = -999;
const LEFT_TO_ANOTHER_APP: isize = 102;
const FIRST_HTTP_ERROR: u16 = 400;

pub(super) struct Told {
    events: Sender<PageEvent>,
    rules: Rules,
    observer: Retained<Observer>,
    page: Cell<usize>,
    status: Cell<Option<u16>>,
    refused: RefCell<Vec<(String, u16)>>,
    asked_with_headers: RefCell<Option<String>>,
}

define_class!(
    // SAFETY: `NSObject` has no requirements for subclasses, and `Delegate` has no `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "AratuPageDelegate"]
    #[ivars = Told]
    pub(super) struct Delegate;

    impl Delegate {
        #[unsafe(method_id(webView:createWebViewWithConfiguration:forNavigationAction:windowFeatures:))]
        fn open_window(
            &self,
            page: &AnyObject,
            _configuration: &AnyObject,
            action: &AnyObject,
            _features: &AnyObject,
        ) -> Option<Retained<AnyObject>> {
            // SAFETY: a `WKNavigationAction` and a `WKWebView`, on the main thread.
            let _: Option<Retained<AnyObject>> = unsafe {
                let request: Retained<AnyObject> = msg_send![action, request];
                msg_send![page, loadRequest: &*request]
            };
            None
        }

        #[unsafe(method(webView:runJavaScriptAlertPanelWithMessage:initiatedByFrame:completionHandler:))]
        fn alert(
            &self,
            page: &AnyObject,
            message: &NSString,
            frame: &AnyObject,
            on_close: &DynBlock<dyn Fn()>,
        ) {
            let on_close = on_close.copy();
            let dialog = dialog_of(frame, message, Kind::Alert);
            ask(page, &dialog, move |_| on_close.call(()));
        }

        #[unsafe(method(webView:runJavaScriptConfirmPanelWithMessage:initiatedByFrame:completionHandler:))]
        fn confirm(
            &self,
            page: &AnyObject,
            message: &NSString,
            frame: &AnyObject,
            on_answer: &DynBlock<dyn Fn(Bool)>,
        ) {
            let on_answer = on_answer.copy();
            let dialog = dialog_of(frame, message, Kind::Confirm);
            ask(page, &dialog, move |answer| {
                on_answer.call((answer.is_some().into(),));
            });
        }

        #[unsafe(method(webView:runJavaScriptTextInputPanelWithPrompt:defaultText:initiatedByFrame:completionHandler:))]
        fn prompt(
            &self,
            page: &AnyObject,
            message: &NSString,
            text: Option<&NSString>,
            frame: &AnyObject,
            on_answer: &DynBlock<dyn Fn(*mut NSString)>,
        ) {
            let on_answer = on_answer.copy();
            let text = text.map_or_else(NSString::new, NSString::retain);
            let dialog = dialog_of(frame, message, Kind::Prompt { text });
            ask(page, &dialog, move |answer| {
                let answer = answer.map(|answer| NSString::from_str(&answer));
                let answer = answer
                    .as_deref()
                    .map_or(std::ptr::null(), std::ptr::from_ref);
                on_answer.call((answer.cast_mut(),));
            });
        }

        #[cfg(target_os = "macos")]
        #[unsafe(method(webView:runOpenPanelWithParameters:initiatedByFrame:completionHandler:))]
        fn choose_files(
            &self,
            page: &AnyObject,
            parameters: &AnyObject,
            _frame: &AnyObject,
            on_chosen: &DynBlock<dyn Fn(*mut AnyObject)>,
        ) {
            super::files::choose(page, parameters, on_chosen);
        }

        #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
        fn decide(&self, page: &AnyObject, action: &AnyObject, decide: &DynBlock<dyn Fn(isize)>) {
            let Asking {
                url,
                is_for_whole_page,
                is_link,
                is_get,
            } = Asking::by(action);
            let scheme = url.as_ref().and_then(|url| url.scheme());
            let is_for_page = scheme.is_none_or(|scheme| {
                let scheme = scheme.to_string().to_lowercase();
                WEB_SCHEMES.contains(&&*scheme)
            });
            let address = url.as_ref().and_then(|url| url.absoluteString());
            let address = address.map_or_else(String::new, |address| address.to_string());
            let Told { events, rules, .. } = self.ivars();
            if is_for_whole_page && rules.catch_and_tell(&address, events) {
                return decide.call((CANCEL,));
            }
            if is_for_whole_page && is_get && self.leads_headers_elsewhere(&address) {
                decide.call((CANCEL,));
                return load_without_headers(page, url.as_deref());
            }
            if !is_for_page && is_link {
                aratu_system::open_url(&address);
            }
            decide.call((if is_for_page { ALLOW } else { CANCEL },));
        }

        #[unsafe(method(webView:decidePolicyForNavigationResponse:decisionHandler:))]
        fn decide_on_answer(
            &self,
            _page: &AnyObject,
            answer: &AnyObject,
            decide: &DynBlock<dyn Fn(isize)>,
        ) {
            // SAFETY: a `WKNavigationResponse` and its `NSURLResponse`, whose URL may be nil.
            let (can_be_shown, is_whole_page, url): (bool, bool, Option<Retained<NSURL>>) = unsafe {
                let response: Retained<AnyObject> = msg_send![answer, response];
                let is_whole_page = msg_send![answer, isForMainFrame];
                if is_whole_page {
                    self.ivars().status.set(Some(status_of(&response)));
                }
                (
                    msg_send![answer, canShowMIMEType],
                    is_whole_page,
                    msg_send![&*response, URL],
                )
            };
            let address = url.and_then(|url| url.absoluteString());
            if let Some(file) = address.filter(|_| !can_be_shown && is_whole_page) {
                aratu_system::open_url(&file.to_string());
            }
            decide.call((if can_be_shown { ALLOW } else { CANCEL },));
        }

        #[unsafe(method(webView:didStartProvisionalNavigation:))]
        fn began(&self, _page: &AnyObject, _load: Option<&AnyObject>) {
            self.ivars().status.take();
        }

        #[unsafe(method(webView:didCommitNavigation:))]
        fn arrived(&self, page: &AnyObject, _load: Option<&AnyObject>) {
            let told = self.ivars();
            told.page.set(told.page.get() + 1);
            told.asked_with_headers.take();
            scrolling::expect_page(&told.observer);
            let http_error = self.http_error_of(page);
            told.events.send(PageEvent::Arrived { http_error });
        }

        #[unsafe(method(webView:didFinishNavigation:))]
        fn finished(&self, page: &AnyObject, _load: Option<&AnyObject>) {
            if !self.ivars().observer.ivars().follows_scroll.get() {
                return self.ivars().events.send(PageEvent::Finished);
            }
            let (delegate, number) = (self.retain(), self.ivars().page.get());
            let web_view = Weak::new(page);
            once_laid_out(page, move || delegate.tell_finished(number, &web_view));
        }

        #[unsafe(method(webView:didFailProvisionalNavigation:withError:))]
        fn did_not_begin(&self, _page: &AnyObject, _load: Option<&AnyObject>, error: &NSError) {
            self.tell_why(error);
        }

        #[unsafe(method(webView:didFailNavigation:withError:))]
        fn did_not_finish(&self, _page: &AnyObject, _load: Option<&AnyObject>, error: &NSError) {
            self.tell_why(error);
        }

        #[unsafe(method(webViewWebContentProcessDidTerminate:))]
        fn ended(&self, _page: &AnyObject) {
            self.ivars().events.send(PageEvent::ProcessEnded);
        }
    }
);

impl Delegate {
    pub(super) fn new(
        main: MainThreadMarker,
        events: Sender<PageEvent>,
        rules: Rules,
        observer: Retained<Observer>,
    ) -> Retained<Self> {
        let delegate = Self::alloc(main).set_ivars(Told {
            events,
            rules,
            observer,
            page: Cell::default(),
            status: Cell::default(),
            refused: RefCell::default(),
            asked_with_headers: RefCell::default(),
        });
        // SAFETY: `init` is the initializer of `NSObject`.
        unsafe { msg_send![super(delegate), init] }
    }

    fn tell_finished(&self, number: usize, web_view: &Weak<AnyObject>) {
        let Told {
            events,
            observer,
            page,
            ..
        } = self.ivars();
        if let Some(web_view) = web_view.load().filter(|_| page.get() == number) {
            scrolling::tell_size(observer, &web_view);
            events.send(PageEvent::Finished);
        }
    }

    // WebKit keeps the last pages in memory, and asks no server again for one that somebody goes back to.
    fn http_error_of(&self, page: &AnyObject) -> Option<u16> {
        // SAFETY: a `WKWebView`, on the main thread.
        let url: Option<Retained<NSURL>> = unsafe { msg_send![page, URL] };
        let address = url.and_then(|url| url.absoluteString())?.to_string();
        let Told {
            status, refused, ..
        } = self.ivars();
        let mut refused = refused.borrow_mut();
        if let Some(status) = status.take() {
            refused.retain(|(own, _)| *own != address);
            refused.extend((status >= FIRST_HTTP_ERROR).then(|| (address.clone(), status)));
        }
        let known = refused.iter().find(|(own, _)| *own == address);
        known.map(|(_, status)| *status)
    }

    pub(super) fn expect(&self, address: &str, has_headers: bool) {
        let Told {
            refused,
            asked_with_headers,
            ..
        } = self.ivars();
        refused
            .borrow_mut()
            .retain(|(own, _)| !is_same_page(own, address));
        asked_with_headers.replace(has_headers.then(|| address.to_owned()));
    }

    // WebKit takes them along to wherever a server redirects, and leaves out `Authorization` alone.
    fn leads_headers_elsewhere(&self, address: &str) -> bool {
        let mut asked = self.ivars().asked_with_headers.borrow_mut();
        let is_elsewhere = |asked: &mut String| !is_same_site(asked, address);
        asked.take_if(is_elsewhere).is_some()
    }

    fn tell_why(&self, error: &NSError) {
        if matches!(error.code(), CANCELLED | LEFT_TO_ANOTHER_APP) {
            return;
        }
        let address = NSString::from_str("NSErrorFailingURLKey");
        // SAFETY: the details of an error are a dictionary with text for its keys.
        let url: Option<Retained<AnyObject>> = unsafe {
            let details: Retained<AnyObject> = msg_send![error, userInfo];
            msg_send![&*details, objectForKey: &*address]
        };
        let url = url.and_then(|url| url.downcast::<NSURL>().ok());
        let url = url.and_then(|url| url.absoluteString());
        self.ivars().events.send(PageEvent::Failed(LoadError {
            url: url.map_or_else(String::new, |url| url.to_string()),
            message: error.localizedDescription().to_string(),
            code: error.code() as i32,
        }));
    }
}

struct Asking {
    url: Option<Retained<NSURL>>,
    is_for_whole_page: bool,
    is_link: bool,
    is_get: bool,
}

impl Asking {
    fn by(action: &AnyObject) -> Self {
        // SAFETY: a `WKNavigationAction` has an `NSURLRequest`, whose URL may be nil, and a `WKFrameInfo`,
        // which is nil for a new window.
        unsafe {
            let request: Retained<AnyObject> = msg_send![action, request];
            let method: Option<Retained<NSString>> = msg_send![&*request, HTTPMethod];
            let frame: Option<Retained<AnyObject>> = msg_send![action, targetFrame];
            let kind: isize = msg_send![action, navigationType];
            Self {
                url: msg_send![&*request, URL],
                is_for_whole_page: frame.is_none_or(|frame| msg_send![&*frame, isMainFrame]),
                is_link: kind == LINK_TAPPED,
                is_get: method.is_none_or(|method| method.to_string() == "GET"),
            }
        }
    }
}

fn load_without_headers(page: &AnyObject, url: Option<&NSURL>) {
    // SAFETY: a `WKWebView` and a request of our own, on the main thread.
    let _: Option<Retained<AnyObject>> = unsafe {
        let request: Retained<AnyObject> = msg_send![class!(NSURLRequest), requestWithURL: url];
        msg_send![page, loadRequest: &*request]
    };
}

fn status_of(response: &AnyObject) -> u16 {
    // SAFETY: only an `NSHTTPURLResponse` is asked for its status.
    let status: isize = unsafe {
        let is_of_http: bool = msg_send![response, isKindOfClass: class!(NSHTTPURLResponse)];
        if is_of_http {
            msg_send![response, statusCode]
        } else {
            0
        }
    };
    status as u16
}

fn dialog_of(frame: &AnyObject, message: &NSString, kind: Kind) -> Dialog {
    // SAFETY: a `WKFrameInfo`, which has the origin of its content.
    let origin = unsafe {
        let origin: Retained<AnyObject> = msg_send![frame, securityOrigin];
        msg_send![&*origin, host]
    };
    Dialog {
        origin,
        message: message.retain(),
        kind,
    }
}
