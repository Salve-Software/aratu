//! Shapes of lines and curves, drawn as how much of each pixel they cover.

mod affine;
mod path;
mod raster;

pub use affine::Affine;
pub use path::Step;
pub use raster::{Mask, Rasterizer};

/// Across and down, or up where the numbers of a font are meant.
pub type Point = [f32; 2];
