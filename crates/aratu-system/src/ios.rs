//! UIKit.

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::ptr::NonNull;
use std::thread;

use aratu_metal::pasteboard;
use aratu_ui::ReplySender;
use block2::{DynBlock, RcBlock};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool};
use objc2::{Message, class, msg_send};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{NSArray, NSDictionary, NSSearchPathDirectory, NSString, NSURL};

use crate::appointments::Appointment;
use crate::directories::created;
use crate::{
    Contact, apple, contact_picker, document_picker, event_editor, photo_picker, photos, quick_look,
};

fn application() -> Retained<AnyObject> {
    // SAFETY: the shared application exists while the app runs.
    unsafe { msg_send![class!(UIApplication), sharedApplication] }
}

pub(crate) fn open_url(url: &str, sender: ReplySender<bool>) {
    let Some(url) = apple::parse_url(url) else {
        return;
    };
    let options = NSDictionary::<NSString, AnyObject>::new();
    let sender = Cell::new(Some(sender));
    let on_done = RcBlock::new(move |is_open: Bool| {
        if let Some(sender) = sender.take() {
            sender.send(is_open.as_bool());
        }
    });
    // SAFETY: the method copies the block, which takes a boolean, and this is the main thread.
    unsafe {
        let _: () = msg_send![
            &*application(),
            openURL: &*url,
            options: &*options,
            completionHandler: &*on_done
        ];
    }
}

pub(crate) fn can_open_url(url: &str) -> bool {
    let can_open = |url: Retained<NSURL>| -> bool {
        // SAFETY: `canOpenURL:` takes a URL and returns a boolean, and this is the main thread.
        unsafe { msg_send![&*application(), canOpenURL: &*url] }
    };
    apple::parse_url(url).is_some_and(can_open)
}

pub(crate) fn open_settings() {
    crate::open_url("app-settings:");
}

pub(crate) fn keep_awake(is_on: bool) {
    // SAFETY: the setter takes a boolean, and this is the main thread.
    unsafe { msg_send![&*application(), setIdleTimerDisabled: is_on] }
}

/// Shows a view controller over everything, for the crates with other services.
pub fn present(shown: &AnyObject) {
    let Some(top) = top_controller() else {
        return;
    };
    // SAFETY: a view controller has both methods, the second of which may return nil.
    let leaving: Option<Retained<AnyObject>> = unsafe {
        let is_leaving: bool = msg_send![&*top, isBeingDismissed];
        if is_leaving {
            msg_send![&*top, transitionCoordinator]
        } else {
            None
        }
    };
    match leaving {
        Some(leaving) => present_after(&leaving, shown),
        None => present_over(&top, shown),
    }
}

fn present_over(controller: &AnyObject, shown: &AnyObject) {
    let on_done: Option<&DynBlock<dyn Fn()>> = None;
    // SAFETY: both are view controllers, the block may be nil, and this is the main thread.
    unsafe {
        let _: () = msg_send![
            controller,
            presentViewController: shown,
            animated: true,
            completion: on_done
        ];
    }
}

fn present_after(leaving: &AnyObject, shown: &AnyObject) {
    let along: Option<&DynBlock<dyn Fn(NonNull<AnyObject>)>> = None;
    let shown = shown.retain();
    let on_gone = RcBlock::new(move |_context: NonNull<AnyObject>| present(&shown));
    // SAFETY: a coordinator has this method, which copies the blocks, and the first may be nil.
    unsafe {
        let _is_queued: bool = msg_send![
            leaving,
            animateAlongsideTransition: along,
            completion: &*on_gone
        ];
    }
}

/// Returns the window that has the keyboard, for the crates with other services.
pub fn key_window() -> Option<Retained<AnyObject>> {
    // SAFETY: the getters exist and may return nil, and this is the main thread.
    unsafe {
        let scenes: Retained<AnyObject> = msg_send![&*application(), connectedScenes];
        let scenes: Retained<NSArray<AnyObject>> = msg_send![&*scenes, allObjects];
        scenes.iter().find_map(|scene| {
            let has_windows: bool = msg_send![&*scene, isKindOfClass: class!(UIWindowScene)];
            let window: Option<Retained<AnyObject>> = if has_windows {
                msg_send![&*scene, keyWindow]
            } else {
                None
            };
            window
        })
    }
}

fn top_controller() -> Option<Retained<AnyObject>> {
    let window = key_window()?;
    // SAFETY: the getters exist and may return nil, and this is the main thread.
    unsafe {
        let mut top: Option<Retained<AnyObject>> = msg_send![&*window, rootViewController];
        while let Some(controller) = &top {
            let above: Option<Retained<AnyObject>> =
                msg_send![&**controller, presentedViewController];
            if above.is_none() {
                break;
            }
            top = above;
        }
        top
    }
}

