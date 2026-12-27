use aratu_components::{search_field, text_field, theme};
use aratu_ui::{
    Appearance, Headless, Key, Modifiers, Role, Signal, column, safe_area, signal, text,
};

use crate::ink::{bounds, contrast, frame};
use crate::phone::{Phone, SMALL, USUAL, enlarge, open};

fn app(phone: Phone, words: Signal<String>) -> Headless {
    open(phone, move || {
        let field = search_field(words).placeholder("Search books");
        let below = text_field(signal(String::new())).label("Name");
        column()
            .padding_edges(safe_area)
            .child(field)
            .child(below)
            .child(text("Emma"))
    })
}

#[test]
fn a_search_is_written_and_cleared() {
    let words = signal(String::new());
    let mut app = app(USUAL, words);
    let field = app.find("Search books").expect("the field");
    assert_eq!((field.role, field.frame[3]), (Role::TextField, 44.0));
    assert!(
        app.find("Clear text").is_none(),
        "there is nothing to clear"
    );
    app.tap("Search books");
    app.type_text("emma");
    app.settle();
    let clear = app.find("Clear text").expect("the button");
    let [_, _, width, height] = clear.frame;
    assert_eq!(clear.role, Role::Button);
    assert!(width >= 44.0 && height >= 44.0, "{width}, {height}");
    app.tap("Clear text");
    app.settle();
    assert_eq!(&*words.get(), "");
    assert!(app.find("Clear text").is_none());
    app.type_text("dune");
    assert_eq!(&*words.get(), "dune", "it is still written in");
}

#[test]
fn a_search_that_was_left_is_written_in_again_once_it_is_cleared() {
    let words = signal("emma".to_owned());
    let mut app = app(USUAL, words);
    assert!(!app.is_keyboard_shown());
    app.tap("Clear text");
    app.settle();
    assert!(app.is_keyboard_shown() && words.with(String::is_empty));
}

#[test]
fn the_return_key_searches_and_puts_the_keyboard_away() {
    let (words, asked) = (signal(String::new()), signal(Vec::new()));
    let mut app = open(USUAL, move || {
        let ask = move |words: &str| asked.update(|asked| asked.push(words.to_owned()));
        let next = text_field(signal(String::new())).label("Name");
        let page = column().padding_edges(safe_area);
        page.child(search_field(words).on_submit(ask)).child(next)
    });
    app.tap("Search");
    app.type_text("emma");
    app.press_key(Key::Enter, Modifiers::default());
    app.settle();
    assert_eq!(asked.get(), ["emma"]);
    assert!(
        !app.is_keyboard_shown(),
        "it does not go on to the next field"
    );
    app.tap("Search");
    app.press_key(Key::Enter, Modifiers::default());
    assert_eq!(asked.get().len(), 2);
}

#[test]
fn a_tap_on_the_magnifier_starts_to_write() {
    let words = signal(String::new());
    let mut app = app(USUAL, words);
    let [x, y, _, height] = frame(&app, "Search books");
    app.tap_at(x + 20.0, y + height / 2.0);
    app.type_text("a");
    assert_eq!(&*words.get(), "a");
}

#[test]
fn the_words_of_a_search_keep_away_from_what_is_beside_them() {
    for (phone, scale) in [(USUAL, 1.0), (SMALL, 2.0)] {
        let words = signal("a very long title of a book with many words".to_owned());
        let mut app = app(phone, words);
        enlarge(&mut app, scale);
        app.settle();
        let [x, y, width, height] = frame(&app, "Search books");
        let muted = theme::muted_text().0;
        let left = [x, y, 40.0 * scale, height];
        let glass = bounds(&mut app, left, |pixel| pixel == muted).expect("the magnifier");
        let ink = theme::text().0;
        let letters = bounds(&mut app, [x, y, width, height], |pixel| pixel == ink);
        let letters = letters.expect("the words");
        assert!(letters[0] >= glass[0] + glass[2] + 2.0, "at {scale}");
        let clear = frame(&app, "Clear text");
        let circle = bounds(&mut app, clear, |pixel| pixel == muted).expect("the button");
        let end = letters[0] + letters[2];
        assert!(end <= circle[0] - 4.0, "{end} beside {circle:?} at {scale}");
        assert!(
            circle[0] + circle[2] <= x + width - 8.0,
            "{circle:?} at {scale}"
        );
    }
}

#[test]
fn a_disabled_search_cannot_be_cleared() {
    let (words, is_off) = (signal("emma".to_owned()), signal(true));
    let mut app = open(USUAL, move || {
        let field = search_field(words).disabled(is_off);
        column().padding_edges(safe_area).child(field)
    });
    assert_eq!(app.read(), ["Search"]);
    is_off.set(false);
    app.settle();
    assert_eq!(app.read(), ["Search", "Clear text"]);
}

#[test]
fn a_search_can_be_read_in_light_and_dark() {
    let mut app = app(USUAL, signal("emma".to_owned()));
    for appearance in [Appearance::Light, Appearance::Dark] {
        app.set_appearance(appearance);
        let [x, y, width, height] = frame(&app, "Search books");
        for part in [
            [x + 4.0, y + 4.0, 34.0, height - 8.0],
            [x + 40.0, y + 4.0, width - 90.0, height - 8.0],
            frame(&app, "Clear text"),
        ] {
            let contrast = contrast(&mut app, part);
            assert!(contrast >= 4.5, "{part:?}: {contrast} in {appearance:?}");
        }
    }
}
