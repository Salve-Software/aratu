//! What the user and the phone set around an app, which the app hears of.

use aratu_scene::Rgba;
use aratu_shell::{AppState, Appearance, Insets};

use super::Headless;
use crate::host::{environment, look_ahead};

impl Headless {
    /// Changes the color behind the app, which is white, as `Config::background` does.
    pub fn set_background(&mut self, color: Rgba) {
        environment::set_window_color(color);
        self.flush();
    }

    /// Changes the size of the window, as when a phone is turned.
    pub fn set_size(&mut self, width: f32, height: f32) {
        self.size = (width, height, self.size.2);
        environment::set_window_size([width, height]);
        self.flush();
    }

    /// Takes the app out of sight, or brings it back.
    pub fn set_app_state(&mut self, state: AppState) {
        environment::set_app_state(&mut self.scene, state);
        self.flush();
    }

    /// Changes the system to light or dark mode.
    pub fn set_appearance(&mut self, appearance: Appearance) {
        self.appearance = appearance;
        self.flush();
    }

    /// Changes the text scale the user chose in the system.
    pub fn set_text_scale(&mut self, scale: f32) {
        let most = self.config.as_ref();
        environment::set_text_scale(most.map_or(scale, |config| config.text_scale_in(scale)));
        self.flush();
    }

    /// Changes how much of each side the bars of the system cover, which is nothing at first.
    pub fn set_safe_area(&mut self, bars: Insets) {
        self.phone.bars = bars;
        environment::set_bottom_bar(bars.bottom);
        self.flush();
    }

    /// Changes how far past the window, across and down, a backend draws what may come in sight.
    pub fn set_drawn_ahead(&mut self, distance: [f32; 2]) {
        look_ahead::set_distance(distance);
        self.flush();
    }
}
