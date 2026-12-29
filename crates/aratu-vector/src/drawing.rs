//! A drawing: shapes in groups, with their paints.

use crate::bounds::{Bounds, EVERYWHERE, around, intersection, union};
use crate::raster::TOLERANCE;
use crate::{Affine, Bitmap, Filter, PathCommand, Point, Rasterizer, Shader, Stroke};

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
    Bitmap(Bitmap),
}

/// Items that are painted over each other first, and then changed, cut and faded as one picture.
/// They show in `area`, in the units of the drawing, and through every stencil.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub items: Vec<Item>,
    pub filter: Option<Box<Filter>>,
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

impl Drawing {
    /// Returns what its bitmaps say, in the order that they are painted.
    pub fn texts(&self) -> Vec<&str> {
        let mut texts = Vec::new();
        collect_texts(&self.items, &mut texts);
        texts
    }

    /// Fills what its lines close, each in the paint of the line.
    #[must_use]
    pub fn filled(mut self) -> Self {
        fill_outlines(&mut self.items);
        self
    }

    /// Makes its lines as many times as thick.
    #[must_use]
    pub fn thickened(mut self, by: f32) -> Self {
        thicken_lines(&mut self.items, by);
        self
    }
}

fn thicken_lines(items: &mut [Item], by: f32) {
    for item in items {
        match item {
            Item::Shape(shape) => {
                if let Some(line) = &mut shape.stroke {
                    line.width *= by;
                }
            }
            Item::Group(group) => {
                thicken_lines(&mut group.items, by);
                for stencil in &mut group.stencils {
                    thicken_lines(&mut stencil.items, by);
                }
            }
            Item::Bitmap(_) => {}
        }
    }
}

fn fill_outlines(items: &mut Vec<Item>) {
    for mut item in std::mem::take(items) {
        match &mut item {
            Item::Shape(outline) if outline.stroke.is_some() => {
                let mut inside = outline.clone();
                inside.stroke = None;
                items.push(Item::Shape(inside));
            }
            Item::Group(group) => fill_outlines(&mut group.items),
            Item::Shape(_) | Item::Bitmap(_) => {}
        }
        items.push(item);
    }
}

fn collect_texts<'a>(items: &'a [Item], texts: &mut Vec<&'a str>) {
    for item in items {
        match item {
            Item::Bitmap(bitmap) => texts.extend(bitmap.text.as_deref()),
            Item::Group(group) if group.opacity > 0.0 => collect_texts(&group.items, texts),
            Item::Group(_) | Item::Shape(_) => {}
        }
    }
}

impl Item {
    /// Returns the box around what it paints, or a somewhat larger one.
    pub fn bounds(&self, map: &Affine) -> Option<Bounds> {
        match self {
            Self::Shape(shape) => shape.bounds(map),
            Self::Group(group) => group.bounds(map),
            Self::Bitmap(bitmap) => bitmap.bounds(map),
        }
    }
}

pub(crate) fn changed_bounds(
    before: Option<&Item>,
    now: Option<&Item>,
    map: &Affine,
) -> Option<Bounds> {
    if let (Some(Item::Shape(before)), Some(Item::Shape(now))) = (before, now)
        && let Some(alike) = now.steps_as_in(before)
    {
        let ends = [before, now].map(|shape| shape.bounds_after(alike, map));
        return ends.into_iter().flatten().reduce(union);
    }
    let bounds = [before, now].map(|item| item?.bounds(map));
    bounds.into_iter().flatten().reduce(union)
}

pub(crate) fn steps_of(items: &[Item]) -> usize {
    let steps = items.iter().map(|item| match item {
        Item::Shape(shape) => shape.steps.len(),
        Item::Group(group) => {
            let stencils = group.stencils.iter();
            let stencils = stencils.map(|stencil| steps_of(&stencil.items));
            steps_of(&group.items) + stencils.sum::<usize>()
        }
        Item::Bitmap(_) => 0,
    });
    steps.sum()
}

pub(crate) fn bounds_of(items: &[Item], map: &Affine) -> Option<Bounds> {
    let bounds = items.iter().filter_map(|item| item.bounds(map));
    bounds.reduce(union)
}

