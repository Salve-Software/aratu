//! `CNContactPickerViewController`, which shows the contacts without giving the app access to them.

use std::cell::RefCell;

use aratu_ui::ReplySender;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, Sel};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, class, define_class, msg_send, sel};
use objc2_foundation::{NSArray, NSString};

use crate::apple::load_system_framework;
use crate::{Contact, ios};

const FULL_NAME: isize = 0;

type OnDone = Box<dyn FnOnce(Vec<Contact>)>;

struct Asked {
    are_several: bool,
    on_done: RefCell<Option<OnDone>>,
}

define_class!(
    // SAFETY: `NSObject` has no requirements for subclasses, and `PickerDelegate` has no `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "AratuContactPickerDelegate"]
    #[ivars = Asked]
    struct PickerDelegate;

    // SAFETY: the protocol has no requirements.
    unsafe impl NSObjectProtocol for PickerDelegate {}

    impl PickerDelegate {
        #[unsafe(method(contactPicker:didSelectContact:))]
        fn did_select(&self, _picker: &AnyObject, contact: &AnyObject) {
            self.end(vec![read(contact)]);
        }

        #[unsafe(method(contactPicker:didSelectContacts:))]
        fn did_select_several(&self, _picker: &AnyObject, contacts: &NSArray<AnyObject>) {
            self.end(contacts.iter().map(|contact| read(&contact)).collect());
        }

        #[unsafe(method(contactPickerDidCancel:))]
        fn was_cancelled(&self, _picker: &AnyObject) {
            self.end(Vec::new());
        }

        #[unsafe(method(presentationControllerDidDismiss:))]
        fn was_swiped_away(&self, _presentation: &AnyObject) {
            self.end(Vec::new());
        }

        // The picker lets the user choose several where its delegate may hear of several.
        #[unsafe(method(respondsToSelector:))]
        fn responds_to(&self, selector: Sel) -> bool {
            let is_for_the_other_kind = if self.ivars().are_several {
                selector == sel!(contactPicker:didSelectContact:)
            } else {
                selector == sel!(contactPicker:didSelectContacts:)
            };
            // SAFETY: `NSObject` has this method.
            !is_for_the_other_kind && unsafe { msg_send![super(self), respondsToSelector: selector] }
        }
    }
);

impl PickerDelegate {
    fn end(&self, contacts: Vec<Contact>) {
        if let Some(on_done) = self.ivars().on_done.take() {
            on_done(contacts);
        }
        DELEGATE.set(None);
    }
}

thread_local! {
    // The picker does not keep its delegate.
    static DELEGATE: RefCell<Option<Retained<PickerDelegate>>> = const { RefCell::new(None) };
}

pub(crate) fn show(are_several: bool, sender: ReplySender<Vec<Contact>>) {
    let Some(main_thread) = MainThreadMarker::new() else {
        return;
    };
    load_system_framework("ContactsUI");
    let on_done: OnDone = Box::new(move |contacts| sender.send(contacts));
    let delegate = PickerDelegate::alloc(main_thread).set_ivars(Asked {
        are_several,
        on_done: RefCell::new(Some(on_done)),
    });
    // SAFETY: the objects have these methods, and this is the main thread.
    unsafe {
        let delegate: Retained<PickerDelegate> = msg_send![super(delegate), init];
        let picker: Retained<AnyObject> = msg_send![class!(CNContactPickerViewController), new];
        let _: () = msg_send![&*picker, setDelegate: &*delegate];
        let presentation: Option<Retained<AnyObject>> = msg_send![&*picker, presentationController];
        if let Some(presentation) = presentation {
            let _: () = msg_send![&*presentation, setDelegate: &*delegate];
        }
        DELEGATE.set(Some(delegate));
        ios::present(&picker);
    }
}

fn read(contact: &AnyObject) -> Contact {
    // SAFETY: the picker gives a contact with all that it has, each number and address under a label.
    unsafe {
        let name: Option<Retained<NSString>> =
            msg_send![class!(CNContactFormatter), stringFromContact: contact, style: FULL_NAME];
        let company: Retained<NSString> = msg_send![contact, organizationName];
        let phones: Retained<NSArray<AnyObject>> = msg_send![contact, phoneNumbers];
        let emails: Retained<NSArray<AnyObject>> = msg_send![contact, emailAddresses];
        let phones = phones.iter().map(|labeled| {
            let phone: Retained<AnyObject> = msg_send![&*labeled, value];
            let phone: Retained<NSString> = msg_send![&*phone, stringValue];
            phone.to_string()
        });
        let emails = emails.iter().map(|labeled| {
            let email: Retained<NSString> = msg_send![&*labeled, value];
            email.to_string()
        });
        Contact {
            name: name.unwrap_or(company).to_string(),
            phones: phones.collect(),
            emails: emails.collect(),
        }
    }
}
