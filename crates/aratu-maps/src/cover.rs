//! Which tiles a map needs, and which of those that are there stand for the others until they are.

use std::ops::RangeInclusive;

use crate::look::Look;
use crate::mercator::{Point, width_at};
use crate::tiles::Tile;

const MOST_TILES: usize = 256;
const FARTHEST_IN_A_SHEET: i32 = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Spot {
    pub(crate) z: u8,
    pub(crate) x: i32,
    pub(crate) y: i32,
}

impl Spot {
    pub(crate) fn tile(self) -> Tile {
        Tile {
            z: self.z,
            x: self.x.rem_euclid(1 << self.z) as u32,
            y: self.y as u32,
        }
    }

    fn above(self, zooms: u8) -> Self {
        Self {
            z: self.z - zooms,
            x: self.x >> zooms,
            y: self.y >> zooms,
        }
    }

    fn parts(self) -> [Self; 4] {
        [[0, 0], [1, 0], [0, 1], [1, 1]].map(|[across, down]| Self {
            z: self.z + 1,
            x: 2 * self.x + across,
            y: 2 * self.y + down,
        })
    }
}

// The tiles of a zoom that are shown together, with places from one of them on: from the corner of the
// earth they would be rough, and in two sheets there would be a line between them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Sheet {
    pub(crate) z: u8,
    origin: [i32; 2],
}

impl Sheet {
    pub(crate) fn near(middle: Point, z: u8, before: &[Self]) -> Self {
        let count = f64::from(z).exp2();
        let origin = [middle.x, middle.y].map(|side| (side * count).floor() as i32);
        let is_near = |sheet: &&Self| {
            let far = [0, 1].map(|axis| (sheet.origin[axis] - origin[axis]).abs());
            sheet.z == z && far.iter().all(|far| *far < FARTHEST_IN_A_SHEET)
        };
        before
            .iter()
            .find(is_near)
            .copied()
            .unwrap_or(Self { z, origin })
    }

    pub(crate) fn point(self) -> Point {
        let count = f64::from(self.z).exp2();
        let [x, y] = self.origin.map(|side| f64::from(side) / count);
        Point { x, y }
    }

    pub(crate) fn place_of(self, spot: Spot) -> [i32; 2] {
        [spot.x - self.origin[0], spot.y - self.origin[1]]
    }
}

pub(crate) fn zoom_of_tiles(look: Look, side: f32, zooms: &RangeInclusive<u8>) -> u8 {
    let zoom = (width_at(look.zoom) / f64::from(side)).log2().round();
    let (least, most) = (f64::from(*zooms.start()), f64::from(*zooms.end()));
    zoom.clamp(least, most) as u8
}

// What is seen of the map, and so many points around it.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Sight {
    look: Look,
    room: [f32; 2],
}

impl Sight {
    pub(crate) fn new(look: Look, room: [f32; 2], around: f64) -> Self {
        let room = room.map(|side| (f64::from(side) + 2.0 * around) as f32);
        Self { look, room }
    }

    fn distance_if_seen(self, spot: Spot) -> Option<f64> {
        let count = f64::from(spot.z).exp2();
        let (sin, cos) = self.look.bearing.sin_cos();
        let half = width_at(self.look.zoom) / count / 2.0 * (sin.abs() + cos.abs());
        let [x, y] = [spot.x, spot.y].map(|side| (f64::from(side) + 0.5) / count);
        let [across, down] = self.look.on_screen(Point { x, y });
        let [wide, high] = self.room.map(|side| f64::from(side) / 2.0 + half);
        (across.abs() < wide && down.abs() < high).then(|| across.hypot(down))
    }

    pub(crate) fn shows(self, point: Point) -> bool {
        let on_screen = self.look.on_screen(point.nearest_to(self.look.middle));
        let mut sides = on_screen.iter().zip(self.room);
        sides.all(|(at, side)| at.abs() <= f64::from(side) / 2.0)
    }

    pub(crate) fn has(self, spot: Spot) -> bool {
        self.distance_if_seen(spot).is_some()
    }

    pub(crate) fn tiles(self, z: u8) -> Vec<Spot> {
        let count = f64::from(z).exp2();
        let (reach, middle) = (self.look.reach(self.room), self.look.middle);
        let range = |middle: f64, reach: f64| {
            let edge = |by: f64| ((middle + by) * count).floor() as i32;
            edge(-reach)..=edge(reach)
        };
        let mut spots = Vec::new();
        for y in range(middle.y, reach[1]).filter(|y| (0..1 << z).contains(y)) {
            for x in range(middle.x, reach[0]) {
                let spot = Spot { z, x, y };
                spots.extend(self.has(spot).then_some(spot));
            }
        }
        if spots.len() > MOST_TILES {
            self.sort_from_the_middle(&mut spots);
            spots.truncate(MOST_TILES);
        }
        spots
    }

    pub(crate) fn sort_from_the_middle(self, spots: &mut [Spot]) {
        let distance = |spot: &Spot| self.distance_if_seen(*spot).unwrap_or(f64::MAX);
        spots.sort_by(|one, other| distance(one).total_cmp(&distance(other)));
    }
}

pub(crate) fn under(spots: &[Spot], zooms: u8) -> Vec<Spot> {
    let mut under = Vec::new();
    for spot in spots {
        let spot = spot.above(zooms);
        if !under.contains(&spot) {
            under.push(spot);
        }
    }
    under
}

// The tiles of a map, in an order that stays while they do. Those of nearer zooms are over the others, which
// are not drawn once each place that is seen has its own.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Cover {
    pub(crate) z: u8,
    pub(crate) spots: Vec<Spot>,
    pub(crate) is_whole: bool,
}

