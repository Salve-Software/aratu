//! What tiles, ways and pins are laid on: a point near the middle of the map. A map that is dragged moves
//! that point by whole pixels, and all the rest along with it, or pins would tremble on their tiles.

use crate::look::Look;
use crate::mercator::{Point, width_at};

const FARTHEST_FROM_ORIGIN: f64 = 8_192.0;

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Board {
    pub(crate) origin: Point,
    pub(crate) zoom: f64,
    bearing: f64,
}

impl Board {
    pub(crate) fn under(look: Look, before: Point) -> Self {
        let [across, down] = look.middle.away_from(before);
        let is_far = across.hypot(down) * width_at(look.zoom) > FARTHEST_FROM_ORIGIN;
        Self {
            origin: if is_far { look.middle } else { before },
            zoom: look.zoom,
            bearing: look.bearing,
        }
    }

    pub(crate) fn place_of(self, point: Point) -> [f64; 2] {
        let from_origin = Look {
            middle: self.origin,
            zoom: self.zoom,
            bearing: self.bearing,
        };
        from_origin.on_screen(point)
    }
}
