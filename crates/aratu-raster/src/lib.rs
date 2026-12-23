//! Draws a scene with the processor, from its changes, as the backends draw it with a GPU (ADR-0077).

mod blend;
mod boxes;
mod canvas;
mod columns;
mod mapping;
mod raster;
mod shadows;
mod textures;

pub use canvas::{Bitmap, Surface};
pub use raster::Raster;
