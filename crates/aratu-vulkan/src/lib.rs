//! The Vulkan backend.
#![expect(unsafe_code, reason = "Vulkan is a C API")]

mod columns;
mod frames;
mod gpu;
mod memory;
mod offscreen;
mod pipelines;
mod quads;
mod rotation;
mod surface;
mod textures;

pub use gpu::{Error, Gpu};
pub use offscreen::Offscreen;
pub use quads::{PendingFrame, QuadRenderer};
pub use rotation::Rotation;
pub use surface::{Acquired, Frame, RenderSurface};
