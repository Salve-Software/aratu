//! Where the panel of a sheet is drawn. At its whole height it goes on under the window, with the
//! corners at its bottom.

use super::rise::Rise;

impl Rise {
    pub(super) fn wholeness(&self) -> f32 {
        self.shape().wholeness(self.height())
    }

    pub(super) fn sunken(&self) -> f32 {
        let has_corners = self.look.margin > 0.0 && !self.stops.is_empty();
        if has_corners {
            self.look.radius * self.wholeness()
        } else {
            0.0
        }
    }

    fn margin(&self) -> f32 {
        self.look.margin * (1.0 - self.wholeness())
    }

    // What is in the sheet ends with the window.
    pub(super) fn under_window(&self) -> f32 {
        (self.sunken() - self.margin() / self.scale()).max(0.0)
    }

    pub(super) fn scale(&self) -> f32 {
        self.shape().scale(self.height())
    }

    // It gets smaller about its middle, and its top has to be where it is held.
    pub(super) fn lowered(&self) -> f32 {
        let height = self.height();
        let reach = height * self.scale() + self.margin() * (1.0 - self.hidden.get());
        let panel = height + self.sunken();
        panel * (1.0 + self.scale()) / 2.0 - reach
    }
}
