//! What iOS and macOS have in common.

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::path::{Path, PathBuf};

use aratu_metal::pasteboard;
use aratu_ui::ReplySender;
use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2_foundation::{
    NSArray, NSBundle, NSData, NSNumber, NSSearchPathDirectory, NSSearchPathDomainMask,
    NSSearchPathForDirectoriesInDomains, NSString, NSURL, NSURLIsExcludedFromBackupKey,
};

const ANY_LIBRARY: *mut c_void = std::ptr::without_provenance_mut(-2_isize as usize);
const RTLD_LAZY: c_int = 1;
#[cfg(target_os = "ios")]
const RTLD_NOW: c_int = 2;

unsafe extern "C" {
    fn dlopen(path: *const c_char, mode: c_int) -> *mut c_void;
    fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
    #[cfg(target_os = "ios")]
    fn dlerror() -> *const c_char;
}

/// Loads a framework of the system for the first call that needs it. One that is linked is loaded as
/// each app starts, with all that it needs itself: hundreds of libraries for the photo picker.
#[doc(hidden)]
pub fn load_system_framework(name: &str) {
    let path = format!("/System/Library/Frameworks/{name}.framework/{name}");
    if let Ok(path) = CString::new(path) {
        // SAFETY: the path is a C string, and the framework of the system stays loaded.
        unsafe { dlopen(path.as_ptr(), RTLD_LAZY) };
    }
}

/// Returns a constant of a framework that was loaded, by its name. All that are asked for are older than the oldest
/// system that is supported.
#[doc(hidden)]
pub fn text_of_framework(name: &CStr) -> &'static NSString {
    // SAFETY: each name is that of a constant, which is a pointer to a text that is never freed.
    let text = unsafe {
        let place = dlsym(ANY_LIBRARY, name.as_ptr()).cast::<*const NSString>();
        place.as_ref().and_then(|text| text.as_ref())
    };
    text.unwrap_or_else(|| panic!("{name:?} is in no framework"))
}

#[cfg(target_os = "ios")]
pub(crate) fn load_framework(name: &str) -> Result<(), String> {
    let app = std::env::current_exe().map_err(|error| error.to_string())?;
    let place = format!("Frameworks/{name}.framework/{name}");
    let path = app
        .with_file_name(place)
        .into_os_string()
        .into_encoded_bytes();
    let path = CString::new(path).map_err(|error| error.to_string())?;
    // SAFETY: the path is a C string, and a framework that is loaded stays so.
    if !unsafe { dlopen(path.as_ptr(), RTLD_NOW) }.is_null() {
        return Ok(());
    }
    // SAFETY: after a call that failed there is a C string, which lives until the next one of this thread.
    let reason = unsafe { std::ffi::CStr::from_ptr(dlerror()) };
    Err(reason.to_string_lossy().into_owned())
}

pub(crate) fn review_controller() -> Option<&'static AnyClass> {
    load_system_framework("StoreKit");
    AnyClass::get(c"SKStoreReviewController")
}

pub(crate) fn parse_url(url: &str) -> Option<Retained<NSURL>> {
    NSURL::URLWithString(&NSString::from_str(url))
}

pub(crate) fn text_items(text: &str) -> Retained<NSArray<AnyObject>> {
    let is_link = text.starts_with("https://") && !text.contains(char::is_whitespace);
    let item: Retained<AnyObject> = match parse_url(text).filter(|_| is_link) {
        Some(url) => url.into(),
        None => NSString::from_str(text).into(),
    };
    NSArray::from_retained_slice(&[item])
}

pub(crate) fn file_items(path: &Path) -> Retained<NSArray<AnyObject>> {
    let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
    NSArray::from_retained_slice(&[url.into()])
}

pub(crate) fn paths_of(urls: &NSArray<NSURL>) -> Vec<PathBuf> {
    let paths = urls.iter().filter_map(|url| url.path());
    paths.map(|path| path.to_string().into()).collect()
}

