//! `UIDocumentPickerViewController`, for the files of the phone and those of the clouds that it knows.

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};

use aratu_ui::ReplySender;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool, NSObject, NSObjectProtocol};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, class, define_class, msg_send};
use objc2_foundation::{NSArray, NSURL};

use crate::{apple, files, ios};

type OnDone = Box<dyn FnOnce(Vec<PathBuf>)>;

define_class!(
    // SAFETY: `NSObject` has no requirements for subclasses, and `DocumentDelegate` has no `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "AratuDocumentPickerDelegate"]
    #[ivars = RefCell<Option<OnDone>>]
    struct DocumentDelegate;

    // SAFETY: the protocol has no requirements.
    unsafe impl NSObjectProtocol for DocumentDelegate {}

    impl DocumentDelegate {
        #[unsafe(method(documentPicker:didPickDocumentsAtURLs:))]
        fn did_pick(&self, _picker: &AnyObject, urls: &NSArray<NSURL>) {
            self.end(apple::paths_of(urls));
        }

        #[unsafe(method(documentPickerWasCancelled:))]
        fn was_cancelled(&self, _picker: &AnyObject) {
            self.end(Vec::new());
        }

        #[unsafe(method(presentationControllerDidDismiss:))]
        fn was_swiped_away(&self, _presentation: &AnyObject) {
            self.end(Vec::new());
        }
    }
);

impl DocumentDelegate {
    fn end(&self, paths: Vec<PathBuf>) {
        if let Some(on_done) = self.ivars().take() {
            on_done(paths);
        }
        DELEGATE.set(None);
    }
}

thread_local! {
    // The picker does not keep its delegate.
    static DELEGATE: RefCell<Option<Retained<DocumentDelegate>>> = const { RefCell::new(None) };
}

// The system copies what is picked to a folder that it empties, and only then tells of it.
pub(crate) fn pick(kinds: &[&str], are_several: bool, sender: ReplySender<Vec<PathBuf>>) {
    let types = apple::content_types(kinds);
    // SAFETY: the picker has the initializer and the setter, on the main thread.
    let picker: Retained<AnyObject> = unsafe {
        let picker = msg_send![class!(UIDocumentPickerViewController), alloc];
        let picker: Retained<AnyObject> =
            msg_send![picker, initForOpeningContentTypes: &*types, asCopy: Bool::YES];
        let _: () = msg_send![&*picker, setAllowsMultipleSelection: are_several];
        picker
    };
    let take = |from: &Path, to: &Path| fs::rename(from, to);
    show(&picker, move |paths| files::take_all(paths, take, sender));
}

pub(crate) fn save(path: &Path, sender: ReplySender<bool>) {
    let items = apple::file_items(path);
    // SAFETY: the picker has the initializer, on the main thread.
    let picker: Retained<AnyObject> = unsafe {
        let picker = msg_send![class!(UIDocumentPickerViewController), alloc];
        msg_send![picker, initForExportingURLs: &*items, asCopy: Bool::YES]
    };
    show(&picker, move |paths| sender.send(!paths.is_empty()));
}

fn show(picker: &AnyObject, on_done: impl FnOnce(Vec<PathBuf>) + 'static) {
    let Some(main_thread) = MainThreadMarker::new() else {
        return;
    };
    let on_done: OnDone = Box::new(on_done);
    let delegate = DocumentDelegate::alloc(main_thread).set_ivars(RefCell::new(Some(on_done)));
    // SAFETY: the objects have these methods, and this is the main thread.
    unsafe {
        let delegate: Retained<DocumentDelegate> = msg_send![super(delegate), init];
        let _: () = msg_send![picker, setDelegate: &*delegate];
        let presentation: Option<Retained<AnyObject>> = msg_send![picker, presentationController];
        if let Some(presentation) = presentation {
            let _: () = msg_send![&*presentation, setDelegate: &*delegate];
        }
        DELEGATE.set(Some(delegate));
    }
    ios::present(picker);
}
