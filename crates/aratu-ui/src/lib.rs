//! Reactive user interfaces: elements, layout, gestures, animations and lists.

mod animation;
#[cfg(feature = "hosted")]
mod apps;
mod around;
pub mod arrange;
mod back;
mod background;
mod bars;
pub mod canvas;
mod clock;
mod clocks;
mod curve;
mod date;
mod editing;
mod element;
mod element_ref;
mod first_answer;
mod frame_time;
mod headless;
mod heights;
mod held;
mod host;
#[cfg(feature = "hosted")]
mod hosted;
pub mod images;
mod item_list;
mod kept_text;
mod language;
mod link;
mod listen;
mod locale;
mod native;
pub mod net;
mod node;
mod of_tests;
mod paste;
mod phrases;
mod place;
mod reorder;
mod resumable;
mod resume;
mod rich;
mod root;
mod saved;
mod screen;
mod sections;
mod selection;
mod settled;
mod spring;
mod stack;
mod start;
mod system;
mod tabs;
mod tape;
mod task;
mod template;
#[cfg(test)]
mod tests;
mod timer;
mod today;
mod transition;
mod unseen;
mod work;
mod written;
mod zoom;

use std::cell::Cell;

use aratu_scene::Scene;

use crate::host::{environment, flush, mounting};
use crate::screen::ScreenApp;

pub use aratu_image::Fit;
pub use aratu_layout::{Align, Justify, Length, Side};
#[doc(hidden)]
pub use aratu_macros::{check_widgets, read_languages, write_words};
pub use aratu_reactive::{
    Ignorable, MayBeIgnored, Memo, Scope, Signal, batch, binding, context, effect, memo,
    on_cleanup, provide, scope, signal, unowned, untrack,
};
#[doc(hidden)]
pub use aratu_reactive::{Mistake, Warning, owner, reading, signal_per_app, take_warnings};
pub use aratu_scene::{
    ColorStop, Corners, GlassGroup, Gradient, Image, Material, MaterialKind, Rect, Rgba,
};
pub use aratu_shell::{
    Access, AccessScroll, AccessState, AppState, Appearance, Autofill, BackEdge, BackPreview,
    Backend, BarIcons, Capitalize, Config, Error, FrameSample, Haptic, Insets, Key, Keyboard,
    Modifiers, NativeView, Preferences, Report, ReturnKey, Role, Tick, android_main, haptic,
    set_appearance,
};
pub use aratu_text::{Align as TextAlign, FontFamily, Icon, Weight};

