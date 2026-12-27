use aratu_components::{ButtonKind, button, dialog, multiline_text_field, nav_bar};
use aratu_ui::{Element, Headless, Signal, column, hide_keyboard, row, show, signal};

use crate::Done;
use crate::ink::{bounds, frame, is_white, middle};
use crate::phone::{Phone, SMALL, USUAL, enlarge, open};

fn asked(phone: Phone, is_open: Signal<bool>, done: Done) -> Headless {
    open(phone, move || {
        let question = dialog(is_open, "Delete the note?")
            .message("It cannot be undone.")
            .action("Keep", ButtonKind::Secondary, done.tell("keep"))
            .action("Delete", ButtonKind::Danger, done.tell("delete"));
        column().child(question)
    })
}

#[test]
fn a_double_tap_on_an_action_runs_it_once() {
    let done = Done::new();
    let mut app = asked(USUAL, signal(true), done);
    app.settle();
    let [x, y] = middle(frame(&app, "Delete"));
    app.tap_at(x, y);
    app.advance(0.1);
    app.tap_at(x, y);
    assert_eq!(done.get(), ["delete"]);
}

#[test]
fn a_dialog_that_is_out_of_sight_takes_no_answer() {
    let done = Done::new();
    let mut app = asked(USUAL, signal(true), done);
    app.settle();
    let delete = middle(frame(&app, "Delete"));
    app.tap("Keep");
    app.advance(0.3);
    let is_seen = bounds(&mut app, [100.0, 300.0, 200.0, 200.0], |pixel| {
        pixel[1] < 200
    });
    assert_eq!(is_seen, None, "nothing of it is on the screen anymore");
    app.tap_at(delete[0], delete[1]);
    assert_eq!(done.get(), ["keep"]);
}

#[test]
fn a_double_tap_on_what_opens_a_dialog_does_not_answer_it() {
    let (is_open, done) = (signal(false), Done::new());
    let mut app = open(USUAL, move || {
        let delete = button("Delete note").on_tap(move || is_open.set(true));
        let question = dialog(is_open, "Delete the note?")
            .message("It cannot be undone.")
            .action("Keep", ButtonKind::Secondary, done.tell("keep"))
            .action("Delete", ButtonKind::Danger, done.tell("delete"));
        column()
            .child(row().height(434.0).shrink(0.0))
            .child(delete)
            .child(question)
    });
    app.tap_at(290.0, 455.0);
    app.advance(0.1);
    app.tap_at(290.0, 455.0);
    app.settle();
    assert_eq!((done.get(), is_open.get()), (vec![], true));
}

fn note(is_open: Signal<bool>) -> Element {
    let question = dialog(is_open, "Discard the note?")
        .message("What you wrote will be lost.")
        .action("Keep", ButtonKind::Secondary, || {})
        .action("Discard", ButtonKind::Danger, || {});
    let field = multiline_text_field(signal(String::new())).label("Note");
    column()
        .child(nav_bar("New note").on_back(move || is_open.set(true)))
        .child(column().padding(16.0).child(field))
        .child(question)
}

#[test]
fn the_buttons_of_a_dialog_are_over_the_keyboard() {
    for phone in [SMALL, USUAL] {
        let is_open = signal(false);
        let mut app = open(phone, move || note(is_open));
        app.tap("Note");
        app.type_text("Buy bread");
        app.settle();
        app.tap("Back");
        app.settle();
        let covered = if app.is_keyboard_shown() {
            phone.keyboard
        } else {
            0.0
        };
        let [_, y, _, height] = frame(&app, "Discard");
        let (end, limit) = (y + height, phone.size[1] - covered);
        assert!(end + 16.0 <= limit, "{}: at {end} of {limit}", phone.name);
    }
}

fn asked_while_writing(is_open: Signal<bool>) -> Headless {
    let mut app = open(USUAL, move || note(is_open));
    app.tap("Note");
    app.type_text("Buy bread");
    app.settle();
    assert!(app.is_keyboard_shown());
    app
}

#[test]
fn a_dialog_gives_the_keyboard_back_to_who_goes_on_writing() {
    let is_open = signal(false);
    let mut app = asked_while_writing(is_open);
    app.tap("Back");
    app.settle();
    assert!(!app.is_keyboard_shown());
    app.tap("Keep");
    app.advance(0.05);
    assert!(app.is_keyboard_shown(), "it comes as the dialog leaves");
    app.type_text(" and milk");
    app.settle();
    let field = app.find("Note").expect("the field");
    assert_eq!(field.value, "Buy bread and milk");
}

#[test]
fn a_keyboard_that_was_put_away_stays_away_after_a_dialog() {
    let is_open = signal(false);
    let mut app = asked_while_writing(is_open);
    hide_keyboard();
    app.settle();
    app.tap("Back");
    app.settle();
    app.tap("Keep");
    app.settle();
    assert!(!app.is_keyboard_shown());
}

#[test]
fn no_keyboard_comes_for_a_field_that_leaves_with_the_answer() {
    let (is_open, is_there) = (signal(false), signal(true));
    let mut app = open(USUAL, move || {
        let question = dialog(is_open, "Discard the note?");
        let discard = move || is_there.set(false);
        let question = question.action("Discard", ButtonKind::Danger, discard);
        let field = || multiline_text_field(signal(String::new())).label("Note");
        let field = show(is_there, move || column().child(field()));
        let bar = nav_bar("New note").on_back(move || is_open.set(true));
        column().child(bar).child(field).child(question)
    });
    app.tap("Note");
    app.settle();
    app.tap("Back");
    app.settle();
    app.tap("Discard");
    app.settle();
    assert_eq!((app.is_keyboard_shown(), app.read().len()), (false, 2));
}

#[test]
fn a_message_of_three_sentences_leaves_the_buttons_on_the_screen() {
    let mut app = open(SMALL, || {
        let question = dialog(signal(true), "Delete your account?")
            .message(
                "Your notes, your photos and the people you share them with are deleted from all \
                 of your devices. Nobody can bring them back. It takes effect at once, and you \
                 are signed out everywhere.",
            )
            .action("Keep", ButtonKind::Secondary, || {})
            .action("Delete", ButtonKind::Danger, || {});
        column().child(question)
    });
    enlarge(&mut app, 2.0);
    app.settle();
    let [_, y, _, height] = app
        .find("Keep")
        .map_or([0.0, f32::MAX, 0.0, 0.0], |keep| keep.frame);
    let end = y + height;
    assert!(
        end <= SMALL.size[1],
        "it ends at {end} of {}",
        SMALL.size[1]
    );
}

#[test]
fn two_words_fit_in_a_button_of_a_dialog() {
    let mut app = open(SMALL, || {
        let question = dialog(signal(true), "Discard your changes?")
            .action("Keep editing", ButtonKind::Secondary, || {})
            .action("Discard changes", ButtonKind::Danger, || {});
        column().child(question)
    });
    enlarge(&mut app, 2.0);
    app.settle();
    let [x, y, width, height] = frame(&app, "Discard changes");
    let letters = bounds(
        &mut app,
        [x + 1.0, y + 14.0, width - 2.0, height - 28.0],
        is_white,
    );
    let [left, _, wide, _] = letters.expect("the letters");
    let sides = [left - x, x + width - left - wide];
    assert!(
        sides.iter().all(|side| *side >= 6.0),
        "room at the sides: {sides:?}"
    );
}
