//! Backend wgpu: colunas da cena em buffers persistentes na GPU, um draw call por camada.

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
