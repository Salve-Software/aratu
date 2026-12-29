//! Paints a drawing in its colors, or as an icon of a single one.

mod areas;
mod blur;
mod canvas;
mod colors;
mod filtered;
mod painted;

pub use painted::Painted;

use canvas::{Brush, Canvas};
use filtered::Pixels;
use smallvec::SmallVec;

use crate::bounds::{Bounds, EVERYWHERE, intersection, whole_pixels, wider};
use crate::drawing::{bounds_of, fit_transform, outline_items};
use crate::raster::Mask;
use crate::{
    Affine, Bitmap, Drawing, Filter, Gradient, Group, Item, Paint, Point, Rasterizer, Shape,
    Stencil, StencilKind, Texels,
};

// Groups in groups hold a canvas each. A drawing gets this many times its size for them, or more
// where it is small: the shadow of an icon is larger than the icon.
const LAYERS: usize = 4;
const LEAST_TEXELS_OF_LAYERS: usize = 1 << 20;
// The picture that a filter begins with, and the shadows that it makes of it.
const CANVASES_OF_A_FILTER: usize = 2;

struct Painter<'a> {
    gradients: &'a [Gradient],
    map: Affine,
    rasterizer: &'a mut Rasterizer,
    texels_left: usize,
}

impl Drawing {
    /// Paints the drawing, as large as it fits, into premultiplied RGBA rows.
    pub fn paint(&self, size: [u32; 2]) -> Vec<u8> {
        let room = size.map(|side| side as f32);
        let map = fit_transform(self.origin, self.size, room);
        let mut canvas = Canvas::new([[0.0; 2], room]);
        self.paint_view(&map, &mut canvas, &mut Rasterizer::default());
        canvas.into_bytes()
    }

    /// Rasterizes the drawing in a single color, as large as it fits in a box.
    /// `None` when it is empty or a side is longer than `longest`.
    pub fn cover<'a>(
        &self,
        corner: Point,
        size: Point,
        longest: u32,
        rasterizer: &'a mut Rasterizer,
    ) -> Option<Mask<'a>> {
        let map = Affine::translate(corner).after(&fit_transform(self.origin, self.size, size));
        self.mask_in(EVERYWHERE, &map, longest, rasterizer)
    }

    /// Returns how much of each pixel of a room the drawing covers, stretched over the box between
    /// two corners. It is cut where the room ends.
    pub fn cover_box(
        &self,
        [low, high]: [Point; 2],
        room: [u32; 2],
        rasterizer: &mut Rasterizer,
    ) -> Vec<u8> {
        let [across, down] = [0, 1].map(|side| (high[side] - low[side]) / self.size[side]);
        let [x, y] = self.origin;
        let (left, top) = (low[0] - across * x, low[1] - down * y);
        let map = Affine([across, 0.0, 0.0, down, left, top]);
        let mut texels = vec![0; room[0] as usize * room[1] as usize];
        let area = intersection(self.view(&map), [[0.0; 2], room.map(|side| side as f32)]);
        let mask = area.and_then(|area| self.mask_in(area, &map, u32::MAX, rasterizer));
        let Some(mask) = mask else {
            return texels;
        };
        let (left, width) = (mask.left as usize, mask.width as usize);
        let rows = texels.chunks_exact_mut(room[0] as usize);
        let covers = mask.texels.chunks_exact(width);
        for (row, covers) in rows.skip(mask.top as usize).zip(covers) {
            row[left..left + width].copy_from_slice(covers);
        }
        texels
    }

    fn mask_in<'a>(
        &self,
        area: Bounds,
        map: &Affine,
        longest: u32,
        rasterizer: &'a mut Rasterizer,
    ) -> Option<Mask<'a>> {
        rasterizer.begin(*map);
        if outline_items(&self.items, &self.gradients, map, area, rasterizer) {
            return rasterizer.mask(longest);
        }
        let shown = intersection(bounds_of(&self.items, map)?, self.view(map))?;
        let area = intersection(shown, area)?;
        let [width, height] = Canvas::size(area);
        if width.max(height) > longest as usize {
            return None;
        }
        let mut canvas = Canvas::new(area);
        self.paint_view(map, &mut canvas, rasterizer);
        Some(rasterizer.hold_mask(canvas.corner, width, canvas.alpha()))
    }

    fn paint_view(&self, map: &Affine, canvas: &mut Canvas, rasterizer: &mut Rasterizer) {
        self.paint_in(&[canvas.bounds()], map, canvas, rasterizer);
    }

    fn paint_in(
        &self,
        areas_apart: &[Bounds],
        map: &Affine,
        canvas: &mut Canvas,
        rasterizer: &mut Rasterizer,
    ) {
        let mut painter = Painter {
            gradients: &self.gradients,
            map: *map,
            rasterizer,
            texels_left: (canvas.texels.len() * LAYERS).max(LEAST_TEXELS_OF_LAYERS),
        };
        let areas = parts_within(self.view(map), areas_apart);
        painter.paint(&self.items, &areas, canvas);
    }

    fn view(&self, map: &Affine) -> Bounds {
        let end = [0, 1].map(|side| self.origin[side] + self.size[side]);
        [self.origin, end].map(|corner| map.apply(corner))
    }
}