pub(crate) fn outline_items(
    items: &[Item],
    gradients: &[Gradient],
    map: &Affine,
    area: Bounds,
    rasterizer: &mut Rasterizer,
) -> bool {
    items.iter().all(|item| match item {
        Item::Shape(shape) if shape.paint.is_opaque(gradients) => {
            rasterizer.set_area(area);
            shape.outline(map, rasterizer);
            true
        }
        Item::Group(group) if group.is_layer() => false,
        Item::Group(group) => {
            let area = group.area_in(map, area);
            area.is_none_or(|area| outline_items(&group.items, gradients, map, area, rasterizer))
        }
        Item::Shape(_) | Item::Bitmap(_) => false,
    })
}

impl Paint {
    fn is_opaque(self, gradients: &[Gradient]) -> bool {
        match self {
            Self::Ink | Self::Color(_) => true,
            Self::Gradient(at) => {
                let gradient = gradients.get(usize::from(at));
                gradient.is_some_and(|gradient| gradient.shader.is_opaque())
            }
        }
    }
}

impl Group {
    /// Items that are painted as they are, until the other fields say more.
    pub fn new(items: Vec<Item>) -> Self {
        Self {
            items,
            filter: None,
            area: None,
            stencils: Vec::new(),
            opacity: 1.0,
        }
    }

    pub(crate) fn is_layer(&self) -> bool {
        self.opacity < 1.0 || !self.stencils.is_empty() || self.filter.is_some()
    }

    pub(crate) fn area_in(&self, map: &Affine, around: Bounds) -> Option<Bounds> {
        match self.area {
            Some(area) => intersection(area.map(|corner| map.apply(corner)), around),
            None => Some(around),
        }
    }

    /// Returns the box around what it paints, or a somewhat larger one.
    pub fn bounds(&self, map: &Affine) -> Option<Bounds> {
        let area = self.area_in(map, EVERYWHERE)?;
        let painted = match &self.filter {
            Some(filter) => filter.area_in(map),
            None => bounds_of(&self.items, map),
        };
        let mut stencils = self.stencils.iter();
        stencils.try_fold(intersection(area, painted?)?, |area, stencil| {
            intersection(area, bounds_of(&stencil.items, map)?)
        })
    }
}

impl Shape {
    /// Returns the upright box that it fills in one color; `None` if it is anything else.
    pub fn as_box(&self) -> Option<Bounds> {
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
                rasterizer.push_stroke(&self.steps, line, tolerance);
            }
        }
        rasterizer.end(self.even_odd, self.opacity);
    }

    // How many of the first steps a line has in common with another of the same style. What a line
    // covers around them does not depend on the steps that follow.
    fn steps_as_in(&self, other: &Self) -> Option<usize> {
        let is_solid = |line: &Stroke| line.dashes.is_empty();
        let is_line = self.stroke.as_ref().is_some_and(is_solid);
        let is_alike = self.stroke == other.stroke
            && self.map == other.map
            && self.paint == other.paint
            && self.opacity == other.opacity;
        let pairs = || self.steps.iter().zip(&other.steps);
        (is_line && is_alike && !matches!(self.paint, Paint::Gradient(_)))
            .then(|| pairs().take_while(|(one, other)| one == other).count())
    }

    fn bounds_after(&self, alike: usize, map: &Affine) -> Option<Bounds> {
        let (passed, rest) = self.steps.split_at(alike);
        let starts = |step: &&PathCommand| matches!(step, PathCommand::Move(_));
        let closes = |step: &PathCommand| *step == PathCommand::Close;
        let is_closed = passed.last().is_some_and(closes)
            || rest.iter().take_while(|step| !starts(step)).any(closes);
        let start = passed.iter().rfind(starts).filter(|_| is_closed);
        let known = passed.last().into_iter().chain(start).chain(rest);
        self.reached(known.flat_map(PathCommand::points), map)
    }

    /// Returns the box around the points of its path and the width of its stroke.
    pub fn bounds(&self, map: &Affine) -> Option<Bounds> {
        self.reached(self.steps.iter().flat_map(PathCommand::points), map)
    }

    fn reached<'a>(
        &self,
        points: impl IntoIterator<Item = &'a Point>,
        map: &Affine,
    ) -> Option<Bounds> {
        let map = map.after(&self.map);
        let points = points.into_iter();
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

/// Returns the map that shows a box as large as it fits, in the middle of a room.
pub fn fit_transform(origin: Point, size: Point, [width, height]: Point) -> Affine {
    let by = (width / size[0]).min(height / size[1]);
    let left = (width - by * size[0]) / 2.0 - by * origin[0];
    let top = (height - by * size[1]) / 2.0 - by * origin[1];
    Affine([by, 0.0, 0.0, by, left, top])
}
