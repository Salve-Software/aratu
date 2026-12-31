//! Apps for iOS, Android and the desktop, with one code base in Rust.

#[cfg(target_os = "android")]
pub mod android;
pub mod prelude;

#[cfg(feature = "auth")]
pub use aratu_auth as auth;
#[cfg(feature = "biometrics")]
pub use aratu_biometrics as biometrics;
#[cfg(feature = "camera")]
pub use aratu_camera as camera;
#[cfg(feature = "charts")]
pub use aratu_charts as charts;
#[cfg(feature = "codes")]
pub use aratu_codes as codes;
#[cfg(feature = "components")]
pub use aratu_components as components;
#[cfg(feature = "explorer")]
pub use aratu_explorer as explorer;
#[cfg(feature = "location")]
pub use aratu_location as location;
#[cfg(feature = "lottie")]
pub use aratu_lottie as lottie;
#[cfg(feature = "maps")]
pub use aratu_maps as maps;
#[cfg(feature = "media")]
pub use aratu_media as media;
#[cfg(feature = "microphone")]
pub use aratu_microphone as microphone;
#[cfg(feature = "notifications")]
pub use aratu_notifications as notifications;
#[cfg(feature = "pdf")]
pub use aratu_pdf as pdf;
#[cfg(feature = "push")]
pub use aratu_push as push;
#[cfg(feature = "refresh")]
pub use aratu_refresh as refresh;
#[cfg(feature = "system")]
pub use aratu_system as system;
#[cfg(feature = "transfers")]
pub use aratu_transfers as transfers;
pub use aratu_ui::*;
#[cfg(feature = "updates")]
pub use aratu_updates as updates;
#[cfg(feature = "web")]
pub use aratu_web as web;
#[cfg(feature = "widgets")]
pub use aratu_widgets as widgets;
#[cfg(feature = "writing")]
pub use aratu_writing as writing;

#[cfg(feature = "dynamic")]
use aratu_dylib as runner;
#[cfg(feature = "dynamic")]
pub use aratu_dylib::reload_entry;
#[cfg(not(feature = "dynamic"))]
use aratu_ui as runner;

/// Mounts the element returned by `root` in a window and runs until it closes.
pub fn run(config: Config, root: impl FnOnce() -> Element + 'static) -> Result<(), Error> {
    prepare();
    runner::run(config, root)
}

/// Like `run`, calling `on_frame` before each frame. When it returns `true`, another frame follows.
pub fn run_with(
    config: Config,
    root: impl FnOnce() -> Element + 'static,
    on_frame: impl FnMut(Tick) -> bool + 'static,
) -> Result<Report, Error> {
    prepare();
    runner::run_with(config, root, on_frame)
}

fn prepare() {
    #[cfg(feature = "notifications")]
    notifications::prepare();
    #[cfg(feature = "push")]
    push::prepare();
    #[cfg(feature = "refresh")]
    refresh::prepare();
    #[cfg(feature = "transfers")]
    transfers::prepare();
    #[cfg(feature = "updates")]
    updates::prepare();
}

/// Defines the entry points of an app from its `run` function, in the root of its library.
///
/// ```no_run
/// # use aratu::{Config, Error, text};
/// aratu::main!(run);
///
/// pub fn run() -> Result<(), Error> {
///     aratu::run(Config::default(), || text("Hello"))
/// }
/// # fn main() {}
/// ```
#[macro_export]
macro_rules! main {
    ($run:expr) => {
        $crate::app_entry!($run);
        $crate::reload_entry!($run);
        $crate::update_entry!($run);
    };
}

/// Makes a function of each word that the app says, which returns it in the language of its user. A word
/// that is missing in one of the languages in `Cargo.toml` does not compile, nor one without its values.
///
/// ```
/// # use aratu::text;
/// # mod words {
/// // src/words.rs, with `languages = ["en", "pt"]` under `[package.metadata.aratu]` in Cargo.toml.
/// aratu::words! {
///     shopping { en: "Shopping", pt: "Compras" }
///     bought(done, all) { en: "{done} of {all}", pt: "{done} de {all}" }
///     items(count) {
///         en: { one: "{count} item", other: "{count} items" },
///         pt: { one: "{count} item", other: "{count} itens" },
///     }
/// }
/// # }
/// let page = [text(words::shopping()), text(words::bought(3, 10)), text(words::items(7))];
/// ```
#[macro_export]
macro_rules! words {
    ($($words:tt)*) => {
        $crate::write_words! { ($crate) () $($words)* }
    };
}

