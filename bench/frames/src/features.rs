//! The screens of what stands on the elements: charts, maps, and texts with styles.

use std::cell::Cell;
use std::fmt::Write;
use std::rc::Rc;

use aratu_charts::{Chart, chart};
use aratu_maps::{MapCamera, Place, Tiles, map};
use aratu_ui::images::blank;
use aratu_ui::{Date, Element, Rgba, Signal, column, row, scroll, signal};
use aratu_writing::{Editor, RichText, rich_area};

use crate::cases::{Case, Screen, case, first_frame};
use crate::system::System;

type Tide = (Date, f32);

const HARBOR: Place = Place::new(-27.5954, -48.5480);
const SEA: Rgba = Rgba::hex(0x78_aa_d2);

pub(crate) const CHARTS: &[Case] = &[
    case("first frame, a chart", [100, 1_000], |on, count, name| {
        first_frame(on, name, move || page(steps(signal(tides(count)))))
    }),
    case("a chart gets a value", [100, 1_000], |on, count, name| {
        let values = signal(tides(count));
        let mut screen = Screen::open(on, move || page(steps(values)));
        screen.each(name, [5, 40], |screen, step| {
            values.update(|values| values[count - 1].1 = tide(step).1);
            screen.go_on();
        })
    }),
    case("a line comes in", [100, 1_000], |on, count, name| {
        let mut screen = Screen::opening(on, move || page(steps(signal(tides(count)))));
        screen.each(name, [4, 40], |screen, _| screen.go_on())
    }),
    case("bars come in", [12, 120], |on, count, name| {
        let mut screen = Screen::opening(on, move || page(catches(count)));
        screen.each(name, [4, 40], |screen, _| screen.go_on())
    }),
    case("a finger over a chart", [100, 1_000], |on, count, name| {
        let read = signal(None);
        let mut screen = Screen::open(on, move || page(steps(signal(tides(count))).selected(read)));
        screen.press([100.0, 120.0]);
        screen.each(name, [20, 100], |screen, step| {
            screen.move_finger([60.0 + (step * 2) as f32, 120.0]);
        })
    }),
];

pub(crate) const MAPS: &[Case] = &[
    case("first frame, a map", [10, 100], |on, count, name| {
        first_frame(on, name, move || {
            harbor(count, MapCamera::new(HARBOR, 13.0))
        })
    }),
    case("a map moves", [10, 100], |on, count, name| {
        let (mut screen, camera) = open_map(on, count);
        screen.each(name, [20, 120], |screen, step| {
            let east = HARBOR.longitude + step as f64 * 0.000_1;
            camera.set(Place::new(HARBOR.latitude, east), 13.0);
            screen.go_on();
        })
    }),
    case("a map comes closer", [10, 100], |on, count, name| {
        let (mut screen, camera) = open_map(on, count);
        screen.each(name, [20, 40], |screen, step| {
            camera.set(HARBOR, 13.0 + (step % 40) as f64 * 0.01);
            screen.go_on();
        })
    }),
];

pub(crate) const STYLED_TEXTS: &[Case] = &[case(
    "a letter in a styled text",
    [20, 200],
    |on, count, name| {
        let mut screen = Screen::open(on, move || {
            let area = rich_area(Editor::new(RichText::from_markdown(&notes(count))));
            column().fill().child(scroll().padding(20.0).child(area))
        });
        screen.tap([100.0, 32.0]);
        screen.each(name, [5, 60], Screen::type_a_letter)
    },
)];

fn open_map(on: System, pins: usize) -> (Screen, MapCamera) {
    let camera = Rc::new(Cell::new(None));
    let kept = Rc::clone(&camera);
    let screen = Screen::open(on, move || {
        let camera = MapCamera::new(HARBOR, 13.0);
        kept.set(Some(camera));
        harbor(pins, camera)
    });
    (screen, camera.get().expect("the map is open"))
}

fn page(chart: Chart<Tide>) -> Element {
    column().fill().padding(20.0).child(chart)
}

fn steps(values: Signal<Vec<Tide>>) -> Chart<Tide> {
    chart(values, |tide: &Tide| tide.0).line("Tide", |tide| tide.1)
}

// Each day is unlike the one before it.
fn catches(days: usize) -> Chart<Tide> {
    let caught = |at: usize| (tide(at).0, (at * 37 % 80) as f32 + 20.0);
    let caught = signal((0..days).map(caught).collect::<Vec<Tide>>());
    chart(caught, |day: &Tide| day.0).bars("Catch", |day| day.1)
}

fn tide(at: usize) -> Tide {
    let day = Date::new(2026, 3, 2).expect("a day").add_days(at as i32);
    (day, ((at as f32) * 0.05).sin() * 40.0 + 60.0)
}

fn tides(count: usize) -> Vec<Tide> {
    (0..count).map(tide).collect()
}

fn harbor(pins: usize, camera: MapCamera) -> Element {
    let tile = blank([256, 256], SEA);
    let tiles = Tiles::new(move |_| tile.clone().into());
    let places = (0..pins).map(|at| {
        let (across, down) = (at % 10, at / 10);
        Place::new(
            HARBOR.latitude + down as f64 * 0.004 - 0.02,
            HARBOR.longitude + across as f64 * 0.006 - 0.03,
        )
    });
    let map = places.fold(map(tiles, camera), |map, place| {
        let pin = row().size(20.0, 20.0).radius(10.0).background(Rgba::BLACK);
        map.pin(place, pin)
    });
    column().fill().background(SEA).child(map)
}

fn notes(lines: usize) -> String {
    let mut text = String::new();
    for line in 0..lines {
        let line = match line % 4 {
            0 => "# The tide of today\n\n",
            1 => {
                "It comes in at **eleven**, and *leaves* the boats at the quay by the evening.\n\n"
            }
            2 => "- [ ] Ask at the [harbor](https://harbor.example) for a lantern\n",
            _ => "- A rope, and `two` oars\n\n",
        };
        text.write_str(line).expect("a text takes all");
    }
    text
}
