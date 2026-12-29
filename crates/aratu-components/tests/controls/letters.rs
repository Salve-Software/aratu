//! Boxes with letters as large as the user asks for.

use aratu_components::{
    calendar, checkbox, icon_button, nav_bar, refreshable, round_button, stepper, tab_view, theme,
};
use aratu_ui::{Date, Element, Headless, Icon, column, row, safe_area, scroll, signal};

use crate::ink::{Pixel, bounds, frame, is_white, middle};
use crate::phone::{SMALL, USUAL, enlarge, open};

const SQUARE: Icon =
    Icon::new(r##"<svg viewBox="0 0 24 24" fill="#000"><path d="M2 2H22V22H2Z"/></svg>"##);

#[test]
fn the_icons_of_tabs_stay_in_their_bar() {
    let mut app = open(USUAL, || {
        let view = tab_view(signal(0)).tab(SQUARE, "Home", || column());
        view.tab(SQUARE, "Settings", || column()).into()
    });
    enlarge(&mut app, 2.0);
    app.settle();
    let top = frame(&app, "Settings")[1];
    let over = bounds(&mut app, [200.0, top - 30.0, 190.0, 28.0], |pixel| {
        pixel[0] < 150
    });
    assert_eq!(over, None, "over the bar, which begins at {top}");
}

#[test]
fn a_check_mark_stays_in_its_box() {
    let mut app = open(USUAL, || {
        let check = checkbox("Remember me", signal(true));
        column()
            .padding_edges(safe_area)
            .child(row().child(Element::from(check)))
    });
    enlarge(&mut app, 2.0);
    app.settle();
    let accent = theme::accent().0;
    let [_, y, _, height] = frame(&app, "Remember me");
    let own = bounds(&mut app, [0.0, y, 60.0, height], |pixel| pixel == accent).expect("the box");
    let mark = bounds(&mut app, own, is_white).expect("the mark");
    let sides = [mark[0] - own[0], own[0] + own[2] - mark[0] - mark[2]];
    assert!(
        sides.iter().all(|side| *side >= 2.0),
        "room beside the mark: {sides:?}"
    );
}

#[test]
fn the_arc_of_a_list_that_loads_stays_in_its_bubble() {
    let mut app = open(USUAL, || {
        column()
            .padding_edges(safe_area)
            .child(refreshable(scroll(), signal(true), || {}))
    });
    enlarge(&mut app, 2.0);
    app.settle();
    let accent = theme::accent().0;
    let (mut left, mut right) = (f32::MAX, f32::MIN);
    for _ in 0..16 {
        app.advance(0.05);
        let arc = bounds(&mut app, [100.0, 59.0, 190.0, 70.0], |pixel| {
            pixel == accent
        });
        let [x, _, width, _] = arc.expect("the arc");
        left = left.min(x);
        right = right.max(x + width);
    }
    let bubble = 40.0_f32.max(right - left + 8.0);
    assert!(
        bubble <= 40.0,
        "an arc of {} in a bubble of 40",
        right - left
    );
}

fn is_dark(pixel: Pixel) -> bool {
    pixel[..3].iter().all(|channel| *channel < 100)
}

// The least room between the ink in a box and one of its sides.
fn room_around(app: &mut Headless, own: [f32; 4], is_ink: impl Fn(Pixel) -> bool) -> f32 {
    let [x, y, width, height] = bounds(app, own, is_ink).expect("something in it");
    let before = (x - own[0]).min(y - own[1]);
    let after = (own[0] + own[2] - x - width).min(own[1] + own[3] - y - height);
    before.min(after)
}

#[test]
fn the_pictures_of_buttons_keep_apart() {
    let mut app = open(SMALL, || {
        let bar = nav_bar("Shopping list").action(SQUARE, "Share", || {});
        let bar = bar.action(SQUARE, "Edit", || {});
        column()
            .padding_edges(safe_area)
            .child(bar)
            .child(row().child(icon_button(SQUARE, "Like", || {})))
            .child(row().child(round_button(SQUARE, "Send").on_tap(|| {})))
            .child(row().child(stepper(signal(2))))
    });
    enlarge(&mut app, 2.0);
    app.settle();
    for name in ["Share", "Edit", "Like"] {
        let own = frame(&app, name);
        let room = room_around(&mut app, own, is_dark);
        assert!(room >= 5.0, "{name} has {room} points around it");
    }
    let [x, y] = middle(frame(&app, "Send"));
    let inside = [x - 20.0, y - 20.0, 40.0, 40.0];
    let room = room_around(&mut app, inside, is_white);
    assert!(room >= 4.0, "it touches the circle: {room}");
}

#[test]
fn a_title_is_read_whole_with_the_largest_letters() {
    let mut app = open(USUAL, || {
        let bar = nav_bar("Shopping list").on_back(|| {});
        let bar = bar.action(SQUARE, "Share", || {});
        column().child(bar.action(SQUARE, "Edit", || {}))
    });
    let width = frame(&app, "Shopping list")[2];
    enlarge(&mut app, 2.0);
    app.settle();
    let growth = frame(&app, "Shopping list")[2] / width;
    assert!((1.3..1.45).contains(&growth), "{growth} times as wide");
}

#[test]
fn the_names_of_five_tabs_keep_apart_on_a_small_phone() {
    const NAMES: [&str; 5] = ["Home", "Search", "Favorites", "Orders", "Profile"];
    let mut app = open(SMALL, || {
        let view = tab_view(signal(0));
        let view = NAMES
            .iter()
            .fold(view, |view, name| view.tab(SQUARE, *name, || column()));
        view.into()
    });
    enlarge(&mut app, 2.0);
    app.settle();
    let tabs = NAMES.map(|name| frame(&app, name));
    for [x, y, width, height] in tabs {
        let edge = bounds(&mut app, [x + width - 1.0, y, 2.0, height], is_dark);
        assert_eq!(edge, None, "ink between two tabs at {}", x + width);
    }
}

#[test]
fn the_days_of_a_calendar_keep_apart_on_a_small_phone() {
    let mut app = open(SMALL, || {
        let day = signal(Date::new(2026, 1, 20));
        column().padding_edges(safe_area).child(calendar(day))
    });
    enlarge(&mut app, 2.0);
    app.settle();
    for day in 26..=30 {
        let date = Date::new(2026, 1, day).expect("a day");
        let own = frame(&app, &date.written("EEEE d MMMM y"));
        let room = room_around(&mut app, own, is_dark);
        assert!(room >= 4.0, "the {day}th has {room} points around it");
    }
}
