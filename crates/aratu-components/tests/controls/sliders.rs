use aratu_components::{progress_bar, slider};
use aratu_ui::{Headless, Signal, column, safe_area, signal};

use crate::ink::{frame, is_white, middle, pixel_at};
use crate::phone::{USUAL, open};

fn volume(value: Signal<f32>, end: f32) -> Headless {
    open(USUAL, move || {
        let slider = slider(value).range(0.0..=end).label("Volume");
        column().padding_edges(safe_area).child(slider)
    })
}

#[test]
fn the_track_of_a_slider_is_under_its_knob() {
    let mut app = volume(signal(0.5), 1.0);
    let middle = middle(frame(&app, "Volume"));
    let pixel = pixel_at(&mut app, middle);
    assert!(is_white(pixel), "the middle of the knob is {pixel:?}");
}

#[test]
fn a_slider_with_nothing_to_choose_keeps_its_value() {
    let value = signal(0.0);
    let mut app = volume(value, 0.0);
    let [x, y] = middle(frame(&app, "Volume"));
    app.drag([x, y], [x + 80.0, y], 0.2);
    assert_eq!(value.get(), 0.0);
}

#[test]
fn a_tap_on_the_track_takes_the_knob_there() {
    let value = signal(0.0);
    let mut app = volume(value, 1.0);
    let [x, y, width, height] = frame(&app, "Volume");
    app.tap_at(x + 0.75 * width, y + height / 2.0);
    app.settle();
    assert!((value.get() - 0.75).abs() < 0.05, "{}", value.get());
}

#[test]
fn a_part_of_nothing_is_no_progress() {
    let (done, all) = (signal(0), signal(0));
    let app = open(USUAL, move || {
        let part = move || done.get() as f32 / all.get() as f32;
        column().padding_edges(safe_area).child(progress_bar(part))
    });
    assert_eq!(app.find("Progress").expect("the bar").value, "0%");
}
