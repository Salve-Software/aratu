//! The window of the activity, and what the system says of it.

use aratu_android::{Configuration, Window};

use super::painter::drawn_ahead;
use crate::{Appearance, Config, Insets, Preferences, View, chosen_appearance};

pub(super) struct Place {
    pub(super) window: Option<Window>,
    pub(super) configuration: Configuration,
    pub(super) insets: Option<[i32; 4]>,
    pub(super) bottom_bar: Option<i32>,
    pub(super) drawn_size: Option<[u32; 2]>,
    last_view: Option<View>,
    chosen_appearance: Option<Appearance>,
}

impl Place {
    pub(super) fn new(configuration: Configuration) -> Self {
        Self {
            window: None,
            configuration,
            insets: None,
            bottom_bar: None,
            drawn_size: None,
            last_view: None,
            chosen_appearance: chosen_appearance(),
        }
    }

    pub(super) fn size(&self) -> Option<[u32; 2]> {
        self.window.as_ref().map(Window::size)
    }

    pub(super) fn scale(&self) -> f32 {
        self.configuration.display_scale
    }

    pub(super) fn appearance(&self, config: &Config) -> Appearance {
        let of_the_system = if self.configuration.is_dark {
            Appearance::Dark
        } else {
            Appearance::Light
        };
        config.appearance_in(of_the_system)
    }

    // Android has no setting for what shines through.
    pub(super) fn preferences(&self) -> Preferences {
        let configuration = &self.configuration;
        Preferences {
            reduced_motion: configuration.removes_animations,
            added_weight: configuration.added_weight,
            more_contrast: configuration.has_more_contrast,
            reduced_transparency: false,
        }
    }

    pub(super) fn has_another_choice_of_appearance(&mut self) -> bool {
        let choice = chosen_appearance();
        std::mem::replace(&mut self.chosen_appearance, choice) != choice
    }

    pub(super) fn is_covered_by_keyboard(&self) -> bool {
        let covered = self.insets.map_or(0, |[_, _, _, bottom]| bottom);
        covered > self.bottom_bar.unwrap_or(covered)
    }

    pub(super) fn view(&self, size: [u32; 2], config: &Config, keyboard: Option<i32>) -> View {
        let scale = self.scale();
        let [width, height] = size.map(|side| side as f32 / scale);
        let mut covered = self.insets.unwrap_or_default();
        let bottom_bar = self.bottom_bar.unwrap_or(covered[3]);
        if let Some(inset) = keyboard {
            covered[3] = inset;
        }
        let [left, top, right, bottom] = covered.map(|pixels| pixels.max(0) as f32 / scale);
        View {
            width,
            height,
            scale,
            safe_area: Insets {
                top,
                right,
                bottom,
                left,
            },
            bottom_bar: bottom_bar.max(0) as f32 / scale,
            appearance: self.appearance(config),
            text_scale: config.text_scale_in(self.configuration.font_scale),
            drawn_ahead: drawn_ahead(config.backend, size).map(|side| side as f32 / scale),
        }
    }

    pub(super) fn keep_view(&mut self, view: Option<View>) -> Option<View> {
        self.last_view = view.or(self.last_view);
        self.last_view
    }
}
