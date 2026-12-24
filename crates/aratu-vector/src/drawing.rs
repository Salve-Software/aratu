//! A drawing: shapes in groups, with their paints.

use crate::bounds::{Bounds, EVERYWHERE, around, intersection, union};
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

/// Items that are painted over each other first, and then cut and faded as one picture.
/// They show in `area`, in the units of the drawing, and through every stencil.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub items: Vec<Item>,
    pub area: Option<[Point; 2]>,
    pub stencils: Vec<Stencil>,
    pub opacity: f32,
}

/// Items that tell where a group shows: where they cover, or where they are light.
#[derive(Clone, Debug, PartialEq)]
pub struct Stencil {
    pub items: Vec<Item>,
    pub kind: StencilKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StencilKind {
    Alpha,
    Luminance,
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
            Self::Group(group) => group.bounds(map),
        }
    }
}

pub(crate) fn bounds_of(items: &[Item], map: &Affine) -> Option<Bounds> {
    let bounds = items.iter().filter_map(|item| item.bounds(map));
    bounds.reduce(union)
}

pub(crate) fn outline_items(
    items: &[Item],
    map: &Affine,
    area: Bounds,
    rasterizer: &mut Rasterizer,
) -> bool {
    items.iter().all(|item| match item {
        Item::Shape(shape) => {
            rasterizer.set_area(area);
            shape.outline(map, rasterizer);
            true
        }
        Item::Group(group) if group.is_layer() => false,
        Item::Group(group) => {
            let area = group.area_in(map, area);
            area.is_none_or(|area| outline_items(&group.items, map, area, rasterizer))
        }
    })
}

impl Group {
    pub(crate) fn is_layer(&self) -> bool {
        self.opacity < 1.0 || !self.stencils.is_empty()
    }

    pub(crate) fn area_in(&self, map: &Affine, around: Bounds) -> Option<Bounds> {
        match self.area {
            Some(area) => intersection(area.map(|corner| map.apply(corner)), around),
            None => Some(around),
        }
    }

    pub(crate) fn bounds(&self, map: &Affine) -> Option<Bounds> {
        let area = self.area_in(map, EVERYWHERE)?;
        let stencils = self.stencils.iter().map(|stencil| &stencil.items);
        let mut parts = stencils.chain([&self.items]);
        parts.try_fold(area, |area, items| {
            intersection(area, bounds_of(items, map)?)
        })
    }
}

impl Shape {
    pub(crate) fn as_box(&self) -> Option<Bounds> {
        use PathCommand::{Close, Line, Move};
        let [Move(a), Line(b), Line(c), Line(d), rest @ ..] = &self.steps[..] else {
            return None;
        };
        let is_closed = match rest {
            [] | [Close] => true,
            [Line(end)] | [Line(end), Close] => end == a,
            _ => false,
        };
        let is_solid = self.stroke.is_none() && self.opacity >= 1.0;
        if !is_closed || !is_solid || matches!(self.paint, Paint::Gradient(_)) {
            return None;
        }
        let [a, b, c, d] = [a, b, c, d].map(|corner| self.map.apply(*corner));
        let bounds = around([a, b, c, d])?;
        let size = [0, 1].map(|side| bounds[1][side] - bounds[0][side]);
        let slack = 1e-4 * (size[0] + size[1]);
        let level =
            |one: Point, other: Point, side: usize| (one[side] - other[side]).abs() <= slack;
        let is_box = |first: usize| {
            let second = 1 - first;
            level(a, b, first) && level(b, c, second) && level(c, d, first) && level(d, a, second)
        };
        (is_box(0) || is_box(1)).then_some(bounds)
    }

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
