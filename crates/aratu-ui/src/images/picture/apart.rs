//! What a system shows for the app while that is not open, such as a widget. It is drawn by the processor, in an
//! app of its own on the thread that asks for it.

use std::time::Duration;

use aratu_reactive::untrack;
use aratu_scene::{Rect, Rgba, Scene};
use aratu_shell::{Access, Appearance, Config, Preferences};

use super::sheet::Sheet;
use super::studio::{Patience, take_a_turn};
use crate::host::{access, environment};
use crate::root::Root;
use crate::screen::forget_app;
use crate::{Element, Image, language, locale, timer};

// The system waits for it.
const LONGEST_WAIT: Duration = Duration::from_secs(5);

/// How it is shown. The clocks of the element stand at this time, in milliseconds since 1970.
#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
pub struct Apart {
    pub size: [f32; 2],
    pub pixels_per_point: f32,
    pub text_scale: f32,
    pub appearance: Appearance,
    pub unix_millis: i64,
}

impl Apart {
    fn put_on(&self, config: &Config) {
        environment::set_colors(config);
        environment::set_font(config.font);
        environment::set_appearance(self.appearance_for(config));
        environment::set_text_scale(config.text_scale_in(self.text_scale));
        environment::set_preferences(Preferences {
            reduced_motion: true,
            reduced_transparency: true,
            ..Preferences::default()
        });
        environment::set_display_scale(self.pixels_per_point);
        environment::set_window_size(self.size);
        language::set_of_app(config.languages);
        language::tell_direction();
        locale::set_time_apart(Some(self.unix_millis));
    }

    // Not what the user chose in the app, which is not known where the app does not run.
    fn appearance_for(&self, config: &Config) -> Appearance {
        let has_dark_colors = config.dark_background.is_some();
        if has_dark_colors {
            self.appearance
        } else {
            Appearance::Light
        }
    }
}

/// Returns the color behind the app in the appearance of now.
#[doc(hidden)]
pub fn color_of_window() -> Rgba {
    untrack(environment::window_color)
}

/// Draws an element as `aratu::run` would show it with this configuration. `then` is called while it is there, with
/// what a screen reader finds in it, and returns the color behind it.
#[doc(hidden)]
pub fn draw_apart<T>(
    apart: &Apart,
    config: impl FnOnce() -> Config,
    element: impl FnOnce() -> Element,
    then: impl FnOnce(Vec<Access>) -> (T, Rgba),
) -> (Image, T) {
    forget_app();
    apart.put_on(&config());
    let mut scene = Scene::new();
    let root = Root::mount(&mut scene, element);
    let mut patience = Patience::new(LONGEST_WAIT);
    loop {
        take_a_turn(&mut scene, apart.size, apart.pixels_per_point);
        if patience.has_waited_enough() {
            break;
        }
    }
    let (told, behind) = then(access::elements());
    let [width, height] = apart.size;
    let all = Rect::new(0.0, 0.0, width, height);
    let image = Sheet::new(&mut scene, (all, apart.pixels_per_point), behind).image();
    root.unmount(&mut scene);
    timer::run_at_end();
    locale::set_time_apart(None);
    forget_app();
    (image, told)
}
