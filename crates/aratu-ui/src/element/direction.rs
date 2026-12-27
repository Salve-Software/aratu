//! Which way an element runs, where that is not the way of the app.

use super::Element;

impl Element {
    /// Keeps the element and all that is in it as they are written, in an app that is mirrored: a player,
    /// a map with pins on it, or code. A `canvas` and an `image` are so by themselves.
    pub fn left_to_right(self) -> Self {
        self.mirrored(false)
    }

    /// Mirrors the element and all that is in it, as an app in Arabic or Hebrew is by itself.
    pub fn right_to_left(self) -> Self {
        self.mirrored(true)
    }

    fn mirrored(mut self, is_mirrored: bool) -> Self {
        self.handlers.get_or_insert_default().is_mirrored = Some(is_mirrored);
        self
    }
}
