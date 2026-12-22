//! Shapes of lines and curves: read from paths, stroked, and drawn as how much of each pixel they
//! cover.

mod affine;
mod numbers;
mod path;
mod raster;
mod stroke;

pub use affine::Affine;
pub use path::{Step, read_path};
pub use raster::{Mask, Rasterizer};
pub use stroke::{Cap, Join, Stroke, stroke};

/// Across and down, or up where the numbers of a font are meant.
pub type Point = [f32; 2];
