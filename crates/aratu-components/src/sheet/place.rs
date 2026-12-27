//! Where the panel of a sheet is drawn. At its whole height it goes on under the window, with the
//! corners at its bottom.

use super::rise::{MAX_WIDTH, Rise};
use aratu_ui::window_size;

impl Rise {
    pub(super) fn wholeness(&self) -> f32 {
        self.shape().wholeness(self.height())
    }

    pub(super) fn sunken(&self) -> f32 {
        if self.stops.is_empty() {
            0.0
        } else {
            self.look.bottom_radius * self.wholeness()
        }
    }

    fn margin(&self) -> f32 {
        self.look.margin * (1.0 - self.wholeness())
    }

    // What is in the sheet ends with the window.
    pub(super) fn under_window(&self) -> f32 {
        let scale = self.shape().scale(self.height());
        (self.sunken() - self.margin() / scale).max(0.0)
    }

    pub(super) fn scale(&self) -> f32 {
        let width = window_size()[0].min(MAX_WIDTH);
        self.shape().scale(self.height()) * self.narrowed_by_the_next(width)
    }

    // It gets smaller about its middle, and its top has to be where it is held.
    pub(super) fn lowered(&self) -> f32 {
        let height = self.height();
        let margin = self.margin() * (1.0 - self.places.away());
        let reach = height * self.shape().scale(height) + margin;
        let panel = height + self.sunken();
        panel * (1.0 + self.scale()) / 2.0 - reach - self.raised_in_stack()
    }
}
