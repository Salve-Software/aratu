use crate::{Element, Headless, Inspected, column, inspect_screen, row, signal, text_input};

const HINT: &str = "Search by name or author";

fn named(app: &Headless, words: &str) -> Inspected {
    let mut all = inspect_screen(app.scene()).into_iter();
    all.find(|found| found.text == words)
        .unwrap_or_else(|| panic!("no {words:?}"))
}

fn part_shown<'a>(app: &Headless, words: &'a str) -> &'a str {
    &words[..named(app, words).cut_at.unwrap_or(words.len())]
}

#[test]
fn a_hint_with_no_room_ends_with_an_ellipsis() {
    let value = signal(String::new());
    let field = move || text_input(value).placeholder(HINT).width(100.0);
    let mut app = Headless::new(200.0, 100.0, 2.0, move || column().child(field()));
    let shown = part_shown(&app, HINT);
    assert!((4..HINT.len()).contains(&shown.len()), "{shown:?}");
    let before = named(&app, HINT).frame;
    app.drag([80.0, 10.0], [20.0, 10.0], 0.2);
    assert_eq!(
        named(&app, HINT).frame,
        before,
        "there is nothing to scroll to"
    );
}

#[test]
fn what_is_written_over_a_hint_goes_on_out_of_sight() {
    let value = signal(String::new());
    let field = move || text_input(value).placeholder(HINT).width(100.0);
    let mut app = Headless::new(200.0, 100.0, 2.0, move || column().child(field()));
    let written = "The Old Man and the Sea";
    for _ in 0..2 {
        value.set(written.to_owned());
        app.settle();
        assert_eq!(part_shown(&app, written), written);
        assert!(named(&app, written).frame.w > 100.0);
        value.set(String::new());
        app.settle();
        assert_ne!(part_shown(&app, HINT), HINT);
    }
    value.set(HINT.to_owned());
    app.settle();
    assert_eq!(part_shown(&app, HINT), HINT, "the same words, but written");
}

#[test]
fn a_field_as_wide_as_its_hint_shows_all_of_it() {
    let hints = [
        "Name", "Email", "Search", "A boat", HINT, "0", "Wi", "fffi", "Área",
    ];
    for scale in [1.0, 1.5, 2.0, 2.625, 3.0] {
        for size in [11.0, 14.5, 16.0, 17.0, 33.3] {
            let field = move |hint: &&str| -> Element {
                let field = text_input(signal(String::new())).placeholder(*hint);
                row().child(field.font_size(size))
            };
            let fields = move || column().children(hints.iter().map(field));
            let app = Headless::new(2_000.0, 1_000.0, scale, fields);
            for hint in hints {
                assert_eq!(part_shown(&app, hint), hint, "{size} points at {scale}");
            }
        }
    }
}
