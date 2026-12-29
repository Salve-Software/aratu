//! A map of tiles that a finger moves, with pins, lines and areas on it. Aratu draws it itself, so it is
//! the same on every system, and needs the tiles of somebody who makes them.

mod board;
mod camera;
mod clusters;
mod cover;
mod ground;
mod hands;
mod here;
mod look;
mod mercator;
mod motion;
mod outside;
mod pins;
mod shapes;
mod tiles;
mod words;

use std::hash::Hash;
use std::rc::Rc;

pub use aratu_geo::{Bounds, Place};
use aratu_ui::canvas::Stroke;
use aratu_ui::{Element, HitTest, IntoItems, IntoProp, Rgba, Signal, column, row, text};
pub use camera::MapCamera;
pub use outside::{open_in_maps, open_way_to};
use pins::{ClusterView, MakePins, Pins};
use shapes::{Ink, Shape};
pub use tiles::{Tile, Tiles};

const ZOOMS_WITHOUT_TILES: f64 = 2.0;
const INK: Rgba = Rgba::rgb(60, 60, 60);

/// A map that is being described. It becomes an element when it is given to a parent.
#[must_use = "a map does nothing until it is a child of an element"]
pub struct Map {
    tiles: Tiles,
    camera: MapCamera,
    pins: Pins,
    shapes: Vec<Box<dyn Fn() -> Shape>>,
    over: Vec<Over>,
    on_tap: Option<Box<dyn FnMut(Place)>>,
    on_long_press: Option<Box<dyn FnMut(Place)>>,
}

enum Over {
    Element(Element),
    Some(Vec<Element>),
    Pins(MakePins, Option<ClusterView>),
}

impl Over {
    fn element(self, pins: Pins) -> Element {
        match self {
            Self::Element(element) => element,
            Self::Some(some) => pins.layer().children(some),
            Self::Pins(make, cluster) => make(cluster),
        }
    }
}

/// A map, which a finger drags and throws, two zoom and turn, and two quick taps bring nearer. It fills the
/// element that it is in.
pub fn map(tiles: Tiles, camera: MapCamera) -> Map {
    Map {
        tiles,
        camera,
        pins: Pins::new(camera),
        shapes: Vec::new(),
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
        if let Some(Over::Some(pins)) = self.over.last_mut() {
            pins.push(pin);
        } else {
            self.over.push(Over::Some(vec![pin]));
        }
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
        let make = self.pins.of_items(items, key, place, pin);
        self.over.push(Over::Pins(make, None));
        self
    }

    /// Has one element stand for the last `pins` where they would lie on each other: it is made of how many
    /// there are, and a tap on it goes to where they are apart.
    pub fn in_clusters(mut self, cluster: impl Fn(usize) -> Element + 'static) -> Self {
        let mut pins = self.over.iter_mut().rev();
        let pins = pins.find_map(|over| match over {
            Over::Pins(_, cluster) => Some(cluster),
            Over::Element(_) | Over::Some(_) => None,
        });
        if let Some(pins) = pins {
            *pins = Some(Rc::new(cluster));
        }
        self
    }

    /// Draws a line from place to place, as a way or a border. It is as wide at any zoom, and under the pins.
    pub fn line<PlacesKind, ColorKind>(
        self,
        places: impl IntoItems<Place, PlacesKind>,
        stroke: Stroke,
        color: impl IntoProp<Rgba, ColorKind>,
    ) -> Self {
        let color = color.into_reader();
        self.shape(places, move || Ink::Line(stroke.clone(), color()))
    }

    /// Fills what is inside of a line from place to place and back to the first, as a zone. A `line` around
    /// the same places is its border.
    pub fn area<PlacesKind, ColorKind>(
        self,
        places: impl IntoItems<Place, PlacesKind>,
        color: impl IntoProp<Rgba, ColorKind>,
    ) -> Self {
        let color = color.into_reader();
        self.shape(places, move || Ink::Area(color()))
    }

    fn shape<Kind>(
        mut self,
        places: impl IntoItems<Place, Kind>,
        ink: impl Fn() -> Ink + 'static,
    ) -> Self {
        let places = places.into_item_reader();
        self.shapes.push(Box::new(move || Shape {
            points: places().into_iter().map(Into::into).collect(),
            ink: ink(),
        }));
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

    /// Shows where the user is, once that is known: the place, and how many meters it may be off, as
    /// `follow` of `location` tells both.
    pub fn here(mut self, here: impl Fn() -> Option<(Place, f64)> + 'static) -> Self {
        self.over.push(Over::Element(here::here(self.pins, here)));
        self
    }
}

impl From<Map> for Element {
    fn from(map: Map) -> Self {
        let Map {
            tiles,
            camera,
            pins,
            shapes,
            over,
            on_tap,
            on_long_press,
            ..
        } = map;
        let shapes = (!shapes.is_empty()).then(|| {
            let shapes = move || shapes.iter().map(|shape| shape()).collect();
            shapes::layer(camera, shapes)
        });
        let over = shapes
            .into_iter()
            .chain(over.into_iter().map(|over| over.element(pins)));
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
