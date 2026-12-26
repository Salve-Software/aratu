//! When a flush is skipped, as nothing changed since the last one.

use std::time::Duration;

use crate::host::testing;
use crate::{Headless, Rgba, animate, column, row, scroll, signal, text, text_input};

const FRAME: f64 = 1.0 / 120.0;

#[test]
fn a_page_rests_from_one_change_to_the_next() {
    let (count, at) = (signal(0), signal(0.0));
    let mut app = Headless::new(200.0, 300.0, 2.0, move || {
        let line = text(move || count.get().to_string());
        let page = scroll().fill().position(at);
        page.child(line)
            .child(row().height(900.0).shrink(0.0).background(Rgba::BLACK))
    });
    app.settle();
    assert!(testing::rests());
    app.advance(1.0);
    assert!(testing::rests(), "frames go by");
    count.set(1);
    assert!(!testing::rests());
    app.advance(FRAME);
    assert!(testing::rests());

    app.press([100.0, 200.0]);
    app.move_finger([100.0, 150.0], 0.1);
    assert!(at.get() > 0.0 && testing::rests(), "a finger that is still");
    app.lift();
    app.settle();
    assert!(testing::rests());
}

#[test]
fn an_animation_ends_the_rest_in_each_frame() {
    let width = signal(10.0);
    let mut app = Headless::new(200.0, 300.0, 2.0, move || {
        let bar = row().height(10.0).offset(move || [width.get(), 0.0]);
        column().fill().child(bar)
    });
    app.settle();
    animate(width, 90.0, 0.5);
    app.advance(0.25);
    let halfway = width.get();
    assert!(halfway > 10.0 && halfway < 90.0);
    app.settle();
    assert!(width.get() == 90.0 && testing::rests());
}

#[test]
fn a_rest_ends_when_the_caret_is_to_blink() {
    let value = signal(String::from("ab"));
    let is_focused = signal(true);
    let mut app = Headless::new(200.0, 300.0, 2.0, move || {
        column().fill().child(text_input(value).focused(is_focused))
    });
    app.advance(FRAME);
    assert!(testing::rests());
    let blinks = testing::next_blink().expect("a field that is edited");
    let wait = blinks.saturating_duration_since(crate::clock::now());
    crate::clock::set_override(Some(blinks + Duration::from_millis(1)));
    assert!(!testing::rests(), "after {wait:?}");
}