pub(crate) fn content_types(kinds: &[&str]) -> Retained<NSArray<AnyObject>> {
    load_system_framework("UniformTypeIdentifiers");
    let kinds = if kinds.is_empty() { &["*/*"] } else { kinds };
    let types: Vec<_> = kinds.iter().filter_map(|kind| content_type(kind)).collect();
    NSArray::from_retained_slice(&types)
}

pub(crate) fn type_of(file: &Path) -> Option<Retained<AnyObject>> {
    load_system_framework("UniformTypeIdentifiers");
    content_type(&file.extension()?.to_string_lossy())
}

pub(crate) fn is_of(kind: &AnyObject, group: &str) -> bool {
    // SAFETY: a type takes another one, and returns whether it is one of those.
    content_type(group).is_some_and(|group| unsafe { msg_send![kind, conformsToType: &*group] })
}

pub(crate) fn copy_image(path: &Path, may_replace: impl FnOnce() -> bool) {
    let content = NSData::dataWithContentsOfFile(&NSString::from_str(&path.to_string_lossy()));
    let (Some(kind), Some(content)) = (type_of(path), content) else {
        return eprintln!("there is no image to copy at {}", path.display());
    };
    // SAFETY: every type has a text that names it.
    let name: Retained<NSString> = unsafe { msg_send![&*kind, identifier] };
    if may_replace() {
        pasteboard::write_data(&content, &name);
    }
}

fn content_type(kind: &str) -> Option<Retained<AnyObject>> {
    let class = AnyClass::get(c"UTType")?;
    let group = match kind {
        "*/*" => Some("public.item"),
        "audio/*" => Some("public.audio"),
        "image/*" => Some("public.image"),
        "text/*" => Some("public.text"),
        "video/*" => Some("public.movie"),
        _ => None,
    };
    let name = NSString::from_str(group.unwrap_or(kind.trim_start_matches('.')));
    // SAFETY: the class methods take a text, and return a type or nil.
    unsafe {
        if group.is_some() {
            msg_send![class, typeWithIdentifier: &*name]
        } else if kind.contains('/') {
            msg_send![class, typeWithMIMEType: &*name]
        } else {
            msg_send![class, typeWithFilenameExtension: &*name]
        }
    }
}

pub(crate) fn paste(sender: ReplySender<Option<String>>) {
    sender.send(pasteboard::read());
}

pub(crate) fn directory(kind: NSSearchPathDirectory) -> PathBuf {
    let domain = NSSearchPathDomainMask::UserDomainMask;
    let paths = NSSearchPathForDirectoriesInDomains(kind, domain, true);
    let first = paths.firstObject();
    first.map_or_else(std::env::temp_dir, |path| path.to_string().into())
}

// So is all that comes into it later.
pub(crate) fn leave_out_of_backups(directory: &Path) {
    let url = NSURL::fileURLWithPath(&NSString::from_str(&directory.to_string_lossy()));
    let is_left_out = NSNumber::numberWithBool(true);
    // SAFETY: the value of this key is a number.
    let told = unsafe {
        url.setResourceValue_forKey_error(Some(&is_left_out), NSURLIsExcludedFromBackupKey)
    };
    if let Err(error) = told {
        eprintln!("backups have {}: {error}", directory.display());
    }
}

#[cfg(test)]
pub(crate) fn is_out_of_backups(directory: &Path) -> bool {
    let url = NSURL::fileURLWithPath(&NSString::from_str(&directory.to_string_lossy()));
    let mut told = None;
    // SAFETY: the value of this key is a number.
    let read =
        unsafe { url.getResourceValue_forKey_error(&mut told, NSURLIsExcludedFromBackupKey) };
    let told = told.and_then(|told| told.downcast::<NSNumber>().ok());
    read.is_ok() && told.is_some_and(|told| told.boolValue())
}

// What an app keeps is under it. One that another app shows has that of its framework.
pub(crate) fn identifier() -> Option<Retained<NSString>> {
    #[cfg(all(target_os = "ios", feature = "hosted"))]
    if let Some(controller) = AnyClass::get(c"AratuViewController") {
        // SAFETY: the class is of the framework, which stays loaded.
        return unsafe { NSBundle::bundleForClass(controller) }.bundleIdentifier();
    }
    NSBundle::mainBundle().bundleIdentifier()
}
