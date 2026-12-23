use std::rc::Rc;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::NSString;

use super::{Answer, Dialog, Kind, system_word};

const FIRST_BUTTON: isize = 1_000;
const FIELD: CGRect = CGRect {
    origin: CGPoint { x: 0.0, y: 0.0 },
    size: CGSize {
        width: 260.0,
        height: 24.0,
    },
};

fn add_button(alert: &AnyObject, name: &str) {
    let table = NSString::from_str("Common");
    let name = system_word(class!(NSApplication), Some(&table), name);
    // SAFETY: `NSAlert` has this method, which returns the button.
    let _: Retained<AnyObject> = unsafe { msg_send![alert, addButtonWithTitle: &*name] };
}

fn add_field(alert: &AnyObject, text: &NSString) -> Retained<AnyObject> {
    // SAFETY: the methods of `NSTextField` and `NSAlert`, on the main thread.
    unsafe {
        let field: Retained<AnyObject> = msg_send![class!(NSTextField), textFieldWithString: text];
        let _: () = msg_send![&*field, setFrame: FIELD];
        let _: () = msg_send![alert, setAccessoryView: &*field];
        let window: Retained<AnyObject> = msg_send![alert, window];
        let _: () = msg_send![&*window, setInitialFirstResponder: &*field];
        field
    }
}

fn text_of(field: &AnyObject) -> String {
    // SAFETY: an `NSTextField`, which always has a text.
    let text: Retained<NSString> = unsafe { msg_send![field, stringValue] };
    text.to_string()
}

pub(crate) fn show(page: &AnyObject, dialog: &Dialog, answer: &Rc<Answer>) {
    // SAFETY: `NSView` has `window`, which may be nil.
    let window: Option<Retained<AnyObject>> = unsafe { msg_send![page, window] };
    let Some(window) = window else { return };
    // SAFETY: `NSAlert` has `new` and both texts, and this is the main thread.
    let alert: Retained<AnyObject> = unsafe {
        let alert: Retained<AnyObject> = msg_send![class!(NSAlert), new];
        let _: () = msg_send![&*alert, setMessageText: &*dialog.origin];
        let _: () = msg_send![&*alert, setInformativeText: &*dialog.message];
        alert
    };
    add_button(&alert, "OK");
    if !matches!(dialog.kind, Kind::Alert) {
        add_button(&alert, "Cancel");
    }
    let field = match &dialog.kind {
        Kind::Prompt { text } => Some(add_field(&alert, text)),
        Kind::Alert | Kind::Confirm => None,
    };
    let answer = Rc::clone(answer);
    let on_close = RcBlock::new(move |button: isize| {
        let text = || field.as_deref().map_or_else(String::new, text_of);
        answer.give((button == FIRST_BUTTON).then(text));
    });
    // SAFETY: both are on the main thread, and the alert copies the block.
    unsafe {
        let () = msg_send![
            &*alert,
            beginSheetModalForWindow: &*window,
            completionHandler: &*on_close
        ];
    }
}
