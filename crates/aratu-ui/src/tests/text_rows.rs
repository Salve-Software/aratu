//! Texts as tall as their font, and what has room for a number of their rows.

use crate::{Element, Headless, column, signal, text, text_area};

fn heights(app: &Headless) -> Vec<f32> {
    let elements = app.elements();
    elements.iter().map(|element| element.frame[3]).collect()
}

fn in_a_column(children: Vec<Element>) -> impl FnOnce() -> Element {
    || column().fill().children(children)
}

fn is_whole(pixels: f32) -> bool {
    (pixels - pixels.round()).abs() < 0.001
}

#[test]
fn a_text_takes_the_rows_of_its_font_up_to_a_whole_pixel() {
    for scale in [1.0, 2.0, 3.0] {
        let one = text("Tide").font_size(17.0);
        let ten = text(["Tide"; 10].join("\n")).font_size(17.0);
        let app = Headless::new(300.0, 800.0, scale, in_a_column(vec![one, ten]));
        let [one, ten] = heights(&app)[..] else {
            panic!("two texts");
        };
        assert!(is_whole(one * scale) && is_whole(ten * scale));
        assert!(ten > 11.0 * 17.0 && ten < 12.5 * 17.0, "{ten}");
        assert!(one >= ten / 10.0 && one < ten / 10.0 + 1.0 / scale + 0.001);
    }
}

#[test]
fn an_area_has_room_for_whole_rows_of_its_font() {
    for user_scale in [1.0, 1.3] {
        for rows in [1, 2, 3] {
            let written = ["Tide"; 3][..rows as usize].join("\n");
            let (empty, full) = (signal(String::new()), signal(["Tide"; 9].join("\n")));
            let text = text(written).font_size(16.0);
            let least = text_area(empty).placeholder("Notes").min_lines(rows);
            let most = text_area(full).max_lines(rows);
            let areas = [least, most].map(|area| area.font_size(16.0));
            let [least, most] = areas;
            let page = in_a_column(vec![text, least, most]);
            let mut app = Headless::new(300.0, 800.0, 3.0, page);
            app.set_text_scale(user_scale);
            let [text, least, most] = heights(&app)[..] else {
                panic!("a text and two areas");
            };
            assert_eq!([least, most], [text; 2], "{rows} rows at {user_scale}");
        }
    }
}
