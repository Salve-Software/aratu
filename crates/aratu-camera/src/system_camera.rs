//! `UIImagePickerController`, which has the interface of the camera app.

use std::cell::RefCell;
use std::path::PathBuf;
use std::thread;

use aratu_ui::ReplySender;
use block2::DynBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, class, define_class, msg_send};
use objc2_foundation::{NSData, NSString};

use crate::apple::save;

const SOURCE_CAMERA: isize = 1;
const JPEG_QUALITY: f64 = 0.9;
const ORIGINAL_IMAGE: &str = "UIImagePickerControllerOriginalImage";

type PathSender = ReplySender<Option<PathBuf>>;

#[link(name = "UIKit", kind = "framework")]
unsafe extern "C-unwind" {
    fn UIImageJPEGRepresentation(image: &AnyObject, quality: f64) -> *mut NSData;
}

define_class!(
    // SAFETY: `NSObject` has no requirements for subclasses, and `CameraDelegate` has no `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "AratuSystemCameraDelegate"]
    #[ivars = RefCell<Option<PathSender>>]
    struct CameraDelegate;

    // SAFETY: the protocol has no requirements.
    unsafe impl NSObjectProtocol for CameraDelegate {}

    impl CameraDelegate {
        #[unsafe(method(imagePickerController:didFinishPickingMediaWithInfo:))]
        fn did_finish(&self, picker: &AnyObject, information: &AnyObject) {
            let key = NSString::from_str(ORIGINAL_IMAGE);
            // SAFETY: the dictionary has the photo under this key.
            let photo = unsafe { msg_send![information, objectForKey: &*key] };
            self.finish(picker, photo);
        }

        #[unsafe(method(imagePickerControllerDidCancel:))]
        fn did_cancel(&self, picker: &AnyObject) {
            self.finish(picker, None);
        }
    }
);

impl CameraDelegate {
    fn finish(&self, picker: &AnyObject, photo: Option<Retained<AnyObject>>) {
        let on_done: Option<&DynBlock<dyn Fn()>> = None;
        // SAFETY: the picker is a view controller, and the block may be nil.
        unsafe {
            let _: () = msg_send![picker, dismissViewControllerAnimated: true, completion: on_done];
        }
        let photo = photo.map(Photo);
        if let Some(sender) = self.ivars().take() {
            thread::spawn(move || sender.send(photo.and_then(Photo::save)));
        }
        DELEGATE.set(None);
    }
}

struct Photo(Retained<AnyObject>);

// SAFETY: a `UIImage` never changes, and any thread may read it.
unsafe impl Send for Photo {}

impl Photo {
    fn save(self) -> Option<PathBuf> {
        // SAFETY: the function returns an object that is autoreleased, or null.
        let jpeg = unsafe {
            Retained::retain_autoreleased(UIImageJPEGRepresentation(&self.0, JPEG_QUALITY))
        };
        save(&jpeg?.to_vec())
    }
}

thread_local! {
    // The picker does not keep its delegate.
    static DELEGATE: RefCell<Option<Retained<CameraDelegate>>> = const { RefCell::new(None) };
}

pub(crate) fn show(sender: PathSender) {
    let Some(main_thread) = MainThreadMarker::new() else {
        return;
    };
    // SAFETY: the classes have these methods, and this is the main thread.
    unsafe {
        let is_available: bool =
            msg_send![class!(UIImagePickerController), isSourceTypeAvailable: SOURCE_CAMERA];
        if !is_available {
            return sender.send(None);
        }
        let delegate = CameraDelegate::alloc(main_thread).set_ivars(RefCell::new(Some(sender)));
        let delegate: Retained<CameraDelegate> = msg_send![super(delegate), init];
        let picker: Retained<AnyObject> = msg_send![class!(UIImagePickerController), new];
        let _: () = msg_send![&*picker, setSourceType: SOURCE_CAMERA];
        let _: () = msg_send![&*picker, setDelegate: &*delegate];
        DELEGATE.set(Some(delegate));
        aratu_system::present(&picker);
    }
}
