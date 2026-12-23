//! The dialogs that the scripts of a page ask for.

#[cfg(target_os = "macos")]
#[path = "dialog/appkit.rs"]
mod kit;
#[cfg(target_os = "ios")]
#[path = "dialog/uikit.rs"]
mod kit;

use std::cell::Cell;
use std::rc::Rc;

use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2::{class, msg_send};
use objc2_foundation::NSString;

pub(super) enum Kind {
    Alert,
    Confirm,
    Prompt { text: Retained<NSString> },
}

pub(super) struct Dialog {
    pub(super) origin: Retained<NSString>,
    pub(super) message: Retained<NSString>,
    pub(super) kind: Kind,
}

type OnAnswer = Box<dyn FnOnce(Option<String>)>;

// WebKit ends the app when one of its questions is never answered, so losing it is a "no".
struct Answer(Cell<Option<OnAnswer>>);

impl Answer {
    fn new(on_answer: impl FnOnce(Option<String>) + 'static) -> Rc<Self> {
        Rc::new(Self(Cell::new(Some(Box::new(on_answer)))))
    }

    fn give(&self, answer: Option<String>) {
        if let Some(on_answer) = self.0.take() {
            on_answer(answer);
        }
    }
}

impl Drop for Answer {
    fn drop(&mut self) {
        self.give(None);
    }
}

pub(super) fn ask(
    page: &AnyObject,
    dialog: &Dialog,
    on_answer: impl FnOnce(Option<String>) + 'static,
) {
    kit::show(page, dialog, &Answer::new(on_answer));
}

fn system_word(kit: &AnyClass, table: Option<&NSString>, word: &str) -> Retained<NSString> {
    let word = NSString::from_str(word);
    let nothing: Option<&NSString> = None;
    // SAFETY: `NSBundle` has both methods, and returns the key if it has no such text.
    unsafe {
        let bundle: Retained<AnyObject> = msg_send![class!(NSBundle), bundleForClass: kit];
        msg_send![&*bundle, localizedStringForKey: &*word, value: nothing, table: table]
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    #[test]
    fn a_question_that_is_lost_is_answered_with_nothing_and_only_once() {
        let answers = Rc::new(RefCell::new(Vec::new()));
        let ask = || {
            let answers = Rc::clone(&answers);
            Answer::new(move |answer| answers.borrow_mut().push(answer))
        };
        drop(ask());
        let asked = ask();
        asked.give(Some("yes".into()));
        asked.give(Some("again".into()));
        drop(asked);
        assert_eq!(*answers.borrow(), [None, Some("yes".to_owned())]);
    }
}