pub(crate) fn open_file(path: &Path, sender: ReplySender<bool>) {
    sender.send(quick_look::show(path));
}

pub(crate) fn share_text(text: &str) {
    share(&apple::text_items(text));
}

pub(crate) fn share_file(path: &Path) {
    share(&apple::file_items(path));
}

fn share(items: &NSArray<AnyObject>) {
    let activities: Option<&NSArray<AnyObject>> = None;
    // SAFETY: the initializer takes the items and optional activities, on the main thread.
    let sheet: Retained<AnyObject> = unsafe {
        msg_send![
            msg_send![class!(UIActivityViewController), alloc],
            initWithActivityItems: items,
            applicationActivities: activities
        ]
    };
    if !photos::may_be_asked() {
        let photos = NSString::from_str("com.apple.UIKit.activity.SaveToCameraRoll");
        let without = NSArray::from_retained_slice(&[photos]);
        // SAFETY: the setter takes the names of activities.
        let _: () = unsafe { msg_send![&*sheet, setExcludedActivityTypes: &*without] };
    }
    set_popover_source(&sheet);
    present(&sheet);
}

// An iPad shows the sheet as a popover, and ends the app if it does not come from a view.
fn set_popover_source(sheet: &AnyObject) {
    // SAFETY: the getters may return nil, and this is the main thread.
    unsafe {
        let popover: Option<Retained<AnyObject>> = msg_send![sheet, popoverPresentationController];
        let (Some(popover), Some(window)) = (popover, key_window()) else {
            return;
        };
        let controller: Option<Retained<AnyObject>> = msg_send![&*window, rootViewController];
        let Some(controller) = controller else {
            return;
        };
        let view: Retained<AnyObject> = msg_send![&*controller, view];
        let bounds: CGRect = msg_send![&*view, bounds];
        let middle = CGPoint::new(bounds.size.width / 2.0, bounds.size.height);
        let source = CGRect::new(middle, CGSize::new(1.0, 1.0));
        let _: () = msg_send![&*popover, setSourceView: &*view];
        let _: () = msg_send![&*popover, setSourceRect: source];
    }
}

pub(crate) fn request_review() {
    let (Some(window), Some(controller)) = (key_window(), apple::review_controller()) else {
        return;
    };
    // SAFETY: a window has the getter, and the class method takes its scene, on the main thread.
    unsafe {
        let scene: Option<Retained<AnyObject>> = msg_send![&*window, windowScene];
        if let Some(scene) = scene {
            let _: () = msg_send![controller, requestReviewInScene: &*scene];
        }
    }
}

pub(crate) fn copy(text: &str) {
    pasteboard::write(text, None);
}

pub(crate) fn copy_image(path: &Path) {
    let (path, before) = (path.to_owned(), pasteboard::changes());
    let nothing_was_copied_since = move || pasteboard::changes() == before;
    thread::spawn(move || apple::copy_image(&path, nothing_was_copied_since));
}

pub(crate) fn save_to_photos(path: &Path, sender: ReplySender<bool>) {
    photos::add(path, sender);
}

pub(crate) fn paste(sender: ReplySender<Option<String>>) {
    apple::paste(sender);
}

pub(crate) fn pick_photos(limit: usize, sender: ReplySender<Vec<PathBuf>>) {
    photo_picker::show(limit, sender);
}

pub(crate) fn pick_files(kinds: &[&str], are_several: bool, sender: ReplySender<Vec<PathBuf>>) {
    document_picker::pick(kinds, are_several, sender);
}

pub(crate) fn pick_contacts(are_several: bool, sender: ReplySender<Vec<Contact>>) {
    contact_picker::show(are_several, sender);
}

pub(crate) fn add_to_calendar(appointment: &Appointment, sender: ReplySender<bool>) {
    event_editor::show(appointment, sender);
}

pub(crate) fn save_file(path: &Path, sender: ReplySender<bool>) {
    document_picker::save(path, sender);
}

pub(crate) fn data_directory() -> PathBuf {
    own_directory(NSSearchPathDirectory::ApplicationSupportDirectory)
}

pub(crate) fn cache_directory() -> PathBuf {
    own_directory(NSSearchPathDirectory::CachesDirectory)
}

pub(crate) fn local_directory() -> PathBuf {
    let library = apple::directory(NSSearchPathDirectory::LibraryDirectory);
    let name = apple::identifier().map_or_else(|| "Local".into(), |name| name.to_string());
    let directory = created(library.join(name));
    apple::leave_out_of_backups(&directory);
    directory
}

// Those of the app are full of its own files, if another app is around this one.
fn own_directory(kind: NSSearchPathDirectory) -> PathBuf {
    let directory = apple::directory(kind);
    #[cfg(feature = "hosted")]
    if let Some(identifier) = apple::identifier() {
        return directory.join(identifier.to_string());
    }
    directory
}
