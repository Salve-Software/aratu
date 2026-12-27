//! Vector graphics: SVG parsing, strokes, gradients and an antialiased rasterizer.

mod affine;
mod bitmap;
mod bounds;
mod drawing;
mod filter;
mod numbers;
mod paint;
mod path;
mod raster;
mod shader;
mod stroke;
mod svg;

pub use affine::Affine;
pub use bitmap::{Bitmap, Texels};
pub use drawing::{Drawing, Gradient, Group, Item, Paint, Shape, Stencil, StencilKind};
pub use filter::{Blend, Combine, Filter, Share, Source, Step};
pub use paint::Painted;
pub use path::{PathCommand, parse_path};
pub use raster::{Mask, Rasterizer, TOLERANCE};
pub use shader::{Color, ColorStops, Shader, Spread};
pub use stroke::{Cap, Join, Stroke, stroke_path};
pub use svg::size_of_svg;

/// Coordinates, with y down in drawings and up in fonts.
pub type Point = [f32; 2];
