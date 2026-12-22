//! Apple systems: what draws on them, and the view an app has in UIKit or AppKit.
#![cfg(target_vendor = "apple")]
#![expect(unsafe_code, reason = "Metal, UIKit and AppKit are Objective-C")]

mod adaptive;
#[cfg(target_os = "macos")]
pub mod appkit;
mod boxes;
mod clock;
mod fence;
pub mod fonts;
mod gpu;
mod guests;
pub mod host;
pub mod images;
#[cfg(target_os = "macos")]
mod layer_shot;
mod layers;
pub mod net;
mod offscreen;
mod pages;
pub mod pasteboard;
mod quads;
mod runs;
mod slide;
mod surface;
pub mod trace;
mod tracks;
#[cfg(target_os = "ios")]
pub mod uikit;
mod window;

pub use adaptive::AdaptiveBackend;
pub use clock::FrameClock;
pub use gpu::{Error, Gpu};
pub use guests::{NativeView, Seated, TestBackend};
#[cfg(target_os = "macos")]
pub use layer_shot::LayerOffscreen;
pub use layers::{LayerBackend, LayerTree};
pub use offscreen::Offscreen;
pub use quads::QuadRenderer;
pub use surface::{SurfaceBackend, SurfaceTarget};
pub use window::WindowBackend;
