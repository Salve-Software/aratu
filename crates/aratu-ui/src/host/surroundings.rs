//! What the system tells of itself, for properties to read.

use aratu_reactive::{Signal, signal, unowned, untrack};
use aratu_scene::Scene;
use aratu_shell::{Appearance, Insets, Life};
use aratu_text::FontFamily;

use super::with;
use crate::clock;

thread_local! {
    static SAFE_AREA: Signal<Insets> = unowned(|| signal(Insets::default()));
    static LIFE: Signal<Life> = unowned(|| signal(Life::Active));
    static APPEARANCE: Signal<Appearance> = unowned(|| signal(Appearance::Light));
    static TEXT_SCALE: Signal<f32> = unowned(|| signal(1.0));
}

/// What system UI covers at each edge of the view; a property that reads it follows the view.
pub fn safe_area() -> Insets {
    SAFE_AREA.with(|area| area.get())
}

/// Where the app stands: in front, in sight but not taking input, or out of sight. Reactive.
pub fn life() -> Life {
    LIFE.with(|life| life.get())
}

/// Whether the system shows things light or dark; a property that reads it follows the system.
pub fn appearance() -> Appearance {
    APPEARANCE.with(|appearance| appearance.get())
}

/// How much larger than written text is, as the user asks the system; texts follow by themselves.
pub fn text_scale() -> f32 {
    TEXT_SCALE.with(|scale| scale.get())
}

/// The scale texts are made at now, which nothing that makes them follows by reading it.
pub(super) fn scale_now() -> f32 {
    TEXT_SCALE.with(|scale| untrack(|| scale.get()))
}

/// The fonts of the texts that ask for none, told before the first of them is mounted.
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

/// The app came to stand somewhere else; out of sight, it lets go of what it can make again.
pub(crate) fn set_life(scene: &mut Scene, now: Life) {
    LIFE.with(|life| {
        if untrack(|| life.get()) != now {
            life.set(now);
        }
    });
    if now == Life::Hidden {
        let_go(scene);
    }
}

/// Lets go of what can be made again: the images no element shows.
pub(crate) fn let_go(scene: &mut Scene) {
    with(|host| host.let_go_of_spares(scene));
}

pub(crate) fn set_safe_area(insets: Insets) {
    SAFE_AREA.with(|area| {
        if untrack(|| area.get()) != insets {
            area.set(insets);
            with(|host| {
                (host.fields.covered, host.fields.revealing) = (insets.bottom, true);
                host.fields.blink_from = clock::now();
            });
        }
    });
}
