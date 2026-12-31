use aratu_shell::{Insets, Key, Modifiers};

use crate::{
    Element, Headless, column, row, safe_area, scroll, show, signal, text, text_area, text_input,
};

const KEYBOARD: f32 = 300.0;

fn labeled(name: &str, has_error: impl Fn() -> bool + 'static) -> Element {
    let field = text_input(signal(String::new())).accessibility_label(name);
    column()
        .shrink(0.0)
        .child(text(format!("{name}:")).height(20.0))
        .child(field.height(40.0))
        .child(show(has_error, || text("What is wrong").height(20.0)))
}

fn keyboard(app: &mut Headless, height: f32) {
    app.set_safe_area(Insets {
        bottom: height,
        ..Insets::default()
    });
}

fn ends(app: &Headless, label: &str) -> [f32; 2] {
    let [_, top, _, height] = app
        .find(label)
        .unwrap_or_else(|| panic!("no {label}"))
        .frame;
    [top, top + height]
}

#[test]
fn a_field_comes_over_the_keyboard_with_its_label_and_its_error() {
    let has_error = signal(false);
    let mut app = Headless::new(300.0, 600.0, 1.0, move || {
        let title = labeled("Title", || false);
        let pages = labeled("Pages", move || has_error.get());
        let form = [room(260.0), title, room(260.0), pages, room(260.0)];
        let form = scroll().flex(1.0).content_insets(safe_area).children(form);
        column().fill().child(form)
    });
    app.tap("Title");
    keyboard(&mut app, KEYBOARD);
    app.settle();
    let edge = 600.0 - KEYBOARD;
    assert_eq!(ends(&app, "Title:"), [edge - 8.0 - 60.0, edge - 8.0 - 40.0]);

    app.press_key(Key::Enter, Modifiers::default());
    app.settle();
    assert_eq!(ends(&app, "Pages")[1], edge - 8.0);
    has_error.set(true);
    app.settle();
    assert_eq!(ends(&app, "What is wrong")[1], edge - 8.0, "it makes room");
    assert_eq!(ends(&app, "Pages")[1], edge - 8.0 - 20.0);
}

#[test]
fn a_field_goes_with_the_keyboard_from_the_moment_it_gets_near() {
    let mut app = Headless::new(300.0, 600.0, 1.0, || {
        let form = [room(300.0), labeled("Title", || false), room(900.0)];
        let form = scroll().flex(1.0).content_insets(safe_area).children(form);
        column().fill().child(form)
    });
    app.tap("Title");
    for step in 0..=100 {
        let height = step as f32 * 3.0;
        keyboard(&mut app, height);
        let end = (600.0 - height - 8.0).min(360.0);
        assert_eq!(
            ends(&app, "Title")[1],
            end,
            "with {height} points of keyboard"
        );
    }
}

#[test]
fn a_field_that_is_shown_later_comes_with_its_label_too() {
    let mut app = Headless::new(300.0, 600.0, 1.0, || {
        let title = show(true, || labeled("Title", || false));
        let form = [room(400.0), title, room(900.0)];
        column().fill().child(scroll().flex(1.0).children(form))
    });
    app.tap("Title");
    keyboard(&mut app, KEYBOARD);
    app.settle();
    assert_eq!(ends(&app, "Title:")[0], 600.0 - KEYBOARD - 8.0 - 60.0);
    assert_eq!(ends(&app, "Title")[1], 600.0 - KEYBOARD - 8.0);
}

#[test]
fn what_is_scrolled_away_by_hand_stays_there_while_the_caret_is_seen() {
    let mut app = Headless::new(300.0, 600.0, 1.0, || {
        let form = [room(300.0), labeled("Title", || false), room(900.0)];
        column().fill().child(scroll().flex(1.0).children(form))
    });
    app.tap("Title");
    keyboard(&mut app, KEYBOARD);
    app.settle();
    app.drag([150.0, 100.0], [150.0, 60.0], 0.3);
    app.settle();
    let by_hand = ends(&app, "Title")[0];
    app.type_text("Dune");
    app.settle();
    assert_eq!(ends(&app, "Title")[0], by_hand);
}

