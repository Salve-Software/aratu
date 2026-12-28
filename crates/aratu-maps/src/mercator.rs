//! The earth as a square, in which every map of tiles has it.

use std::f64::consts::PI;

use aratu_geo::Place;

const MOST_LATITUDE: f64 = 85.051_128_779_806_59;
const TILE: f64 = 256.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Point {
    pub(crate) x: f64,
    pub(crate) y: f64,
}

impl Point {
    pub(crate) fn moved(self, [across, down]: [f64; 2]) -> Self {
        Self {
            x: self.x + across,
            y: self.y + down,
        }
    }

    pub(crate) fn away_from(self, other: Self) -> [f64; 2] {
        [self.x - other.x, self.y - other.y]
    }

    pub(crate) fn nearest_to(self, other: Self) -> Self {
        let earths = (other.x - self.x).round();
        Self {
            x: self.x + earths,
            y: self.y,
        }
    }

    pub(crate) fn place(self) -> Place {
        let longitude = (self.x - self.x.floor()) * 360.0 - 180.0;
        let latitude = (PI * (1.0 - 2.0 * self.y)).sinh().atan().to_degrees();
        Place::new(latitude, longitude)
    }
}

impl From<Place> for Point {
    fn from(place: Place) -> Self {
        let latitude = place.latitude.clamp(-MOST_LATITUDE, MOST_LATITUDE);
        let up = latitude.to_radians().tan().asinh();
        Self {
            x: (place.longitude + 180.0) / 360.0,
            y: (1.0 - up / PI) / 2.0,
        }
    }
}

pub(crate) fn width_at(zoom: f64) -> f64 {
    TILE * zoom.exp2()
}

pub(crate) fn zoom_of_width(points: f64) -> f64 {
    (points / TILE).log2()
}

pub(crate) fn width_of_meter(place: Place) -> f64 {
    const AROUND: f64 = 40_075_016.686;
    1.0 / (AROUND * place.latitude.to_radians().cos().max(1e-6))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_is_where_the_tiles_have_it() {
        assert_eq!(Point::from(Place::new(0.0, 0.0)), Point { x: 0.5, y: 0.5 });
        let florianopolis = Point::from(Place::new(-27.5954, -48.5480));
        let tile = [florianopolis.x, florianopolis.y].map(|side| (side * 8_192.0).floor());
        assert_eq!(tile, [2_991.0, 4_749.0], "of zoom 13");
    }

    #[test]
    fn a_point_and_its_place_are_the_same() {
        for (latitude, longitude) in [(-27.5954, -48.548), (64.1466, -21.9426), (0.0, 179.9)] {
            let place = Place::new(latitude, longitude);
            let back = Point::from(place).place();
            assert!((back.latitude - latitude).abs() < 1e-9, "{back:?}");
            assert!((back.longitude - longitude).abs() < 1e-9, "{back:?}");
        }
        let pole = Point::from(Place::new(90.0, 0.0));
        assert!(pole.y.abs() < 1e-9, "{pole:?}");
    }

    #[test]
    fn fiji_is_near_samoa() {
        let (fiji, samoa) = (Place::new(-17.8, 178.0), Place::new(-13.8, -172.0));
        let (fiji, samoa) = (Point::from(fiji), Point::from(samoa));
        let near = samoa.nearest_to(fiji);
        assert!((near.x - fiji.x).abs() < 0.03, "{near:?} for {fiji:?}");
        assert!((near.place().longitude - -172.0).abs() < 1e-9);
    }

    #[test]
    fn a_meter_is_as_long_as_the_map_shows_it() {
        let place = Place::new(-27.5954, -48.5480);
        let next = Place::new(-27.5954, -48.5480 + 0.001);
        let [across, _] = Point::from(next).away_from(Point::from(place));
        let meters = across / width_of_meter(place);
        assert!((meters - place.distance_to(next)).abs() < 0.3, "{meters}");
    }
}
