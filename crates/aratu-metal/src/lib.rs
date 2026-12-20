//! Backend Metal: buffers compartilhados escritos no lugar, sem camada intermediária.
#![cfg(target_vendor = "apple")]

mod clock;
mod gpu;
mod offscreen;
mod quads;
mod surface;
mod window;

pub use clock::FrameClock;
pub use gpu::{Error, Gpu};
pub use offscreen::Offscreen;
pub use quads::QuadRenderer;
pub use surface::{SurfaceBackend, SurfaceTarget};
pub use window::WindowBackend;
