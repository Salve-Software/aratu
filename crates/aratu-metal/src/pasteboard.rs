//! The system's general pasteboard, for plain text.

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use objc2_foundation::NSString;

/// The uniform type of plain UTF-8 text.
const PLAIN_TEXT: &str = "public.utf8-plain-text";

#[cfg(target_os = "macos")]
fn general() -> Option<Retained<AnyObject>> {
    // SAFETY: `NSPasteboard` answers `generalPasteboard` with the shared pasteboard, or nil.
    unsafe { msg_send![class!(NSPasteboard), generalPasteboard] }
}

#[cfg(target_os = "ios")]
fn general() -> Option<Retained<AnyObject>> {
    // SAFETY: `UIPasteboard` answers `generalPasteboard` with the shared pasteboard, or nil.
    unsafe { msg_send![class!(UIPasteboard), generalPasteboard] }
}

/// The text on the pasteboard, if it holds text.
pub fn read() -> Option<String> {
    let pasteboard = general()?;
    #[cfg(target_os = "macos")]
    let text: Option<Retained<NSString>> = {
        let kind = NSString::from_str(PLAIN_TEXT);
        // SAFETY: `stringForType:` takes a type identifier and returns a string or nil.
        unsafe { msg_send![&*pasteboard, stringForType: &*kind] }
    };
    #[cfg(target_os = "ios")]
    let text: Option<Retained<NSString>> = {
        let _ = PLAIN_TEXT;
        // SAFETY: `string` returns the pasteboard's first string, or nil.
        unsafe { msg_send![&*pasteboard, string] }
    };
    text.map(|text| text.to_string())
}

/// Replaces what the pasteboard holds with `text`.
pub fn write(text: &str) {
    let Some(pasteboard) = general() else {
        return;
    };
    let text = NSString::from_str(text);
    #[cfg(target_os = "macos")]
    {
        let kind = NSString::from_str(PLAIN_TEXT);
        // SAFETY: `clearContents` takes no arguments and returns the new change count.
        let _: isize = unsafe { msg_send![&*pasteboard, clearContents] };
        // SAFETY: `setString:forType:` takes a string and a type identifier.
        let _: bool = unsafe { msg_send![&*pasteboard, setString: &*text, forType: &*kind] };
    }
    #[cfg(target_os = "ios")]
    {
        // SAFETY: `setString:` takes the string that replaces the pasteboard's contents.
        let _: () = unsafe { msg_send![&*pasteboard, setString: &*text] };
    }
}
