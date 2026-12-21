//! wgpu backend: the scene's columns in persistent GPU buffers, one draw call per layer.

mod gpu;
mod offscreen;
mod quads;
mod surface;
mod window;

pub use gpu::{Error, Gpu};
pub use offscreen::{OFFSCREEN_FORMAT, Offscreen};
pub use quads::QuadRenderer;
pub use surface::{Acquired, Frame, RenderSurface};
pub use window::{Prepared, WindowBackend};
