use aratu_components::{icon_button, menu};
use aratu_ui::{Element, Headless, Icon, column, element_ref, row, safe_area, signal};

use crate::Done;
use crate::ink::{bounds, frame, middle};
use crate::phone::{Phone, SMALL, USUAL, enlarge, open};

const DOTS: Icon = Icon::new("");

fn with_menu(phone: Phone, scale: f32, items: Vec<&'static str>, done: Done) -> Headless {
    let mut app = open(phone, move || {
        let (is_open, anchor) = (signal(false), element_ref());
        let more = icon_button(DOTS, "More", move || is_open.set(true)).reference(anchor);
        let options = items.iter().fold(menu(is_open, anchor), |options, item| {
            options.item(*item, done.tell(item))
        });
        let bar = row().child(row().flex(1.0)).child(more);
        column()
            .padding_edges(safe_area)
            .child(bar)
            .child(Element::from(options))
    });
    enlarge(&mut app, scale);
    app.tap("More");
    app.settle();
    app
}

#[test]
fn a_double_tap_on_an_item_runs_it_once() {
    let done = Done::new();
    let mut app = with_menu(USUAL, 1.0, vec!["Duplicate", "Delete"], done);
    let [x, y] = middle(frame(&app, "Duplicate"));
    app.tap_at(x, y);
    app.advance(0.05);
    app.tap_at(x, y);
    assert_eq!(done.get(), ["Duplicate"]);
}

const COUNTRIES: [&str; 14] = [
    "Argentina",
    "Bolivia",
    "Brazil",
    "Chile",
    "Colombia",
    "Ecuador",
    "Guyana",
    "Mexico",
    "Panama",
    "Paraguay",
    "Peru",
    "Suriname",
    "Uruguay",
    "Venezuela",
];

#[test]
fn the_last_item_of_a_long_menu_can_be_tapped() {
    let done = Done::new();
    let mut app = with_menu(SMALL, 1.0, COUNTRIES.to_vec(), done);
    let [x, y] = middle(frame(&app, "Bolivia"));
    app.drag([x, y + 350.0], [x, y], 0.3);
    app.settle();
    let last = app.find("Venezuela").map(|last| last.frame);
    let is_there = last.is_some_and(|[_, y, _, height]| y + height <= SMALL.size[1]);
    assert!(
        is_there,
        "the last one is at {last:?}, in a window of {:?}",
        SMALL.size
    );
}

#[test]
fn a_label_of_two_lines_does_not_run_into_the_item_over_it() {
    let done = Done::new();
    let items = vec!["Edit", "Share with other people", "Rename"];
    let mut app = with_menu(USUAL, 2.0, items, done);
    let [x, y, width, height] = frame(&app, "Edit");
    let beside = [x + 90.0, y + 4.0, width - 100.0, height - 4.0];
    let letters = bounds(&mut app, beside, |pixel| pixel[1] < 120);
    assert_eq!(letters, None, "beside a word of four letters");
}

#[test]
fn a_menu_does_not_stay_behind_as_the_window_turns() {
    let mut app = with_menu(USUAL, 1.0, vec!["Edit", "Share"], Done::new());
    app.set_size(844.0, 390.0);
    app.settle();
    let end = app.find("Edit").map(|edit| edit.frame[0] + edit.frame[2]);
    let is_beside = end.is_none_or(|end| (800.0..=844.0).contains(&end));
    assert!(is_beside, "it ends at {end:?}, and the button is at 800");
}
