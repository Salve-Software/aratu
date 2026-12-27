//! AppKit.

use std::cell::RefCell;
use std::path::{Path, PathBuf};

use aratu_metal::pasteboard;
use aratu_ui::ReplySender;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use objc2_core_foundation::CGRect;
use objc2_foundation::{NSArray, NSBundle, NSSearchPathDirectory, NSString, NSURL};

use crate::apple;

const RESPONSE_OK: isize = 1;
const RECT_EDGE_MAX_Y: usize = 3;
const IDLE_DISPLAY_SLEEP_DISABLED: u64 = 1 << 40;

thread_local! {
    static ACTIVITY: RefCell<Option<Retained<AnyObject>>> = const { RefCell::new(None) };
}

pub(crate) fn open_url(url: &str, sender: ReplySender<bool>) {
    let is_open = apple::parse_url(url).filter(has_app).is_some_and(|url| {
        // SAFETY: `openURL:` takes a URL and returns whether it was opened.
        unsafe { msg_send![&*workspace(), openURL: &*url] }
    });
    sender.send(is_open);
}

pub(crate) fn can_open_url(url: &str) -> bool {
    apple::parse_url(url).is_some_and(|url| has_app(&url))
}

fn has_app(url: &Retained<NSURL>) -> bool {
    // SAFETY: the method takes a URL, and returns that of an app or nil.
    let app: Option<Retained<NSURL>> =
        unsafe { msg_send![&*workspace(), URLForApplicationToOpenURL: &**url] };
    app.is_some()
}

fn workspace() -> Retained<AnyObject> {
    // SAFETY: there always is a shared workspace.
    unsafe { msg_send![class!(NSWorkspace), sharedWorkspace] }
}

pub(crate) fn open_settings() {
    crate::open_url("x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension");
}

pub(crate) fn keep_awake(is_on: bool) {
    let reason = NSString::from_str("something on the screen is watched");
    // SAFETY: the activity that began is ended once, and both methods take what is given here.
    let begun: Option<Retained<AnyObject>> = unsafe {
        let process: Retained<AnyObject> = msg_send![class!(NSProcessInfo), processInfo];
        if let Some(activity) = ACTIVITY.take() {
            let _: () = msg_send![&*process, endActivity: &*activity];
        }
        is_on.then(|| {
            msg_send![
                &*process,
                beginActivityWithOptions: IDLE_DISPLAY_SLEEP_DISABLED,
                reason: &*reason
            ]
        })
    };
    ACTIVITY.set(begun);
}

pub(crate) fn share_text(text: &str) {
    share(&apple::text_items(text));
}

pub(crate) fn share_file(path: &Path) {
    share(&apple::file_items(path));
}

fn share(items: &NSArray<AnyObject>) {
    let Some(view) = content_view() else { return };
    // SAFETY: the picker has these methods, and this is the main thread.
    unsafe {
        let bounds: CGRect = msg_send![&*view, bounds];
        let picker: Retained<AnyObject> =
            msg_send![msg_send![class!(NSSharingServicePicker), alloc], initWithItems: items];
        let _: () = msg_send![
            &*picker,
            showRelativeToRect: bounds,
            ofView: &*view,
            preferredEdge: RECT_EDGE_MAX_Y
        ];
    }
}

fn content_view() -> Option<Retained<AnyObject>> {
    // SAFETY: both getters may return nil, and this is the main thread.
    unsafe {
        let app: Retained<AnyObject> = msg_send![class!(NSApplication), sharedApplication];
        let window: Option<Retained<AnyObject>> = msg_send![&*app, keyWindow];
        msg_send![&*window?, contentView]
    }
}

pub(crate) fn request_review() {
    if let Some(controller) = apple::review_controller() {
        // SAFETY: the class method takes nothing, and this is the main thread.
        unsafe { msg_send![controller, requestReview] }
    }
}

pub(crate) fn copy(text: &str) {
    pasteboard::write(text);
}

pub(crate) fn paste(sender: ReplySender<Option<String>>) {
    apple::paste(sender);
}

pub(crate) fn pick_photos(limit: usize, sender: ReplySender<Vec<PathBuf>>) {
    let kinds = NSArray::from_retained_slice(&[NSString::from_str("public.image")]);
    // SAFETY: the panel has these methods, and runs on the main thread until the user closes it.
    let urls: Option<Retained<NSArray<NSURL>>> = unsafe {
        let panel: Retained<AnyObject> = msg_send![class!(NSOpenPanel), openPanel];
        let _: () = msg_send![&*panel, setAllowsMultipleSelection: limit > 1];
        let _: () = msg_send![&*panel, setAllowedFileTypes: &*kinds];
        let response: isize = msg_send![&*panel, runModal];
        if response == RESPONSE_OK {
            msg_send![&*panel, URLs]
        } else {
            None
        }
    };
    let urls = urls.iter().flat_map(|urls| urls.iter());
    let paths = urls.filter_map(|url| Some(url.path()?.to_string().into()));
    sender.send(paths.take(limit).collect());
}

pub(crate) fn data_directory() -> PathBuf {
    apple::directory(NSSearchPathDirectory::ApplicationSupportDirectory).join(app_name())
}

pub(crate) fn cache_directory() -> PathBuf {
    apple::directory(NSSearchPathDirectory::CachesDirectory).join(app_name())
}

fn app_name() -> String {
    if let Some(identifier) = NSBundle::mainBundle().bundleIdentifier() {
        return identifier.to_string();
    }
    let executable = std::env::current_exe().unwrap_or_default();
    let name = executable.file_stem().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use std::pin::pin;
    use std::process::{self, Command};
    use std::task::{Context, Poll, Waker};
    use std::time::{Duration, Instant};

    use objc2::sel;

    use super::keep_awake;
    use crate::{apple, try_open_url};

    fn does_the_display_stay_on() -> bool {
        let told = Command::new("/usr/bin/pmset")
            .args(["-g", "assertions"])
            .output();
        let told = String::from_utf8(told.expect("a tool of the system").stdout);
        let ours = format!("pid {}(", process::id());
        let told = told.expect("a text");
        let mut own = told.lines().filter(|line| line.contains(&ours));
        own.any(|line| line.contains("PreventUserIdleDisplaySleep"))
    }

    #[test]
    fn the_system_keeps_the_display_on_while_it_is_asked_to() {
        for is_on in [true, false] {
            keep_awake(is_on);
            let began = Instant::now();
            while does_the_display_stay_on() != is_on {
                assert!(
                    began.elapsed() < Duration::from_secs(10),
                    "asked for {is_on}"
                );
            }
        }
    }

    #[test]
    fn the_class_that_asks_for_a_rating_is_found_when_it_is_needed() {
        let controller = apple::review_controller().expect("the class of StoreKit");
        assert!(controller.metaclass().responds_to(sel!(requestReview)));
    }

    #[test]
    fn an_address_that_no_app_takes_is_told() {
        for address in ["aratu-boat:call", "no address"] {
            let told = pin!(try_open_url(address));
            let told = told.poll(&mut Context::from_waker(Waker::noop()));
            assert_eq!(told, Poll::Ready(false), "{address}");
        }
    }
}
