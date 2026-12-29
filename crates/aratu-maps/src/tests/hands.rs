use aratu_ui::signal;

use super::*;

#[test]
fn what_a_finger_drags_stays_under_it() {
    let (mut app, camera) = open(colored);
    app.settle();
    let (from, to) = ([100.0, 200.0], [260.0, 520.0]);
    let held = camera.place_at(from);
    app.drag(from, to, 1.5);
    let there = camera.place_at(to);
    assert!(near(there, held, 400.0), "{there:?} for {held:?}");
    assert_eq!(camera.zoom(), 13.0);
}

#[test]
fn a_map_that_is_thrown_goes_on_until_a_finger_holds_it() {
    let (mut app, camera) = open(colored);
    app.settle();
    app.drag([200.0, 500.0], [200.0, 300.0], 0.1);
    let left = camera.place();
    app.advance(0.2);
    let then = camera.place();
    assert!(left.distance_to(then) > 500.0 && then.latitude < left.latitude);
    app.press([200.0, 300.0]);
    app.advance(0.5);
    assert!(near(camera.place(), then, 60.0), "it stops under a finger");
}

#[test]
fn two_fingers_bring_it_nearer_around_what_is_between_them() {
    let (mut app, camera) = open(colored);
    app.settle();
    let middle = [120.0, 220.0];
    let held = camera.place_at(middle);
    app.pinch(middle, [60.0, 240.0], 0.0, 0.5);
    app.settle();
    assert!((14.5..15.2).contains(&camera.zoom()), "{}", camera.zoom());
    assert!(near(camera.place_at(middle), held, 40.0));
    assert_eq!(camera.bearing(), 0.0, "they did not turn");

    app.pinch(middle, [120.0, 120.0], 1.2, 0.5);
    app.settle();
    let bearing = camera.bearing();
    assert!((300.0..320.0).contains(&bearing), "{bearing} degrees");
    camera.turn_to(0.0);
    app.settle();
    assert_eq!(camera.bearing(), 0.0);
}

#[test]
fn two_quick_taps_bring_it_nearer() {
    let (mut app, camera) = open(colored);
    app.settle();
    let held = camera.place_at([300.0, 600.0]);
    app.tap_at(300.0, 600.0);
    app.tap_at(300.0, 600.0);
    app.settle();
    assert_eq!(camera.zoom(), 14.0);
    assert!(near(camera.place_at([300.0, 600.0]), held, 5.0));
}

#[test]
fn quick_taps_zoom_by_twos_and_one_that_stops_the_map_taps_nothing() {
    let taps = signal(0);
    let (mut app, camera) = open_with(colored, move |map| {
        map.on_tap(move |_| taps.update(|taps| *taps += 1))
    });
    app.settle();
    for _ in 0..4 {
        app.tap_at(195.0, 350.0);
    }
    app.settle();
    assert_eq!((camera.zoom(), taps.get()), (15.0, 1));
}

#[test]
fn two_fingers_that_tap_take_it_farther() {
    let taps = signal(0);
    let (mut app, camera) = open_with(colored, move |map| {
        map.on_tap(move |_| taps.update(|taps| *taps += 1))
    });
    app.settle();
    let held = camera.place_at([100.0, 500.0]);
    app.pinch([100.0, 500.0], [80.0, 80.0], 0.0, 0.05);
    app.settle();
    assert_eq!((camera.zoom(), taps.get()), (12.0, 0));
    assert!(near(camera.place_at([100.0, 500.0]), held, 5.0));
    app.pinch([100.0, 500.0], [80.0, 80.0], 0.0, 0.6);
    app.settle();
    assert_eq!(camera.zoom(), 12.0, "they rested there, and did not tap");
}

#[test]
fn a_second_tap_that_is_held_zooms_as_the_finger_goes_up_and_down() {
    let taps = signal(0);
    let (mut app, camera) = open_with(colored, move |map| {
        map.on_tap(move |_| taps.update(|taps| *taps += 1))
    });
    app.settle();
    let from = [300.0, 200.0];
    let held = camera.place_at(from);
    app.tap_at(from[0], from[1]);
    app.press(from);
    app.move_finger([300.0, 340.0], 0.4);
    let nearer = camera.zoom();
    assert!((13.9..=14.1).contains(&nearer), "{nearer}");
    assert!(near(camera.place_at(from), held, 5.0));
    app.move_finger([300.0, 212.0], 0.4);
    assert!((camera.zoom() - nearer + 1.0).abs() < 1e-6);
    app.lift();
    app.settle();
    assert!(
        (camera.zoom() - nearer + 1.0).abs() < 1e-6,
        "{}",
        camera.zoom()
    );
    assert_eq!(taps.get(), 1);
}

#[test]
fn a_tap_and_a_finger_that_is_held_tell_their_places() {
    let places = signal(Vec::new());
    let (mut app, camera) = open_with(colored, move |map| {
        map.on_tap(move |place| places.push(place))
            .on_long_press(move |place| places.push(place))
    });
    app.settle();
    app.tap_at(300.0, 200.0);
    assert!(near(places.get()[0], camera.place_at([300.0, 200.0]), 5.0));
    app.press([90.0, 600.0]);
    app.advance(0.7);
    app.lift();
    assert_eq!(places.get().len(), 2);
    assert!(near(places.get()[1], camera.place_at([90.0, 600.0]), 5.0));
}

#[test]
fn a_screen_reader_zooms_by_steps() {
    let (mut app, camera) = open(colored);
    app.settle();
    app.increase("Map");
    app.settle();
    assert_eq!(camera.zoom(), 14.0);
    app.decrease("Map");
    app.settle();
    assert_eq!(camera.zoom(), 13.0);
}
