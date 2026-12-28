//! The clipboard of the system.

#[cfg(target_os = "android")]
use aratu_android::clipboard as platform;
#[cfg(target_vendor = "apple")]
use aratu_metal::pasteboard as platform;

#[cfg(not(any(target_vendor = "apple", target_os = "android")))]
mod platform {
    pub(super) fn read() -> Option<String> {
        None
    }

    pub(super) fn read_html() -> Option<String> {
        None
    }

    pub(super) fn write(_text: &str, _html: Option<&str>) {}
}

/// Returns the text, if there is one, for a key in a plain field. On Android the editor of the system
/// takes that key.
pub fn read() -> Option<String> {
    #[cfg(target_vendor = "apple")]
    return platform::read();
    #[cfg(not(target_vendor = "apple"))]
    None
}

/// Puts a text there, for a key in a plain field. On Android the editor of the system takes that key.
pub fn write(text: &str) {
    #[cfg(target_vendor = "apple")]
    platform::write(text, None);
    #[cfg(not(target_vendor = "apple"))]
    let _ = text;
}

/// Returns the text, for a field that has styles, which no system pastes there.
pub fn read_text() -> Option<String> {
    platform::read()
}

/// Returns the text as HTML, if it has styles.
pub fn read_html() -> Option<String> {
    platform::read_html()
}

/// Puts a text there, and the same as HTML.
pub fn write_styled(text: &str, html: &str) {
    platform::write(text, Some(html));
}
