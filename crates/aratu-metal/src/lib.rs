//! Backend Metal: buffers compartilhados escritos no lugar, sem camada intermediária.
#![cfg(target_vendor = "apple")]

mod adaptive;
mod clock;
mod gpu;
mod host;
#[cfg(target_os = "macos")]
mod layer_shot;
mod layers;
mod offscreen;
mod quads;
mod surface;
mod window;

pub use adaptive::AdaptiveBackend;
pub use clock::FrameClock;
pub use gpu::{Error, Gpu};
#[cfg(target_os = "macos")]
pub use layer_shot::LayerOffscreen;
pub use layers::{LayerBackend, LayerTree};
pub use offscreen::Offscreen;
pub use quads::QuadRenderer;
pub use surface::{SurfaceBackend, SurfaceTarget};
pub use window::WindowBackend;
