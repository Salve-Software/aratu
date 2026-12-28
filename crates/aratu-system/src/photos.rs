//! The library of photos of Apple's systems, which is asked only to add something.

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::thread;

use aratu_ui::ReplySender;
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool};
use objc2::{class, msg_send};
use objc2_foundation::{NSBundle, NSError, NSString, NSURL};

use crate::apple;

const WHY: &str = "NSPhotoLibraryAddUsageDescription";
const ADD_ONLY: isize = 1;
const AUTHORIZED: isize = 3;
const LIMITED: isize = 4;
const PHOTO: isize = 1;
const VIDEO: isize = 2;

// The system ends an app that asks and does not say why.
pub(crate) fn may_be_asked() -> bool {
    let key = NSString::from_str(WHY);
    let why = NSBundle::mainBundle().objectForInfoDictionaryKey(&key);
    why.is_some()
}

pub(crate) fn add(file: &Path, sender: ReplySender<bool>) {
    if !may_be_asked() {
        eprintln!("the Info.plist of the app has no {WHY}, so nothing goes to the photos");
        return sender.send(false);
    }
    let file = file.to_owned();
    thread::spawn(move || ask(file, sender));
}

fn ask(file: PathBuf, sender: ReplySender<bool>) {
    apple::load_system_framework("Photos");
    let Some(library) = AnyClass::get(c"PHPhotoLibrary") else {
        return sender.send(false);
    };
    let waiting = Cell::new(Some((file, sender)));
    let on_answer = RcBlock::new(move |answer: isize| {
        let Some((file, sender)) = waiting.take() else {
            return;
        };
        if matches!(answer, AUTHORIZED | LIMITED) {
            add_allowed(library, &file, sender);
        } else {
            sender.send(false);
        }
    });
    // SAFETY: the class method takes a level of access, and copies the block, which takes a number.
    unsafe {
        let _: () = msg_send![
            library,
            requestAuthorizationForAccessLevel: ADD_ONLY,
            handler: &*on_answer
        ];
    }
}

fn add_allowed(library: &AnyClass, file: &Path, sender: ReplySender<bool>) {
    let url = NSURL::fileURLWithPath(&NSString::from_str(&file.to_string_lossy()));
    let is_video = apple::type_of(file).is_some_and(|kind| apple::is_of(&kind, "video/*"));
    let kind = if is_video { VIDEO } else { PHOTO };
    let change = RcBlock::new(move || {
        let options: Option<&AnyObject> = None;
        // SAFETY: the request is made in a change, and takes the file of a photo or of a video.
        unsafe {
            let request: Retained<AnyObject> =
                msg_send![class!(PHAssetCreationRequest), creationRequestForAsset];
            let _: () = msg_send![
                &*request,
                addResourceWithType: kind,
                fileURL: &*url,
                options: options
            ];
        }
    });
    let sender = Cell::new(Some(sender));
    let on_done = RcBlock::new(move |is_added: Bool, error: *mut NSError| {
        // SAFETY: the error is nil, or valid during the call.
        if let Some(error) = unsafe { error.as_ref() } {
            eprintln!("cannot add to the photos: {error}");
        }
        if let Some(sender) = sender.take() {
            sender.send(is_added.as_bool());
        }
    });
    // SAFETY: there always is a shared library, which copies both blocks and calls each once.
    unsafe {
        let library: Retained<AnyObject> = msg_send![library, sharedPhotoLibrary];
        let _: () = msg_send![
            &*library,
            performChanges: &*change,
            completionHandler: &*on_done
        ];
    }
}
