//! A field for a number, as somebody writes in it.

use aratu_components::{button, form, number_field, text_field};
use aratu_ui::{Element, Headless, Key, Locale, Modifiers, Signal, binding, column, signal};

use crate::Done;
use crate::phone::{USUAL, open};

const TO_200: &str = "Enter a number from 10 to 200";

fn screen(field: impl FnOnce() -> Element + 'static) -> Headless {
    open(USUAL, move || {
        let other = text_field(signal(String::new())).label("Other");
        column().padding(80.0).gap(16.0).child(field()).child(other)
    })
}

fn weight(value: Signal<i32>) -> Headless {
    screen(move || number_field(value, 10..=200).label("Weight").into())
}

fn has(app: &Headless, words: &str) -> bool {
    app.read().iter().any(|line| line == words)
}

fn shown(app: &Headless, label: &str) -> String {
    app.find(label).expect("the field").value
}

fn erase(app: &mut Headless, letters: usize) {
    for _ in 0..letters {
        app.press_key(Key::Backspace, Modifiers::default());
    }
}

// What the signal has, what the field shows, and whether it tells that this is wrong.
fn typed(app: &mut Headless, value: Signal<i32>, text: &str) -> (i32, String, bool) {
    app.type_text(text);
    (value.get(), shown(app, "Weight"), has(app, TO_200))
}

#[test]
fn a_number_counts_as_it_is_typed_and_the_one_from_before_while_it_is_none() {
    let value = signal(80);
    let mut app = weight(value);
    assert_eq!(shown(&app, "Weight"), "80");
    app.tap("Weight");
    erase(&mut app, 2);
    assert_eq!(
        (value.get(), has(&app, TO_200)),
        (80, false),
        "it is empty for a moment"
    );
    assert_eq!(
        typed(&mut app, value, "1"),
        (80, "1".into(), false),
        "on the way"
    );
    assert_eq!(typed(&mut app, value, "2"), (12, "12".into(), false));
    assert_eq!(typed(&mut app, value, "0"), (120, "120".into(), false));
    assert_eq!(
        typed(&mut app, value, "0"),
        (80, "1200".into(), true),
        "more digits do not help"
    );
    erase(&mut app, 1);
    assert_eq!((value.get(), has(&app, TO_200)), (120, false));
}

#[test]
fn a_number_on_its_way_is_told_once_the_field_is_left() {
    let value = signal(80);
    let mut app = weight(value);
    app.tap("Weight");
    erase(&mut app, 2);
    app.type_text("5");
    app.tap("Other");
    app.settle();
    assert_eq!((value.get(), shown(&app, "Weight")), (80, "5".into()));
    assert!(has(&app, TO_200), "{:?}", app.read());

    app.tap("Weight");
    app.type_text("5");
    app.settle();
    assert_eq!((value.get(), has(&app, TO_200)), (55, false));
    erase(&mut app, 2);
    app.type_text("6");
    assert!(!has(&app, TO_200), "another number is on its way");
}

#[test]
fn a_field_that_is_left_shows_the_number_that_counts() {
    let (value, sold) = (signal(80), signal(None));
    let mut app = screen(move || {
        let sold = number_field(sold, 0..).label("Sold");
        let weight = number_field(value, 10..=200).label("Weight");
        column().child(weight).child(sold)
    });
    app.tap("Weight");
    erase(&mut app, 2);
    app.tap("Sold");
    assert_eq!(
        (value.get(), shown(&app, "Weight")),
        (80, "80".into()),
        "it was left empty"
    );
    app.type_text("007");
    assert_eq!((sold.get(), shown(&app, "Sold")), (Some(7), "007".into()));
    app.tap("Weight");
    assert_eq!(shown(&app, "Sold"), "7");
    app.tap("Sold");
    erase(&mut app, 1);
    app.tap("Weight");
    assert_eq!((sold.get(), shown(&app, "Sold")), (None, String::new()));
    assert!(
        !app.read().iter().any(|line| line.contains("Enter")),
        "none is right too"
    );
}

#[test]
fn what_changes_elsewhere_is_shown_also_in_the_middle_of_writing() {
    let book = signal((120_u32, false));
    let mut app = screen(move || {
        let page = binding(
            move || if book.get().1 { 300 } else { book.get().0 },
            move |page| book.update(|book| book.0 = page),
        );
        number_field(page, 0..=300).label("Page").into()
    });
    book.set((120, true));
    app.settle();
    assert_eq!(
        (shown(&app, "Page"), book.get()),
        ("300".into(), (120, true))
    );
    book.set((120, false));
    app.settle();
    app.tap("Page");
    app.type_text("9");
    assert_eq!(
        (shown(&app, "Page"), book.get()),
        ("1209".into(), (120, false))
    );
    book.set((7, false));
    app.settle();
    assert_eq!(shown(&app, "Page"), "7");
    app.type_text("5");
    assert_eq!(book.get(), (75, false));
}

#[test]
fn a_range_may_change() {
    let (pages, page) = (signal(300), signal(250));
    let mut app = screen(move || {
        let ends = move || 0..=pages.get();
        number_field(page, ends).label("Page").into()
    });
    pages.set(200);
    app.settle();
    assert!(has(&app, "Enter a number from 0 to 200"));
    assert_eq!(page.get(), 250, "only who writes changes it");
    pages.set(400);
    app.settle();
    assert!(!app.read().iter().any(|line| line.contains("Enter")));
}

