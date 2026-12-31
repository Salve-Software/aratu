//! System settings as signals.

use std::cell::Cell;
#[cfg(feature = "hosted")]
use std::cell::RefCell;
use std::thread::LocalKey;
use std::time::Instant;

use aratu_reactive::{Signal, context, provide, reading, signal_per_app, untrack};
use aratu_scene::{Rgba, Scene};
use aratu_shell::{AppState, Appearance, Config, Insets, Preferences};
use aratu_text::FontFamily;

use super::mirror::turned_insets;
use super::reveal::Reveal;
use super::{Host, baking, less_motion, read, rest, with};
#[cfg(feature = "hosted")]
use crate::apps::Kept;
use crate::{clock, clocks};

thread_local! {
    static IS_RIGHT_TO_LEFT: Signal<bool> = signal_per_app(|| false);
    static SAFE_AREA: Signal<Insets> = signal_per_app(Insets::default);
    static BOTTOM_BAR: Signal<f32> = signal_per_app(|| 0.0);
    static WINDOW_SIZE: Signal<[f32; 2]> = signal_per_app(|| [0.0; 2]);
    static LIFE: Signal<AppState> = signal_per_app(AppState::default);
    static ACTIVE_SINCE: Cell<Option<Instant>> = const { Cell::new(None) };
    static SCHEME: Signal<Scheme> = signal_per_app(Scheme::default);
    static PREFERENCES: Signal<Preferences> = signal_per_app(|| Preferences::NONE);
    static USER_LETTERS: Signal<UserLetters> = signal_per_app(|| UserLetters::AS_WRITTEN);
    static DISPLAY_SCALE: Signal<f32> = signal_per_app(|| 1.0);
    static FONT_OF_WORK: Cell<Option<Option<&'static FontFamily>>> = const { Cell::new(None) };
    static WINDOW_COLORS: Cell<[Rgba; 2]> = const { Cell::new([Rgba::WHITE; 2]) };
    static TEXT_COLORS: Cell<[Option<Rgba>; 2]> = const { Cell::new([None; 2]) };
}

#[cfg(feature = "hosted")]
thread_local! {
    static KEEPERS: RefCell<Vec<fn()>> = const { RefCell::new(Vec::new()) };
}

/// What the colors of an app go by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Scheme {
    pub appearance: Appearance,
    pub has_more_contrast: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct UserLetters {
    pub(crate) scale: f32,
    pub(crate) added_weight: i16,
}

impl UserLetters {
    pub(crate) const AS_WRITTEN: Self = Self {
        scale: 1.0,
        added_weight: 0,
    };
}

/// Returns the width and the height of the window, in points. Reactive.
#[cfg_attr(debug_assertions, track_caller)]
pub fn window_size() -> [f32; 2] {
    reading(|| WINDOW_SIZE.with(|size| size.get()))
}

/// Returns whether the app runs from right to left, because its language does. Reactive.
#[cfg_attr(debug_assertions, track_caller)]
pub fn is_right_to_left() -> bool {
    reading(|| IS_RIGHT_TO_LEFT.with(|is| is.get()))
}

/// Returns what `is_right_to_left` does, for a component that asks once: the signal takes 160
/// instructions more.
#[doc(hidden)]
pub fn runs_from_right() -> bool {
    read(Host::is_app_mirrored)
}

struct SafeAreaInside(Box<dyn Fn() -> Insets>);

/// Returns the space covered by the system's bars, the notch and the keyboard on each side.
/// Reactive.
#[cfg_attr(debug_assertions, track_caller)]
pub fn safe_area() -> Insets {
    reading(|| match context::<SafeAreaInside>() {
        Some(inside) => (inside.0)(),
        None => window_safe_area(),
    })
}

/// Changes what `safe_area` returns in this scope, for a container that covers some of it itself.
pub fn provide_safe_area(insets: impl Fn() -> Insets + 'static) {
    provide(SafeAreaInside(Box::new(insets)));
}

/// Returns the space covered on each side of the window, whatever containers cover. Reactive.
#[cfg_attr(debug_assertions, track_caller)]
pub fn window_safe_area() -> Insets {
    reading(|| SAFE_AREA.with(|area| area.get()))
}

/// Returns the space covered on each side of the window without the keyboard, for a bar that stays
/// under it. Reactive.
#[cfg_attr(debug_assertions, track_caller)]
pub fn system_bars() -> Insets {
    reading(|| Insets {
        bottom: BOTTOM_BAR.with(|bar| bar.get()),
        ..window_safe_area()
    })
}

/// Returns whether the app is active, inactive or hidden. It opens as inactive, until the system makes it
/// active. Reactive.
#[cfg_attr(debug_assertions, track_caller)]
pub fn app_state() -> AppState {
    reading(|| LIFE.with(|life| life.get()))
}

/// Returns whether the system is in light or dark mode. Reactive.
#[cfg_attr(debug_assertions, track_caller)]
pub fn appearance() -> Appearance {
    reading(scheme).appearance
}

