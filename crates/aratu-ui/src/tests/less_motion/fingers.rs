use super::{RED, calm, dot, open, place};
use crate::{
    Element, Headless, Signal, column, horizontal_scroll, list_of, row, scroll, scroll_to,
    scroll_to_top, signal,
};

const FRAME: f64 = 1.0 / 60.0;

fn rows(position: Signal<f64>) -> Element {
    let rest = (0..29).map(|_| row().height(40.0).shrink(0.0));
    let list = scroll().fill().overscroll(true).position(position);
    list.child(dot()).children(rest)
}

fn top(app: &Headless) -> f32 {
    place(app, RED)[1]
}

#[test]
fn a_thrown_list_stops_at_its_end() {
    let farthest = |preferences| {
        let position = signal(0.0);
        let mut app = open(preferences, move || rows(position));
        position.set(500.0);
        app.advance(FRAME);
        app.drag([150.0, 100.0], [150.0, 300.0], 0.05);
        let mut farthest = f32::MIN;
        for _ in 0..300 {
            app.advance(FRAME);
            farthest = farthest.max(top(&app));
        }
        assert_eq!((position.get(), app.is_moving()), (0.0, false));
        farthest
    };
    assert!(farthest(aratu_shell::Preferences::NONE) > 5.0);
    assert_eq!(farthest(super::LESS), 0.0);
}

#[test]
fn a_list_that_is_sent_to_a_place_is_there_at_once() {
    let position = signal(0.0);
    let mut app = calm(move || rows(position));
    let places = [(500.0, 500.0), (f64::MAX, 780.0), (f64::MIN, 0.0)];
    for (to, place) in places {
        scroll_to(position, to);
        app.advance(FRAME);
        assert_eq!((position.get(), app.is_moving()), (place, false));
    }
    position.set(500.0);
    scroll_to_top();
    app.advance(FRAME);
    assert_eq!((position.get(), app.is_moving()), (0.0, false));
}

#[test]
fn a_list_that_is_sent_to_its_end_shows_its_last_row_at_once() {
    let (position, items) = (signal(0.0), signal((0..300).collect::<Vec<u32>>()));
    let mut app = calm(move || {
        let uneven = |item: Signal<u32>| {
            let item = item.get_untracked();
            let height = 20.0 + (item % 7) as f32 * 15.0;
            row().height(height).accessibility_label(item.to_string())
        };
        list_of(items, |item| *item, uneven)
            .position(position)
            .fill()
    });
    scroll_to(position, f64::MAX);
    app.advance(FRAME);
    let [_, y, _, height] = app.find("299").expect("the last row").frame;
    assert!((y + height - super::VIEW.1).abs() <= 1.0, "{y} {height}");
}

#[test]
fn a_list_follows_the_finger_past_its_end_and_comes_back() {
    let position = signal(0.0);
    let mut app = calm(move || rows(position));
    app.press([150.0, 100.0]);
    app.move_finger([150.0, 250.0], 0.2);
    let pulled = top(&app);
    assert!(pulled > 30.0, "{pulled}");
    app.lift();
    let mut before = pulled;
    for _ in 0..5 {
        app.advance(FRAME);
        assert!(top(&app) < before && top(&app) > 0.0, "straight back");
        before = top(&app);
    }
    app.settle();
    assert_eq!(top(&app), 0.0);
}

#[test]
fn pages_go_on_to_the_next_one_from_a_finger() {
    let position = signal(0.0);
    let mut app = calm(move || {
        let page = |_| column().fill().shrink(0.0);
        let pages = horizontal_scroll().paged().position(position).fill();
        pages.children((0..3).map(page))
    });
    app.drag([280.0, 200.0], [60.0, 200.0], 0.1);
    app.advance(FRAME);
    let on_its_way = position.get();
    assert!(on_its_way > 100.0 && on_its_way < 300.0, "{on_its_way}");
    app.settle();
    assert_eq!(position.get(), 300.0);
}

fn viewer() -> Headless {
    calm(|| {
        let photo = row().size(200.0, 100.0).shrink(0.0).background(RED);
        column().fill().center().child(photo.zoomable(4.0))
    })
}

#[test]
fn two_taps_on_a_photo_show_it_large_at_once() {
    let mut app = viewer();
    let small = place(&app, RED);
    for _ in 0..2 {
        app.tap_at(120.0, 180.0);
    }
    app.advance(FRAME);
    assert_eq!(place(&app, RED)[2], 500.0);
    app.advance(1.0);
    for _ in 0..2 {
        app.tap_at(150.0, 200.0);
    }
    app.advance(FRAME);
    assert_eq!(place(&app, RED), small);
}

#[test]
fn a_photo_comes_back_from_the_fingers_that_made_it_too_small() {
    let mut app = viewer();
    app.pinch([150.0, 200.0], [190.0, 20.0], 0.0, 0.3);
    let held = place(&app, RED)[2];
    assert!(held < 190.0, "{held}");
    app.advance(FRAME);
    let next = place(&app, RED)[2];
    assert!(next > held && next < 199.0, "{next} after {held}");
    app.settle();
    assert_eq!(place(&app, RED)[2], 200.0);
}
