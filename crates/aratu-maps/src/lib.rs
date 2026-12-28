//! A map of tiles that a finger moves, with pins on it. Aratu draws it itself, so it is the same on every
//! system, and needs the tiles of somebody who makes them.

mod camera;
mod cover;
mod ground;
mod hands;
mod look;
mod mercator;
mod motion;
mod pins;
mod tiles;
mod words;

use std::hash::Hash;

pub use aratu_geo::{Bounds, Place};
use aratu_ui::{Element, HitTest, IntoItems, IntoProp, Rgba, Signal, column, row, text};
pub use camera::MapCamera;
use pins::Pins;
pub use tiles::{Tile, Tiles};

const ZOOMS_WITHOUT_TILES: f64 = 2.0;
const INK: Rgba = Rgba::rgb(60, 60, 60);

/// A map that is being described. It becomes an element when it is given to a parent.
#[must_use = "a map does nothing until it is a child of an element"]
pub struct Map {
    tiles: Tiles,
    camera: MapCamera,
    pins: Pins,
    over: Vec<Element>,
    on_tap: Option<Box<dyn FnMut(Place)>>,
    on_long_press: Option<Box<dyn FnMut(Place)>>,
}

/// A map, which a finger drags and throws, two zoom and turn, and two quick taps bring nearer. It fills the
/// element that it is in.
pub fn map(tiles: Tiles, camera: MapCamera) -> Map {
    Map {
        tiles,
        camera,
        pins: Pins::new(camera),
        over: Vec::new(),
        on_tap: None,
        on_long_press: None,
    }
}

impl Map {
    /// Puts an element at a place, or at one that a signal changes. It has the place in its middle, and
    /// `.slide([0.0, -0.5])` has it stand there. It is as large at any zoom, and over what came before.
    pub fn pin<Kind>(mut self, place: impl IntoProp<Place, Kind>, pin: Element) -> Self {
        let place = place.into_reader();
        let pin = self.pins.at(move || place().into(), pin);
        self.over.push(self.pins.layer().child(pin));
        self
    }

    /// Puts an element at the place of each item, those in the south over those in the north. Only the ones
    /// near what is seen are made, so there may be thousands. The key is as in `each`.
    pub fn pins<T: Clone + PartialEq + 'static, K: Hash + 'static, Kind>(
        mut self,
        items: impl IntoItems<T, Kind>,
        key: impl Fn(&T) -> K + 'static,
        place: impl Fn(&T) -> Place + 'static,
        pin: impl Fn(Signal<T>) -> Element + 'static,
    ) -> Self {
        self.over.push(self.pins.of_items(items, key, place, pin));
        self
    }

    /// Called with the place that is tapped. A pin with an `on_tap` keeps its taps, and of two quick ones,
    /// which zoom, only the first is told.
    pub fn on_tap(mut self, tap: impl FnMut(Place) + 'static) -> Self {
        self.on_tap = Some(Box::new(tap));
        self
    }

    /// Called with a place on which a finger was held, as to put a pin there.
    pub fn on_long_press(mut self, press: impl FnMut(Place) + 'static) -> Self {
        self.on_long_press = Some(Box::new(press));
        self
    }
}

impl From<Map> for Element {
    fn from(map: Map) -> Self {
        let Map {
            tiles,
            camera,
            over,
            on_tap,
            on_long_press,
            ..
        } = map;
        let farthest = f64::from(*tiles.zooms.end()) + ZOOMS_WITHOUT_TILES;
        camera.limit([0.0, farthest]);
        let credit = tiles.credit.clone().map(credit);
        let content = column()
            .fill()
            .clip()
            .left_to_right()
            .measure(camera.room)
            .child(ground::tiles(&tiles, camera));
        let mut content = hands::moved_by_hand(content, camera, on_tap).children(over);
        if let Some(mut press) = on_long_press {
            content = content.on_long_press_at(move |at| press(camera.place_from_middle(at.about)));
        }
        match credit {
            Some(credit) => content.child(credit),
            None => content,
        }
    }
}

fn credit(words: String) -> Element {
    let words = text(words).font_size(10.0).color(INK);
    row()
        .absolute()
        .right(0.0)
        .bottom(0.0)
        .padding_horizontal(4.0)
        .padding_vertical(2.0)
        .background(Rgba::WHITE.with_opacity(0.75))
        .hit_test(HitTest::Nothing)
        .child(words)
}

#[cfg(test)]
mod tests;