pub use animation::control::{Animation, End, animate};
pub use animation::pace::{IntoPace, Pace};
pub use animation::{repeat, spring, spring_from, sprung, stop_animation};
#[doc(hidden)]
pub use aratu_shell::{Input, Pointer, StyledInput};
pub use around::{answer, given};
#[doc(hidden)]
pub use back::is_over_another_screen;
pub use back::{go_back, has_way_back, on_back};
#[doc(hidden)]
pub use background::background_outside;
pub use background::{Background, WorkGuard, background, work_guard};
pub use bars::hide_system_bars;
#[doc(hidden)]
pub use canvas::Sketch;
pub use canvas::canvas;
pub use clock::now;
pub use curve::Curve;
pub use date::moment::Moment;
pub use date::{Date, DateError, Time};
pub use element::decoration::Shadow;
pub use element::fields::{text_area, text_input};
pub use element::lists::{
    Anchor, KeyboardDismiss, horizontal_scroll, list, measured_list, one_of, overlay, scroll, show,
    variable_list,
};
#[doc(hidden)]
pub use element::media::made_image;
pub use element::media::{ImageSource, ImageState, image};
#[doc(hidden)]
pub use element::props::PropBox;
pub use element::props::{Fixed, FromSignal, IntoProp, IntoState, IntoText, Reactive};
#[doc(hidden)]
#[expect(deprecated, reason = "the notes are for who takes them by these names")]
pub use element::signposts::{Color, ColorScheme, color_scheme};
#[doc(hidden)]
pub use element::source::is_of_app;
pub use element::texts::{icon, text};
pub use element::words::Words;
pub use element::{Element, column, row};
pub use element_ref::{ElementRef, element_ref};
pub use first_answer::FirstAnswer;
pub use frame_time::last_frame_time;
pub use headless::Headless;
#[doc(hidden)]
pub use headless::device::{
    folder_of_test, has_slow_disk, launch_number, on_test_phone, set_test_clipboard,
    set_test_clipboard_image, test_clipboard, test_clipboard_html, test_clipboard_image,
};
#[doc(hidden)]
pub use headless::live::{Lived, tape_live, tape_live_until};
pub use headless::replay::{Difference, Replay};
pub use headless::story::SessionEvent;
#[doc(hidden)]
pub use held::{Held, hold_while};
pub use host::access::{announce, is_screen_reader_on};
#[doc(hidden)]
pub use host::another_item::{comes_by_scrolling, is_of_another_item};
#[cfg(feature = "hosted")]
#[doc(hidden)]
pub use host::environment::when_an_app_hides;
#[doc(hidden)]
pub use host::environment::{Scheme, runs_from_right, scheme};
pub use host::environment::{
    app_state, appearance, display_scale, is_right_to_left, light_dark, prefers_bold_text,
    prefers_more_contrast, prefers_reduced_motion, prefers_reduced_transparency, provide_safe_area,
    safe_area, system_bars, text_scale, window_safe_area, window_size,
};
pub use host::gestures::inner_drags::InnerDrag;
pub use host::gestures::pans::{Pan, PanAxis, PanPhase};
pub use host::gestures::targets::TapPosition;
pub use host::gestures::touched::HitTest;
pub use host::gestures::touches::{Touch, TouchHolder, TouchPhase};
#[doc(hidden)]
pub use host::inspector::looks::{InspectedLine, Looks};
#[doc(hidden)]
pub use host::inspector::{
    Gesture, Inspected, InspectedScroll, inspect, inspect_screen, touched_at,
};
pub use host::keyboard::{hide_keyboard, show_keyboard};
pub use host::pictures::ahead::preload_image;
pub use host::pinches::Pinch;
pub use host::scrolling::{fling, scroll_to, scroll_to_top};
#[cfg(feature = "hosted")]
#[doc(hidden)]
pub use hosted::open_app;
#[cfg(all(feature = "hosted", target_os = "ios"))]
#[doc(hidden)]
pub use hosted::open_view;
pub use item_list::{IntoItems, Items, list_of};
#[doc(hidden)]
pub use kept_text::{
    Boxes, Composition, FieldEdit, Keeper, KeptBox, KeptLink, kept_area, kept_text,
};
#[doc(hidden)]
pub use language::plurals;
pub use language::translations::Count;
#[doc(hidden)]
pub use language::translations::{Translation, Translations, Value};
pub use link::on_link;
pub use listen::{Reply, ReplySender, Sender, listen, reply};
#[doc(hidden)]
pub use listen::{Written, ask_outside, ask_outside_as, listen_outside, listen_outside_as};
pub use locale::{LocalTime, Locale, local_time, locale, time_zone};
pub use native::native;
pub use net::fetch;
pub use net::network::is_online;
pub use node::Node;
#[doc(hidden)]
pub use paste::{PasteLook, copied_text, paste_control};
#[doc(hidden)]
pub use phrases::Phrase;
#[doc(hidden)]
pub use phrases::words_of_user;
pub use reorder::{Board, Slot};
#[doc(hidden)]
pub use resumable::KeptAsk;
pub use resumable::{Resumable, resumable, step};
#[doc(hidden)]
pub use resume::on_active_again;
pub use resume::on_resume;
pub use rich::{Span, rich, span};
#[doc(hidden)]
pub use root::{code_version, reload};
pub use saved::saved;
pub use sections::{Section, SectionRow, section_list};
pub use selection::Selection;
pub use settled::settled;
pub use spring::Spring;
pub use stack::back_look::{BackGesture, BackLook, ScreenLook};
pub use stack::transition::StackTransition;
pub use stack::{Stack, stack};
#[doc(hidden)]
pub use start::TabStart;
pub use tabs::tabs;
#[doc(hidden)]
pub use tape::{
    address_without_values, fact, fact_of_now, is_played, note_files, note_folder, note_panic,
    record_session_with, show_tool, text_without_secrets, without_secrets,
};
pub use tape::{end_session, from_outside, is_taped, record_session};
pub use task::{Sleep, Task, sleep, spawn};
pub use template::Template;
#[doc(hidden)]
pub use timer::after_or_at_end;
pub use timer::{Timer, after};
pub use transition::Transition;
#[doc(hidden)]
pub use unseen::{
    do_before_opening, is_open, is_unseen, run_unseen, turn_of_unseen, wake_unseen_by, works_unseen,
};
pub use work::FrameWork;
#[doc(hidden)]
pub use written::numbers::{Amount, localized};
pub use written::numbers::{money, number, percent};
#[cfg(all(feature = "hosted", target_os = "android"))]
#[doc(hidden)]
pub use {aratu_shell::on_run, hosted::open_in_activity};

thread_local! {
    static LAST_MOUNTED: Cell<Option<Scope>> = const { Cell::new(None) };
}

/// Mounts `root` in a scene with no window, already laid out; for tests and screenshots. What was
/// mounted in this way before stops following its signals.
pub fn mount(scene: &mut Scene, root: Element, width: f32, height: f32, scale: f32) {
    if let Some(before) = LAST_MOUNTED.take() {
        before.dispose();
    }
    environment::set_display_scale(scale);
    let (mounted, ()) = scope(|| mounting::mount(scene, root));
    LAST_MOUNTED.set(Some(mounted));
    flush::flush(scene, width, height, scale);
}

/// Mounts the element returned by `root` in a window and runs until it closes.
pub fn run(config: Config, root: impl FnOnce() -> Element + 'static) -> Result<(), Error> {
    run_with(config, root, |_| false).map(drop)
}

/// Like `run`, calling `on_frame` before each frame. When it returns `true`, another frame follows.
pub fn run_with(
    config: Config,
    root: impl FnOnce() -> Element + 'static,
    on_frame: impl FnMut(Tick) -> bool + 'static,
) -> Result<Report, Error> {
    environment::set_colors(&config);
    language::set_of_app(config.languages);
    if root::is_asked_for() {
        root::set_new_root(config, Box::new(root));
        return Ok(Report::default());
    }
    let font = config.font;
    aratu_shell::run(config, ScreenApp::new(Box::new(root), font, on_frame))
}
