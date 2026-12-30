//! What an app shows on the home screen of a phone. A widget is described as the app is, and the phone has it drawn
//! while the app is closed. Computers have none.
#![cfg_attr(
    target_os = "ios",
    expect(unsafe_code, reason = "Swift asks for the pictures")
)]

#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "ios")]
mod apple;
mod data;
#[cfg(not(any(target_os = "ios", target_os = "android")))]
mod desktop;
mod drawing;
mod links;
mod place;
#[cfg(test)]
mod tests;

use aratu_ui::{Config, Element};

#[cfg(target_os = "android")]
use android as platform;
#[cfg(target_os = "ios")]
use apple as platform;
#[cfg(not(any(target_os = "ios", target_os = "android")))]
use desktop as platform;

#[cfg(target_os = "android")]
#[doc(hidden)]
pub use android::register;
#[cfg(target_os = "ios")]
#[doc(hidden)]
pub use apple::{Drawn, Request, Taken, draw_for_swift};
pub use data::{get, put};
pub use drawing::shown;
pub use links::link;
pub use place::{Place, Size};

/// What describes a widget.
#[doc(hidden)]
pub type Describe = fn(&mut Place) -> Element;

/// The widgets of an app, as `aratu::widgets!` writes them down.
#[doc(hidden)]
pub struct Widgets {
    pub look: fn() -> Config,
    pub all: &'static [(&'static str, Describe)],
}
