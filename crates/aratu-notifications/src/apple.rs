//! `UNUserNotificationCenter`.

use std::cell::RefCell;
use std::ptr::NonNull;
use std::sync::mpsc::channel;
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::Duration;

use aratu_metal::host::open_link;
use aratu_system::Permission;
use aratu_ui::{ReplySender, Time};
use block2::{DynBlock, RcBlock};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool, NSObject, NSObjectProtocol};
use objc2::{AnyThread, class, define_class, msg_send, sel};
use objc2_foundation::{NSArray, NSBundle, NSDictionary, NSError, NSString};

use crate::{Notification, When};

#[link(name = "UserNotifications", kind = "framework")]
unsafe extern "C" {}

const ALERT_SOUND_AND_BADGE: usize = 1 << 2 | 1 << 1 | 1;
const BANNER_LIST_SOUND_AND_BADGE: usize = 1 << 4 | 1 << 3 | 1 << 1 | 1;
const NOTHING: usize = 0;
const LINK: &str = "link";
const SHORTEST_TRIGGER_SECONDS: f64 = 0.1;
const LONGEST_WAIT_FOR_SETTINGS: Duration = Duration::from_millis(100);
const NOT_DETERMINED: isize = 0;
const DENIED: isize = 1;

/// Is given a `UNNotification`, and what takes whether the user sees it.
#[doc(hidden)]
pub type OnPushed = fn(&AnyObject, Box<dyn FnOnce(bool)>);

static ON_PUSHED: OnceLock<OnPushed> = OnceLock::new();

/// Has `ask` decide on each notification that a server sends while the app is open.
#[doc(hidden)]
pub fn on_pushed(ask: OnPushed) {
    let _ = ON_PUSHED.set(ask);
}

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
            notification: &AnyObject,
            present: &DynBlock<dyn Fn(usize)>,
        ) {
            let Some(ask) = ON_PUSHED.get().filter(|_| is_pushed(notification)) else {
                return present.call((BANNER_LIST_SOUND_AND_BADGE,));
            };
            let present = present.copy();
            let answer = move |is_shown| {
                let how = if is_shown { BANNER_LIST_SOUND_AND_BADGE } else { NOTHING };
                present.call((how,));
            };
            ask(notification, Box::new(answer));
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
    let is_of_app_around = cfg!(all(target_os = "ios", feature = "hosted"));
    let is_ready = is_of_app_around || DELEGATE.with_borrow(Option::is_some);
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

fn is_pushed(notification: &AnyObject) -> bool {
    // SAFETY: a notification has these properties, and one that is shown at once has no trigger.
    unsafe {
        let request: Retained<AnyObject> = msg_send![notification, request];
        let trigger: Option<Retained<AnyObject>> = msg_send![&*request, trigger];
        trigger.is_some_and(
            |trigger| msg_send![&*trigger, isKindOfClass: class!(UNPushNotificationTrigger)],
        )
    }
}

fn link_of(response: &AnyObject) -> Option<String> {
    let key = NSString::from_str(LINK);
    // SAFETY: a response has these properties.
    let link: Option<Retained<AnyObject>> = unsafe {
        let notification: Retained<AnyObject> = msg_send![response, notification];
        let request: Retained<AnyObject> = msg_send![&*notification, request];
        let content: Retained<AnyObject> = msg_send![&*request, content];
        let information: Retained<AnyObject> = msg_send![&*content, userInfo];
        msg_send![&*information, objectForKey: &*key]
    };
    let link = link?.downcast::<NSString>().ok()?;
    Some(link.to_string())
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
            requestAuthorizationWithOptions: ALERT_SOUND_AND_BADGE,
            completionHandler: &*on_answer
        ];
    }
}

fn request_id(id: &str, weekday: Option<u8>) -> String {
    weekday.map_or_else(|| id.to_owned(), |day| format!("{id}#{day}"))
}

fn request_ids(id: &str) -> impl Iterator<Item = String> {
    let weekdays = std::iter::once(None).chain((0..7).map(Some));
    weekdays.map(move |day| request_id(id, day))
}

type Trigger = Option<Retained<AnyObject>>;