fn parts_within(outer: Bounds, areas: &[Bounds]) -> SmallVec<[Bounds; 4]> {
    let parts = areas.iter().filter_map(|area| intersection(outer, *area));
    parts.collect()
}

impl<'a> Painter<'a> {
    fn paint(&mut self, items: &[Item], areas: &[Bounds], canvas: &mut Canvas) {
        if areas.is_empty() {
            return;
        }
        for item in items {
            match item {
                Item::Shape(shape) => self.paint_shape(shape, areas, canvas),
                Item::Group(group) if group.is_layer() => {
                    for area in areas {
                        self.paint_layer(group, *area, canvas);
                    }
                }
                Item::Group(group) => match group.area_in(&self.map, EVERYWHERE) {
                    Some(area) if area != EVERYWHERE => {
                        self.paint(&group.items, &parts_within(area, areas), canvas);
                    }
                    Some(_) => self.paint(&group.items, areas, canvas),
                    None => {}
                },
                Item::Bitmap(bitmap) => {
                    for area in areas {
                        self.paint_bitmap(bitmap, *area, canvas);
                    }
                }
            }
        }
    }

    fn paint_layer(&mut self, group: &Group, area: Bounds, canvas: &mut Canvas) {
        let Some(area) = group.area_in(&self.map, area) else {
            return;
        };
        let bounds = group.bounds(&self.map).map(whole_pixels);
        let Some(area) = bounds.and_then(|bounds| intersection(area, bounds)) else {
            return;
        };
        let [width, height] = Canvas::size(area);
        let Some(left) = self.texels_left.checked_sub(width * height) else {
            return self.paint(&group.items, &[area], canvas);
        };
        let before = std::mem::replace(&mut self.texels_left, left);
        let mut layer = Canvas::new(area);
        match &group.filter {
            Some(filter) => self.paint_filtered(&group.items, filter, area, &mut layer),
            None => self.paint(&group.items, &[area], &mut layer),
        }
        for stencil in &group.stencils {
            match self.cover(stencil, whole_pixels(area)) {
                Some(mask) if stencil.is_inverted => layer.cut_out(&mask),
                Some(mask) => layer.keep(&mask),
                None if stencil.is_inverted => {}
                None => layer.clear(),
            }
        }
        canvas.blend(&layer, group.opacity);
        self.texels_left = before;
    }

    fn paint_filtered(
        &mut self,
        items: &[Item],
        filter: &Filter,
        area: Bounds,
        canvas: &mut Canvas,
    ) {
        let [across, down] = self.map.stretch();
        let [right, below] = filter.reach();
        let rounded = filter.steps.len() as f32;
        let reach = [right * across, below * down].map(|side| side + rounded);
        let near = wider(area, reach);
        let whole = filter.area_in(&self.map);
        let Some(near) = whole.and_then(|whole| intersection(whole, near)) else {
            return;
        };
        let near = whole_pixels(near);
        let [width, height] = Canvas::size(near);
        let needed = CANVASES_OF_A_FILTER * width * height;
        let Some(left) = self.texels_left.checked_sub(needed) else {
            return self.paint(items, &[area], canvas);
        };
        let before = std::mem::replace(&mut self.texels_left, left);
        let mut picture = Canvas::new(near);
        self.paint(items, &[near], &mut picture);
        self.texels_left = before;

        let shown = Canvas::size(area);
        let (corner, from) = (canvas.corner, picture.corner);
        let [left, top] = [0, 1].map(|side| (corner[side] - from[side]) as usize);
        match &*filter.run(&self.map, picture.texels, width) {
            Pixels::Nothing => {}
            Pixels::Shade(color, covers) => {
                let rows = covers.chunks_exact(width).skip(top).take(shown[1]);
                let rows = rows.map(|row| &row[left..][..shown[0]]);
                let mask = self.rasterizer.hold_rows(corner, shown[0], rows, 1.0);
                canvas.fill(&mask, &Brush::Solid(*color));
            }
            Pixels::Colors(texels) => {
                let rows = texels.chunks_exact(width * 4).skip(top).take(shown[1]);
                let rows = rows.map(|row| &row[left * 4..][..shown[0] * 4]);
                canvas.blend_rows(corner, shown[0], rows, 1.0);
            }
        }
    }