/// The languages in the `Cargo.toml` of the app, for its `Config`: `languages: aratu::languages!()`.
#[macro_export]
macro_rules! languages {
    () => {
        $crate::read_languages!()
    };
}

/// Tells the phones which functions describe the widgets of the app, each under its own name in `Cargo.toml`. The first
/// one here returns the `Config` that `run` gives to `aratu::run`, for their colors, their font and their languages.
///
/// ```ignore
/// aratu::main!(run);
/// aratu::widgets!(look, next_tide);
/// ```
#[cfg(feature = "widgets")]
#[macro_export]
macro_rules! widgets {
    ($look:expr, $($widget:ident),+ $(,)?) => {
        $crate::check_widgets!($($widget)+);
        const _: () = {
            static WIDGETS: $crate::widgets::Widgets = $crate::widgets::Widgets {
                look: $look,
                all: &[$((stringify!($widget), $widget)),+],
            };

            #[cfg(target_os = "ios")]
            #[allow(unsafe_code, reason = "the extension finds the function by its name")]
            #[unsafe(no_mangle)]
            unsafe extern "C" fn aratu_draw_widget(
                request: *const $crate::widgets::Request,
                context: *mut ::core::ffi::c_void,
                taken: $crate::widgets::Taken,
            ) {
                // SAFETY: the extension gives a request that it keeps until this returns.
                unsafe { $crate::widgets::draw_for_swift(&WIDGETS, request, context, taken) }
            }

            #[cfg(target_os = "android")]
            #[allow(unsafe_code, reason = "Java finds the function by its exported name")]
            #[unsafe(no_mangle)]
            extern "system" fn Java_dev_aratu_widgets_WidgetProvider_register(
                _: *mut ::core::ffi::c_void,
                _: *mut ::core::ffi::c_void,
            ) {
                $crate::widgets::register(&WIDGETS);
            }

            let _ = &WIDGETS;
        };
    };
}

#[doc(hidden)]
#[cfg(not(feature = "dynamic"))]
#[macro_export]
macro_rules! reload_entry {
    ($run:expr) => {};
}

#[doc(hidden)]
#[cfg(feature = "updates")]
#[macro_export]
macro_rules! update_entry {
    ($run:expr) => {
        #[allow(
            unsafe_code,
            reason = "an app that is open enters an update by this name"
        )]
        #[unsafe(no_mangle)]
        fn aratu_run() -> ::std::result::Result<(), ::std::string::String> {
            let run = $run;
            run().map(|_| ()).map_err(|error| error.to_string())
        }
    };
}

#[doc(hidden)]
#[cfg(not(feature = "updates"))]
#[macro_export]
macro_rules! update_entry {
    ($run:expr) => {};
}

#[doc(hidden)]
#[cfg(not(feature = "hosted"))]
#[macro_export]
macro_rules! app_entry {
    ($run:expr) => {
        $crate::android_main!($run);
    };
}

#[doc(hidden)]
#[cfg(feature = "hosted")]
#[macro_export]
macro_rules! app_entry {
    ($run:expr) => {
        #[cfg(target_os = "android")]
        $crate::on_run!(|| $crate::open_in_activity($run));

        #[cfg(target_os = "ios")]
        #[allow(
            unsafe_code,
            reason = "`AratuViewController` finds the function by its name"
        )]
        #[unsafe(no_mangle)]
        extern "C" fn aratu_open_view() -> *mut ::core::ffi::c_void {
            $crate::open_view($run)
        }
    };
}

#[cfg(doctest)]
#[doc = include_str!("../../../README.md")]
struct ReadmeExamples;
