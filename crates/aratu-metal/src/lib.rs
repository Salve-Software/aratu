//! Apple platforms: the Metal and Core Animation backends, and the UIKit and AppKit hosts.
#![cfg(target_vendor = "apple")]
#![expect(unsafe_code, reason = "Metal, UIKit and AppKit are Objective-C")]

mod adaptive;
#[cfg(target_os = "macos")]
pub mod appkit;
mod boxes;
mod breaks;
mod clock;
mod columns;
#[cfg(not(stills))]
mod fence;
pub mod fonts;
mod gpu;
pub mod host;
pub mod image_files;
pub mod images;
#[cfg(target_os = "macos")]
mod layer_offscreen;
mod layers;
pub mod locale;
mod locked;
mod materials;
mod native_views;
pub mod net;
mod offscreen;
mod pages;
pub mod pasteboard;
mod quads;
mod rounding;
mod runs;
mod shapes;
mod shared_image;
mod slide;
#[cfg(stills)]
mod stills;
mod surface;
mod symbols;
pub mod trace;
mod tracks;
#[cfg(target_os = "ios")]
pub mod uikit;
mod window;

pub use adaptive::AdaptiveBackend;
pub use clock::FrameClock;
pub use gpu::{Error, Gpu};
#[cfg(target_os = "macos")]
pub use layer_offscreen::LayerOffscreen;
pub use layers::{LayerBackend, LayerTree};
pub use native_views::{MountedView, NativeView, SceneView};
pub use offscreen::Offscreen;
pub use quads::QuadRenderer;
pub use shapes::draws_shapes;
pub use shared_image::{share_image, share_pixels};
pub use surface::{SurfaceBackend, SurfaceTarget};
pub use window::WindowBackend;
