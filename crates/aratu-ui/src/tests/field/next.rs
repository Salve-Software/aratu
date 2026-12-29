use std::cell::RefCell;
use std::rc::Rc;

use aratu_shell::{Key, Modifiers, ReturnKey};

use crate::host::text_input;
use crate::{
    Access, Element, Headless, Stack, column, list, on_cleanup, overlay, show, signal, stack, text,
    text_area, text_input,
};

const ENTER: Key = Key::Enter;
const SHIFT: Modifiers = Modifiers {
    shift: true,
    alt: false,
    command: false,
};

fn field(name: &'static str) -> Element {
    text_input(signal(name.to_owned())).height(40.0)
}

fn open(root: impl FnOnce() -> Element) -> Headless {
    Headless::new(300.0, 600.0, 1.0, root)
}

fn focused() -> Option<String> {
    Some(text_input::text_input()?.state.text)
}

fn return_key() -> ReturnKey {
    text_input::text_input()
        .expect("a focused field")
        .return_key
}

fn press(app: &mut Headless, key: Key) -> Option<String> {
    app.press_key(key, Modifiers::default());
    focused()
}

#[test]
fn enter_goes_on_to_the_next_field_and_ends_the_last_one() {
    let mut app = open(|| {
        let written = text_input(signal("read".into())).height(40.0).read_only();
        let both = column().child(field("title")).child(written);
        column().fill().child(both).child(field("author"))
    });
    app.tap_at(100.0, 20.0);
    assert_eq!(
        (focused(), return_key()),
        (Some("title".into()), ReturnKey::Next)
    );
    assert_eq!(
        press(&mut app, ENTER),
        Some("author".into()),
        "one can write there"
    );
    assert_eq!(return_key(), ReturnKey::Done);
    assert!(app.is_keyboard_shown());
    assert_eq!(press(&mut app, ENTER), None);
    assert!(!app.is_keyboard_shown());
}

#[test]
fn a_field_that_does_something_on_enter_stays() {
    let sent = signal(Vec::new());
    let mut app = open(move || {
        let send = move |text: &str| sent.update(|sent| sent.push(text.to_owned()));
        let message = field("message").on_submit(send);
        let search = field("search").return_key(ReturnKey::Search);
        let note = text_area(signal("note".into())).height(40.0);
        column().fill().child(message).child(search).child(note)
    });
    app.tap_at(100.0, 20.0);
    assert_eq!(return_key(), ReturnKey::Return);
    assert_eq!(press(&mut app, ENTER), Some("message".into()));
    assert_eq!(sent.get(), ["message"]);

    app.tap_at(100.0, 60.0);
    assert_eq!(return_key(), ReturnKey::Search);
    assert_eq!(press(&mut app, ENTER), Some("note".into()));
    assert_eq!(return_key(), ReturnKey::Return);
    assert_eq!(
        press(&mut app, ENTER),
        Some("note\n".into()),
        "it has lines"
    );
}

#[test]
fn tab_goes_around_and_selects_what_is_there() {
    let mut app = open(|| {
        let names = ["one", "two", "three"];
        column().fill().children(names.map(field))
    });
    assert_eq!(press(&mut app, Key::Tab), Some("one".into()));
    assert_eq!(app.selected(), Some("one".into()));
    assert_eq!(press(&mut app, Key::Tab), Some("two".into()));
    for expected in ["one", "three", "two"] {
        app.press_key(Key::Tab, SHIFT);
        assert_eq!(focused(), Some(expected.into()));
    }
    app.type_text("2");
    assert_eq!(focused(), Some("2".into()));
}

#[test]
fn a_field_out_of_reach_is_passed_over() {
    let (is_open, screens) = (signal(false), Stack::new(0));
    let mut app = open(move || {
        let form = move |depth: u32| {
            let below = depth == 0;
            let names = if below {
                ["below", "last below"]
            } else {
                ["first", "last"]
            };
            column().fill().children(names.map(field))
        };
        let dialog = move || column().fill().accessibility_modal().child(field("dialog"));
        let over = overlay(move || is_open.get(), dialog);
        column().fill().child(stack(screens, form)).child(over)
    });
    screens.push(1);
    app.settle();
    app.tap_at(100.0, 20.0);
    assert_eq!(focused(), Some("first".into()));
    assert_eq!(press(&mut app, ENTER), Some("last".into()));
    assert_eq!(
        press(&mut app, Key::Tab),
        Some("first".into()),
        "not of the one below"
    );

    is_open.set(true);
    app.settle();
    assert_eq!(press(&mut app, Key::Tab), Some("dialog".into()));
    assert_eq!(press(&mut app, Key::Tab), Some("dialog".into()));
}

#[test]
fn a_disabled_field_is_passed_over() {
    let is_off = signal(true);
    let mut app = open(move || {
        let city = field("city").accessibility_disabled(is_off);
        let group = column().accessibility_disabled(is_off);
        let form = column().fill().child(field("name")).child(city);
        form.child(group.child(field("code"))).child(field("phone"))
    });
    app.tap_at(100.0, 20.0);
    assert_eq!(press(&mut app, ENTER), Some("phone".into()));
    assert_eq!(press(&mut app, Key::Tab), Some("name".into()));
    is_off.set(false);
    assert_eq!(press(&mut app, ENTER), Some("city".into()));
    assert_eq!(press(&mut app, ENTER), Some("code".into()));
}

