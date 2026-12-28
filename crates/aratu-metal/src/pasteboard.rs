//! The general pasteboard.

use objc2::rc::{Allocated, Retained};
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use objc2_foundation::{NSArray, NSData, NSDictionary, NSError, NSRange, NSString, ns_string};

const PLAIN_TEXT: &str = "public.utf8-plain-text";
const HTML: &str = "public.html";
const RTF: &str = "public.rtf";

// Without a head there is no sheet of styles, and each tag has its own.
const NOT_WANTED: [&str; 5] = ["doctype", "html", "head", "body", "xml"];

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

/// Returns the text on the pasteboard, if any.
pub fn read() -> Option<String> {
    let pasteboard = general()?;
    #[cfg(target_os = "macos")]
    let text: Option<Retained<NSString>> = {
        let kind = NSString::from_str(PLAIN_TEXT);
        // SAFETY: `stringForType:` takes a type identifier and returns a string or nil.
        unsafe { msg_send![&*pasteboard, stringForType: &*kind] }
    };
    #[cfg(target_os = "ios")]
    // SAFETY: `string` returns the pasteboard's first string, or nil.
    let text: Option<Retained<NSString>> = unsafe { msg_send![&*pasteboard, string] };
    text.map(|text| text.to_string())
}

fn data_of(kind: &str) -> Option<Retained<NSData>> {
    let (pasteboard, kind) = (general()?, NSString::from_str(kind));
    // SAFETY: each system has one, which takes the identifier of a type and returns its data or nil.
    unsafe {
        if cfg!(target_os = "macos") {
            msg_send![&*pasteboard, dataForType: &*kind]
        } else {
            msg_send![&*pasteboard, dataForPasteboardType: &*kind]
        }
    }
}

/// Returns the text on the pasteboard as HTML, if it has styles.
pub fn read_html() -> Option<String> {
    let page = data_of(HTML).or_else(|| page_of_rtf(&*data_of(RTF)?))?;
    Some(String::from_utf8_lossy(&page.to_vec()).into_owned())
}

// The text views of Apple's systems copy RTF and no HTML. A string with styles reads one and writes the other.
fn page_of_rtf(rtf: &NSData) -> Option<Retained<NSData>> {
    let kind = ns_string!("DocumentType");
    let from = NSDictionary::from_slices(&[kind], &[ns_string!("NSRTF")]);
    let not_wanted = NOT_WANTED.map(NSString::from_str);
    let not_wanted = NSArray::from_retained_slice(&not_wanted);
    let to: Retained<NSDictionary<NSString, AnyObject>> = NSDictionary::from_slices(
        &[kind, ns_string!("ExcludedElements")],
        &[ns_string!("NSHTML").as_ref(), not_wanted.as_ref()],
    );
    // SAFETY: AppKit and UIKit add these to an attributed string, with these signatures.
    unsafe {
        let text: Allocated<AnyObject> = msg_send![class!(NSAttributedString), alloc];
        let text: Result<Retained<AnyObject>, Retained<NSError>> = msg_send![
            text,
            initWithData: rtf,
            options: &*from,
            documentAttributes: std::ptr::null_mut::<*mut AnyObject>(),
            error: _
        ];
        let text = text.ok()?;
        let whole = NSRange::new(0, msg_send![&*text, length]);
        let page: Result<Retained<NSData>, Retained<NSError>> =
            msg_send![&*text, dataFromRange: whole, documentAttributes: &*to, error: _];
        page.ok()
    }
}

/// Puts a text on the pasteboard, and the same as HTML for who shows its styles.
pub fn write(text: &str, html: Option<&str>) {
    let Some(pasteboard) = general() else {
        return;
    };
    let kinds = [Some((PLAIN_TEXT, text)), html.map(|page| (HTML, page))];
    let kinds = kinds.into_iter().flatten();
    let (kinds, contents): (Vec<_>, Vec<_>) = kinds
        .map(|(kind, content)| (NSString::from_str(kind), NSString::from_str(content)))
        .unzip();
    #[cfg(target_os = "macos")]
    // SAFETY: the first takes nothing, and the second a string and the identifier of its type.
    unsafe {
        let _: isize = msg_send![&*pasteboard, clearContents];
        for (kind, content) in kinds.iter().zip(&contents) {
            let _: bool = msg_send![&*pasteboard, setString: &**content, forType: &**kind];
        }
    }
    #[cfg(target_os = "ios")]
    {
        let kinds: Vec<&NSString> = kinds.iter().map(|kind| &**kind).collect();
        let item = NSDictionary::from_retained_objects(&kinds, &contents);
        let items = NSArray::from_retained_slice(&[item]);
        // SAFETY: it takes dictionaries from the identifiers of types to what there is of them.
        let _: () = unsafe { msg_send![&*pasteboard, setItems: &*items] };
    }
}

/// Returns a number that is another one after each change of the pasteboard.
#[cfg(target_os = "ios")]
pub fn changes() -> isize {
    // SAFETY: the getter returns a number, and the pasteboard is for every thread.
    general().map_or(0, |pasteboard| unsafe {
        msg_send![&*pasteboard, changeCount]
    })
}

/// Puts the content of a file on the pasteboard, with the identifier of its type.
pub fn write_data(content: &NSData, kind: &NSString) {
    let Some(pasteboard) = general() else {
        return;
    };
    #[cfg(target_os = "macos")]
    // SAFETY: the first takes nothing, and the second the content and the identifier of its type.
    unsafe {
        let _: isize = msg_send![&*pasteboard, clearContents];
        let _: bool = msg_send![&*pasteboard, setData: content, forType: kind];
    }
    #[cfg(target_os = "ios")]
    // SAFETY: it takes the content that replaces what was there, and the identifier of its type.
    unsafe {
        let _: () = msg_send![&*pasteboard, setData: content, forPasteboardType: kind];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_text_view_copies_is_read_as_a_page() {
        let rtf = r#"{\rtf1\ansi\ansicpg1252{\fonttbl\f0\fswiss Helvetica;\f1\fnil Helvetica-Bold;}
\pard\f0\fs24 Leaving on \f1\b Friday\f0\b0 , \i soon\i0 , see {\field{\*\fldinst{HYPERLINK "https://a.b/c"}}{\fldrslt this}}.\
Caf\'e9}"#;
        let page = page_of_rtf(&NSData::with_bytes(rtf.as_bytes())).expect("a page");
        let page = String::from_utf8(page.to_vec()).expect("a text");
        let [bold, italic] = if cfg!(target_os = "ios") {
            ["font-weight: bold;", "font-style: italic;"]
        } else {
            ["<b>Friday</b>", "<i>soon</i>"]
        };
        for wanted in [
            bold,
            italic,
            "<a href=\"https://a.b/c\">this</a>",
            "Caf\u{e9}",
        ] {
            assert!(page.contains(wanted), "{wanted} in {page}");
        }
        assert!(page.starts_with("<p"), "{page}");
        assert!(!page.contains("<style"), "{page}");
        assert!(page_of_rtf(&NSData::with_bytes(b"no such text")).is_none());
    }
}
