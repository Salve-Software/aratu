//! APNs, by the delegate of the app. The delegate gets its methods from here, as the App Store asks each app that
//! has them for the right to notifications from a server.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::fs;
use std::ptr;
use std::sync::{Mutex, PoisonError};

use aratu_metal::uikit::app_delegate;
use aratu_notifications::on_pushed;
use aratu_ui::Sender;
use block2::DynBlock;
use objc2::ffi::{class_addMethod, method_getTypeEncoding};
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, NSObject};
use objc2::{ClassType, class, define_class, msg_send, sel};
use objc2_foundation::{NSArray, NSBundle, NSData, NSError, NSString};

use crate::phone::Told;
use crate::profile::is_for_development;
use crate::{Message, Service, Token, words};

const NEW_DATA: usize = 0;
const NO_DATA: usize = 1;
const ALSO_WHAT_IS_NO_LIST: usize = 1 << 2;

type Answer = Box<dyn FnOnce(bool)>;

static TELLER: Mutex<Option<Sender<Told>>> = Mutex::new(None);

thread_local! {
    static LAST_NUMBER: Cell<u64> = const { Cell::new(0) };
    static WAITING: RefCell<Vec<(u64, Answer)>> = const { RefCell::new(Vec::new()) };
}

define_class!(
    // SAFETY: `NSObject` has no requirements for subclasses, and `Methods` has no `Drop`.
    #[unsafe(super(NSObject))]
    #[name = "AratuPushMethods"]
    struct Methods;

    impl Methods {
        #[unsafe(method(application:didRegisterForRemoteNotificationsWithDeviceToken:))]
        fn registered(&self, _app: &AnyObject, token: &NSData) {
            let digits = token.to_vec().into_iter().map(|byte| format!("{byte:02x}"));
            let token = Token {
                service: service(),
                value: digits.collect(),
            };
            if let Some(teller) = teller() {
                teller.send(Told::Token(token));
            }
        }

        #[unsafe(method(application:didFailToRegisterForRemoteNotificationsWithError:))]
        fn failed(&self, _app: &AnyObject, error: &NSError) {
            eprintln!(
                "there is no token for notifications from a server: {}\n\
                 `aratu docs push` tells what Apple needs for one",
                error.localizedDescription()
            );
        }

        // One with a title comes to the delegate of the notifications, too.
        #[unsafe(method(application:didReceiveRemoteNotification:fetchCompletionHandler:))]
        fn received(
            &self,
            _app: &AnyObject,
            information: &AnyObject,
            done: &DynBlock<dyn Fn(usize)>,
        ) {
            if has_alert(information) {
                return done.call((NO_DATA,));
            }
            let nothing = String::new;
            let message = words::message(nothing(), nothing(), nothing(), data_in(information));
            let done = done.copy();
            ask(message, move |is_heard| {
                done.call((if is_heard { NEW_DATA } else { NO_DATA },));
            });
        }
    }
);

pub(crate) fn prepare() {
    if cfg!(feature = "hosted") {
        return;
    }
    let delegate: *const AnyClass = app_delegate();
    for name in [
        sel!(application:didRegisterForRemoteNotificationsWithDeviceToken:),
        sel!(application:didFailToRegisterForRemoteNotificationsWithError:),
        sel!(application:didReceiveRemoteNotification:fetchCompletionHandler:),
    ] {
        let method = Methods::class().instance_method(name);
        let method = method.expect("the class has each of them");
        // SAFETY: the types are those of the method, which needs nothing of the object that has it.
        unsafe {
            let types = method_getTypeEncoding(method);
            class_addMethod(delegate.cast_mut(), name, method.implementation(), types);
        }
    }
    on_pushed(|notification, show| match message_of(notification) {
        only_a_number if only_a_number.is_only_for_the_app() => show(true),
        message => ask(message, show),
    });
}

pub(crate) fn tell(teller: Sender<Told>) {
    *TELLER.lock().unwrap_or_else(PoisonError::into_inner) = Some(teller);
}

