//! Places on a map and in a list, and a sheet with the one that is tapped. The sample draws its own map,
//! where an app has `Tiles::url`.

use aratu::canvas::Stroke;
use aratu::images::blank;
use aratu::maps::{MapCamera, Place, Tiles, map, open_way_to};
use aratu::prelude::*;

#[derive(Clone, Copy, PartialEq)]
struct Spot {
    name: &'static str,
    about: &'static str,
    place: Place,
}

const fn spot(name: &'static str, about: &'static str, north: f64, east: f64) -> Spot {
    let place = Place::new(north, east);
    Spot { name, about, place }
}

const SPOTS: [Spot; 4] = [
    spot(
        "Harbor",
        "Boats leave at seven, nine and noon.",
        10.028,
        -29.985,
    ),
    spot(
        "Lighthouse",
        "Open until sunset, 142 steps.",
        10.041,
        -29.951,
    ),
    spot(
        "Rock pools",
        "Only at low tide. Mind the crabs.",
        9.988,
        -29.962,
    ),
    spot("Long beach", "Shade, water and a kiosk.", 9.979, -30.013),
];
const SHORE: [(f64, f64); 10] = [
    (10.048, -29.946),
    (10.030, -29.941),
    (10.008, -29.952),
    (9.984, -29.954),
    (9.968, -29.982),
    (9.966, -30.019),
    (9.982, -30.034),
    (10.004, -30.012),
    (10.026, -29.998),
    (10.045, -29.966),
];
const TRAIL: [(f64, f64); 5] = [
    (10.028, -29.985),
    (10.021, -29.969),
    (10.003, -29.967),
    (9.996, -29.992),
    (9.979, -30.013),
];

pub(crate) fn sample() -> Element {
    let (chosen, is_open) = (signal(SPOTS[0]), signal(false));
    let camera = MapCamera::new(SPOTS[0].place, 12.0);
    camera.show(SPOTS.map(|spot| spot.place), Insets::all(48.0));
    let go_to = move |spot: Spot| {
        camera.go_to(spot.place, 14.0);
        chosen.set(spot);
        is_open.set(true);
    };
    let pin = move |spot: Signal<Spot>| {
        let is_chosen = move || is_open.get() && chosen.get() == spot.get();
        pin(is_chosen)
            .accessibility_label(move || spot.get().name)
            .on_tap(move || go_to(spot.get_untracked()))
    };
    let sea = Tiles::new(|_| blank([1, 1], theme::field()).into());
    let place = |(north, east): &(f64, f64)| Place::new(*north, *east);
    let [shore, trail] =
        [&SHORE[..], &TRAIL].map(|line| line.iter().map(place).collect::<Vec<_>>());
    let dashes = Stroke::new(3.0).dashed([6.0, 5.0]);
    let island = map(sea, camera)
        .area(shore, theme::surface)
        .line(trail, dashes, theme::muted_text)
        .pins(SPOTS.to_vec(), |spot| spot.name, |spot| spot.place, pin);
    let row = move |spot: Signal<Spot>| {
        let row = list_row(move || spot.get().name).subtitle(move || spot.get().about);
        row.on_tap(move || go_to(spot.get_untracked())).into()
    };
    let rows = list_of(SPOTS.to_vec(), |spot| spot.name, row);
    let content = column()
        .child(column().flex(2.0).child(island))
        .child(column().flex(1.0).child(rows))
        .child(sheet(is_open, move || about(chosen.get_untracked())));
    page("The island").filled_by(content).into()
}

fn pin(is_chosen: impl Fn() -> bool + 'static) -> Element {
    let dot = row()
        .size(18.0, 18.0)
        .radius(9.0)
        .background(theme::accent)
        .border(3.0, Rgba::WHITE)
        .shadow(Shadow::new(4.0))
        .scale(move || if is_chosen() { 1.5 } else { 1.0 });
    column().padding(13.0).child(dot)
}

fn about(spot: Spot) -> Element {
    let way = button("Show the way").on_tap(move || open_way_to(spot.place));
    column()
        .gap(12.0)
        .child(heading(spot.name))
        .child(body(spot.about))
        .child(way)
}
