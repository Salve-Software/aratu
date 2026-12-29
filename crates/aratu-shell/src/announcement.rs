/// Has the screen reader say a text, if one is on.
pub fn announce(text: &str) {
    #[cfg(target_os = "ios")]
    aratu_metal::uikit::announce(text);
    #[cfg(target_os = "macos")]
    aratu_metal::appkit::announce(text);
    #[cfg(target_os = "android")]
    aratu_android::announce(text);
    #[cfg(not(any(target_vendor = "apple", target_os = "android")))]
    let _ = text;
}

/// Returns whether a screen reader is on, as far as the system tells.
pub fn is_screen_reader_on() -> bool {
    #[cfg(target_os = "ios")]
    return aratu_metal::uikit::is_screen_reader_on();
    #[cfg(target_os = "macos")]
    return aratu_metal::appkit::is_screen_reader_on();
    #[cfg(target_os = "android")]
    return aratu_android::is_explored_by_touch();
    #[cfg(not(any(target_vendor = "apple", target_os = "android")))]
    false
}
