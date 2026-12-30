//! Icons that most apps need, in one style: lines of two points in a square of 24. Those that follow a
//! line of text, as an arrow to the next page or a list does, are `directional`.

use aratu_ui::Icon;

macro_rules! svg {
    ($path:literal) => {
        concat!(
            r##"<svg viewBox="0 0 24 24" fill="none" stroke="#000" stroke-width="2" "##,
            r#"stroke-linecap="round" stroke-linejoin="round"><path d=""#,
            $path,
            r#""/></svg>"#
        )
    };
}

macro_rules! drawn {
    ($path:literal) => {
        Icon::new(svg!($path))
    };
    ($path:literal, $on_android:literal) => {
        drawn!($path).on_android(svg!($on_android))
    };
}

macro_rules! icons {
    ($($name:ident $($points:ident)? $path:literal $(/ $on_android:literal)?)*) => {
        $(pub const $name: Icon = drawn!($path $(, $on_android)?)$(.$points())?;)*

        #[cfg(test)]
        const ALL: &[(&str, Icon)] = &[$((stringify!($name), $name)),*];
    };
}

icons! {
    ADD "M12 5V19M5 12H19"
    ARCHIVE "M3.5 4.5H20.5V9H3.5ZM5 9V19.5H19V9M10 13H14"
    BACK directional "M15 5L8 12L15 19" / "M20 12H4M11 5L4 12L11 19"
    BELL "M6.5 16V11A5.5 5.5 0 0 1 17.5 11V16L19 18H5ZM10.5 21H13.5"
    BOOK directional "M5 18.5V5.5A2 2 0 0 1 7 3.5H19V17H6.5A1.75 1.75 0 0 0 6.5 20.5H19V17"
    BOOKMARK "M6.5 4H17.5V20.5L12 16.5L6.5 20.5Z"
    CALENDAR "M4.5 6H19.5V20H4.5ZM4.5 10.5H19.5M8.5 3.5V7M15.5 3.5V7"
    CAMERA "M3.5 8H7.5L9 5.5H15L16.5 8H20.5V19H3.5ZM15.5 13.2A3.5 3.5 0 1 0 8.5 13.2A3.5 3.5 0 0 0 15.5 13.2Z"
    CARD "M3 5.5H21V18.5H3ZM3 10H21M6.5 14.5H9.5"
    CART "M3 4.5H5.5L7.5 15.5H17.5L20 8H6.2M9.5 19.5A0.5 0.5 0 1 1 8.5 19.5A0.5 0.5 0 0 1 9.5 19.5ZM16.5 19.5A0.5 0.5 0 1 1 15.5 19.5A0.5 0.5 0 0 1 16.5 19.5Z"
    CHART "M4 20H20M7 16V11.5M12 16V5M17 16V8.5"
    CHAT directional "M4 5H20V16.5H11L6.5 20.5V16.5H4Z"
    CHECK "M5 12.5L9.8 17.3L19 7.5"
    CIRCLE "M21 12A9 9 0 1 1 3 12A9 9 0 0 1 21 12Z"
    CIRCLE_CHECK "M21 12A9 9 0 1 1 3 12A9 9 0 0 1 21 12ZM7.8 12.3L10.8 15.3L16.2 9.3"
    CLOCK "M21 12A9 9 0 1 1 3 12A9 9 0 0 1 21 12ZM12 7V12L15.5 14"
    CLOSE "M6 6L18 18M18 6L6 18"
    CLOUD "M7 18.5A4 4 0 0 1 6.6 10.5A5.7 5.7 0 0 1 17.6 11A3.8 3.8 0 0 1 17.5 18.5Z"
    COPY "M9 9H20V20H9ZM5.5 15H4V4H15V5.5"
    DELETE "M4.5 7H19.5M9.5 7V4H14.5V7M6.5 7L7.5 20H16.5L17.5 7M10.3 11V16M13.7 11V16"
    DOWN "M5 9L12 16L19 9"
    DOWNLOAD "M12 4V15M7.5 10.5L12 15L16.5 10.5M5 19.5H19"
    EDIT "M4 20L5 15.5L16 4.5L19.5 8L8.5 19ZM13.5 7L17 10.5"
    EYE "M2.5 12C5 7.7 8.2 5.5 12 5.5S19 7.7 21.5 12C19 16.3 15.8 18.5 12 18.5S5 16.3 2.5 12ZM15 12A3 3 0 1 0 9 12A3 3 0 0 0 15 12Z"
    EYE_OFF "M9.8 5.8A9.6 9.6 0 0 1 12 5.5C15.8 5.5 19 7.7 21.5 12A17 17 0 0 1 19.2 15.1M6.4 7.4A15.5 15.5 0 0 0 2.5 12C5 16.3 8.2 18.5 12 18.5A9.3 9.3 0 0 0 16.4 17.4M9.9 9.9A3 3 0 0 0 14.1 14.1M4 4L20 20"
    FILTER "M4 5H20L14 12.5V18L10 20V12.5Z"
    FLAG "M6 21V4H18.5L16 8.5L18.5 13H6"
    FOLDER "M3.5 19V5.5H9.5L11.5 8H20.5V19Z"
    GLOBE "M21 12A9 9 0 1 1 3 12A9 9 0 0 1 21 12ZM3 12H21M12 3C14.5 5.7 15.8 8.7 15.8 12S14.5 18.3 12 21C9.5 18.3 8.2 15.3 8.2 12S9.5 5.7 12 3Z"
    GRIP "M5 9H19M5 15H19"
    HEART "M12 20C6 15.8 3.5 12.6 3.5 9.2A4.6 4.6 0 0 1 12 7A4.6 4.6 0 0 1 20.5 9.2C20.5 12.6 18 15.8 12 20Z"
    HELP "M21 12A9 9 0 1 1 3 12A9 9 0 0 1 21 12ZM9.4 9.6A2.7 2.7 0 1 1 13.2 12C12.4 12.4 12 12.9 12 13.8M12 17H12.01"
    HOME "M4 11L12 4L20 11V20H14.5V14.5H9.5V20H4Z"
    INFO "M21 12A9 9 0 1 1 3 12A9 9 0 0 1 21 12ZM12 11V16.5M12 7.5H12.01"
    LEFT directional "M15 5L8 12L15 19"
    LINK "M10 14A4.2 4.2 0 0 0 16 14L19 11A4.2 4.2 0 0 0 13 5L12 6M14 10A4.2 4.2 0 0 0 8 10L5 13A4.2 4.2 0 0 0 11 19L12 18"
    LIST directional "M9 6H20M9 12H20M9 18H20M4.5 6H4.51M4.5 12H4.51M4.5 18H4.51"
    LOCK "M5.5 11H18.5V20.5H5.5ZM8 11V8A4 4 0 0 1 16 8V11"
    MAIL "M3.5 5.5H20.5V18.5H3.5ZM4 7L12 13L20 7"
    MAP "M9 4.5L3.5 6.5V19.5L9 17.5L15 19.5L20.5 17.5V4.5L15 6.5ZM9 4.5V17.5M15 6.5V19.5"
    MENU "M4 7H20M4 12H20M4 17H20"
    MICROPHONE "M15 11A3 3 0 0 1 9 11V6A3 3 0 0 1 15 6ZM5.5 11A6.5 6.5 0 0 0 18.5 11M12 17.5V21"
    MINUS "M5 12H19"
    MOON "M20 14.2A8.3 8.3 0 1 1 9.8 4A6.6 6.6 0 0 0 20 14.2Z"
    MORE "M5.5 12A0.5 0.5 0 1 1 4.5 12A0.5 0.5 0 0 1 5.5 12ZM12.5 12A0.5 0.5 0 1 1 11.5 12A0.5 0.5 0 0 1 12.5 12ZM19.5 12A0.5 0.5 0 1 1 18.5 12A0.5 0.5 0 0 1 19.5 12Z" / "M12.5 5A0.5 0.5 0 1 1 11.5 5A0.5 0.5 0 0 1 12.5 5ZM12.5 12A0.5 0.5 0 1 1 11.5 12A0.5 0.5 0 0 1 12.5 12ZM12.5 19A0.5 0.5 0 1 1 11.5 19A0.5 0.5 0 0 1 12.5 19Z"
    MUSIC "M9 17.5V5.5L19 4V16M9 17.5A2.5 2.5 0 1 1 4 17.5A2.5 2.5 0 0 1 9 17.5ZM19 16A2.5 2.5 0 1 1 14 16A2.5 2.5 0 0 1 19 16Z"
    NEXT "M6 5L16 12L6 19ZM19 5V19"
    NOTE directional "M6 3.5H14L18.5 8V20.5H6ZM14 3.5V8H18.5M9.5 12.5H15M9.5 16.5H15"
    PASTE "M8.5 5H5V20.5H19V5H15.5M8.5 3.5H15.5V7.5H8.5Z"
    PAUSE "M8.5 5V19M15.5 5V19"
    PEOPLE "M12.5 8A3.5 3.5 0 1 1 5.5 8A3.5 3.5 0 0 1 12.5 8ZM2.5 19.5C3 16.5 5.5 14.5 9 14.5S15 16.5 15.5 19.5M15.5 4.8A3.5 3.5 0 0 1 15.5 11.2M18 14.9C20 15.6 21.2 17.2 21.5 19.5"
    PERSON "M16 8A4 4 0 1 1 8 8A4 4 0 0 1 16 8ZM4.5 20.5C5.3 17 8 15 12 15S18.7 17 19.5 20.5"
    PHONE "M6 4H9.5L11 8.5L8.8 10.2A11 11 0 0 0 13.8 15.2L15.5 13L20 14.5V18A2 2 0 0 1 18 20C10.8 19.5 4.5 13.2 4 6A2 2 0 0 1 6 4Z"
    PHOTO "M3.5 5H20.5V19H3.5ZM3.5 16.5L8.5 11.5L13 16L15.5 13.5L20.5 18.5M16 8.8A0.5 0.5 0 1 1 15 8.8A0.5 0.5 0 0 1 16 8.8Z"
    PIN "M12 21C7.3 16 5 12.8 5 10A7 7 0 0 1 19 10C19 12.8 16.7 16 12 21ZM14.5 10A2.5 2.5 0 1 0 9.5 10A2.5 2.5 0 0 0 14.5 10Z"
    PLAY "M7 4.5L19 12L7 19.5Z"
    PREVIOUS "M18 5L8 12L18 19ZM5 5V19"
    RAIN "M7 14.5A4 4 0 0 1 6.6 6.5A5.7 5.7 0 0 1 17.6 7A3.8 3.8 0 0 1 17.5 14.5ZM8 18L7 20.5M12.5 18L11.5 20.5M17 18L16 20.5"
    REDO directional "M15.5 5L20 9.5L15.5 14M20 9.5H9.5A5 5 0 0 0 9.5 19.5H15"
    REFRESH "M19.5 12A7.5 7.5 0 1 1 17 6.4L19.5 8.7M19.5 4V8.7H14.8"
    REPLY directional "M9.5 6L4 11.5L9.5 17M4 11.5H14.5A5.5 5.5 0 0 1 20 17V18.5"
    RIGHT directional "M9 5L16 12L9 19"
    SEARCH "M17.5 10.5A7 7 0 1 1 3.5 10.5A7 7 0 0 1 17.5 10.5ZM15.5 15.5L20.5 20.5"
    SEND directional "M3.5 11.5L20.5 3.5L14 20.5L10.5 13.5ZM10.5 13.5L20.5 3.5"
    SETTINGS "M4 7H11M17 7H20M4 17H7M13 17H20M17 7A3 3 0 1 1 11 7A3 3 0 0 1 17 7ZM13 17A3 3 0 1 1 7 17A3 3 0 0 1 13 17Z"
    SHARE "M12 15V3.5M8 7.5L12 3.5L16 7.5M8 11H5.5V20.5H18.5V11H16" / "M9 12A2.5 2.5 0 1 1 4 12A2.5 2.5 0 0 1 9 12ZM19 5.5A2.5 2.5 0 1 1 14 5.5A2.5 2.5 0 0 1 19 5.5ZM19 18.5A2.5 2.5 0 1 1 14 18.5A2.5 2.5 0 0 1 19 18.5ZM8.7 10.7L14.3 6.8M8.7 13.3L14.3 17.2"
    SIGN_OUT directional "M10 4H5V20H10M9.5 12H20M16 8L20 12L16 16"
    SMILE "M21 12A9 9 0 1 1 3 12A9 9 0 0 1 21 12ZM8.5 14.2A4.3 4.3 0 0 0 15.5 14.2M9 9.3H9.01M15 9.3H15.01"
    SORT "M7.5 5V19M4 15.5L7.5 19L11 15.5M16.5 19V5M13 8.5L16.5 5L20 8.5"
    SOUND "M4 9.5H7.5L12 5.5V18.5L7.5 14.5H4ZM15.5 9A4.2 4.2 0 0 1 15.5 15M18 6.5A7.8 7.8 0 0 1 18 17.5"
    SOUND_OFF "M4 9.5H7.5L12 5.5V18.5L7.5 14.5H4ZM16 9.5L21 14.5M21 9.5L16 14.5"
    STAR "M12 3.4L14.3 9.4L20.7 9.8L15.7 13.8L17.4 20L12 16.5L6.6 20L8.3 13.8L3.3 9.8L9.7 9.4Z"
    STOP "M6.5 6.5H17.5V17.5H6.5Z"
    SUN "M16 12A4 4 0 1 1 8 12A4 4 0 0 1 16 12ZM12 2.5V4.5M12 19.5V21.5M2.5 12H4.5M19.5 12H21.5M5.3 5.3L6.7 6.7M17.3 17.3L18.7 18.7M5.3 18.7L6.7 17.3M17.3 6.7L18.7 5.3"
    TAG "M4 4H12L20 12L12 20L4 12ZM8.5 8A0.5 0.5 0 1 1 7.5 8A0.5 0.5 0 0 1 8.5 8Z"
    UNDO directional "M8.5 5L4 9.5L8.5 14M4 9.5H14.5A5 5 0 0 1 14.5 19.5H9"
    UP "M5 15L12 8L19 15"
    UPLOAD "M12 15V4M7.5 8.5L12 4L16.5 8.5M5 19.5H19"
    WARNING "M12 4L21.5 20H2.5ZM12 10V14.5M12 17.2H12.01"
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use aratu_ui::{Headless, Rgba, icon, row};

    use super::*;

    const PIXELS: usize = 96;

    fn ink_of(shown: Icon) -> Vec<bool> {
        ink_in(shown, false)
    }

    fn ink_in(shown: Icon, is_mirrored: bool) -> Vec<bool> {
        Headless::set_right_to_left(is_mirrored);
        let mut app = Headless::new(24.0, 24.0, 4.0, move || {
            let shown = icon(shown).font_size(24.0).color(Rgba::BLACK);
            row().background(Rgba::WHITE).child(shown)
        });
        let picture = app.picture();
        let pixels = picture.pixels();
        pixels.chunks_exact(4).map(|pixel| pixel[0] < 128).collect()
    }

    #[test]
    fn each_icon_is_unlike_the_others_and_clear_of_the_edge() {
        let mut seen = HashSet::new();
        for (name, shown) in ALL.iter().filter(|(name, _)| *name != "BACK") {
            let ink = ink_of(*shown);
            let places = (0..ink.len()).filter(|at| ink[*at]);
            let sides = places.flat_map(|at| [at % PIXELS, at / PIXELS]);
            let (least, most) = sides.fold((PIXELS, 0), |(least, most), side| {
                (least.min(side), most.max(side))
            });
            assert!(least >= 4 && most < PIXELS - 4, "{name}: {least} to {most}");
            assert!(seen.insert(ink), "{name} looks as another");
        }
    }

    #[test]
    fn a_filled_icon_has_all_of_its_lines() {
        for (name, shown) in ALL {
            let (lines, filled) = (ink_of(*shown), ink_of(shown.filled()));
            let keeps = lines.iter().zip(&filled).all(|(line, fill)| fill >= line);
            assert!(keeps, "{name}");
        }
        let more = [HEART, STAR, FLAG, BOOKMARK, BELL].map(|icon| {
            let count = |icon| ink_of(icon).iter().filter(|is_ink| **is_ink).count();
            count(icon.filled()) > count(icon) * 5 / 4
        });
        assert_eq!(more, [true; 5]);
    }

    #[test]
    fn what_points_along_a_line_is_turned_around_with_it() {
        let turned: Vec<&str> = ALL
            .iter()
            .filter(|(name, shown)| {
                let (here, mirrored) = (ink_of(*shown), ink_in(*shown, true));
                let is_turned = here != mirrored;
                let rows = here.chunks_exact(PIXELS).zip(mirrored.chunks_exact(PIXELS));
                let is_image = |(one, other): (&[bool], &[bool])| one.iter().eq(other.iter().rev());
                assert!(!is_turned || { rows }.all(is_image), "{name}");
                is_turned
            })
            .map(|(name, _)| *name)
            .collect();
        let expected = [
            "BACK", "BOOK", "CHAT", "LEFT", "LIST", "NOTE", "REDO", "REPLY", "RIGHT", "SEND",
            "SIGN_OUT", "UNDO",
        ];
        assert_eq!(turned, expected);
    }

    #[test]
    fn a_dot_has_no_hole() {
        let ink = ink_of(MORE);
        let middles = [5, 12, 19].map(|at| ink[48 * PIXELS + at * 4]);
        assert_eq!(middles, [true; 3]);
    }
}
