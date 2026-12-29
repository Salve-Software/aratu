//! Elements at places of a map. They keep their size, and only those near what is seen are made.

use std::hash::Hash;
use std::rc::Rc;

use aratu_geo::{Bounds, Place};
use aratu_ui::{
    Element, Insets, IntoItems, Memo, Signal, background, column, effect, is_right_to_left, memo,
    signal, spawn, untrack,
};

use crate::camera::MapCamera;
use crate::clusters::{Cluster, Clusters, step_of};
use crate::cover::Sight;
use crate::ground::around_the_middle;
use crate::look::Look;
use crate::mercator::{Point, width_at};

const MADE_AHEAD: f64 = 64.0;
const FARTHEST_FROM_ORIGIN: f64 = 8_192.0;
const ROOM_AROUND: f32 = 64.0;
const NEAREST: f64 = 22.0;

pub(crate) type ClusterView = Rc<dyn Fn(usize) -> Element>;
pub(crate) type MakePins = Box<dyn FnOnce(Option<ClusterView>) -> Element>;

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

    pub(crate) fn zoom(self) -> f64 {
        self.board.get().zoom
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
    ) -> MakePins {
        let items = memo(items.into_item_reader());
        Box::new(move |cluster| {
            let points = memo(move || {
                let point = |item: &T| Point::from(place(item));
                items.with(|items| items.iter().map(point).collect::<Vec<_>>())
            });
            let is_clustered = cluster.is_some();
            let clusters = if is_clustered {
                in_background(points)
            } else {
                alone(points)
            };
            let (sight, camera) = (self.sight(), self.camera);
            let step = memo(move || {
                if is_clustered {
                    step_of(camera.zoom())
                } else {
                    NEAREST
                }
            });
            let near = move || {
                let (sight, step) = (sight.get(), step.get());
                let mut near: Vec<Cluster> = clusters.with(|clusters| {
                    let near = clusters.at(step).iter();
                    near.filter(|cluster| sight.shows(cluster.point))
                        .copied()
                        .collect()
                });
                near.sort_by(|one, other| one.point.y.total_cmp(&other.point.y));
                items.with(|items| {
                    let shown =
                        |cluster: Cluster| Some((items.get(cluster.first)?.clone(), cluster));
                    near.into_iter().filter_map(shown).collect::<Vec<_>>()
                })
            };
            let one = move |shown: Signal<(T, Cluster)>| {
                let at = move || shown.with(|(_, cluster)| cluster.point);
                let cluster = cluster
                    .as_ref()
                    .filter(|_| shown.with_untracked(|(_, it)| it.count > 1));
                let view = if let Some(view) = cluster {
                    self.opened_by_a_tap(shown.with_untracked(|(_, it)| *it), view)
                } else {
                    let item = signal(shown.with_untracked(|(item, _)| item.clone()));
                    effect(move || shown.with(|(new, _)| item.set(new.clone())));
                    pin(item)
                };
                self.at(at, view)
            };
            let key = move |(item, cluster): &(T, Cluster)| (key(item), cluster.count);
            self.layer().each(near, key, one)
        })
    }

    fn opened_by_a_tap(self, cluster: Cluster, view: &ClusterView) -> Element {
        let camera = self.camera;
        let open = move || {
            let south_west = Point {
                x: cluster.low.x,
                y: cluster.high.y,
            };
            let north_east = Point {
                x: cluster.high.x,
                y: cluster.low.y,
            };
            let bounds = Bounds::new(south_west.place(), north_east.place());
            camera.take_apart(bounds, Insets::all(ROOM_AROUND));
        };
        column().center().child(view(cluster.count)).on_tap(open)
    }
}

fn alone(points: Memo<Vec<Point>>) -> Memo<Clusters> {
    memo(move || points.with(|points| Clusters::of_none(points)))
}

fn in_background(points: Memo<Vec<Point>>) -> Memo<Clusters> {
    let made = signal(Clusters::default());
    effect(move || {
        let points = points.get();
        spawn(async move {
            made.set(background(move || Clusters::new(&points)).await);
        });
    });
    memo(move || made.get())
}