#[test]
fn a_form_needs_a_number_that_is_required() {
    let (pages, saved) = (signal(None::<u32>), Done::new());
    let mut app = open(USUAL, move || {
        let form = form();
        let field = number_field(pages, 1..=9_999).label("Pages").required(form);
        let save = saved.tell("saved");
        let save = button("Save").on_tap(move || {
            if form.check() {
                save();
            }
        });
        column().padding(80.0).child(field).child(save)
    });
    let problem = "Enter a number from 1 to 9999";
    assert!(!has(&app, problem));
    app.tap("Save");
    app.settle();
    assert!(has(&app, problem) && saved.get().is_empty());
    app.type_text("0");
    assert!(
        !has(&app, problem),
        "the form went to it, and a number is on its way"
    );
    app.tap("Save");
    assert!(has(&app, problem) && saved.get().is_empty());
    app.type_text("320");
    app.settle();
    app.tap("Save");
    assert_eq!((pages.get(), saved.get().len()), (Some(320), 1));
}

#[test]
fn a_form_has_rules_of_its_own_for_a_number() {
    let (even, is_free) = (signal(None::<u32>), Done::new());
    let mut app = open(USUAL, move || {
        let form = form();
        let odd = |number: Option<u32>| (number? % 2 == 1).then_some("An even number");
        let field = number_field(even, 0..=100).label("Chairs").check(form, odd);
        let check = is_free.tell("right");
        let button = button("Check").on_tap(move || {
            if form.check() {
                check();
            }
        });
        column().padding(80.0).child(field).child(button)
    });
    app.tap("Check");
    assert_eq!(is_free.get().len(), 1, "none is needed");
    app.tap("Chairs");
    app.type_text("1");
    assert!(!has(&app, "An even number"));
    app.tap("Check");
    app.settle();
    assert!(has(&app, "An even number") && is_free.get().len() == 1);
    app.type_text("2");
    app.settle();
    app.tap("Check");
    assert!(!has(&app, "An even number") && is_free.get().len() == 2);
}

#[test]
fn a_field_that_is_off_is_right_with_any_number() {
    let (is_off, value) = (signal(false), signal(500));
    let mut app = screen(move || {
        let field = number_field(value, 10..=200).label("Weight");
        field.disabled(is_off).into()
    });
    assert!(has(&app, TO_200), "a number that was wrong before");
    is_off.set(true);
    app.settle();
    assert!(!has(&app, TO_200));
    assert_eq!((value.get(), shown(&app, "Weight")), (500, "500".into()));
}

#[test]
fn the_number_is_told_as_the_field_is_left_or_submitted() {
    let (value, sent) = (signal(80), signal(Vec::new()));
    let mut app = screen(move || {
        let send = move |number| sent.update(|sent| sent.push(number));
        let field = number_field(value, 10..=200).label("Weight");
        field
            .on_submit(send)
            .on_blur(move |number| send(-number))
            .into()
    });
    app.tap("Weight");
    erase(&mut app, 2);
    app.type_text("5");
    app.press_key(Key::Enter, Modifiers::default());
    assert_eq!(sent.get(), [] as [i32; 0], "it is not a right one");
    assert!(has(&app, TO_200));
    app.type_text("5");
    app.press_key(Key::Enter, Modifiers::default());
    app.tap("Other");
    assert_eq!(sent.get(), [55, -55]);
}

#[test]
fn a_price_has_the_sign_and_the_decimals_of_its_user() {
    let german = || Locale {
        tag: "de-DE".into(),
        ..Locale::default()
    };
    if !cfg!(target_vendor = "apple") {
        return;
    }
    Headless::set_locale(german());
    let price = signal(9.9);
    let mut app = screen(move || {
        number_field(price, 0.5..=99.0)
            .decimals(2)
            .label("Preis")
            .into()
    });
    assert_eq!(shown(&app, "Preis"), "9,90");
    app.tap("Preis");
    erase(&mut app, 4);
    for (text, number) in [
        ("1", 1.0),
        ("2", 12.0),
        (",", 12.0),
        ("4", 12.4),
        ("5", 12.45),
        ("6", 12.46),
    ] {
        app.type_text(text);
        assert_eq!(price.get(), number, "after {text:?}");
    }
    assert_eq!(
        shown(&app, "Preis"),
        "12,456",
        "nothing changes under the finger"
    );
    app.tap("Other");
    assert_eq!(shown(&app, "Preis"), "12,46");
    app.tap("Preis");
    erase(&mut app, 5);
    app.type_text("100");
    app.settle();
    assert!(
        has(&app, "Zahl von 0,50 bis 99,00 eingeben"),
        "{:?}",
        app.read()
    );
}

#[test]
fn a_number_below_zero_may_begin_with_its_minus() {
    let degrees = signal(0);
    let mut app = screen(move || number_field(degrees, -20..=40).label("Degrees").into());
    app.tap("Degrees");
    erase(&mut app, 1);
    app.type_text("-");
    assert!(degrees.get() == 0 && !has(&app, "Enter a number from -20 to 40"));
    app.type_text("12");
    assert_eq!(degrees.get(), -12);
    app.type_text("0");
    assert!(degrees.get() == 0 && has(&app, "Enter a number from -20 to 40"));
}

#[test]
fn a_whole_number_is_asked_for_where_a_part_was_written() {
    let mut app = weight(signal(80));
    app.tap("Weight");
    app.type_text(".5");
    assert!(has(&app, "Enter a whole number"));
}
