use std::rc::Rc;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use objc2_foundation::{NSArray, NSString};

use super::{Answer, Dialog, Kind, system_word};

const ALERT_STYLE: isize = 1;
const DEFAULT_ACTION: isize = 0;
const CANCEL_ACTION: isize = 1;

fn add_action(alert: &AnyObject, name: &str, style: isize, on_tap: impl Fn() + 'static) {
    let on_tap = RcBlock::new(move |_action: *mut AnyObject| on_tap());
    let name = system_word(class!(UIApplication), None, name);
    // SAFETY: the action copies the block, and an alert takes actions until it is shown.
    unsafe {
        let action: Retained<AnyObject> = msg_send![
            class!(UIAlertAction),
            actionWithTitle: &*name,
            style: style,
            handler: &*on_tap
        ];
        let _: () = msg_send![alert, addAction: &*action];
    }
}

fn add_field(alert: &AnyObject, text: &NSString) -> Option<Retained<AnyObject>> {
    let on_added: Option<&block2::DynBlock<dyn Fn(*mut AnyObject)>> = None;
    // SAFETY: an alert takes fields until it is shown, and the block may be nil.
    unsafe {
        let _: () = msg_send![alert, addTextFieldWithConfigurationHandler: on_added];
        let fields: Option<Retained<NSArray<AnyObject>>> = msg_send![alert, textFields];
        let field = fields?.lastObject()?;
        let _: () = msg_send![&*field, setText: text];
        Some(field)
    }
}

fn text_of(field: &AnyObject) -> String {
    // SAFETY: a `UITextField`, whose text may be nil.
    let text: Option<Retained<NSString>> = unsafe { msg_send![field, text] };
    text.map_or_else(String::new, |text| text.to_string())
}

pub(crate) fn show(_page: &AnyObject, dialog: &Dialog, answer: &Rc<Answer>) {
    // SAFETY: `UIAlertController` has this constructor, and this is the main thread.
    let alert: Retained<AnyObject> = unsafe {
        msg_send![
            class!(UIAlertController),
            alertControllerWithTitle: &*dialog.origin,
            message: &*dialog.message,
            preferredStyle: ALERT_STYLE
        ]
    };
    let field = match &dialog.kind {
        Kind::Prompt { text } => add_field(&alert, text),
        Kind::Alert | Kind::Confirm => None,
    };
    if !matches!(dialog.kind, Kind::Alert) {
        let answer = Rc::clone(answer);
        add_action(&alert, "Cancel", CANCEL_ACTION, move || answer.give(None));
    }
    let answer = Rc::clone(answer);
    add_action(&alert, "OK", DEFAULT_ACTION, move || {
        answer.give(Some(field.as_deref().map_or_else(String::new, text_of)));
    });
    aratu_system::present(&alert);
}
