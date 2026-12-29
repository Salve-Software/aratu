//! The box around several places.

use serde::{Deserialize, Serialize};

use crate::Place;

const AROUND: f64 = 360.0;

/// A box on the earth, by two of its corners. Its west is east of its east if it goes over the date line.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bounds {
    pub south_west: Place,
    pub north_east: Place,
}

impl Bounds {
    pub const fn new(south_west: Place, north_east: Place) -> Self {
        Self {
            south_west,
            north_east,
        }
    }

    /// Returns the smallest box with all of some places in it, or `None` if there are none.
    pub fn around(places: impl IntoIterator<Item = Place>) -> Option<Self> {
        let (mut longitudes, mut south, mut north) = (Vec::new(), f64::MAX, f64::MIN);
        for place in places {
            south = south.min(place.latitude);
            north = north.max(place.latitude);
            longitudes.push(place.longitude);
        }
        longitudes.sort_by(f64::total_cmp);
        let (first, last) = (*longitudes.first()?, *longitudes.last()?);
        let (mut west, mut east, mut widest) = (first, last, first + AROUND - last);
        for pair in longitudes.windows(2) {
            if pair[1] - pair[0] > widest {
                (west, east, widest) = (pair[1], pair[0], pair[1] - pair[0]);
            }
        }
        Some(Self::new(Place::new(south, west), Place::new(north, east)))
    }

    /// Returns whether a place is in it or on its edge.
    pub fn contains(self, place: Place) -> bool {
        let (west, east) = (self.south_west.longitude, self.north_east.longitude);
        let is_between = if west <= east {
            (west..=east).contains(&place.longitude)
        } else {
            place.longitude >= west || place.longitude <= east
        };
        is_between
            && (self.south_west.latitude..=self.north_east.latitude).contains(&place.latitude)
    }

    /// Returns the place in the middle of it.
    pub fn center(self) -> Place {
        let (west, east) = (self.south_west.longitude, self.north_east.longitude);
        let width = (east - west).rem_euclid(AROUND);
        let longitude = west + width / 2.0;
        let longitude = if longitude > AROUND / 2.0 {
            longitude - AROUND
        } else {
            longitude
        };
        let latitude = f64::midpoint(self.south_west.latitude, self.north_east.latitude);
        Place::new(latitude, longitude)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_places_are_in_the_box_around_them() {
        let places = [[-27.6, -48.5], [-22.9, -43.2], [-23.5, -46.6]];
        let places = places.map(|[latitude, longitude]| Place::new(latitude, longitude));
        let bounds = Bounds::around(places).expect("places");
        assert_eq!(bounds.south_west, Place::new(-27.6, -48.5));
        assert_eq!(bounds.north_east, Place::new(-22.9, -43.2));
        assert!(places.iter().all(|place| bounds.contains(*place)));
        assert!(!bounds.contains(Place::new(-20.0, -45.0)));
        assert_eq!(Bounds::around([]), None);
    }

    #[test]
    fn islands_at_both_sides_of_the_date_line_are_near_each_other() {
        let (fiji, samoa) = (Place::new(-17.8, 178.0), Place::new(-13.8, -172.0));
        let bounds = Bounds::around([samoa, fiji]).expect("places");
        assert_eq!(bounds.south_west, Place::new(-17.8, 178.0));
        assert_eq!(bounds.north_east, Place::new(-13.8, -172.0));
        assert!(bounds.contains(Place::new(-15.0, 180.0)));
        assert!(bounds.contains(Place::new(-15.0, -175.0)));
        assert!(!bounds.contains(Place::new(-15.0, 0.0)));
        let center = bounds.center();
        assert!((center.longitude - -177.0).abs() < 1e-9, "{center:?}");
    }

    #[test]
    fn a_single_place_is_a_box_too() {
        let harbor = Place::new(-27.6, -48.5);
        let bounds = Bounds::around([harbor]).expect("a place");
        assert_eq!((bounds.center(), bounds.contains(harbor)), (harbor, true));
    }
}
