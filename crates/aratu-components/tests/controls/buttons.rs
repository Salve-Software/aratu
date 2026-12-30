use aratu_components::{ButtonKind, button, theme};
use aratu_ui::{Align, Appearance, column, safe_area, signal};

use crate::ink::{bounds, contrast, frame, is_white, middle, pixel_at};
use crate::phone::{SMALL, USUAL, open};

#[test]
fn a_busy_button_turns_its_arc_in_the_middle() {
    let mut app = open(USUAL, || {
        let save = button("Create account").on_tap(|| {}).busy(true);
        column().padding_edges(safe_area).child(save)
    });
    let place = frame(&app, "Create account");
    let (mut left, mut right) = (f32::MAX, f32::MIN);
    for _ in 0..16 {
        let arc = bounds(&mut app, place, is_white).expect("the arc");
        left = left.min(arc[0]);
        right = right.max(arc[0] + arc[2]);
        app.advance(0.05);
    }
    let (found, expected) = (left.midpoint(right), middle(place)[0]);
    assert!(
        (found - expected).abs() <= 1.0,
        "at {found}, and not {expected}"
    );
}

#[test]
fn a_button_is_as_wide_when_it_gets_busy() {
    let is_busy = signal(false);
    let app = open(USUAL, move || {
        let save = button("Save").on_tap(|| {}).busy(is_busy);
        column()
            .align(Align::Start)
            .padding_edges(safe_area)
            .child(save)
    });
    let mut app = app;
    let before = frame(&app, "Save")[2];
    is_busy.set(true);
    app.advance(0.1);
    assert_eq!(frame(&app, "Save")[2], before);
}

#[test]
#[cfg_attr(
    not(target_vendor = "apple"),
    ignore = "it is about the fonts of an iPhone"
)]
fn a_label_in_two_lines_keeps_away_from_the_edges() {
    let app = open(SMALL, || {
        let save = button("Save the changes and go on to the payment").on_tap(|| {});
        column().padding(20.0).child(save)
    });
    let [_, _, _, height] = frame(&app, "Save the changes");
    assert!(height >= 2.0 * 19.0 + 16.0, "{height} for two lines of 19");
}

#[test]
fn the_lines_of_a_label_are_in_the_middle() {
    let mut app = open(SMALL, || {
        let save = button("Save the changes and go to the payment now").on_tap(|| {});
        column().padding(20.0).child(save)
    });
    let [x, y, width, height] = frame(&app, "Save the changes");

    let last = [x, y + height / 2.0, width, height / 2.0 - 4.0];
    let last = bounds(&mut app, last, is_white).expect("the last line");
    let (found, expected) = (middle(last)[0], x + width / 2.0);
    assert!(
        (found - expected).abs() <= 2.0,
        "at {found}, and not {expected}"
    );
}

#[test]
fn a_button_of_red_words_has_no_fill_until_it_is_pressed() {
    for appearance in [Appearance::Light, Appearance::Dark] {
        let mut app = open(USUAL, || {
            let delete = button("Delete account").kind(ButtonKind::PlainDanger);
            column()
                .padding_edges(safe_area)
                .child(delete.on_tap(|| {}))
        });
        app.set_appearance(appearance);
        let place = frame(&app, "Delete account");
        let ground = pixel_at(&mut app, [place[0] + 60.0, place[1] + 10.0]);
        assert_eq!(ground, theme::background().0);
        let red = theme::danger().0;
        assert!(bounds(&mut app, place, |pixel| pixel == red).is_some());
        assert!(contrast(&mut app, place) >= 4.5);
        app.press(middle(place));
        let pressed = pixel_at(&mut app, [place[0] + 60.0, place[1] + 10.0]);
        assert_ne!(pressed, ground, "in {appearance:?}");
    }
}

#[test]
fn a_finger_that_slides_off_a_button_leaves_it() {
    let mut app = open(USUAL, || {
        column()
            .padding_edges(safe_area)
            .child(button("Pay").on_tap(|| {}))
    });
    let [x, y, width, height] = frame(&app, "Pay");
    let inside = [x + 20.0, y + 8.0];
    let at_rest = pixel_at(&mut app, inside);
    app.press([x + width / 2.0, y + height / 2.0]);
    app.move_finger([x + width / 2.0, y + 400.0], 0.2);
    app.advance(0.5);
    assert_eq!(
        pixel_at(&mut app, inside),
        at_rest,
        "lifting it now does nothing"
    );
}
