//! `UIImagePickerController`, which has the interface of the camera app.

use std::cell::RefCell;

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

type PathSender = ReplySender<Option<std::path::PathBuf>>;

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
            // SAFETY: the dictionary has the photo under this key, and the function returns an
            // object that is autoreleased, or null.
            let photo = unsafe {
                let image: Option<Retained<AnyObject>> =
                    msg_send![information, objectForKey: &*key];
                let jpeg = image.map(|image| UIImageJPEGRepresentation(&image, JPEG_QUALITY));
                jpeg.and_then(|jpeg| Retained::retain_autoreleased(jpeg))
            };
            self.finish(picker, photo.map(|photo| photo.to_vec()));
        }

        #[unsafe(method(imagePickerControllerDidCancel:))]
        fn did_cancel(&self, picker: &AnyObject) {
            self.finish(picker, None);
        }
    }
);

impl CameraDelegate {
    fn finish(&self, picker: &AnyObject, photo: Option<Vec<u8>>) {
        let on_done: Option<&DynBlock<dyn Fn()>> = None;
        // SAFETY: the picker is a view controller, and the block may be nil.
        unsafe {
            let _: () = msg_send![picker, dismissViewControllerAnimated: true, completion: on_done];
        }
        if let Some(sender) = self.ivars().take() {
            sender.send(photo.and_then(|photo| save(&photo)));
        }
        DELEGATE.set(None);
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
