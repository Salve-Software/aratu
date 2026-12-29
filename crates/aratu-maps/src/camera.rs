//! What is seen of the earth, which a finger and the app both change.

use aratu_geo::{Bounds, Place};
use aratu_ui::{
    Curve, Insets, Memo, Signal, animate, batch, display_scale, effect, memo,
    prefers_reduced_motion, signal, stop_animation, untrack,
};

use crate::board::Board;
use crate::look::Look;
use crate::mercator::{Point, width_at, zoom_of_width};
use crate::motion::{Motion, Way};

const ZOOMS: [f64; 2] = [0.0, 22.0];
const NEAREST_TO_SHOW: f64 = 16.0;

/// Where a map looks: the place in its middle, how near that is, and which way is up. It is the same for
/// all who have a copy.
#[derive(Clone, Copy)]
pub struct MapCamera {
    pub(crate) look: Signal<Look>,
    pub(crate) room: Signal<[f32; 2]>,
    pub(crate) board: Memo<Board>,
    zooms: Signal<[f64; 2]>,
    motion: Signal<Option<Motion>>,
    part: Signal<f32>,
    wanted: Signal<Option<(Bounds, Insets)>>,
}

impl MapCamera {
    /// Looks at a place from a zoom: from 4 a country is seen, from 11 a city, and from 16 a street. Make
    /// it while the screen is described, as a signal.
    pub fn new(place: Place, zoom: f64) -> Self {
        let look = Look {
            middle: place.into(),
            zoom,
            bearing: 0.0,
        };
        let (now, mut origin) = (signal(look), look.middle);
        let board = memo(move || {
            let board = Board::under(now.get(), origin);
            origin = board.origin;
            board
        });
        let camera = Self {
            look: now,
            room: signal([0.0, 0.0]),
            board,
            zooms: signal(ZOOMS),
            motion: signal(None),
            part: signal(0.0),
            wanted: signal(None),
        };
        effect(move || {
            let part = camera.part.get();
            if let Some(motion) = camera.motion.get_untracked() {
                camera.turn(motion.at(part.into()));
            }
        });
        effect(move || {
            camera.room.with(|_| ());
            match camera.wanted.get_untracked() {
                Some((bounds, insets)) if camera.has_room() => {
                    camera.wanted.set(None);
                    camera.turn(camera.look_at_all(bounds, insets, NEAREST_TO_SHOW));
                }
                _ => camera.turn(camera.look.get_untracked()),
            }
        });
        camera
    }

    pub(crate) fn place_along(self, point: Point) -> [f32; 2] {
        let (look, board) = (self.look.get(), self.board.get());
        let (origin, beside) = (look.on_screen(board.origin), board.place_of(point));
        let scale = f64::from(display_scale());
        let whole = |side: f64| (side * scale).round() / scale;
        [0, 1].map(|axis| (whole(origin[axis]) + beside[axis]) as f32)
    }

    fn has_room(self) -> bool {
        self.room.get_untracked().iter().all(|side| *side > 0.0)
    }

    pub(crate) fn limit(self, zooms: [f64; 2]) {
        self.zooms.set(zooms);
        self.turn(self.look.get_untracked());
    }

    fn kept(self, look: Look) -> Look {
        if !self.has_room() {
            return look;
        }
        let [least, most] = self.zooms.get_untracked();
        look.within(&(least..=most), self.room.get_untracked())
    }

    pub(crate) fn turn(self, look: Look) {
        self.look.set(self.kept(look));
    }

    pub(crate) fn is_moving(self) -> bool {
        self.motion.with_untracked(Option::is_some) && self.part.get_untracked() < 1.0
    }

    pub(crate) fn stop(self) {
        stop_animation(self.part);
        self.motion.set(None);
    }

    pub(crate) fn begin(self, motion: Motion) {
        batch(|| {
            self.motion.set(Some(motion));
            self.part.set(0.0);
        });
        animate(self.part, 1.0, (motion.seconds() as f32, Curve::LINEAR)).essential();
    }

    pub(crate) fn look_in(self, seconds: f64) -> Option<Look> {
        let motion = self.motion.get()?;
        let part = f64::from(self.part.get()) + seconds / motion.seconds().max(1e-3);
        Some(self.kept(motion.at(part.min(1.0))))
    }

    pub(crate) fn end_of_way(self) -> Option<Look> {
        Some(self.kept(self.motion.get()?.at(1.0)))
    }

    fn go(self, to: Look) {
        let from = self.look.get_untracked();
        self.stop();
        if untrack(prefers_reduced_motion) || !self.has_room() {
            return self.turn(to);
        }
        let way = Way::new(from, self.kept(to), self.room.get_untracked());
        self.begin(Motion::Way(way));
    }

    /// Returns the place in the middle of the map. Reactive, as are the zoom, the bearing and the bounds.
    pub fn place(self) -> Place {
        self.look.get().middle.place()
    }

    /// Returns how near it is: each one more is twice as near.
    pub fn zoom(self) -> f64 {
        self.look.get().zoom
    }

