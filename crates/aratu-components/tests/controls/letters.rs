//! Boxes with letters as large as the user asks for.

use aratu_components::{checkbox, refreshable, tab_view, theme};
use aratu_ui::{Element, Icon, column, row, safe_area, scroll, signal};

use crate::ink::{bounds, frame, is_white};
use crate::phone::{USUAL, enlarge, open};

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
