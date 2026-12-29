//! Draws a scene with the processor, from its changes, as the backends draw it with a GPU (ADR-0077).

mod arcs;
mod bands;
mod blend;
mod boxes;
mod canvas;
mod changed;
mod corners;
#[cfg(test)]
mod counted;
mod glance;
mod mapping;
mod masked;
mod part;
mod pen;
mod pictures;
mod points;
mod ramps;
mod raster;
mod shadows;
mod textures;

pub use canvas::{Area, Bitmap, Paper, Surface};
pub use corners::areas_cut_by;
pub use part::{Content, Part};
pub use raster::Raster;
