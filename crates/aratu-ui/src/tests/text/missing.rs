//! Texts that are not there.

use crate::{Element, Headless, column, signal, text};

fn below(app: &Headless) -> f32 {
    app.find("Below").expect("the text below").frame[1]
}

fn screen(between: Element) -> Element {
    let above = text("Above").height(20.0);
    let below = text("Below").height(20.0);
    column()
        .fill()
        .gap(10.0)
        .child(above)
        .child(between.height(20.0))
        .child(below)
}

#[test]
fn a_text_that_is_none_takes_no_room() {
    let mut app = Headless::new(300.0, 300.0, 1.0, || screen(text(None::<&str>)));
    assert_eq!((app.read().len(), below(&app)), (2, 30.0));
    app = Headless::new(300.0, 300.0, 1.0, || screen(text(Some("Between"))));
    assert_eq!((app.read().len(), below(&app)), (3, 60.0));
}

#[test]
fn a_text_takes_room_only_while_there_is_one() {
    let note = signal(None::<String>);
    let mut app = Headless::new(300.0, 300.0, 1.0, move || screen(text(note)));
    assert_eq!((app.read().len(), below(&app)), (2, 30.0));
    note.set(Some("A note".to_owned()));
    app.settle();
    assert_eq!(
        (app.read(), below(&app)),
        (words(["Above", "A note", "Below"]), 60.0)
    );
    note.set(Some(String::new()));
    app.settle();
    assert_eq!(below(&app), 60.0, "an empty text is one");
    note.set(None);
    app.settle();
    assert_eq!((app.read(), below(&app)), (words(["Above", "Below"]), 30.0));
}

#[test]
fn what_hides_an_element_adds_up() {
    let (note, is_folded) = (signal(None::<String>), signal(false));
    let between = move || text(move || note.get()).hidden(is_folded).hidden(false);
    let mut app = Headless::new(300.0, 300.0, 1.0, move || screen(between()));
    let mut below_with = |note_now: Option<&str>, folded: bool| {
        note.set(note_now.map(str::to_owned));
        is_folded.set(folded);
        app.settle();
        below(&app)
    };
    assert_eq!(below_with(Some("A note"), false), 60.0);
    assert_eq!(below_with(Some("A note"), true), 30.0);
    assert_eq!(below_with(None, true), 30.0);
    assert_eq!(below_with(None, false), 30.0);
    assert_eq!(below_with(Some("Another"), false), 60.0);
}

fn words<const COUNT: usize>(shown: [&str; COUNT]) -> Vec<String> {
    shown.map(str::to_owned).to_vec()
}