#[test]
fn a_form_that_does_not_fit_over_the_keyboard_shows_the_line_of_the_caret() {
    let mut app = Headless::new(300.0, 600.0, 1.0, || {
        let text_above = text("A long story").height(400.0).shrink(0.0);
        let field = text_input(signal(String::new())).accessibility_label("Answer");
        let page = [
            text_above,
            field.height(40.0),
            row().height(400.0).shrink(0.0),
        ];
        column().fill().child(scroll().flex(1.0).children(page))
    });
    app.tap("Answer");
    keyboard(&mut app, KEYBOARD);
    app.settle();
    let [top, bottom] = ends(&app, "Answer");
    assert!(
        top > 200.0 && bottom <= 600.0 - KEYBOARD,
        "{top} to {bottom}"
    );
}

fn room(height: f32) -> Element {
    row().height(height).shrink(0.0)
}

fn card(name: &str) -> Element {
    let words = text("What it is about").height(100.0);
    let button = text("Save").height(48.0).on_tap(|| {});
    column()
        .shrink(0.0)
        .child(labeled(name, || false))
        .child(words)
        .child(button)
}

// How far up the page goes as the keyboard comes for a touch at this place.
fn moved(at: [f32; 2], label: &str, page: impl IntoIterator<Item = Element> + 'static) -> f32 {
    let mut app = Headless::new(300.0, 600.0, 1.0, move || {
        column().fill().child(scroll().flex(1.0).children(page))
    });
    let before = ends(&app, label)[0];
    app.tap_at(at[0], at[1]);
    keyboard(&mut app, KEYBOARD);
    app.settle();
    before - ends(&app, label)[0]
}

#[test]
fn a_field_in_sight_stays_where_it_is() {
    let touch = [100.0, 240.0];
    let ends_over_the_keyboard = [room(200.0), labeled("Title", || false), room(900.0)];
    assert_eq!(moved(touch, "Title", ends_over_the_keyboard), 0.0);
    let goes_on_under_it = [room(200.0), card("Title"), room(900.0)];
    assert_eq!(moved(touch, "Title", goes_on_under_it), 0.0);
    let is_cut_by_it = [room(245.0), labeled("Title", || false), room(900.0)];
    assert_eq!(moved([100.0, 270.0], "Title", is_cut_by_it), 13.0);
}

#[test]
fn a_covered_field_comes_up_no_further_than_it_has_to() {
    let touch = [100.0, 450.0];
    let least = 400.0 + 60.0 + 8.0 - (600.0 - KEYBOARD);
    assert_eq!(
        moved(touch, "Title", [room(400.0), card("Title"), room(900.0)]),
        least
    );
    let last_of_a_form = [
        labeled("Author", || false),
        room(340.0),
        labeled("Title", || false),
        text("Save").height(48.0).on_tap(|| {}),
        room(900.0),
    ];
    assert_eq!(moved(touch, "Title", last_of_a_form), least);
}

#[test]
fn a_long_text_shows_the_line_that_is_written_in() {
    let story = |lines: usize| {
        let words = signal(vec!["One"; lines].join("\n"));
        text_area(words)
            .line_height(20.0)
            .accessibility_label("Story")
    };
    let page = move |lines| [room(200.0), story(lines), room(900.0)];
    assert_eq!(moved([10.0, 270.0], "Story", page(12)), 0.0, "in sight");
    let covered = 200.0 + 180.0 + 8.0 - (600.0 - KEYBOARD);
    assert_eq!(moved([10.0, 370.0], "Story", page(12)), covered);
    let with_the_last_one = covered + 20.0;
    assert_eq!(moved([10.0, 370.0], "Story", page(10)), with_the_last_one);
    let a_short_one = [room(280.0), story(4), room(900.0)];
    assert_eq!(
        moved([10.0, 290.0], "Story", a_short_one),
        280.0 + 80.0 + 8.0 - 300.0
    );
}