fn requests_for(id: &str, when: &When) -> Vec<(String, Trigger)> {
    match when {
        When::After(delay) if delay.is_zero() => vec![(request_id(id, None), None)],
        When::After(delay) => vec![(request_id(id, None), Some(after(*delay)))],
        When::At(day, time) => {
            let parts = clock_parts(*time);
            let gregorian = NSString::from_str("gregorian");
            // SAFETY: the classes have these methods, and the parts of a day are integers.
            unsafe {
                let calendar: Option<Retained<AnyObject>> =
                    msg_send![class!(NSCalendar), calendarWithIdentifier: &*gregorian];
                let _: () = msg_send![&*parts, setCalendar: calendar.as_deref()];
                let _: () = msg_send![&*parts, setYear: day.year() as isize];
                let _: () = msg_send![&*parts, setMonth: isize::from(day.month())];
                let _: () = msg_send![&*parts, setDay: isize::from(day.day())];
            }
            vec![(request_id(id, None), Some(when_clock_has(&parts, false)))]
        }
        When::Every(weekdays, time) if weekdays.len() == 7 => {
            let trigger = when_clock_has(&clock_parts(*time), true);
            vec![(request_id(id, None), Some(trigger))]
        }
        When::Every(weekdays, time) => {
            let on = |day: &u8| {
                let (parts, from_sunday) = (clock_parts(*time), isize::from((day + 1) % 7 + 1));
                // SAFETY: the class has this property, which is an integer.
                let _: () = unsafe { msg_send![&*parts, setWeekday: from_sunday] };
                (
                    request_id(id, Some(*day)),
                    Some(when_clock_has(&parts, true)),
                )
            };
            weekdays.iter().map(on).collect()
        }
    }
}

fn clock_parts(time: Time) -> Retained<AnyObject> {
    // SAFETY: the class has these properties, which are integers.
    unsafe {
        let parts: Retained<AnyObject> = msg_send![class!(NSDateComponents), new];
        let _: () = msg_send![&*parts, setHour: isize::from(time.hour())];
        let _: () = msg_send![&*parts, setMinute: isize::from(time.minute())];
        parts
    }
}

fn when_clock_has(parts: &AnyObject, repeats: bool) -> Retained<AnyObject> {
    // SAFETY: the class has this method, which copies the parts.
    unsafe {
        msg_send![
            class!(UNCalendarNotificationTrigger),
            triggerWithDateMatchingComponents: parts,
            repeats: repeats
        ]
    }
}

fn after(delay: Duration) -> Retained<AnyObject> {
    let seconds = delay.as_secs_f64().max(SHORTEST_TRIGGER_SECONDS);
    // SAFETY: the class has this method, and the time is more than zero.
    unsafe {
        msg_send![
            class!(UNTimeIntervalNotificationTrigger),
            triggerWithTimeInterval: seconds,
            repeats: false
        ]
    }
}

pub(crate) fn show(notification: &Notification, when: &When) {
    let Some(center) = center() else {
        return;
    };
    let requests = requests_for(&notification.id, when);
    let is_asked = |name: &String| requests.iter().any(|(asked, _)| asked == name);
    forget(
        &center,
        request_ids(&notification.id).filter(|name| !is_asked(name)),
    );
    let content = content_of(notification);
    let on_added: Option<&DynBlock<dyn Fn(*mut NSError)>> = None;
    for (name, trigger) in &requests {
        let name = NSString::from_str(name);
        // SAFETY: the classes have these methods, and the trigger and the block may be nil.
        unsafe {
            let request: Retained<AnyObject> = msg_send![
                class!(UNNotificationRequest),
                requestWithIdentifier: &*name,
                content: &*content,
                trigger: trigger.as_deref()
            ];
            let _: () = msg_send![
                &*center,
                addNotificationRequest: &*request,
                withCompletionHandler: on_added
            ];
        }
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
    if let Some(center) = center() {
        forget(&center, request_ids(id));
    }
}

pub(crate) fn dismiss_all() {
    if let Some(center) = center() {
        // SAFETY: the center has this method.
        let _: () = unsafe { msg_send![&*center, removeAllDeliveredNotifications] };
    }
}

pub(crate) fn set_badge(count: u32) {
    let Some(center) = center() else {
        return;
    };
    let on_set: Option<&DynBlock<dyn Fn(*mut NSError)>> = None;
    let count = count as isize;
    // SAFETY: the center is asked for the method, which macOS 12 lacks, and the block may be nil.
    unsafe {
        let set_badge = sel!(setBadgeCount:withCompletionHandler:);
        if msg_send![&*center, respondsToSelector: set_badge] {
            let _: () = msg_send![&*center, setBadgeCount: count, withCompletionHandler: on_set];
        }
    }
}

fn forget(center: &AnyObject, names: impl Iterator<Item = String>) {
    let names: Vec<_> = names.map(|name| NSString::from_str(&name)).collect();
    let names = NSArray::from_retained_slice(&names);
    // SAFETY: both methods take an array of strings.
    unsafe {
        let _: () = msg_send![center, removePendingNotificationRequestsWithIdentifiers: &*names];
        let _: () = msg_send![center, removeDeliveredNotificationsWithIdentifiers: &*names];
    }
}
