//! A drawing: shapes in groups, with their paints.

use crate::bounds::{Bounds, around, union};
use crate::raster::TOLERANCE;
use crate::{Affine, PathCommand, Point, Rasterizer, Shader, Stroke, stroke_path};

/// What an SVG draws inside its view box, from back to front.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drawing {
    pub origin: Point,
    pub size: Point,
    pub items: Vec<Item>,
    pub gradients: Vec<Gradient>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Shape(Shape),
    Group(Group),
}

/// Items that are painted over each other first, and then fade as one picture.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub items: Vec<Item>,
    pub opacity: f32,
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

impl Item {
    pub(crate) fn bounds(&self, map: &Affine) -> Option<Bounds> {
        match self {
            Self::Shape(shape) => shape.bounds(map),
            Self::Group(group) => bounds_of(&group.items, map),
        }
    }
}

pub(crate) fn bounds_of(items: &[Item], map: &Affine) -> Option<Bounds> {
    let bounds = items.iter().filter_map(|item| item.bounds(map));
    bounds.reduce(union)
}

impl Shape {
    pub(crate) fn outline(&self, map: &Affine, rasterizer: &mut Rasterizer) {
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

    fn bounds(&self, map: &Affine) -> Option<Bounds> {
        let map = map.after(&self.map);
        let points = self.steps.iter().flat_map(PathCommand::points);
        let [low, high] = around(points.map(|point| map.apply(*point)))?;
        let reach = self.stroke.as_ref().map_or(0.0, Stroke::reach);
        let [a, b, c, d, ..] = map.0;
        let more = [reach * a.hypot(c), reach * b.hypot(d)];
        Some([
            [low[0] - more[0], low[1] - more[1]],
            [high[0] + more[0], high[1] + more[1]],
        ])
    }
}

pub(crate) fn fit_transform(origin: Point, size: Point, [width, height]: Point) -> Affine {
    let by = (width / size[0]).min(height / size[1]);
    let left = (width - by * size[0]) / 2.0 - by * origin[0];
    let top = (height - by * size[1]) / 2.0 - by * origin[1];
    Affine([by, 0.0, 0.0, by, left, top])
}
