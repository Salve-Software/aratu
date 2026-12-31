use aratu_components::{Page, body, button, multiline_text_field, page, refreshable, text_field};
use aratu_ui::{Align, Element, Headless, Insets, Signal, column, list, one_of, row, signal};

use crate::ink::frame;
use crate::phone::{SMALL, USUAL, open};

const NOTCH: f32 = 59.0;

fn turned(build: impl Fn() -> Page + 'static) -> Headless {
    let mut app = open(USUAL, move || build().into());
    app.set_size(844.0, 390.0);
    app.set_safe_area(Insets::horizontal(NOTCH) + Insets::bottom(21.0));
    app.settle();
    app
}

fn bottom_of(app: &Headless, label: &str) -> f32 {
    let [_, y, _, height] = frame(app, label);
    y + height
}

fn rows() -> Element {
    let name = |index: Signal<usize>| move || format!("Row {}", index.get());
    list(40, 50.0, move |index| {
        row().accessibility_label(name(index))
    })
}

fn to_the_end(app: &mut Headless) {
    for _ in 0..12 {
        app.drag([200.0, 400.0], [200.0, 80.0], 0.1);
    }
    app.settle();
}

#[test]
fn a_page_keeps_clear_of_the_notch_of_a_phone_that_is_turned() {
    let app = turned(|| {
        let save = button("Save").on_tap(|| {});
        page("Boats").child(body("Albatross")).footer(save)
    });
    for label in ["Albatross", "Save"] {
        let [x, _, width, _] = frame(&app, label);
        assert!(x >= NOTCH && x + width <= 844.0 - NOTCH, "{label}: {x}");
    }
}

#[test]
fn what_is_long_scrolls_until_all_of_it_is_clear_of_the_edge() {
    let mut app = open(USUAL, || {
        let lines = (0..40).map(|at| body(format!("Line {at}")));
        page("Boats").children(lines).into()
    });
    to_the_end(&mut app);
    let end = 844.0 - USUAL.bottom - 16.0;
    assert_eq!(bottom_of(&app, "Line 39"), end);
}

#[test]
fn a_field_and_what_is_at_the_bottom_stay_over_the_keyboard() {
    let mut app = open(SMALL, || {
        let fields = (0..6).map(|at| {
            let name = format!("Field {at}");
            text_field(signal(String::new())).label(name)
        });
        let save = button("Save").on_tap(|| {});
        page("A boat").children(fields).footer(save).into()
    });
    app.tap("Field 3");
    app.settle();
    let keyboard = 568.0 - SMALL.keyboard;
    let save = frame(&app, "Save")[1];
    assert!(bottom_of(&app, "Save") <= keyboard);
    assert!(bottom_of(&app, "Field 3") <= save, "in sight over it");
}

#[test]
fn a_long_message_in_large_letters_leaves_its_button_over_the_keyboard() {
    let words = "Put on sunscreen before we leave, and again every two hours after that";
    let mut app = open(SMALL, move || {
        let message = multiline_text_field(signal(words.to_owned())).placeholder("Message");
        let message = message.min_lines(1).max_lines(5);
        let send = button("Send").on_tap(|| {});
        let writing = row().align(Align::End);
        let writing = writing.child(column().flex(1.0).child(message)).child(send);
        page("Boat").filled_by(rows()).footer(writing).into()
    });
    app.set_text_scale(2.0);
    app.tap("Message");
    app.settle();
    for label in ["Message", "Send"] {
        let over_the_keyboard = 568.0 - SMALL.keyboard;
        assert!(bottom_of(&app, label) <= over_the_keyboard, "{label}");
    }
    assert!(app.find("Row 0").is_some(), "what it answers to");
}

#[test]
fn a_list_goes_on_under_the_edge_and_rests_clear_of_it() {
    let builds: [fn() -> Element; 2] = [rows, || {
        let loaded = || refreshable(rows(), signal(false), || {}).into();
        one_of(|| 1, move |_| loaded())
    }];
    for build in builds {
        let mut app = open(USUAL, move || page("Boats").filled_by(build()).into());
        assert_eq!(frame(&app, "Row 0")[1], bottom_of_the_bar());
        let is_under_the_edge = app.elements().iter().any(|row| {
            let [_, y, _, height] = row.frame;
            y + height > 844.0 - USUAL.bottom
        });
        assert!(is_under_the_edge);
        to_the_end(&mut app);
        assert_eq!(bottom_of(&app, "Row 39"), 844.0 - USUAL.bottom);
    }
}

fn bottom_of_the_bar() -> f32 {
    USUAL.top + 52.0
}