    fn cover(&mut self, stencil: &Stencil, area: Bounds) -> Option<Mask<'_>> {
        let (is_alpha, items) = (stencil.kind == StencilKind::Alpha, &stencil.items);
        self.rasterizer.begin(self.map);
        if is_alpha && outline_items(items, self.gradients, &self.map, area, self.rasterizer) {
            return self.rasterizer.mask(u32::MAX);
        }
        let mut canvas = Canvas::new(area);
        self.paint(items, &[area], &mut canvas);
        let (corner, width) = (canvas.corner, canvas.width);
        Some(match stencil.kind {
            StencilKind::Alpha => self.rasterizer.hold_mask(corner, width, canvas.alpha()),
            StencilKind::Luminance => {
                (self.rasterizer).hold_mask(corner, width, canvas.luminance())
            }
        })
    }

    fn paint_shape(&mut self, shape: &Shape, areas: &[Bounds], canvas: &mut Canvas) {
        let Some(bounds) = shape.bounds(&self.map) else {
            return;
        };
        let is_there = |area: &&Bounds| intersection(bounds, **area).is_some();
        let there: SmallVec<[Bounds; 4]> = areas.iter().filter(is_there).copied().collect();
        if there.is_empty() {
            return;
        }
        let Some(brush) = self.brush(shape) else {
            return;
        };
        if let [area] = there[..] {
            self.rasterizer.begin_clipped(self.map, area);
            shape.outline(&self.map, self.rasterizer);
            if let Some(mask) = self.rasterizer.mask(u32::MAX) {
                canvas.fill(&mask, &brush);
            }
        } else {
            self.rasterizer.begin(self.map);
            shape.outline(&self.map, self.rasterizer);
            (self.rasterizer).masks_in(&there, |mask| canvas.fill(mask, &brush));
        }
    }

    fn paint_bitmap(&mut self, bitmap: &Bitmap, area: Bounds, canvas: &mut Canvas) {
        let Some(bounds) = bitmap.bounds(&self.map) else {
            return;
        };
        let Some(shown) = intersection(bounds, whole_pixels(area)) else {
            return;
        };
        let (corner, [width, _]) = (shown[0].map(|side| side as i32), Canvas::size(shown));
        match &bitmap.texels {
            Texels::Coverage {
                levels,
                paint,
                opacity,
            } => {
                let brush = self.brush_with(*paint, |painter, of_box| {
                    Some(if of_box {
                        over_box(bounds)
                    } else {
                        painter.map
                    })
                });
                let Some(brush) = brush else {
                    return;
                };
                let rows = bitmap.rows_in(levels, 1, (bounds, shown));
                let mask = self.rasterizer.hold_rows(corner, width, rows, *opacity);
                canvas.fill(&mask, &brush);
            }
            Texels::Colors(texels) => {
                canvas.blend_rows(
                    corner,
                    width,
                    bitmap.rows_in(texels, 4, (bounds, shown)),
                    1.0,
                );
            }
        }
    }

    fn brush(&mut self, shape: &Shape) -> Option<Brush<'a>> {
        self.brush_with(shape.paint, |painter, of_box| {
            let there = painter.map.after(&shape.map);
            if !of_box {
                return Some(there);
            }
            let bounds = path_bounds(shape, painter.rasterizer)?;
            Some(there.after(&over_box(bounds)))
        })
    }

    fn brush_with(
        &mut self,
        paint: Paint,
        place: impl FnOnce(&mut Self, bool) -> Option<Affine>,
    ) -> Option<Brush<'a>> {
        let gradient = match paint {
            Paint::Ink => return Some(Brush::Solid([0, 0, 0])),
            Paint::Color(color) => return Some(Brush::Solid(color)),
            Paint::Gradient(gradient) => self.gradients.get(usize::from(gradient))?,
        };
        let there = place(self, gradient.of_box)?;
        let back = there.after(&gradient.map).inverse()?;
        Some(Brush::Shader(&gradient.shader, back))
    }
}

fn over_box([low, high]: Bounds) -> Affine {
    let [width, height] = [0, 1].map(|side| high[side] - low[side]);
    Affine([width, 0.0, 0.0, height, low[0], low[1]])
}

fn path_bounds(shape: &Shape, rasterizer: &mut Rasterizer) -> Option<Bounds> {
    rasterizer.begin(Affine::default());
    (shape.steps.iter()).for_each(|step| rasterizer.push(*step));
    rasterizer.bounds()
}
