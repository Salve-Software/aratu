//! The window and what the user chose in the system, which change around a tree.

use aratu_scene::{Rgba, Scene};
use aratu_shell::Preferences;

use crate::host::{environment, flush};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Surroundings {
    pub(super) window: [f32; 2],
    pub(super) scale: f32,
    pub(super) letters: f32,
    pub(super) is_dark: bool,
    pub(super) is_mirrored: bool,
    pub(super) preferences: Preferences,
}

impl Surroundings {
    pub(super) const USUAL: Self = Self {
        window: [super::VIEW.0, super::VIEW.1],
        scale: 2.0,
        letters: 1.0,
        is_dark: false,
        is_mirrored: false,
        preferences: Preferences::NONE,
    };

    pub(super) fn set_choices(&self) {
        environment::set_text_scale(self.letters);
        environment::set_right_to_left(self.is_mirrored);
        environment::set_preferences(self.preferences);
        let window = if self.is_dark {
            Rgba::BLACK
        } else {
            Rgba::WHITE
        };
        environment::set_window_color(window);
    }

    pub(super) fn flush(&self, scene: &mut Scene) {
        let [width, height] = self.window;
        flush::flush(scene, width, height, self.scale);
    }
}
