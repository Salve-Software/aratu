//! Draws a scene with the processor. To the renderer that every backend shares it is one more GPU,
//! whose memory is the program's and whose shaders are functions (ADR-0077).

mod blend;
mod boxes;
mod canvas;
mod gpu;
mod mapping;
mod shadows;
mod textures;

pub use canvas::{Bitmap, Surface};
pub use gpu::Raster;
