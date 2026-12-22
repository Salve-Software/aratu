//! wgpu backend: what the renderer draws with on Linux and Windows, and the window it shows in.

mod gpu;
mod offscreen;
mod quads;
mod surface;
mod window;

pub use gpu::{Error, Gpu};
pub use offscreen::{OFFSCREEN_FORMAT, Offscreen};
pub use quads::QuadRenderer;
pub use surface::{Acquired, Frame, RenderSurface};
pub use window::WindowBackend;