    /// Returns which way is up, in degrees clockwise from the north.
    pub fn bearing(self) -> f64 {
        self.look.get().bearing.to_degrees().rem_euclid(360.0)
    }

    /// Returns the box around all that is seen.
    pub fn bounds(self) -> Bounds {
        let (look, room) = (self.look.get(), self.room.get());
        let [across, down] = look.reach(room);
        let corner = |x: f64, y: f64| Point { x, y }.place();
        let Point { x, y } = look.middle;
        let (north, south) = ((y - down).max(0.0), (y + down).min(1.0));
        let (mut south_west, mut north_east) =
            (corner(x - across, south), corner(x + across, north));
        if across >= 0.5 {
            (south_west.longitude, north_east.longitude) = (-180.0, 180.0);
        }
        Bounds::new(south_west, north_east)
    }

    /// Looks at another place at once.
    pub fn set(self, place: Place, zoom: f64) {
        self.stop();
        self.wanted.set(None);
        self.turn(Look {
            middle: place.into(),
            zoom,
            ..self.look.get_untracked()
        });
    }

    /// Goes to another place. If that is far away, the way there shows both.
    pub fn go_to(self, place: Place, zoom: f64) {
        self.go(Look {
            middle: place.into(),
            zoom,
            ..self.look.get_untracked()
        });
    }

    pub(crate) fn step(self, zooms: f64) {
        let look = self.look.get_untracked();
        self.go(Look {
            zoom: look.zoom + zooms,
            ..look
        });
    }

    /// Turns the map until a direction is up, in degrees clockwise from the north: 0 for a compass that
    /// is tapped.
    pub fn turn_to(self, bearing: f64) {
        self.go(Look {
            bearing: bearing.to_radians(),
            ..self.look.get_untracked()
        });
    }

    /// Goes to where all of some places are seen, with room at the sides, as for what lies over the map.
    /// It is there at once while the map is not on the screen yet.
    pub fn show(self, places: impl IntoIterator<Item = Place>, room: Insets) {
        let Some(bounds) = Bounds::around(places) else {
            return;
        };
        if self.has_room() {
            self.go(self.look_at_all(bounds, room, NEAREST_TO_SHOW));
        } else {
            self.wanted.set(Some((bounds, room)));
        }
    }

    pub(crate) fn take_apart(self, bounds: Bounds, room: Insets) {
        let [_, nearest] = self.zooms.get_untracked();
        self.go(self.look_at_all(bounds, room, nearest));
    }

    fn look_at_all(self, bounds: Bounds, insets: Insets, nearest: f64) -> Look {
        let now = self.look.get_untracked();
        let corners = [bounds.south_west, bounds.north_east].map(Point::from);
        let north_east = Point {
            x: corners[0].x + (corners[1].x - corners[0].x).rem_euclid(1.0),
            ..corners[1]
        };
        let middle = Point {
            x: f64::midpoint(corners[0].x, north_east.x),
            y: f64::midpoint(corners[0].y, north_east.y),
        };
        let turned = Look {
            middle,
            zoom: 0.0,
            ..now
        };
        let points = [
            corners[0],
            north_east,
            Point {
                x: corners[0].x,
                y: north_east.y,
            },
            Point {
                x: north_east.x,
                y: corners[0].y,
            },
        ];
        let [mut wide, mut high] = [0.0_f64; 2];
        for [x, y] in points.map(|point| turned.on_screen(point)) {
            (wide, high) = (wide.max(2.0 * x.abs()), high.max(2.0 * y.abs()));
        }
        let [width, height] = self.room.get_untracked().map(f64::from);
        let across = (width - f64::from(insets.left + insets.right)).max(1.0);
        let down = (height - f64::from(insets.top + insets.bottom)).max(1.0);
        let times = (across / wide.max(1e-12)).min(down / high.max(1e-12));
        let zoom = zoom_of_width(width_at(0.0) * times).min(nearest);
        let aside = [
            f64::from(insets.left - insets.right) / 2.0,
            f64::from(insets.top - insets.bottom) / 2.0,
        ];
        Look { zoom, ..turned }.dragged(aside)
    }

    /// Returns the place that is at a point of the map, from its top left corner.
    pub fn place_at(self, point: [f32; 2]) -> Place {
        let room = self.room.get_untracked();
        self.place_from_middle([0, 1].map(|side| point[side] - room[side] / 2.0))
    }

    pub(crate) fn place_from_middle(self, point: [f32; 2]) -> Place {
        let look = self.look.get_untracked();
        look.at(point.map(f64::from)).place()
    }

    /// Returns where a place is on the map, from its top left corner. Reactive.
    pub fn point_of(self, place: Place) -> [f32; 2] {
        let (look, room) = (self.look.get(), self.room.get());
        let point = Point::from(place).nearest_to(look.middle);
        let on_screen = look.on_screen(point);
        [0, 1].map(|side| on_screen[side] as f32 + room[side] / 2.0)
    }
}
