//! `LAContext`.

use std::cell::RefCell;
use std::ptr;

use aratu_system::load_system_framework;
use aratu_ui::ReplySender;
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool};
use objc2::{class, msg_send};
use objc2_foundation::{NSError, NSString};

use crate::{Error, Method};

const WITHOUT_CODE: isize = 1;
const WITH_CODE: isize = 2;

const TOUCH_ID: isize = 1;

const USER_CANCELED: isize = -2;
const OTHER_PASSWORD_WANTED: isize = -3;
const SYSTEM_CANCELED: isize = -4;
const NO_CODE: isize = -5;
const NOT_AVAILABLE: isize = -6;
const NOT_ENROLLED: isize = -7;
const APP_CANCELED: isize = -9;
const NO_SENSOR_PAIRED: isize = -12;
const NO_SENSOR_CONNECTED: isize = -13;

pub(crate) struct Question(Retained<AnyObject>);

impl Drop for Question {
    fn drop(&mut self) {
        // SAFETY: the class has this method, which does nothing after the answer.
        let _: () = unsafe { msg_send![&*self.0, invalidate] };
    }
}

fn context() -> Retained<AnyObject> {
    load_system_framework("LocalAuthentication");
    // SAFETY: the class comes with its framework, and needs nothing to start with.
    unsafe { msg_send![class!(LAContext), new] }
}

pub(crate) fn method() -> Method {
    let context = context();
    if !can_ask(&context, WITHOUT_CODE) {
        let has_code = can_ask(&context, WITH_CODE);
        return if has_code {
            Method::Code
        } else {
            Method::Nothing
        };
    }
    // SAFETY: the property is known once the context was asked.
    let kind: isize = unsafe { msg_send![&*context, biometryType] };
    match kind {
        TOUCH_ID => Method::Finger,
        _ => Method::Face,
    }
}

fn can_ask(context: &AnyObject, policy: isize) -> bool {
    let error: *mut *mut NSError = ptr::null_mut();
    // SAFETY: the method takes a policy, and a place for the error or null.
    unsafe { msg_send![context, canEvaluatePolicy: policy, error: error] }
}

pub(crate) fn ask(
    reason: &str,
    does_code_count: bool,
    sender: ReplySender<Result<(), Error>>,
) -> Question {
    let context = context();
    let sender = RefCell::new(Some(sender));
    let on_answer = RcBlock::new(move |is_owner: Bool, error: *mut NSError| {
        // SAFETY: it is an error that lives during the call, or null.
        let code = unsafe { error.as_ref() }.map_or(0, NSError::code);
        if let Some(sender) = sender.take() {
            sender.send(is_owner.as_bool().then_some(()).ok_or(error_of(code)));
        }
    });
    let policy = if does_code_count {
        WITH_CODE
    } else {
        WITHOUT_CODE
    };
    let reason = NSString::from_str(reason);
    // SAFETY: the reason is not empty, and the block is called once, whichever the thread.
    unsafe {
        let _: () = msg_send![
            &*context,
            evaluatePolicy: policy,
            localizedReason: &*reason,
            reply: &*on_answer
        ];
    }
    Question(context)
}

fn error_of(code: isize) -> Error {
    match code {
        USER_CANCELED | OTHER_PASSWORD_WANTED | SYSTEM_CANCELED | APP_CANCELED => Error::Canceled,
        NO_CODE | NOT_AVAILABLE | NOT_ENROLLED | NO_SENSOR_PAIRED | NO_SENSOR_CONNECTED => {
            Error::NotSetUp
        }
        _ => Error::Failed,
    }
}
