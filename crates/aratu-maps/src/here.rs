//! Where the user is.

use aratu_geo::Place;
use aratu_ui::{Element, HitTest, Rgba, Shadow, column, memo, row, show};

use crate::mercator::{Point, width_at, width_of_meter};
use crate::pins::Pins;

const BLUE: Rgba = Rgba::rgb(10, 122, 255);
const DOT: f32 = 22.0;
const RING: f32 = 3.0;
const LARGEST_CIRCLE: f64 = 8_192.0;

pub(crate) fn here(pins: Pins, here: impl Fn() -> Option<(Place, f64)> + 'static) -> Element {
    let here = memo(here);
    let point = memo(move || {
        let place = here.get().map(|(place, _)| place);
        place.map(Point::from).unwrap_or_default()
    });
    let side = move || {
        here.get().map_or(0.0, |(place, meters)| {
            let side = 2.0 * meters * width_of_meter(place) * width_at(pins.zoom());
            side.min(LARGEST_CIRCLE) as f32
        })
    };
    let mark = move || {
        let around = row().width(side).height(side).radius(LARGEST_CIRCLE as f32);
        let around = around.shrink(0.0).background(BLUE.with_opacity(0.16));
        let dot = row().absolute().size(DOT, DOT).radius(DOT / 2.0);
        let dot = dot.background(BLUE).border(RING, Rgba::WHITE);
        let dot = dot.shadow(Shadow::new(4.0));
        column().center().child(around).child(dot)
    };
    let mark = show(move || here.get().is_some(), mark).hit_test(HitTest::Nothing);
    pins.layer().child(pins.at(move || point.get(), mark))
}
