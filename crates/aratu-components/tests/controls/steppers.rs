use aratu_components::{Stepper, list_row, stepper, theme};
use aratu_ui::{Appearance, Element, Headless, Signal, column, row, safe_area, signal};

use crate::ink::{bounds, contrast, frame, middle};
use crate::phone::{SMALL, USUAL, enlarge, open};

fn app(guests: Signal<i32>, describe: fn(Stepper<i32>) -> Stepper<i32>) -> Headless {
    open(USUAL, move || {
        let guests = describe(stepper(guests).label("Guests"));
        column()
            .padding_edges(safe_area)
            .child(row().padding(16.0).child(guests))
    })
}

#[test]
fn the_buttons_change_the_number_up_to_the_ends_of_its_range() {
    let guests = signal(2);
    let mut app = app(guests, |guests| guests.range(1..=4));
    assert_eq!(
        app.read(),
        ["Decrease, Guests", "Guests", "Increase, Guests"]
    );
    app.tap("Decrease");
    assert_eq!(guests.get(), 1);
    let is_off = |app: &Headless, label: &str| app.find(label).expect("a button").state.disabled;
    assert!(is_off(&app, "Decrease") && !is_off(&app, "Increase"));
    app.tap("Decrease");
    assert_eq!(guests.get(), 1);
    for _ in 0..5 {
        app.tap("Increase");
    }
    assert_eq!(guests.get(), 4);
    assert!(is_off(&app, "Increase"));
}

#[test]
fn a_stepper_goes_from_zero_up_if_it_has_no_range() {
    let (guests, seen) = (signal(1), signal(Vec::new()));
    let mut app = open(USUAL, move || {
        let keep = move |guests| seen.update(|seen| seen.push(guests));
        column()
            .padding_edges(safe_area)
            .child(row().child(stepper(guests).step(5).on_change(keep)))
    });
    assert_eq!(app.read(), ["Decrease", "1", "Increase"], "it has no name");
    for label in ["Decrease", "Decrease", "Increase"] {
        app.tap(label);
    }
    assert_eq!(seen.get(), [0, 5], "what changes nothing is not told");
    guests.set(100);
    assert_eq!(seen.get().len(), 2, "nor what the app changes");
}

#[test]
fn a_button_that_is_held_goes_on() {
    let guests = signal(0);
    let mut app = app(guests, |guests| guests.range(0..=12));
    let place = middle(frame(&app, "Increase"));
    app.press(place);
    app.advance(0.4);
    assert_eq!(guests.get(), 0, "it may be a tap");
    app.advance(0.65);
    let after_a_second = guests.get();
    assert!((5..=7).contains(&after_a_second), "{after_a_second}");
    app.lift();
    app.advance(1.0);
    assert_eq!(guests.get(), after_a_second, "it ends with the finger");
    app.press(place);
    app.advance(3.0);
    app.lift();
    assert_eq!(guests.get(), 12);
    app.tap("Decrease");
    assert_eq!(guests.get(), 11);
}

#[test]
fn a_screen_reader_steps_the_number_itself() {
    let guests = signal(2);
    let app = app(guests, |guests| {
        guests
            .range(1..=8)
            .text(|guests| format!("{guests} guests"))
    });
    let number = app.find("Guests").expect("the number");
    assert!(number.state.adjustable && number.value == "2 guests");
}

#[test]
fn the_buttons_stay_where_they_are_as_the_number_gets_longer() {
    let (guests, weight) = (signal(9), signal(99.5));
    let mut app = open(SMALL, move || {
        let guests = stepper(guests).range(1..=200).label("Guests");
        let weight = stepper(weight).range(40.0..=150.0).step(0.5);
        let weight = weight
            .text(|weight| format!("{weight:.1} kg"))
            .label("Weight");
        column()
            .padding_edges(safe_area)
            .child(list_row("Guests").trailing(guests))
            .child(list_row("Weight").trailing(weight))
    });
    for name in ["Guests", "Weight"] {
        let buttons = [format!("Decrease, {name}"), format!("Increase, {name}")];
        let before = buttons.each_ref().map(|button| frame(&app, button));
        app.tap(&buttons[1]);
        app.settle();
        assert_eq!(buttons.each_ref().map(|button| frame(&app, button)), before);
        for [_, _, width, height] in before {
            assert!(width >= 44.0 && height >= 44.0, "{name}: {width}, {height}");
        }
    }
    assert_eq!((guests.get(), weight.get()), (10, 100.0));
}

#[test]
fn a_disabled_stepper_keeps_its_number() {
    let (guests, is_off) = (signal(2), signal(true));
    let mut app = open(USUAL, move || {
        let guests = stepper(guests).label("Guests").disabled(is_off);
        column().padding_edges(safe_area).child(row().child(guests))
    });
    let labels = ["Decrease, Guests", "Guests", "Increase, Guests"];
    for label in labels {
        assert!(app.find(label).expect("a part").state.disabled, "{label}");
    }
    app.tap("Increase");
    let place = middle(frame(&app, "Increase"));
    app.press(place);
    app.advance(1.0);
    app.lift();
    assert_eq!(guests.get(), 2);
    is_off.set(false);
    app.tap("Increase");
    assert_eq!(guests.get(), 3);
}

#[test]
fn a_stepper_can_be_read_and_has_room_for_large_letters() {
    for (scale, appearance) in [
        (1.0, Appearance::Light),
        (1.0, Appearance::Dark),
        (2.0, Appearance::Light),
    ] {
        let mut app = app(signal(128), |guests| guests.range(1..=200));
        app.set_appearance(appearance);
        enlarge(&mut app, scale);
        app.settle();
        let number = frame(&app, "Guests");
        let contrast = contrast(&mut app, number);
        assert!(contrast >= 4.5, "{contrast} in {appearance:?}");
        let ink = theme::text().0;
        let letters = bounds(&mut app, number, |pixel| pixel == ink).expect("the number");
        assert!(
            letters[1] >= number[1] + 4.0,
            "{letters:?} in {number:?} at {scale}"
        );
    }
    let _: Element = stepper(signal(0.5_f32)).step(0.1).into();
}
