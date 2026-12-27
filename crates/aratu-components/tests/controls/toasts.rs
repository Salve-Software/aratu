use std::time::Duration;

use aratu_components::{Toast, button, tab_view, theme, toast};
use aratu_ui::{
    Appearance, Element, Headless, Icon, Role, Signal, column, safe_area, signal, text,
};

use crate::Done;
use crate::ink::{bounds, contrast, frame, middle};
use crate::phone::{Phone, SMALL, USUAL, enlarge, open};

type Message = Signal<Option<Toast>>;

fn app(phone: Phone, message: Message) -> Headless {
    open(phone, move || {
        let page = column().padding_edges(safe_area).child(text("Notes"));
        page.child(toast(message))
    })
}

fn deleted(done: Done) -> Toast {
    Toast::new("Note deleted").action("Undo", done.tell("undone"))
}

#[test]
fn an_action_runs_once_and_closes_the_toast() {
    let (message, done) = (signal(None), Done::new());
    let mut app = app(USUAL, message);
    message.set(Some(deleted(done)));
    app.settle();
    assert_eq!(app.read(), ["Notes", "Note deleted", "Undo"]);
    assert_eq!(app.find("Undo").map(|undo| undo.role), Some(Role::Button));
    let [x, y] = middle(frame(&app, "Undo"));
    app.tap_at(x, y);
    app.advance(0.05);
    app.tap_at(x, y);
    app.settle();
    assert_eq!(done.get(), ["undone"]);
    assert_eq!(
        (app.read(), message.get().is_none()),
        (vec!["Notes".into()], true)
    );
}

// In whole seconds.
fn time_of(app: &mut Headless, message: Message, toast: Toast) -> u32 {
    message.set(Some(toast));
    let mut tenths = 0;
    while message.with_untracked(Option::is_some) {
        app.advance(0.1);
        tenths += 1;
    }
    (tenths + 5) / 10
}

#[test]
fn a_toast_with_an_action_stays_for_six_seconds_and_another_as_long_as_it_is_told() {
    let (message, done) = (signal(None), Done::new());
    let mut app = app(USUAL, message);
    let mut lasts = |toast| time_of(&mut app, message, toast);
    assert_eq!(lasts(Toast::new("Saved")), 3);
    assert_eq!(lasts(deleted(done)), 6);
    let long = deleted(done).duration(Duration::from_secs(10));
    assert_eq!(lasts(long), 10);
    assert!(done.get().is_empty());
}

#[test]
fn a_toast_waits_for_who_gets_to_its_button_by_a_screen_reader() {
    let (message, done) = (signal(None), Done::new());
    let mut app = app(USUAL, message);
    app.set_screen_reader(true);
    let mut lasts = |toast| time_of(&mut app, message, toast);
    let told = |seconds| deleted(done).duration(Duration::from_secs(seconds));
    assert_eq!(lasts(Toast::new("Saved")), 3, "it is only heard");
    assert_eq!([lasts(deleted(done)), lasts(told(4))], [60, 60]);
    assert_eq!(lasts(told(90)), 90);
    message.set(Some(deleted(done)));
    app.advance(40.0);
    app.tap("Undo");
    assert_eq!(
        (done.get(), message.get().is_none()),
        (vec!["undone"], true)
    );
}

#[test]
fn a_new_toast_comes_up_in_the_place_of_the_last() {
    let (message, done) = (signal(None), Done::new());
    let mut app = app(USUAL, message);
    message.set(Some(deleted(done)));
    app.settle();
    let at_rest = frame(&app, "Undo");
    message.set(Some(
        Toast::new("Note deleted").action("Undo", done.tell("the second")),
    ));
    app.advance(0.03);
    assert_eq!(app.read().len(), 3, "one of them can be used");
    assert!(frame(&app, "Undo")[1] > at_rest[1] + 5.0, "it comes up");
    app.settle();
    assert_eq!(frame(&app, "Undo"), at_rest);
    app.tap("Undo");
    assert_eq!(done.get(), ["the second"]);
}

#[test]
fn a_toast_does_not_leave_under_the_finger() {
    let (message, done) = (signal(None), Done::new());
    let mut app = app(USUAL, message);
    message.set(Some(deleted(done)));
    app.advance(5.9);
    app.press(middle(frame(&app, "Undo")));
    app.advance(1.0);
    app.lift();
    app.settle();
    assert_eq!(done.get(), ["undone"]);

    message.set(Some(Toast::new("Saved")));
    app.advance(3.5);
    assert!(
        message.with(Option::is_none),
        "the next one leaves by itself"
    );
}