#[test]
fn a_field_that_is_not_shown_is_passed_over() {
    let (is_short, is_asked_again) = (signal(true), signal(false));
    let mut app = open(move || {
        let again = column().hidden(move || !is_asked_again.get());
        let form = column().fill().child(field("name"));
        let form = form.child(field("street").hidden(is_short));
        form.child(again.child(field("again")))
            .child(field("phone"))
    });
    app.tap_at(100.0, 20.0);
    assert_eq!(press(&mut app, ENTER), Some("phone".into()));
    is_short.set(false);
    is_asked_again.set(true);
    app.settle();
    app.press_key(Key::Tab, Modifiers::default());
    assert_eq!(press(&mut app, ENTER), Some("street".into()));
    assert_eq!(press(&mut app, ENTER), Some("again".into()));
}

#[test]
fn the_return_key_leads_on_as_the_next_field_is_shown() {
    let is_short = signal(true);
    let mut app = open(move || {
        let form = column().fill().child(field("name"));
        form.child(field("street").hidden(is_short))
    });
    app.tap_at(100.0, 20.0);
    assert_eq!(return_key(), ReturnKey::Done);
    is_short.set(false);
    app.settle();
    assert_eq!(return_key(), ReturnKey::Next);
}

#[test]
fn the_fields_of_a_list_come_in_the_order_of_its_rows() {
    let position = signal(0.0);
    let mut app = open(move || {
        let row = |_| field("row");
        let rows = list(100, 40.0, row).height(200.0).position(position);
        column().fill().child(rows)
    });
    for to in [400.0, 360.0] {
        position.set(to);
        app.settle();
    }
    let focused_row = |app: &Headless| {
        let is_focused = |one: &Access| one.field.as_ref()?.selection;
        let mut read = app.elements().into_iter();
        read.find(|one| is_focused(one).is_some())?.index
    };
    app.tap_at(100.0, 20.0);
    assert_eq!(focused_row(&app), Some(9));
    app.press_key(ENTER, Modifiers::default());
    assert_eq!(focused_row(&app), Some(10));
}

#[test]
fn the_return_key_follows_the_fields_that_come_and_go() {
    let has_more = signal(false);
    let mut app = open(move || {
        let more = show(move || has_more.get(), || field("more"));
        column().fill().child(field("title")).child(more)
    });
    app.tap_at(100.0, 20.0);
    assert_eq!(return_key(), ReturnKey::Done);
    has_more.set(true);
    app.settle();
    assert_eq!(return_key(), ReturnKey::Next);
    has_more.set(false);
    app.settle();
    assert_eq!(return_key(), ReturnKey::Done);
}

#[test]
fn the_return_key_passes_over_a_field_that_is_turned_off() {
    let is_off = signal(false);
    let mut app = open(move || {
        let author = field("author").disabled(is_off);
        column().fill().child(field("title")).child(author)
    });
    app.tap_at(100.0, 20.0);
    for (turned_off, key) in [(true, ReturnKey::Done), (false, ReturnKey::Next)] {
        is_off.set(turned_off);
        app.settle();
        assert_eq!(return_key(), key);
    }
}

#[test]
fn a_field_tells_its_text_when_it_is_left() {
    let told = Rc::new(RefCell::new(Vec::new()));
    let (is_shown, title, author) = (signal(true), signal("Dune".to_owned()), signal(false));
    let tell = {
        let told = Rc::clone(&told);
        move |name: &'static str| {
            let told = Rc::clone(&told);
            move |text: &str| told.borrow_mut().push(format!("{name}: {text}"))
        }
    };
    let mut app = open(move || {
        let title = text_input(title).height(40.0).on_blur(tell("title"));
        let author = field("Frank").focused(author).on_blur(tell("author"));
        let page = field("12").on_blur(tell("page"));
        let page = show(move || is_shown.get(), {
            let page = RefCell::new(Some(page));
            move || page.take().expect("it is shown once")
        });
        column().fill().child(title).child(author).child(page)
    });
    let take = || std::mem::take(&mut *told.borrow_mut());

    app.tap_at(100.0, 20.0);
    app.type_text(" 2");
    assert_eq!(take(), [""; 0], "it is still written in");
    author.set(true);
    app.settle();
    assert_eq!(take(), ["title: Dune 2"]);
    app.tap_at(100.0, 100.0);
    assert_eq!(take(), ["author: Frank"]);
    is_shown.set(false);
    app.settle();
    assert_eq!(take(), ["page: 12"], "the field is gone");

    app.tap_at(100.0, 20.0);
    app.tap_at(100.0, 400.0);
    assert_eq!(take(), ["title: Dune 2"]);
}

#[test]
fn what_a_field_changes_as_it_is_left_is_shown_at_once() {
    let (text_now, shown) = (signal("7 ".to_owned()), signal(String::new()));
    let mut app = open(move || {
        let field = text_input(text_now).height(40.0);
        let keep = move |text: &str| shown.set(text.trim().to_owned());
        let told = text(move || format!("Page {}", shown.get()));
        column().fill().child(field.on_blur(keep)).child(told)
    });
    app.tap_at(100.0, 20.0);
    app.press_key(ENTER, Modifiers::default());
    assert!(app.find("Page 7").is_some());
}

#[test]
fn a_screen_that_closes_ends_its_field_first() {
    let kept = signal(None);
    let screens = Stack::new(false);
    let mut app = open(move || {
        let screen = move |is_form: bool| {
            let draft = signal("draft".to_owned());
            on_cleanup(move || assert!(!is_form || kept.get_untracked().is_some()));
            let keep = move |text: &str| kept.set(Some(text.to_owned()));
            let field = text_input(draft).height(40.0).on_blur(keep);
            column().fill().children(is_form.then_some(field))
        };
        stack(screens, screen)
    });
    screens.push(true);
    app.settle();
    app.tap_at(100.0, 20.0);
    app.go_back();
    assert_eq!(kept.get(), Some("draft".into()));
    app.settle();
}
