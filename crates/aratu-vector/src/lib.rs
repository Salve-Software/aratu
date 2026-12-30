//! Vector graphics: paths, strokes, gradients, filters and an antialiased rasterizer.

mod affine;
mod bitmap;
pub mod bounds;
mod changes;
mod drawing;
mod filter;
pub mod numbers;
mod paint;
mod path;
mod picture;
mod raster;
mod shader;
mod stroke;

pub use affine::Affine;
pub use bitmap::{Bitmap, Texels};
pub use drawing::{
    Drawing, Gradient, Group, Item, Paint, Shape, Stencil, StencilKind, fit_transform,
};
pub use filter::{Blend, Combine, Filter, Share, Source, Step};
pub use paint::Painted;
pub use path::{PathCommand, flatten_path, parse_path, push_ellipse, push_rect};
pub use picture::Picture;
pub use raster::{Mask, Rasterizer, TOLERANCE};
pub use shader::{Color, ColorStops, Shader, Spread};
pub use stroke::{Cap, Join, Stroke, stroke_path};

/// Coordinates, with y down in drawings and up in fonts.
pub type Point = [f32; 2];
