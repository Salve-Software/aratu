//! The icons of a format bar, in the style of those of the components.

use aratu_ui::Icon;

macro_rules! icons {
    ($($name:ident $($points:ident)? $path:literal)*) => {
        $(pub(crate) const $name: Icon = Icon::new(concat!(
            r##"<svg viewBox="0 0 24 24" fill="none" stroke="#000" stroke-width="2" "##,
            r#"stroke-linecap="round" stroke-linejoin="round"><path d=""#,
            $path,
            r#""/></svg>"#
        ))$(.$points())?;)*
    };
}

icons! {
    BOLD "M7.5 5H12.5A3.5 3.5 0 0 1 12.5 12H7.5ZM7.5 12H13.5A3.5 3.5 0 0 1 13.5 19H7.5Z"
    ITALIC "M10.5 5H17M7 19H13.5M14 5L10 19"
    UNDERLINE "M7 4V11A5 5 0 0 0 17 11V4M6 20H18"
    STRIKE "M4 12H20M16.3 8C16 6 14.4 5 12.1 5C9.7 5 8 6.2 8 8.3C8 8.9 8.1 9.4 8.4 9.8M7.6 15.8C7.9 18 9.6 19 12.1 19C14.6 19 16.5 17.8 16.5 15.6"
    HEADING "M6.5 5V19M17.5 5V19M6.5 12H17.5"
    BULLETS directional "M9 6H20M9 12H20M9 18H20M4.5 6H4.51M4.5 12H4.51M4.5 18H4.51"
    NUMBERS directional "M10.5 6H20M10.5 12H20M10.5 18H20M4 4.8L5.6 4V8.6M4 14.6A1.5 1.5 0 0 1 7 15C7 16.4 4.2 17.4 4 19.4H7.2"
    CHECKS directional "M3.5 6.8L5.2 8.5L8.2 5M3.5 16.8L5.2 18.5L8.2 15M12 7H20.5M12 17H20.5"
    QUOTE directional "M5 5V19M10 7H20M10 12H20M10 17H16"
    CODE "M8.5 7L3.5 12L8.5 17M15.5 7L20.5 12L15.5 17"
    INDENT directional "M4 5H20M11.5 10H20M11.5 14H20M4 19H20M4 9.2L7 12L4 14.8"
    OUTDENT directional "M4 5H20M11.5 10H20M11.5 14H20M4 19H20M7 9.2L4 12L7 14.8"
}
