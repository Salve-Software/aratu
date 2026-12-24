//! A drawing: shapes, their paints and their outlines.

use crate::raster::TOLERANCE;
use crate::{Affine, PathCommand, Point, Rasterizer, Shader, Stroke, stroke_path};

/// The shapes of an SVG, inside its view box.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drawing {
    pub origin: Point,
    pub size: Point,
    pub shapes: Vec<Shape>,
    pub gradients: Vec<Gradient>,
}

/// A gradient; when `of_box` is set, its units are fractions of the shape's box.
#[derive(Clone, Debug, PartialEq)]
pub struct Gradient {
    pub shader: Shader,
    pub map: Affine,
    pub of_box: bool,
}

/// A path with its paint and the map from its units to the drawing's.
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    pub steps: Vec<PathCommand>,
    pub map: Affine,
    pub stroke: Option<Stroke>,
    pub even_odd: bool,
    pub paint: Paint,
    pub opacity: f32,
}

/// The paint of a shape: the color of the surrounding text, a color, or a gradient by index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paint {
    Ink,
    Color([u8; 3]),
    Gradient(u16),
}

impl Shape {
    /// Adds the outline of the shape to a rasterizer.
    pub fn outline(&self, map: &Affine, rasterizer: &mut Rasterizer) {
        let map = map.after(&self.map);
        rasterizer.set_transform(map);
        match &self.stroke {
            None => (self.steps.iter()).for_each(|step| rasterizer.push(*step)),
            Some(line) => {
                let tolerance = TOLERANCE / map.growth().max(f32::EPSILON);
                stroke_path(&self.steps, line, tolerance, &mut |step| {
                    rasterizer.push(step);
                });
            }
        }
        rasterizer.end(self.even_odd, self.opacity);
    }
}

impl Drawing {
    /// Adds the outline of every shape, for a drawing of a single color.
    pub fn outline(&self, map: Affine, rasterizer: &mut Rasterizer) {
        rasterizer.begin(map);
        for shape in &self.shapes {
            shape.outline(&map, rasterizer);
        }
    }

    /// Returns the map that centers the drawing in `room`, as large as it fits.
    pub fn fit_in(&self, room: Point) -> Affine {
        fit_transform(self.origin, self.size, room)
    }
}

pub(crate) fn fit_transform(origin: Point, size: Point, [width, height]: Point) -> Affine {
    let by = (width / size[0]).min(height / size[1]);
    let left = (width - by * size[0]) / 2.0 - by * origin[0];
    let top = (height - by * size[1]) / 2.0 - by * origin[1];
    Affine([by, 0.0, 0.0, by, left, top])
}
