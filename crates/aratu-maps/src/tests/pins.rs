use std::cell::Cell;
use std::rc::Rc;

use aratu_ui::canvas::Stroke;
use aratu_ui::{Element, Headless, Rgba, row, signal};

use super::*;

pub(super) fn dot(color: Rgba) -> Element {
    row().size(20.0, 20.0).radius(10.0).background(color)
}

#[test]
fn a_pin_is_at_its_place_wherever_the_map_goes() {
    let (mut app, camera) = open_with(colored, |map| {
        let mark = dot(Rgba::BLACK)
            .accessibility_label("The harbor")
            .on_tap(|| ());
        map.pin(harbor(), mark)
    });
    app.settle();
    for (place, zoom, bearing) in [
        (harbor(), 13.0, 0.0),
        (Place::new(-27.605, -48.545), 14.3, 0.8),
        (Place::new(-27.5963, -48.5485), 17.0, -2.0),
    ] {
        camera.set(place, zoom);
        camera.look.update(|look| look.bearing = bearing);
        app.settle();
        let [x, y, width, height] = app.find("The harbor").expect("a pin").frame;
        let expected = camera.point_of(harbor());
        let middle = [x + width / 2.0, y + height / 2.0];
        let off = (middle[0] - expected[0]).hypot(middle[1] - expected[1]);
        assert!(
            off < 0.6 && (width, height) == (20.0, 20.0),
            "{middle:?}, not {expected:?}"
        );
    }
}

#[test]
fn a_map_that_is_dragged_takes_all_along_by_as_many_pixels() {
    let ways = signal(vec![harbor(), Place::new(-27.590, -48.556)]);
    let (mut app, camera) = open_with(colored, move |map| {
        let beside = |at: usize| Place::new(-27.5954 + at as f64 * 0.000_7, -48.5480);
        let pins = (0..5).map(beside);
        let map = map.line(ways, Stroke::new(3.0), Rgba::BLACK);
        pins.fold(map, |map, place| map.pin(place, dot(Rgba::BLACK)))
    });
    for zoom in [13.0, 13.4] {
        camera.set(harbor(), zoom);
        app.settle();
        let mut ways = vec![Vec::new(); app.scene().layers().len()];
        for step in 0..60 {
            let east = harbor().longitude + f64::from(step) * 0.000_031;
            camera.set(Place::new(harbor().latitude, east), zoom);
            app.advance(1.0 / 120.0);
            for (way, layer) in ways.iter_mut().zip(app.scene().layers()) {
                way.push(layer.placement().offset[0]);
            }
        }
        let steps = |way: &Vec<f32>| -> Vec<f32> {
            let steps = way.windows(2).map(|pair| pair[1] - pair[0]);
            steps.map(|step| (step * 100.0).round()).collect()
        };
        let mut moved: Vec<Vec<f32>> = ways.iter().map(steps).collect();
        moved.retain(|steps| steps.iter().any(|step| *step != 0.0));
        assert!(moved.len() >= 7, "tiles, a line and pins: {}", moved.len());
        moved.dedup();
        assert_eq!(moved.len(), 1, "at {zoom}: {moved:?}");
    }
}

#[test]
fn a_pin_goes_where_its_signal_says() {
    let boat = signal(harbor());
    let (mut app, camera) = open_with(colored, move |map| {
        map.pin(boat, dot(Rgba::BLACK).accessibility_label("Boat"))
    });
    app.settle();
    for place in [Place::new(-27.590, -48.556), Place::new(-27.602, -48.540)] {
        boat.set(place);
        app.settle();
        let [x, y, width, height] = app.find("Boat").expect("the boat").frame;
        let there = camera.point_of(place);
        assert!((x + width / 2.0 - there[0]).abs() < 1.0);
        assert!((y + height / 2.0 - there[1]).abs() < 1.0);
    }
}

#[test]
fn only_the_pins_near_what_is_seen_are_made() {
    let made = Rc::new(Cell::new(0));
    let count = Rc::clone(&made);
    let (mut app, camera) = open_with(colored, move |map| {
        let boats: Vec<u32> = (0..10_000).collect();
        let place = |boat: &u32| {
            let [across, down] = [boat % 100, boat / 100].map(|side| f64::from(side) * 0.01);
            Place::new(-28.0 + down, -49.0 + across)
        };
        map.pins(
            boats,
            |boat| *boat,
            place,
            move |boat| {
                count.set(count.get() + 1);
                dot(Rgba::BLACK)
                    .accessibility_label(move || format!("Boat {}", boat.get()))
                    .on_tap(|| ())
            },
        )
    });
    app.settle();
    let at_first = made.get();
    assert!((100..200).contains(&at_first), "{at_first} of 10,000");
    app.drag([200.0, 400.0], [180.0, 380.0], 0.5);
    app.settle();
    assert_eq!(made.get(), at_first, "a short way asks for none");
    camera.set(Place::new(-27.3, -48.3), 13.0);
    app.settle();
    assert!(app.find("Boat 7070").is_some(), "{:?}", app.read());
}

#[test]
fn a_pin_keeps_its_taps_and_a_screen_reader_finds_it() {
    let (places, taps) = (signal(Vec::new()), signal(0));
    let (mut app, _) = open_with(colored, move |map| {
        let pin = dot(Rgba::BLACK).accessibility_label("Harbor");
        let pin = pin.on_tap(move || taps.update(|taps| *taps += 1));
        map.pin(harbor(), pin)
            .on_tap(move |place| places.push(place))
    });
    app.settle();
    app.tap("Harbor");
    assert_eq!((taps.get(), places.get().len()), (1, 0));
}

#[test]
fn a_map_is_the_same_from_right_to_left_and_a_pin_is_mirrored() {
    let shown = |is_mirrored: bool| {
        Headless::set_right_to_left(is_mirrored);
        let (mut app, _) = open_with(colored, |map| {
            let light = |name: &'static str, color| dot(color).accessibility_label(name);
            let lights = row().gap(4.0);
            let lights = lights.child(light("Red", Rgba::rgb(200, 0, 0)));
            let lights = lights.child(light("Green", Rgba::rgb(0, 160, 0)));
            map.pin(Place::new(-27.590, -48.556), lights)
        });
        app.settle();
        let left = |name: &str| app.find(name).expect(name).frame[0];
        let (red, green) = (left("Red"), left("Green"));
        ((red - green).signum(), red.min(green), app.picture())
    };
    let ([as_written, mirrored], corner) = ([shown(false), shown(true)], [0, 4 * 780 * 1_399]);
    assert_eq!((as_written.0, mirrored.0), (-1.0, 1.0));
    assert_eq!(as_written.1, mirrored.1, "at the same place");
    for at in corner {
        let [one, other] = [&as_written, &mirrored].map(|it| it.2.pixels()[at..at + 4].to_vec());
        assert_eq!(one, other, "the tile of a corner");
    }
}
