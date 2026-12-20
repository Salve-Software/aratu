//! Backend Metal: buffers compartilhados escritos no lugar, sem camada intermediária.
#![cfg(target_vendor = "apple")]

mod gpu;
mod offscreen;
mod quads;
mod window;

pub use gpu::{Error, Gpu};
pub use offscreen::Offscreen;
pub use quads::QuadRenderer;
pub use window::WindowBackend;
