//! Vulkan backend: what the renderer draws with, and the window it shows frames in.
#![expect(unsafe_code, reason = "Vulkan is a C API")]

mod columns;
mod frames;
mod gpu;
mod memory;
mod offscreen;
mod pipelines;
mod quads;
mod surface;
mod textures;
mod turn;

pub use gpu::{Error, Gpu};
pub use offscreen::Offscreen;
pub use quads::{Backlog, QuadRenderer};
pub use surface::{Acquired, Frame, RenderSurface};
pub use turn::Turn;
