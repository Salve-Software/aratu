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
