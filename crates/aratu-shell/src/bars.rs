/// The icons that a phone draws over an app: the clock and the signs at the top, and the buttons at the bottom.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum BarIcons {
    /// As the system has them over an app of its own, light on a dark phone.
    #[default]
    AsTheSystem,
    Light,
    Dark,
}

/// Hides the bars of a phone, or shows them again. The safe area of the view stays as it is with them.
pub fn set_bars_hidden(is_hidden: bool) {
    #[cfg(target_os = "ios")]
    aratu_metal::uikit::set_bars_hidden(is_hidden);
    #[cfg(target_os = "android")]
    aratu_android::set_bars_hidden(is_hidden);
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    let _ = is_hidden;
}

/// Sets the icons over the status bar, and those over the bar at the bottom where a phone has one with buttons.
pub fn set_bar_icons(top: BarIcons, bottom: BarIcons) {
    #[cfg(target_os = "ios")]
    aratu_metal::uikit::set_status_bar(match top {
        BarIcons::AsTheSystem => None,
        icons => Some(icons == BarIcons::Light),
    });
    #[cfg(target_os = "android")]
    aratu_android::set_bar_icons([top, bottom].map(|icons| match icons {
        BarIcons::AsTheSystem => None,
        icons => Some(icons == BarIcons::Light),
    }));
    #[cfg(not(target_os = "android"))]
    let _ = bottom;
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    let _ = top;
}