#[test]
fn a_drag_down_puts_a_toast_away() {
    let (message, done) = (signal(None), Done::new());
    let mut app = app(USUAL, message);
    message.set(Some(deleted(done)));
    app.settle();
    let at_rest = frame(&app, "Note deleted");
    let [x, y] = middle(at_rest);
    app.drag([x, y], [x, y - 60.0], 0.3);
    app.drag([x, y], [x, y + 20.0], 0.5);
    app.settle();
    assert_eq!(frame(&app, "Note deleted"), at_rest, "it was not far");
    app.drag([x, y], [x, y + 60.0], 0.3);
    app.settle();
    assert!(message.with(Option::is_none) && done.get().is_empty());
}

#[test]
fn a_toast_that_an_action_asks_for_is_shown() {
    let message = signal(None);
    let mut app = app(USUAL, message);
    let restore = move || message.set(Some(Toast::new("Restored")));
    message.set(Some(Toast::new("Deleted").action("Undo", restore)));
    app.settle();
    app.tap("Undo");
    app.settle();
    assert_eq!(app.read(), ["Notes", "Restored"]);
}

#[test]
fn the_words_of_a_toast_leave_room_for_its_action() {
    let long = "The conversation with Ana was moved to the archive";
    for (phone, scale) in [(USUAL, 1.0), (SMALL, 1.0), (SMALL, 2.0)] {
        let (message, done) = (signal(None), Done::new());
        let mut app = app(phone, message);
        enlarge(&mut app, scale);
        for label in ["Undo", "Show the archive"] {
            message.set(Some(Toast::new(long).action(label, done.tell("done"))));
            app.settle();
            let [x, y, width, height] = frame(&app, label);
            let words = frame(&app, long);
            assert!(
                width >= 44.0 && height >= 44.0,
                "{label}: {width}, {height}"
            );
            assert!(words[0] >= 20.0 && x + width <= phone.size[0] - 20.0);
            let is_beside = words[0] + words[2] <= x;
            let is_below = words[1] + words[3] <= y;
            assert!(is_beside || is_below, "{label} in {phone:?} at {scale}");
            assert!(words[2] >= 100.0, "{} points for the words", words[2]);
            let ground = theme::text().0;
            let window = [0.0, 0.0, phone.size[0], phone.size[1]];
            let bubble = bounds(&mut app, window, |pixel| pixel == ground).expect("the toast");
            assert!(words[0] >= bubble[0] + 12.0, "{words:?} in {bubble:?}");
            let end = (x + width).max(words[0] + words[2]);
            assert!(end <= bubble[0] + bubble[2] - 4.0, "{end} in {bubble:?}");
            app.tap(label);
        }
        assert_eq!(done.get(), ["done", "done"]);
    }
}

#[test]
fn the_action_of_a_toast_can_be_read_in_light_and_dark() {
    let message = signal(None);
    let mut app = app(USUAL, message);
    message.set(Some(deleted(Done::new())));
    app.settle();
    for appearance in [Appearance::Light, Appearance::Dark] {
        app.set_appearance(appearance);
        for label in ["Undo", "Note deleted"] {
            let place = frame(&app, label);
            let contrast = contrast(&mut app, place);
            assert!(contrast >= 4.5, "{label}: {contrast} in {appearance:?}");
        }
    }
}

#[test]
fn a_toast_is_over_the_tabs_and_what_is_beside_it_can_be_tapped() {
    let (message, done) = (signal(None), Done::new());
    let mut app = open(USUAL, move || {
        let page = move || {
            let add = button("Add").on_tap(done.tell("added"));
            let page = column().padding_edges(safe_area);
            page.child(column().flex(1.0))
                .child(add)
                .child(toast(message))
        };
        let square = Icon::new("");
        let view = tab_view(signal(0)).tab(square, "Notes", page);
        Element::from(view.tab(square, "Settings", || column()))
    });
    message.set(Some(Toast::new("Saved")));
    app.settle();
    let [_, y, _, height] = frame(&app, "Saved");
    assert!(y + height <= frame(&app, "Settings")[1]);
    let [_, y, _, height] = frame(&app, "Add");
    app.tap_at(12.0, y + height / 2.0);
    assert_eq!(done.get(), ["added"]);
}

#[test]
fn a_toast_is_said_with_what_it_offers() {
    let (message, done) = (signal(None), Done::new());
    let mut app = app(USUAL, message);
    message.set(Some(Toast::new("Saved")));
    message.set(Some(deleted(done)));
    assert_eq!(app.announced(), ["Saved", "Note deleted, Undo"]);
    app.advance(10.0);
    assert!(app.announced().is_empty(), "it leaves in silence");
}