impl Cover {
    pub(crate) fn new(
        z: u8,
        seen: &[Spot],
        wanted: Vec<Spot>,
        is_there: impl Fn(&Spot) -> bool,
    ) -> Self {
        let mut cover = Self {
            z,
            spots: wanted,
            is_whole: true,
        };
        for spot in seen.iter().filter(|spot| !is_there(spot)) {
            cover.is_whole = false;
            cover.add(spot.parts().into_iter().filter(&is_there));
        }
        cover
    }

    pub(crate) fn add(&mut self, spots: impl IntoIterator<Item = Spot>) {
        self.spots.extend(spots);
    }

    pub(crate) fn sorted(mut self) -> Self {
        self.spots.sort_unstable();
        self.spots.dedup();
        self
    }

    pub(crate) fn of_zoom(&self, z: u8) -> &[Spot] {
        let from = self.spots.partition_point(|spot| spot.z < z);
        let to = self.spots.partition_point(|spot| spot.z <= z);
        &self.spots[from..to]
    }
}

#[cfg(test)]
mod tests {
    use aratu_geo::Place;

    use super::*;

    const ROOM: [f32; 2] = [390.0, 700.0];

    fn look(zoom: f64, bearing: f64) -> Look {
        Look {
            middle: Place::new(-27.5954, -48.5480).into(),
            zoom,
            bearing,
        }
    }

    fn spot(z: u8, x: i32, y: i32) -> Spot {
        Spot { z, x, y }
    }

    #[test]
    fn all_that_is_seen_has_a_tile_and_little_more_has() {
        for bearing in [0.0, 0.4, 0.8, 2.3] {
            let look = look(13.0, bearing);
            let spots = Sight::new(look, ROOM, 0.0).tiles(13);
            let mut from_the_middle = spots.clone();
            Sight::new(look, ROOM, 0.0).sort_from_the_middle(&mut from_the_middle);
            assert_eq!(from_the_middle[0], spot(13, 2_991, 4_749));
            for (across, down) in [
                (0.0, 0.0),
                (-194.0, -349.0),
                (194.0, 349.0),
                (-194.0, 349.0),
            ] {
                let point = look.at([across, down]);
                let [x, y] = [point.x, point.y].map(|side| (side * 8_192.0).floor() as i32);
                assert!(
                    spots.contains(&spot(13, x, y)),
                    "{across}, {down} at {bearing}"
                );
            }
            assert!(spots.len() <= 15, "{} at {bearing}", spots.len());
        }
        let more = Sight::new(look(13.0, 0.0), ROOM, 128.0).tiles(13);
        assert!(more.len() > Sight::new(look(13.0, 0.0), ROOM, 0.0).tiles(13).len());
    }

    #[test]
    fn a_tile_is_shown_near_its_own_size() {
        let zoom = |zoom, side| zoom_of_tiles(look(zoom, 0.0), side, &(2..=16));
        assert_eq!(
            [12.4, 12.6, 1.0, 18.0].map(|at| zoom(at, 256.0)),
            [12, 13, 2, 16]
        );
        assert_eq!(zoom(12.4, 512.0), 11, "a large one has more in it");
    }

    #[test]
    fn beside_an_earth_is_another_one() {
        let far_east = Look {
            middle: Place::new(0.0, 179.9).into(),
            ..look(3.0, 0.0)
        };
        let spots = Sight::new(far_east, ROOM, 0.0).tiles(3);
        assert!(spots.contains(&spot(3, 8, 4)) && spots.contains(&spot(3, 7, 4)));
        assert_eq!(spot(3, 8, 4).tile(), Tile { z: 3, x: 0, y: 4 });
        assert_eq!(spot(3, -1, 4).tile(), Tile { z: 3, x: 7, y: 4 });
        let whole = Sight::new(look(0.0, 0.0), ROOM, 0.0).tiles(0);
        assert!(whole.iter().all(|spot| spot.y == 0));
    }

    #[test]
    fn what_is_not_there_yet_has_its_parts_in_its_place() {
        let seen = [spot(13, 2_990, 4_748), spot(13, 2_991, 4_748)];
        assert_eq!(under(&seen, 4), [spot(9, 186, 296)]);
        let parts = seen[0].parts();
        assert!(parts.iter().all(|part| part.above(1) == seen[0]));
        let cover = |there: &[Spot]| {
            Cover::new(13, &seen, seen.to_vec(), |spot| there.contains(spot)).sorted()
        };
        assert_eq!(cover(&[]).spots, seen);
        let with_two = cover(&[seen[1], parts[0], parts[3], spot(14, 0, 0)]);
        assert_eq!(with_two.of_zoom(13), seen);
        assert_eq!(with_two.of_zoom(14), [parts[0], parts[3]]);
        assert!(!with_two.is_whole);
        assert!(cover(&seen).is_whole, "nothing under them is seen");
    }

    #[test]
    fn a_sheet_stays_until_the_map_has_gone_far_from_it() {
        let point = |x: f64| Point {
            x: x / 8_192.0,
            y: 0.5,
        };
        let first = Sheet::near(point(2_990.5), 13, &[]);
        assert_eq!(first.place_of(spot(13, 2_992, 4_095)), [2, -1]);
        assert_eq!(
            first.point(),
            Point {
                x: 2_990.0 / 8_192.0,
                y: 0.5
            }
        );
        assert_eq!(Sheet::near(point(3_005.5), 13, &[first]), first);
        let next = Sheet::near(point(3_006.5), 13, &[first]);
        assert_eq!(next.place_of(spot(13, 3_006, 4_096)), [0, 0]);
        assert_ne!(Sheet::near(point(2_990.5), 12, &[first]).z, first.z);
    }
}
