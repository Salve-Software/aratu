//! `PHPickerViewController`, which shows the photos without giving the app access to them.

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use aratu_ui::ReplySender;
use block2::{DynBlock, RcBlock};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, class, define_class, msg_send};
use objc2_foundation::{NSArray, NSError, NSString, NSURL};

use crate::apple::load_system_framework;
use crate::{cache_directory, ios};

type PathsSender = ReplySender<Vec<PathBuf>>;

define_class!(
    // SAFETY: `NSObject` has no requirements for subclasses, and `PickerDelegate` has no `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "AratuPhotoPickerDelegate"]
    #[ivars = RefCell<Option<PathsSender>>]
    struct PickerDelegate;

    // SAFETY: the protocol has no requirements.
    unsafe impl NSObjectProtocol for PickerDelegate {}

    impl PickerDelegate {
        #[unsafe(method(picker:didFinishPicking:))]
        fn did_finish(&self, picker: &AnyObject, results: &NSArray<AnyObject>) {
            let on_done: Option<&DynBlock<dyn Fn()>> = None;
            // SAFETY: the picker is a view controller, and the block may be nil.
            unsafe {
                let _: () =
                    msg_send![picker, dismissViewControllerAnimated: true, completion: on_done];
            }
            if let Some(sender) = self.ivars().take() {
                copy_all(results, sender);
            }
            DELEGATE.set(None);
        }

        #[unsafe(method(presentationControllerDidDismiss:))]
        fn was_swiped_away(&self, _presentation: &AnyObject) {
            if let Some(sender) = self.ivars().take() {
                sender.send(Vec::new());
            }
            DELEGATE.set(None);
        }
    }
);

thread_local! {
    // The picker does not keep its delegate.
    static DELEGATE: RefCell<Option<Retained<PickerDelegate>>> = const { RefCell::new(None) };
}

pub(crate) fn show(limit: usize, sender: PathsSender) {
    let Some(main_thread) = MainThreadMarker::new() else {
        return;
    };
    load_system_framework("PhotosUI");
    let delegate = PickerDelegate::alloc(main_thread).set_ivars(RefCell::new(Some(sender)));
    // SAFETY: the objects have these methods, and this is the main thread.
    unsafe {
        let delegate: Retained<PickerDelegate> = msg_send![super(delegate), init];
        let configuration: Retained<AnyObject> = msg_send![class!(PHPickerConfiguration), new];
        let images: Retained<AnyObject> = msg_send![class!(PHPickerFilter), imagesFilter];
        let _: () = msg_send![&*configuration, setFilter: &*images];
        let _: () = msg_send![&*configuration, setSelectionLimit: limit as isize];
        let picker: Retained<AnyObject> = msg_send![
            msg_send![class!(PHPickerViewController), alloc],
            initWithConfiguration: &*configuration
        ];
        let _: () = msg_send![&*picker, setDelegate: &*delegate];
        let presentation: Option<Retained<AnyObject>> = msg_send![&*picker, presentationController];
        if let Some(presentation) = presentation {
            let _: () = msg_send![&*presentation, setDelegate: &*delegate];
        }
        DELEGATE.set(Some(delegate));
        ios::present(&picker);
    }
}

struct Copies {
    paths: Vec<Option<PathBuf>>,
    pending: usize,
    sender: Option<PathsSender>,
}

fn copy_all(results: &NSArray<AnyObject>, sender: PathsSender) {
    if results.is_empty() {
        return sender.send(Vec::new());
    }
    let copies = Arc::new(Mutex::new(Copies {
        paths: vec![None; results.len()],
        pending: results.len(),
        sender: Some(sender),
    }));
    let directory = cache_directory().join("photos");
    let kind = NSString::from_str("public.image");
    for (index, result) in results.iter().enumerate() {
        let (copies, directory) = (Arc::clone(&copies), directory.clone());
        let on_loaded = RcBlock::new(move |url: *mut NSURL, _error: *mut NSError| {
            // SAFETY: the URL is nil, or valid during the call.
            let source = unsafe { url.as_ref() }.and_then(NSURL::path);
            let source = source.map(|source| PathBuf::from(source.to_string()));
            let copy = source.and_then(|source| copy_into(&directory, &source, index));
            finish(&copies, index, copy);
        });
        // SAFETY: every result has a provider, whose method takes a type and a block.
        unsafe {
            let provider: Retained<AnyObject> = msg_send![&*result, itemProvider];
            let _progress: Option<Retained<AnyObject>> = msg_send![
                &*provider,
                loadFileRepresentationForTypeIdentifier: &*kind,
                completionHandler: &*on_loaded
            ];
        }
    }
}

fn copy_into(directory: &Path, source: &Path, index: usize) -> Option<PathBuf> {
    let time = SystemTime::now().duration_since(UNIX_EPOCH).ok()?;
    let mut copy = directory.join(format!("{}-{index}", time.as_millis()));
    copy.set_extension(source.extension()?);
    fs::create_dir_all(directory).ok()?;
    fs::copy(source, &copy).ok()?;
    Some(copy)
}

fn finish(copies: &Mutex<Copies>, index: usize, path: Option<PathBuf>) {
    let mut copies = copies.lock().unwrap_or_else(PoisonError::into_inner);
    copies.paths[index] = path;
    copies.pending -= 1;
    if copies.pending == 0
        && let Some(sender) = copies.sender.take()
    {
        sender.send(copies.paths.drain(..).flatten().collect());
    }
}