/// Returns `appearance` and `prefers_more_contrast`, for no more than one of them. Reactive.
#[cfg_attr(debug_assertions, track_caller)]
pub fn scheme() -> Scheme {
    reading(|| SCHEME.with(|scheme| scheme.get()))
}

/// Returns a color for light mode and another for dark mode. Pass it where a color is reactive.
pub fn light_dark(light: Rgba, dark: Rgba) -> impl Fn() -> Rgba + Copy {
    move || match appearance() {
        Appearance::Light => light,
        Appearance::Dark => dark,
    }
}

/// Returns the text scale the user chose in the system. Texts already follow it. Reactive.
#[cfg_attr(debug_assertions, track_caller)]
pub fn text_scale() -> f32 {
    reading(user_letters).scale
}

pub(crate) fn user_letters() -> UserLetters {
    USER_LETTERS.with(|letters| letters.get())
}

pub(crate) fn preferences() -> Preferences {
    PREFERENCES.with(|preferences| preferences.get())
}

/// Returns whether the user asked for less motion. What Aratu moves follows it already: it is for
/// what a `canvas` draws over and over. Reactive.
#[cfg_attr(debug_assertions, track_caller)]
pub fn prefers_reduced_motion() -> bool {
    reading(preferences).reduced_motion
}

/// Returns whether the user asked for bold letters. Texts already are heavier. Reactive.
#[cfg_attr(debug_assertions, track_caller)]
pub fn prefers_bold_text() -> bool {
    reading(preferences).added_weight > 0
}

/// Returns whether the user asked for more contrast, for the colors that are not from the theme of
/// the components. Reactive.
#[cfg_attr(debug_assertions, track_caller)]
pub fn prefers_more_contrast() -> bool {
    reading(scheme).has_more_contrast
}

/// Returns whether the user asked for nothing to shine through. A `material` is a color already.
/// Reactive.
#[cfg_attr(debug_assertions, track_caller)]
pub fn prefers_reduced_transparency() -> bool {
    reading(preferences).reduced_transparency
}

/// Returns how many pixels a point has in the display that the window is in. Reactive.
#[cfg_attr(debug_assertions, track_caller)]
pub fn display_scale() -> f32 {
    reading(|| DISPLAY_SCALE.with(|scale| scale.get()))
}

pub(crate) fn set_colors(config: &Config) {
    let appearances = [Appearance::Light, Appearance::Dark];
    WINDOW_COLORS.set(appearances.map(|now| config.background_in(now)));
    TEXT_COLORS.set(appearances.map(|now| config.text_color_in(now)));
    renew_text_color();
}

// Behind the window, and in the texts without a color of their own, in the light and in the dark.
#[derive(Clone, Copy)]
pub(crate) struct WindowColors([Rgba; 2], [Option<Rgba>; 2]);

pub(crate) fn window_colors() -> WindowColors {
    WindowColors(WINDOW_COLORS.get(), TEXT_COLORS.get())
}

pub(crate) fn put_on_window_colors(WindowColors(window, text): WindowColors) {
    WINDOW_COLORS.set(window);
    TEXT_COLORS.set(text);
    renew_text_color();
}

pub(crate) fn set_window_color(color: Rgba) {
    WINDOW_COLORS.set([color; 2]);
    SCHEME.with(|scheme| scheme.update(|_| ()));
    renew_text_color();
}

fn renew_text_color() {
    let is_dark = untrack(appearance) == Appearance::Dark;
    let own = TEXT_COLORS.get()[usize::from(is_dark)];
    let color = own.unwrap_or_else(|| readable_on(untrack(window_color)));
    with(|host| host.set_default_text_color(color));
}

fn readable_on(Rgba([red, green, blue, _]): Rgba) -> Rgba {
    let light = [red, green, blue].map(u32::from);
    let light = light[0] * 299 + light[1] * 587 + light[2] * 114;
    if light < 128_000 {
        Rgba::WHITE
    } else {
        Rgba::BLACK
    }
}

pub(crate) fn window_color() -> Rgba {
    let [light, dark] = WINDOW_COLORS.get();
    light_dark(light, dark)()
}

fn current_scheme() -> Scheme {
    SCHEME.with(|scheme| scheme.get_untracked())
}

pub(super) fn has_more_contrast() -> bool {
    current_scheme().has_more_contrast
}

pub(super) fn current_letters() -> UserLetters {
    USER_LETTERS.with(|letters| letters.get_untracked())
}

pub(super) fn current_display_scale() -> f32 {
    DISPLAY_SCALE.with(|scale| scale.get_untracked())
}

// A thread that works for the app is told of it by `set_font_of_work`.
pub(crate) fn font_of_app() -> Option<&'static FontFamily> {
    let told = FONT_OF_WORK.get();
    told.unwrap_or_else(|| read(|host| host.labels.font))
}

pub(crate) fn set_font_of_work(font: Option<&'static FontFamily>) {
    FONT_OF_WORK.set(Some(font));
}

