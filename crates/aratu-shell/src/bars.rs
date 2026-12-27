/// Hides the bars of a phone, or shows them again. The safe area of the view stays as it is with them.
pub fn set_bars_hidden(is_hidden: bool) {
    #[cfg(target_os = "ios")]
    aratu_metal::uikit::set_bars_hidden(is_hidden);
    #[cfg(target_os = "android")]
    aratu_android::set_bars_hidden(is_hidden);
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    let _ = is_hidden;
}
