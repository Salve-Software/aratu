//! Shapes of lines and curves: read from SVG, stroked, and drawn as how much of each pixel they cover.

mod affine;
mod numbers;
mod paint;
mod path;
mod raster;
mod shader;
mod stroke;
mod svg;

pub use affine::Affine;
pub use path::{Step, read_path};
pub use raster::{Mask, Rasterizer, TOLERANCE};
pub use shader::{Color, ColorLine, Shader, Spread};
pub use stroke::{Cap, Join, Stroke, stroke};
pub use svg::{Drawing, Gradient, Paint, Shape};

/// Across and down, or up where the numbers of a font are meant.
pub type Point = [f32; 2];