pub(crate) fn set_font(font: Option<&'static FontFamily>) {
    with(|host| {
        host.labels.font = font;
        if let Some(text) = &mut host.labels.system {
            text.set_family(font);
        }
    });
}

fn set_if_other<T: Clone + PartialEq + 'static>(
    signal: &'static LocalKey<Signal<T>>,
    now: T,
) -> bool {
    signal.with(|signal| {
        let is_other = signal.get_untracked() != now;
        if is_other {
            signal.set(now);
        }
        is_other
    })
}

pub(crate) fn set_text_scale(now: f32) {
    set_letters(UserLetters {
        scale: now,
        ..current_letters()
    });
}

fn set_letters(now: UserLetters) {
    if current_letters() != now {
        with(|host| {
            host.restyle_texts(now);
            host.fields.revealing = Reveal::Field;
        });
        USER_LETTERS.with(|letters| letters.set(now));
    }
}

pub(crate) fn set_display_scale(now: f32) {
    if current_display_scale() != now {
        with(|host| host.fit_text_to_pixels(now));
        DISPLAY_SCALE.with(|scale| scale.set(now));
    }
}

pub(crate) fn set_appearance(now: Appearance) {
    let scheme = current_scheme();
    if scheme.appearance != now {
        let now = Scheme {
            appearance: now,
            ..scheme
        };
        SCHEME.with(|scheme| scheme.set(now));
        renew_text_color();
    }
}

pub(crate) fn set_preferences(now: Preferences) {
    if untrack(preferences) == now {
        return;
    }
    let scheme = Scheme {
        has_more_contrast: now.more_contrast,
        ..current_scheme()
    };
    if set_if_other(&SCHEME, scheme) {
        with(Host::show_placeholders_again);
    }
    set_letters(UserLetters {
        added_weight: now.added_weight,
        ..current_letters()
    });
    less_motion::ask(now.reduced_motion);
    set_if_other(&PREFERENCES, now);
}

// iOS drops what its compositor plays while an app is out of sight, so it is sent again. Images that
// move rest until then.
pub(crate) fn set_app_state(scene: &mut Scene, now: AppState) {
    if untrack(app_state) == AppState::Hidden && now != AppState::Hidden {
        baking::unbake();
        rest::note_change();
        clocks::look_again();
    }
    if set_if_other(&LIFE, now) {
        ACTIVE_SINCE.set((now == AppState::Active).then(clock::now));
    }
    if now == AppState::Hidden {
        #[cfg(feature = "hosted")]
        tell_what_keeps_values();
        free_memory(scene);
    }
}

/// Calls `keep` each time that one of the apps of this thread goes out of sight or ends, for a crate
/// that keeps values of all of them.
#[cfg(feature = "hosted")]
#[doc(hidden)]
pub fn when_an_app_hides(keep: fn()) {
    KEEPERS.with_borrow_mut(|keepers| keepers.push(keep));
}

#[cfg(feature = "hosted")]
pub(crate) fn tell_what_keeps_values() {
    for keep in KEEPERS.with_borrow(Clone::clone) {
        keep();
    }
}

#[cfg(feature = "hosted")]
pub(crate) fn keep_per_app(kept: &mut Kept) {
    kept.cell(&ACTIVE_SINCE, None);
    kept.cell(&WINDOW_COLORS, [Rgba::WHITE; 2]);
    kept.cell(&TEXT_COLORS, [None; 2]);
}

pub(crate) fn reset_app_state() {
    set_if_other(&LIFE, AppState::default());
    ACTIVE_SINCE.take();
}

pub(crate) fn active_since() -> Option<Instant> {
    ACTIVE_SINCE.get()
}

pub(crate) fn free_memory(scene: &mut Scene) {
    with(|host| host.drop_spares(scene));
}

pub(crate) fn set_window_size(now: [f32; 2]) {
    set_if_other(&WINDOW_SIZE, now);
}

pub(super) fn bottom_bar() -> f32 {
    BOTTOM_BAR.with(|bar| bar.get_untracked())
}

pub(crate) fn set_bottom_bar(inset: f32) {
    set_if_other(&BOTTOM_BAR, inset);
}

pub(crate) fn set_right_to_left(now: bool) {
    if set_if_other(&IS_RIGHT_TO_LEFT, now) {
        with(|host| host.mirror_app(now));
        let insets = SAFE_AREA.with(|area| area.get_untracked());
        set_if_other(&SAFE_AREA, turned_insets(insets));
    }
}

pub(crate) fn set_safe_area(mut insets: Insets) -> bool {
    if insets.left != insets.right && untrack(is_right_to_left) {
        insets = turned_insets(insets);
    }
    let is_other = set_if_other(&SAFE_AREA, insets);
    if is_other {
        with(|host| {
            let covers_more = insets.bottom > host.fields.keyboard_height;
            if covers_more && !host.is_dragging() {
                host.fields.revealing = Reveal::FieldOverRisingKeyboard;
            }
            host.fields.keyboard_height = insets.bottom;
            host.fields.blink_from = clock::now();
        });
    }
    is_other
}
