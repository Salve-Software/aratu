//! The framework as a dynamic library, for development. An app that links it is built in a fraction
//! of a second, and gets its new versions from `aratu run` without starting again.

#![expect(unsafe_code, reason = "loads the new versions of the app")]

mod client;
mod crash;
mod inspector;
mod problem;
mod replay;
mod tool;

#[cfg(feature = "auth")]
use aratu_auth as _;
#[cfg(feature = "biometrics")]
use aratu_biometrics as _;
#[cfg(feature = "camera")]
use aratu_camera as _;
#[cfg(feature = "charts")]
use aratu_charts as _;
#[cfg(feature = "codes")]
use aratu_codes as _;
#[cfg(feature = "components")]
use aratu_components as _;
#[cfg(feature = "location")]
use aratu_location as _;
#[cfg(feature = "lottie")]
use aratu_lottie as _;
#[cfg(feature = "maps")]
use aratu_maps as _;
#[cfg(feature = "media")]
use aratu_media as _;
#[cfg(feature = "microphone")]
use aratu_microphone as _;
#[cfg(feature = "notifications")]
use aratu_notifications as _;
#[cfg(feature = "pdf")]
use aratu_pdf as _;
#[cfg(feature = "push")]
use aratu_push as _;
#[cfg(feature = "refresh")]
use aratu_refresh as _;
#[cfg(feature = "system")]
use aratu_system as _;
#[cfg(feature = "transfers")]
use aratu_transfers as _;
use aratu_ui::{Config, Element, Error, Report, Tick, is_unseen};
#[cfg(feature = "updates")]
use aratu_updates as _;
#[cfg(feature = "web")]
use aratu_web as _;
#[cfg(feature = "widgets")]
use aratu_widgets as _;
#[cfg(feature = "writing")]
use aratu_writing as _;

/// Like `aratu_ui::run`, and connects to `aratu run`.
pub fn run(config: Config, root: impl FnOnce() -> Element + 'static) -> Result<(), Error> {
    if let Some(session) = replay::asked() {
        replay::tell(&session, config, with_tools(root));
        return Ok(());
    }
    let _connection = (!is_unseen()).then(|| client::connect(&config));
    aratu_ui::run(config, with_tools(root))
}

/// Like `aratu_ui::run_with`, and connects to `aratu run`. `on_frame` is not called as a session is played.
pub fn run_with(
    config: Config,
    root: impl FnOnce() -> Element + 'static,
    on_frame: impl FnMut(Tick) -> bool + 'static,
) -> Result<Report, Error> {
    if let Some(session) = replay::asked() {
        replay::tell(&session, config, with_tools(root));
        return Ok(Report::default());
    }
    let _connection = (!is_unseen()).then(|| client::connect(&config));
    aratu_ui::run_with(config, with_tools(root), on_frame)
}

fn with_tools(root: impl FnOnce() -> Element + 'static) -> impl FnOnce() -> Element + 'static {
    move || root().child(inspector::layer()).child(problem::panel())
}

/// Exports the function that the running app calls in a new version of itself.
#[macro_export]
macro_rules! reload_entry {
    ($run:expr) => {
        #[allow(unsafe_code, reason = "the app finds the entry point by its name")]
        #[unsafe(no_mangle)]
        fn aratu_main() -> ::std::result::Result<(), ::std::string::String> {
            let run = $run;
            run().map(|_| ()).map_err(|error| error.to_string())
        }
    };
}
