//! Elements at places of a map. They keep their size, and only those near what is seen are made.

use std::hash::Hash;

use aratu_geo::Place;
use aratu_ui::{
    Element, IntoItems, Memo, Signal, column, effect, is_right_to_left, memo, signal, untrack,
};

use crate::camera::MapCamera;
use crate::cover::Sight;
use crate::ground::around_the_middle;
use crate::look::Look;
use crate::mercator::{Point, width_at};

const MADE_AHEAD: f64 = 64.0;
const FARTHEST_FROM_ORIGIN: f64 = 8_192.0;

// How the map is turned, and a point near its middle that pins have their places from. A map that is
// dragged moves that point, and none of them.
#[derive(Clone, Copy, PartialEq)]
struct Board {
    origin: Point,
    zoom: f64,
    bearing: f64,
}

impl Board {
    fn look(self) -> Look {
        Look {
            middle: self.origin,
            zoom: self.zoom,
            bearing: self.bearing,
        }
    }

    fn place_of(self, point: Point) -> [f32; 2] {
        let place = self.look().on_screen(point.nearest_to(self.origin));
        place.map(|side| side as f32)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Pins {
    camera: MapCamera,
    board: Memo<Board>,
}

impl Pins {
    pub(crate) fn new(camera: MapCamera) -> Self {
        let mut origin = untrack(|| camera.look.get()).middle;
        let board = memo(move || {
            let look = camera.look.get();
            let [across, down] = look.middle.away_from(origin);
            if across.hypot(down) * width_at(look.zoom) > FARTHEST_FROM_ORIGIN {
                origin = look.middle;
            }
            Board {
                origin,
                zoom: look.zoom,
                bearing: look.bearing,
            }
        });
        Self { camera, board }
    }

    pub(crate) fn layer(self) -> Element {
        let (look, board) = (self.camera.look, self.board);
        around_the_middle().offset(move || {
            let origin = look.get().on_screen(board.get().origin);
            origin.map(|side| side as f32)
        })
    }

    pub(crate) fn at(self, point: impl Fn() -> Point + 'static, pin: Element) -> Element {
        let board = self.board;
        let pin = if untrack(is_right_to_left) {
            column().right_to_left().child(pin)
        } else {
            pin
        };
        column()
            .absolute()
            .size(0.0, 0.0)
            .left(0.0)
            .top(0.0)
            .center()
            .offset(move || board.get().place_of(point()))
            .child(pin.shrink(0.0))
    }

    // It changes only as a map goes out of what is made, so that a map that is dragged asks no pin.
    fn sight(self) -> Memo<Sight> {
        let camera = self.camera;
        let mut made: Option<(Look, [f32; 2])> = None;
        memo(move || {
            let (look, room) = (camera.look.get(), camera.room.get());
            let is_near = |(of, in_room): &(Look, [f32; 2])| {
                let [across, down] = look.on_screen(of.middle);
                let is_as_large = (look.zoom - of.zoom).abs() < 0.25 && *in_room == room;
                is_as_large && look.bearing == of.bearing && across.hypot(down) < MADE_AHEAD
            };
            let (look, room) = *made.insert(made.filter(is_near).unwrap_or((look, room)));
            Sight::new(look, room, 2.0 * MADE_AHEAD)
        })
    }

    pub(crate) fn of_items<T: Clone + PartialEq + 'static, K: Hash + 'static, Kind>(
        self,
        items: impl IntoItems<T, Kind>,
        key: impl Fn(&T) -> K + 'static,
        place: impl Fn(&T) -> Place + 'static,
        pin: impl Fn(Signal<T>) -> Element + 'static,
    ) -> Element {
        let items = memo(items.into_item_reader());
        let points = memo(move || {
            let point = |item: &T| Point::from(place(item));
            items.with(|items| items.iter().map(point).collect::<Vec<_>>())
        });
        let sight = self.sight();
        let near = move || {
            let sight = sight.get();
            let mut near: Vec<(usize, Point)> = points.with(|points| {
                let points = points.iter().copied().enumerate();
                points.filter(|(_, point)| sight.shows(*point)).collect()
            });
            near.sort_by(|(_, one), (_, other)| one.y.total_cmp(&other.y));
            items.with(|items| {
                let shown = |(at, point): (usize, Point)| Some((items.get(at)?.clone(), point));
                near.into_iter().filter_map(shown).collect::<Vec<_>>()
            })
        };
        let one = move |shown: Signal<(T, Point)>| {
            let item = signal(shown.with_untracked(|(item, _)| item.clone()));
            effect(move || shown.with(|(new, _)| item.set(new.clone())));
            self.at(move || shown.with(|(_, point)| *point), pin(item))
        };
        self.layer()
            .each(near, move |(item, _): &(T, Point)| key(item), one)
    }
}
