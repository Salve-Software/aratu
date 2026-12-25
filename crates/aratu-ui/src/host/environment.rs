//! System settings as signals.

use std::cell::Cell;

use aratu_reactive::{Signal, context, provide, signal, unowned, untrack};
use aratu_scene::{Rgba, Scene};
use aratu_shell::{AppState, Appearance, Insets};
use aratu_text::FontFamily;

use super::with;
use crate::clock;

thread_local! {
    static SAFE_AREA: Signal<Insets> = unowned(|| signal(Insets::default()));
    static BOTTOM_BAR: Signal<f32> = unowned(|| signal(0.0));
    static WINDOW_SIZE: Signal<[f32; 2]> = unowned(|| signal([0.0; 2]));
    static LIFE: Signal<AppState> = unowned(|| signal(AppState::Active));
    static APPEARANCE: Signal<Appearance> = unowned(|| signal(Appearance::Light));
    static TEXT_SCALE: Signal<f32> = unowned(|| signal(1.0));
    static DISPLAY_SCALE: Signal<f32> = unowned(|| signal(1.0));
    static WINDOW_COLORS: Cell<[Rgba; 2]> = const { Cell::new([Rgba::WHITE; 2]) };
}

/// Returns the width and the height of the window, in points. Reactive.
pub fn window_size() -> [f32; 2] {
    WINDOW_SIZE.with(|size| size.get())
}

struct SafeAreaInside(Box<dyn Fn() -> Insets>);

/// Returns the space covered by the system's bars, the notch and the keyboard on each side.
/// Reactive.
pub fn safe_area() -> Insets {
    match context::<SafeAreaInside>() {
        Some(inside) => (inside.0)(),
        None => window_safe_area(),
    }
}

/// Changes what `safe_area` returns in this scope, for a container that covers some of it itself.
pub fn provide_safe_area(insets: impl Fn() -> Insets + 'static) {
    provide(SafeAreaInside(Box::new(insets)));
}

/// Returns the space covered on each side of the window, whatever containers cover. Reactive.
pub fn window_safe_area() -> Insets {
    SAFE_AREA.with(|area| area.get())
}

/// Returns the space covered on each side of the window without the keyboard, for a bar that stays
/// under it. Reactive.
pub fn system_bars() -> Insets {
    Insets {
        bottom: BOTTOM_BAR.with(|bar| bar.get()),
        ..window_safe_area()
    }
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

/// Returns how many pixels a point has in the display that the window is in. Reactive.
pub fn display_scale() -> f32 {
    DISPLAY_SCALE.with(|scale| scale.get())
}

pub(crate) fn set_window_colors(light: Rgba, dark: Rgba) {
    WINDOW_COLORS.set([light, dark]);
}

pub(crate) fn window_color() -> Rgba {
    let [light, dark] = WINDOW_COLORS.get();
    untrack(light_dark(light, dark))
}

pub(super) fn current_text_scale() -> f32 {
    TEXT_SCALE.with(|scale| untrack(|| scale.get()))
}

pub(super) fn current_display_scale() -> f32 {
    DISPLAY_SCALE.with(|scale| untrack(|| scale.get()))
}

pub(crate) fn set_font(font: Option<&'static FontFamily>) {
    with(|host| {
        host.labels.font = font;
        if let Some(text) = &mut host.labels.system {
            text.set_family(font);
        }
    });
}

pub(crate) fn set_text_scale(now: f32) {
    TEXT_SCALE.with(|scale| {
        if untrack(|| scale.get()) != now {
            with(|host| host.rescale_text(now));
            scale.set(now);
        }
    });
}

pub(crate) fn set_display_scale(now: f32) {
    if current_display_scale() != now {
        with(|host| host.fit_text_to_pixels(now));
        DISPLAY_SCALE.with(|scale| scale.set(now));
    }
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

pub(crate) fn set_window_size(now: [f32; 2]) {
    WINDOW_SIZE.with(|size| {
        if untrack(|| size.get()) != now {
            size.set(now);
        }
    });
}

pub(crate) fn set_bottom_bar(inset: f32) {
    BOTTOM_BAR.with(|bar| {
        if untrack(|| bar.get()) != inset {
            bar.set(inset);
        }
    });
}

pub(crate) fn set_safe_area(insets: Insets) {
    SAFE_AREA.with(|area| {
        if untrack(|| area.get()) != insets {
            area.set(insets);
            with(|host| {
                let covers_more = insets.bottom > host.fields.keyboard_height;
                host.fields.revealing |= covers_more && !host.is_dragging();
                host.fields.keyboard_height = insets.bottom;
                host.fields.blink_from = clock::now();
            });
        }
    });
}
