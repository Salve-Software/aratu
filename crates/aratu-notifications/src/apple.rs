//! `UNUserNotificationCenter`.

use std::cell::RefCell;
use std::ptr::NonNull;
use std::sync::mpsc::channel;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use aratu_metal::host::open_link;
use aratu_system::Permission;
use aratu_ui::ReplySender;
use block2::{DynBlock, RcBlock};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool, NSObject, NSObjectProtocol};
use objc2::{AnyThread, class, define_class, msg_send};
use objc2_foundation::{NSArray, NSBundle, NSDictionary, NSError, NSString};

use crate::Notification;

#[link(name = "UserNotifications", kind = "framework")]
unsafe extern "C" {}

const ALERT_AND_SOUND: usize = 1 << 2 | 1 << 1;
const BANNER_LIST_AND_SOUND: usize = 1 << 4 | 1 << 3 | 1 << 1;
const LINK: &str = "link";
const SHORTEST_TRIGGER_SECONDS: f64 = 0.1;
const LONGEST_WAIT_FOR_SETTINGS: Duration = Duration::from_millis(100);
const NOT_DETERMINED: isize = 0;
const DENIED: isize = 1;

define_class!(
    // SAFETY: `NSObject` has no requirements for subclasses, and `CenterDelegate` has no `Drop`.
    #[unsafe(super(NSObject))]
    #[name = "AratuNotificationCenterDelegate"]
    struct CenterDelegate;

    // SAFETY: the protocol has no requirements.
    unsafe impl NSObjectProtocol for CenterDelegate {}

    impl CenterDelegate {
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn will_present(
            &self,
            _center: &AnyObject,
            _notification: &AnyObject,
            present: &DynBlock<dyn Fn(usize)>,
        ) {
            present.call((BANNER_LIST_AND_SOUND,));
        }

        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn did_receive(
            &self,
            _center: &AnyObject,
            response: &AnyObject,
            on_done: &DynBlock<dyn Fn()>,
        ) {
            if let Some(link) = link_of(response) {
                open_link(link);
            }
            on_done.call(());
        }
    }
);

thread_local! {
    // The center does not keep its delegate.
    static DELEGATE: RefCell<Option<Retained<CenterDelegate>>> = const { RefCell::new(None) };
}

// An executable outside of a bundle has no center, and asking for it ends the process.
fn center() -> Option<Retained<AnyObject>> {
    NSBundle::mainBundle().bundleIdentifier()?;
    // SAFETY: the shared center, in a process with a bundle.
    Some(unsafe { msg_send![class!(UNUserNotificationCenter), currentNotificationCenter] })
}

pub(crate) fn prepare() {
    let is_ready = DELEGATE.with_borrow(Option::is_some);
    let Some(center) = center().filter(|_| !is_ready) else {
        return;
    };
    // SAFETY: `init` of `NSObject`, and the delegate has the methods of the protocol.
    unsafe {
        let delegate: Retained<CenterDelegate> = msg_send![CenterDelegate::alloc(), init];
        let _: () = msg_send![&*center, setDelegate: &*delegate];
        DELEGATE.set(Some(delegate));
    }
}

fn link_of(response: &AnyObject) -> Option<String> {
    let key = NSString::from_str(LINK);
    // SAFETY: a response has these properties, and only `add` puts a value under the key.
    let link: Option<Retained<NSString>> = unsafe {
        let notification: Retained<AnyObject> = msg_send![response, notification];
        let request: Retained<AnyObject> = msg_send![&*notification, request];
        let content: Retained<AnyObject> = msg_send![&*request, content];
        let information: Retained<AnyObject> = msg_send![&*content, userInfo];
        msg_send![&*information, objectForKey: &*key]
    };
    link.map(|link| link.to_string())
}

pub(crate) fn permission() -> Permission {
    let Some(center) = center() else {
        return Permission::Denied;
    };
    let (sender, status) = channel();
    let on_settings = RcBlock::new(move |settings: NonNull<AnyObject>| {
        // SAFETY: the settings live during the call, and their status is an `NSInteger`.
        let status: isize = unsafe { msg_send![settings.as_ref(), authorizationStatus] };
        let _ = sender.send(status);
    });
    // SAFETY: the center copies the block and calls it once, on a queue of its own.
    unsafe {
        let _: () =
            msg_send![&*center, getNotificationSettingsWithCompletionHandler: &*on_settings];
    }
    match status.recv_timeout(LONGEST_WAIT_FOR_SETTINGS) {
        Ok(NOT_DETERMINED) | Err(_) => Permission::Undecided,
        Ok(DENIED) => Permission::Denied,
        Ok(_) => Permission::Granted,
    }
}

pub(crate) fn request_permission(sender: ReplySender<()>) {
    let Some(center) = center() else {
        return;
    };
    let sender = Mutex::new(Some(sender));
    let on_answer = RcBlock::new(move |_is_allowed: Bool, _error: *mut NSError| {
        drop(sender.lock().unwrap_or_else(PoisonError::into_inner).take());
    });
    // SAFETY: the center copies the block and calls it once, on a queue of its own.
    unsafe {
        let _: () = msg_send![
            &*center,
            requestAuthorizationWithOptions: ALERT_AND_SOUND,
            completionHandler: &*on_answer
        ];
    }
}

pub(crate) fn show(notification: Notification, delay: Duration) {
    let Some(center) = center() else {
        return;
    };
    let id = NSString::from_str(&notification.id);
    let on_added: Option<&DynBlock<dyn Fn(*mut NSError)>> = None;
    // SAFETY: the classes have these methods, and the trigger and the block may be nil.
    unsafe {
        let trigger: Option<Retained<AnyObject>> = if delay.is_zero() {
            None
        } else {
            msg_send![
                class!(UNTimeIntervalNotificationTrigger),
                triggerWithTimeInterval: delay.as_secs_f64().max(SHORTEST_TRIGGER_SECONDS),
                repeats: false
            ]
        };
        let request: Retained<AnyObject> = msg_send![
            class!(UNNotificationRequest),
            requestWithIdentifier: &*id,
            content: &*content_of(&notification),
            trigger: trigger.as_deref()
        ];
        let _: () = msg_send![
            &*center,
            addNotificationRequest: &*request,
            withCompletionHandler: on_added
        ];
    }
}

fn content_of(notification: &Notification) -> Retained<AnyObject> {
    let title = NSString::from_str(&notification.title);
    let body = NSString::from_str(&notification.body);
    // SAFETY: the class has these properties.
    unsafe {
        let content: Retained<AnyObject> = msg_send![class!(UNMutableNotificationContent), new];
        let sound: Retained<AnyObject> = msg_send![class!(UNNotificationSound), defaultSound];
        let _: () = msg_send![&*content, setTitle: &*title];
        let _: () = msg_send![&*content, setBody: &*body];
        let _: () = msg_send![&*content, setSound: &*sound];
        if let Some(link) = &notification.link {
            let (key, link) = (NSString::from_str(LINK), NSString::from_str(link));
            let information = NSDictionary::from_slices(&[&*key], &[&*link]);
            let _: () = msg_send![&*content, setUserInfo: &*information];
        }
        content
    }
}

pub(crate) fn cancel(id: &str) {
    let Some(center) = center() else {
        return;
    };
    let ids = NSArray::from_retained_slice(&[NSString::from_str(id)]);
    // SAFETY: both methods take an array of strings.
    unsafe {
        let _: () = msg_send![&*center, removePendingNotificationRequestsWithIdentifiers: &*ids];
        let _: () = msg_send![&*center, removeDeliveredNotificationsWithIdentifiers: &*ids];
    }
}
