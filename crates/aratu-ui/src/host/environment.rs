//! System settings as signals.

use aratu_reactive::{Signal, signal, unowned, untrack};
use aratu_scene::{Rgba, Scene};
use aratu_shell::{AppState, Appearance, Insets};
use aratu_text::FontFamily;

use super::with;
use crate::clock;

thread_local! {
    static SAFE_AREA: Signal<Insets> = unowned(|| signal(Insets::default()));
    static LIFE: Signal<AppState> = unowned(|| signal(AppState::Active));
    static APPEARANCE: Signal<Appearance> = unowned(|| signal(Appearance::Light));
    static TEXT_SCALE: Signal<f32> = unowned(|| signal(1.0));
}

/// Returns the space covered by the system's bars, the notch and the keyboard on each side.
/// Reactive.
pub fn safe_area() -> Insets {
    SAFE_AREA.with(|area| area.get())
}

/// Returns whether the app is active, inactive or hidden. Reactive.
pub fn app_state() -> AppState {
    LIFE.with(|life| life.get())
}

/// Returns whether the system is in light or dark mode. Reactive.
pub fn appearance() -> Appearance {
    APPEARANCE.with(|appearance| appearance.get())
}

/// Returns a color for light mode and another for dark mode. Pass it where a color is reactive.
pub fn light_dark(light: Rgba, dark: Rgba) -> impl Fn() -> Rgba + Copy {
    move || match appearance() {
        Appearance::Light => light,
        Appearance::Dark => dark,
    }
}

/// Returns the text scale the user chose in the system. Texts already follow it. Reactive.
pub fn text_scale() -> f32 {
    TEXT_SCALE.with(|scale| scale.get())
}

pub(super) fn current_text_scale() -> f32 {
    TEXT_SCALE.with(|scale| untrack(|| scale.get()))
}

pub(crate) fn set_font(font: Option<&'static FontFamily>) {
    with(|host| host.labels.font = font);
}

pub(crate) fn set_text_scale(now: f32) {
    TEXT_SCALE.with(|scale| {
        if untrack(|| scale.get()) != now {
            with(|host| host.rescale_text(now));
            scale.set(now);
        }
    });
}

pub(crate) fn set_appearance(now: Appearance) {
    APPEARANCE.with(|appearance| {
        if untrack(|| appearance.get()) != now {
            appearance.set(now);
        }
    });
}

pub(crate) fn set_app_state(scene: &mut Scene, now: AppState) {
    LIFE.with(|life| {
        if untrack(|| life.get()) != now {
            life.set(now);
        }
    });
    if now == AppState::Hidden {
        free_memory(scene);
    }
}

pub(crate) fn free_memory(scene: &mut Scene) {
    with(|host| host.drop_spares(scene));
}

pub(crate) fn set_safe_area(insets: Insets) {
    SAFE_AREA.with(|area| {
        if untrack(|| area.get()) != insets {
            area.set(insets);
            with(|host| {
                (host.fields.keyboard_height, host.fields.revealing) = (insets.bottom, true);
                host.fields.blink_from = clock::now();
            });
        }
    });
}
