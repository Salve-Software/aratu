//! `EKEventEditViewController`, which is of another process since iOS 17: it needs no access to the calendars, and gives
//! the app none.

use std::cell::RefCell;

use aratu_ui::{Moment, ReplySender};
use block2::DynBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol};
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, available, class, define_class, msg_send,
};
use objc2_foundation::{NSDate, NSString};

use crate::apple::load_system_framework;
use crate::appointments::{Appointment, Span};
use crate::ios;

const SAVED: isize = 1;

struct Asked {
    _store_of_the_event: Retained<AnyObject>,
    sender: RefCell<Option<ReplySender<bool>>>,
}

define_class!(
    // SAFETY: `NSObject` has no requirements for subclasses, and `EditorDelegate` has no `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "AratuEventEditorDelegate"]
    #[ivars = Asked]
    struct EditorDelegate;

    // SAFETY: the protocol has no requirements.
    unsafe impl NSObjectProtocol for EditorDelegate {}

    impl EditorDelegate {
        #[unsafe(method(eventEditViewController:didCompleteWithAction:))]
        fn did_complete(&self, editor: &AnyObject, action: isize) {
            let on_done: Option<&DynBlock<dyn Fn()>> = None;
            // SAFETY: the editor is a view controller, and the block may be nil.
            unsafe {
                let _: () =
                    msg_send![editor, dismissViewControllerAnimated: true, completion: on_done];
            }
            if let Some(sender) = self.ivars().sender.take() {
                sender.send(action == SAVED);
            }
            DELEGATE.set(None);
        }
    }
);

thread_local! {
    // The editor does not keep its delegate.
    static DELEGATE: RefCell<Option<Retained<EditorDelegate>>> = const { RefCell::new(None) };
}

pub(crate) fn show(appointment: &Appointment, sender: ReplySender<bool>) {
    let Some(main_thread) = MainThreadMarker::new() else {
        return;
    };
    if !available!(ios = 17.0) {
        return sender.send(false);
    }
    load_system_framework("EventKitUI");
    // SAFETY: the classes have these methods, and this is the main thread.
    unsafe {
        let store: Retained<AnyObject> = msg_send![class!(EKEventStore), new];
        let event = event_in(&store, appointment);
        let editor: Retained<AnyObject> = msg_send![class!(EKEventEditViewController), new];
        let _: () = msg_send![&*editor, setEventStore: &*store];
        let _: () = msg_send![&*editor, setEvent: &*event];
        let delegate = EditorDelegate::alloc(main_thread).set_ivars(Asked {
            _store_of_the_event: store,
            sender: RefCell::new(Some(sender)),
        });
        let delegate: Retained<EditorDelegate> = msg_send![super(delegate), init];
        let _: () = msg_send![&*editor, setEditViewDelegate: &*delegate];
        DELEGATE.set(Some(delegate));
        ios::present(&editor);
    }
}

fn event_in(store: &AnyObject, appointment: &Appointment) -> Retained<AnyObject> {
    let texts = [&appointment.title, &appointment.place, &appointment.notes];
    let [title, place, notes] = texts.map(|text| NSString::from_str(text));
    let [begins, ends] = appointment.time.moments().map(date);
    let is_all_day = matches!(appointment.time, Span::Days(..));
    // SAFETY: an event has these setters.
    unsafe {
        let event: Retained<AnyObject> = msg_send![class!(EKEvent), eventWithEventStore: store];
        let _: () = msg_send![&*event, setTitle: &*title];
        let _: () = msg_send![&*event, setLocation: &*place];
        let _: () = msg_send![&*event, setNotes: &*notes];
        let _: () = msg_send![&*event, setStartDate: &*begins];
        let _: () = msg_send![&*event, setEndDate: &*ends];
        let _: () = msg_send![&*event, setAllDay: is_all_day];
        event
    }
}

fn date(moment: Moment) -> Retained<NSDate> {
    let seconds = moment.unix_millis() as f64 / 1_000.0;
    NSDate::dateWithTimeIntervalSince1970(seconds)
}