pub(crate) fn register() {
    if cfg!(feature = "hosted") {
        return eprintln!(
            "the app around this one gets the token for notifications from a server, and not `token`"
        );
    }
    // SAFETY: an app that runs has its object, and the method of it for the main thread is called there.
    unsafe {
        let app: Retained<AnyObject> = msg_send![class!(UIApplication), sharedApplication];
        let _: () = msg_send![&*app, registerForRemoteNotifications];
    }
}

fn teller() -> Option<Sender<Told>> {
    let teller = TELLER.lock().unwrap_or_else(PoisonError::into_inner);
    teller.clone()
}

fn ask(message: Message, answer: impl FnOnce(bool) + 'static) {
    let Some(teller) = teller() else {
        return answer(!message.is_only_for_the_app());
    };
    let number = LAST_NUMBER.get() + 1;
    LAST_NUMBER.set(number);
    WAITING.with_borrow_mut(|waiting| waiting.push((number, Box::new(answer))));
    teller.send(Told::Message(number, message));
}

pub(crate) fn answer(number: u64, _message: Message, is_shown: bool) {
    let answer = WAITING.with_borrow_mut(|waiting| {
        let at = waiting.iter().position(|(waits, _)| *waits == number)?;
        Some(waiting.remove(at).1)
    });
    if let Some(answer) = answer {
        answer(is_shown);
    }
}

fn message_of(notification: &AnyObject) -> Message {
    // SAFETY: a `UNNotification` has these properties. The texts are nil if the server sent none, whatever the
    // headers say.
    unsafe {
        let request: Retained<AnyObject> = msg_send![notification, request];
        let id: Option<Retained<NSString>> = msg_send![&*request, identifier];
        let content: Retained<AnyObject> = msg_send![&*request, content];
        let title: Option<Retained<NSString>> = msg_send![&*content, title];
        let body: Option<Retained<NSString>> = msg_send![&*content, body];
        let information: Retained<AnyObject> = msg_send![&*content, userInfo];
        let texts = [id, title, body].map(|text| text.map(|text| text.to_string()));
        let [id, title, body] = texts.map(Option::unwrap_or_default);
        words::message(id, title, body, data_in(&information))
    }
}

fn under(name: &str, information: &AnyObject) -> Option<Retained<AnyObject>> {
    let name = NSString::from_str(name);
    // SAFETY: what comes from a server is a dictionary, whose keys are texts.
    unsafe { msg_send![information, objectForKey: &*name] }
}

fn has_alert(information: &AnyObject) -> bool {
    under("aps", information).is_some_and(|aps| under("alert", &aps).is_some())
}

fn data_in(information: &AnyObject) -> BTreeMap<String, String> {
    // SAFETY: as in `under`.
    let names: Retained<NSArray<NSString>> = unsafe { msg_send![information, allKeys] };
    let names = names.iter().map(|name| name.to_string());
    let of_the_app = names.filter(|name| name != "aps");
    let with_value = |name: String| {
        let value = text_of(&*under(&name, information)?);
        Some((name, value))
    };
    of_the_app.filter_map(with_value).collect()
}

fn text_of(value: &AnyObject) -> String {
    if let Some(text) = value.downcast_ref::<NSString>() {
        return text.to_string();
    }
    let error: *mut *mut NSError = ptr::null_mut();
    // SAFETY: the value came as JSON, and nobody has to be told of an error.
    let json: Option<Retained<NSData>> = unsafe {
        msg_send![
            class!(NSJSONSerialization),
            dataWithJSONObject: value,
            options: ALSO_WHAT_IS_NO_LIST,
            error: error
        ]
    };
    let json = json.map(|json| json.to_vec()).unwrap_or_default();
    String::from_utf8(json).unwrap_or_default()
}

fn service() -> Service {
    let profile = || {
        let [name, kind] = ["embedded", "mobileprovision"].map(NSString::from_str);
        let file = NSBundle::mainBundle().pathForResource_ofType(Some(&name), Some(&kind));
        fs::read(file?.to_string()).ok()
    };
    if cfg!(target_abi = "sim") || profile().is_some_and(|profile| is_for_development(&profile)) {
        Service::AppleSandbox
    } else {
        Service::Apple
    }
}
