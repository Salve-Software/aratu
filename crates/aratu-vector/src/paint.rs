//! Paints a drawing in its colors, or as an icon of a single one.

mod blur;
mod canvas;
mod colors;
mod filtered;
mod painted;

pub use painted::Painted;

use canvas::{Brush, Canvas};
use filtered::Pixels;

use crate::bounds::{Bounds, EVERYWHERE, intersection, whole_pixels, wider};
use crate::drawing::{bounds_of, fit_transform, outline_items};
use crate::raster::Mask;
use crate::{
    Affine, Bitmap, Drawing, Filter, Gradient, Group, Item, Paint, Point, Rasterizer, Shape,
    Stencil, StencilKind, Texels,
};

// Groups in groups hold a canvas each. A drawing gets this many times its size for them.
const LAYERS: usize = 4;
// The shadow of an icon is larger than that.
const LEAST_TEXELS_OF_A_FILTER: usize = 1 << 20;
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
        if outline_items(&self.items, map, area, rasterizer) {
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
        self.paint_in(canvas.bounds(), map, canvas, rasterizer);
    }

    fn paint_in(
        &self,
        area: Bounds,
        map: &Affine,
        canvas: &mut Canvas,
        rasterizer: &mut Rasterizer,
    ) {
        let mut painter = Painter {
            gradients: &self.gradients,
            map: *map,
            rasterizer,
            texels_left: canvas.texels.len() * LAYERS,
        };
        if let Some(area) = intersection(self.view(map), area) {
            painter.paint(&self.items, area, canvas);
        }
    }

    fn view(&self, map: &Affine) -> Bounds {
        let end = [0, 1].map(|side| self.origin[side] + self.size[side]);
        [self.origin, end].map(|corner| map.apply(corner))
    }
}

impl<'a> Painter<'a> {
    fn paint(&mut self, items: &[Item], area: Bounds, canvas: &mut Canvas) {
        for item in items {
            match item {
                Item::Shape(shape) => self.paint_shape(shape, area, canvas),
                Item::Group(group) => self.paint_group(group, area, canvas),
                Item::Bitmap(bitmap) => self.paint_bitmap(bitmap, area, canvas),
            }
        }
    }

    fn paint_group(&mut self, group: &Group, area: Bounds, canvas: &mut Canvas) {
        let Some(area) = group.area_in(&self.map, area) else {
            return;
        };
        if !group.is_layer() {
            return self.paint(&group.items, area, canvas);
        }
        let bounds = group.bounds(&self.map).map(whole_pixels);
        let Some(area) = bounds.and_then(|bounds| intersection(area, bounds)) else {
            return;
        };
        let [width, height] = Canvas::size(area);
        let Some(left) = self.texels_left.checked_sub(width * height) else {
            return self.paint(&group.items, area, canvas);
        };
        let before = std::mem::replace(&mut self.texels_left, left);
        let mut layer = Canvas::new(area);
        match &group.filter {
            Some(filter) => self.paint_filtered(&group.items, filter, area, &mut layer),
            None => self.paint(&group.items, area, &mut layer),
        }
        for stencil in &group.stencils {
            match self.cover(stencil, whole_pixels(area)) {
                Some(mask) => layer.keep(&mask),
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
        if needed > self.texels_left.max(LEAST_TEXELS_OF_A_FILTER) {
            return self.paint(items, area, canvas);
        }
        let left = self.texels_left.saturating_sub(needed);
        let before = std::mem::replace(&mut self.texels_left, left);
        let mut picture = Canvas::new(near);
        self.paint(items, near, &mut picture);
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
        let is_alpha = stencil.kind == StencilKind::Alpha;
        self.rasterizer.begin(self.map);
        if is_alpha && outline_items(&stencil.items, &self.map, area, self.rasterizer) {
            return self.rasterizer.mask(u32::MAX);
        }
        let mut canvas = Canvas::new(area);
        self.paint(&stencil.items, area, &mut canvas);
        let (corner, width) = (canvas.corner, canvas.width);
        Some(match stencil.kind {
            StencilKind::Alpha => self.rasterizer.hold_mask(corner, width, canvas.alpha()),
            StencilKind::Luminance => {
                (self.rasterizer).hold_mask(corner, width, canvas.luminance())
            }
        })
    }

    fn paint_shape(&mut self, shape: &Shape, area: Bounds, canvas: &mut Canvas) {
        let is_there = |bounds| intersection(bounds, area).is_some();
        if !shape.bounds(&self.map).is_some_and(is_there) {
            return;
        }
        let Some(brush) = self.brush(shape) else {
            return;
        };
        self.rasterizer.begin_clipped(self.map, area);
        shape.outline(&self.map, self.rasterizer);
        if let Some(mask) = self.rasterizer.mask(u32::MAX) {
            canvas.fill(&mask, &brush);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn painted(inside: &str) -> Vec<[u8; 4]> {
        let svg = format!("<svg viewBox='0 0 4 4'>{inside}</svg>");
        let drawing = Drawing::parse(&svg).expect("a drawing");
        let texels = drawing.paint([8, 8]);
        let texels = texels.chunks_exact(4);
        texels
            .map(|texel| texel.try_into().expect("four channels"))
            .collect()
    }

    fn at(texels: &[[u8; 4]], x: usize, y: usize) -> [u8; 4] {
        texels[y * 8 + x]
    }

    #[test]
    fn shapes_are_painted_in_order_each_in_its_color() {
        let texels = painted(
            "<rect width='4' height='2' fill='#ff0000'/>
             <rect x='2' width='2' height='4' fill='#0000ff' opacity='0.5'/>",
        );
        assert_eq!(at(&texels, 0, 0), [255, 0, 0, 255]);
        assert_eq!(at(&texels, 7, 0), [127, 0, 128, 255]);
        assert_eq!(at(&texels, 7, 7), [0, 0, 128, 128], "premultiplied");
        assert_eq!(at(&texels, 0, 7), [0; 4]);
    }

    #[test]
    fn an_open_path_with_a_gradient_over_its_box_covers_no_more_than_in_a_color() {
        let gradient = "<linearGradient id='g'><stop stop-color='#ff0000'/>
            <stop offset='1' stop-color='#ff0000'/></linearGradient>";
        for path in [
            "<path d='M0.5 0.5L3 2L1 3.5' fill='none' stroke-linecap='round' stroke='red'/>",
            "<path d='M0 0L4 1L1 4' fill='red'/>",
        ] {
            let in_color = painted(path);
            let with_gradient = path.replace("red", "url(#g)");
            assert_eq!(painted(&format!("{gradient}{with_gradient}")), in_color);
        }
    }

    const OVER: &str = "<rect width='3' height='4' fill='#ff0000'/>
        <rect x='1' width='3' height='4' fill='#0000ff'/>";

    #[test]
    fn a_group_fades_as_one_picture() {
        let texels = painted(&format!("<g opacity='.5'>{OVER}</g>"));
        assert_eq!(at(&texels, 0, 0), [128, 0, 0, 128]);
        assert_eq!(
            at(&texels, 4, 4),
            [0, 0, 128, 128],
            "nothing red shows through"
        );
        let line = painted(
            "<rect x='1' y='1' width='2' height='2' fill='#ff0000' stroke='#0000ff'
             opacity='0.5'/>",
        );
        assert_eq!(at(&line, 2, 2), [0, 0, 128, 128], "nor through a line");
    }

    #[test]
    fn a_faded_group_in_another_fades_twice() {
        let texels = painted(&format!(
            "<rect width='4' height='4' fill='#00ff00'/>
             <g opacity='.5'>{OVER}<g opacity='.5'>
             <rect width='4' height='2' fill='#fff'/><rect width='4' height='1' fill='#fff'/>
             </g></g>"
        ));
        assert_eq!(at(&texels, 4, 7), [0, 127, 128, 255]);
        assert_eq!(at(&texels, 4, 0), [64, 191, 128, 255]);
    }

    #[test]
    fn a_group_of_an_icon_covers_as_it_fades() {
        let svg = format!("<svg viewBox='0 0 4 4'><g opacity='.5'>{OVER}</g></svg>");
        let drawing = Drawing::parse(&svg).expect("a drawing");
        let mut rasterizer = Rasterizer::default();
        let mask = drawing.cover([10.0, -8.0], [8.0; 2], 64, &mut rasterizer);
        let mask = mask.expect("an icon");
        assert_eq!((mask.left, mask.top), (10, -8));
        assert_eq!((mask.width, mask.height), (8, 8));
        assert_eq!(mask.texels, [128; 64]);
        let mask = drawing.cover([0.0; 2], [80.0; 2], 64, &mut rasterizer);
        assert_eq!(mask, None, "longer than the longest side");
    }

    #[test]
    fn a_drawing_covers_a_box_as_much_as_it_paints_there() {
        let shapes = "<rect x='-2' width='4' height='2' fill='#fff'/>
            <circle cx='3' cy='3' r='1.5' fill='#f00' opacity='.5'/>";
        let faded = format!("{shapes}<g opacity='.5'>{OVER}</g>");
        for inside in [shapes, &faded] {
            let svg = format!("<svg viewBox='0 0 4 4'>{inside}</svg>");
            let drawing = Drawing::parse(&svg).expect("a drawing");
            let mut rasterizer = Rasterizer::default();
            let whole = [[0.0; 2], [8.0; 2]];
            let covered = drawing.cover_box(whole, [8, 8], &mut rasterizer);
            let is_near = |(one, other): (&u8, &u8)| one.abs_diff(*other) <= 1;
            let painted = drawing.paint([8, 8]);
            let alphas: Vec<u8> = painted.chunks_exact(4).map(|texel| texel[3]).collect();
            assert!(covered.iter().zip(&alphas).all(is_near), "{covered:?}");
            let cut = drawing.cover_box([[-3.0, 0.0], [5.0, 8.0]], [4, 8], &mut rasterizer);
            let middle = covered.chunks_exact(8).flat_map(|row| &row[3..7]);
            assert!(cut.iter().zip(middle).all(is_near), "{cut:?}");
        }
    }

    #[test]
    fn a_drawing_is_stretched_over_the_box_it_covers() {
        let svg = "<svg viewBox='2 0 4 4'><path d='M2 0h2v4H2z'/></svg>";
        let drawing = Drawing::parse(svg).expect("a drawing");
        let mut rasterizer = Rasterizer::default();
        let wide = drawing.cover_box([[0.0; 2], [8.0, 2.0]], [8, 2], &mut rasterizer);
        assert_eq!(wide, [[255, 255, 255, 255, 0, 0, 0, 0]; 2].concat());
        let away = drawing.cover_box([[9.0; 2], [12.0; 2]], [2, 2], &mut rasterizer);
        assert_eq!(away, [0; 4]);
    }

    const ALL: &str = "<rect width='4' height='4' fill='#ff0000'/>
        <rect width='4' height='4' fill='#0000ff'/>";

    #[test]
    fn a_box_cuts_a_group_at_any_part_of_a_pixel() {
        let texels = painted(&format!(
            "<clipPath id='a'><rect x='1.25' y='1' width='1.5' height='2'/></clipPath>
             <g clip-path='url(#a)'>{ALL}</g>"
        ));
        let row = [0, 1, 2, 3, 4, 5, 6].map(|x| at(&texels, x, 3)[3]);
        assert_eq!(
            row,
            [0, 0, 192, 255, 255, 192, 0],
            "two shapes at half a pixel"
        );
        assert_eq!(at(&texels, 3, 1), [0; 4]);
        assert_eq!(at(&texels, 3, 2), [0, 0, 255, 255]);
        let once = painted(&format!(
            "<clipPath id='a'><rect x='1.25' y='1' width='1.5' height='2'/></clipPath>
             <g clip-path='url(#a)' opacity='.5'>{ALL}</g>"
        ));
        assert_eq!(at(&once, 3, 3), [0, 0, 128, 128]);
    }

    #[test]
    fn a_group_shows_where_all_its_stencils_cover() {
        let texels = painted(&format!(
            "<clipPath id='a'><path d='M0 0h4v4z'/></clipPath>
             <clipPath id='b' clip-path='url(#a)'><path d='M0 0h4L0 4z'/></clipPath>
             <g clip-path='url(#b)'>{ALL}</g>"
        ));
        let inside = [at(&texels, 4, 0), at(&texels, 3, 1)];
        assert_eq!(inside, [[0, 0, 255, 255]; 2]);
        let outside = [at(&texels, 0, 4), at(&texels, 7, 4), at(&texels, 4, 6)];
        assert_eq!(outside, [[0; 4]; 3]);
    }

    #[test]
    fn an_edge_in_a_pixel_cuts_it_once() {
        let half = "<clipPath id='a'><path d='M1.25 0H4V4H1.25V2z'/></clipPath>";
        let texels = painted(&format!("{half}<g clip-path='url(#a)'>{ALL}</g>"));
        let row = [1, 2, 3].map(|x| at(&texels, x, 3)[3]);
        assert_eq!(row, [0, 128, 255], "by a stencil");
        let texels = painted(
            "<clipPath id='a'><rect x='1.25' width='3' height='4'/></clipPath>
             <clipPath id='b'><path d='M0 0H4V4H0V2z'/></clipPath>
             <g clip-path='url(#a)'><g clip-path='url(#b)'>
             <rect width='4' height='4'/></g></g>",
        );
        let row = [1, 2, 3].map(|x| at(&texels, x, 3)[3]);
        assert_eq!(row, [0, 128, 255], "by a box around a stencil");
    }

    #[test]
    fn a_stencil_hides_what_is_beside_it() {
        for (curve, shown) in [("M1 0Q3 2 1 4z", 3), ("M3 0Q1 2 3 4z", 4)] {
            let texels = painted(&format!(
                "<clipPath id='a'><path d='{curve}'/></clipPath>
                 <g clip-path='url(#a)'>{ALL}</g>"
            ));
            let row: Vec<_> = (0..8).filter(|x| at(&texels, *x, 4)[3] > 0).collect();
            assert!(row.contains(&shown) && row.len() == 2, "{curve}: {row:?}");
        }
    }

    const LIGHTS: &str = "<rect width='1' height='4' fill='#fff'/>
        <rect x='1' width='1' height='4' fill='#808080'/>
        <rect x='2' width='1' height='4' fill='#ff0000'/>
        <rect x='3' width='1' height='4' fill='#000'/>";

    #[test]
    fn a_mask_shows_a_group_where_it_is_light_or_where_it_covers() {
        let row = |kind: &str| {
            let texels = painted(&format!(
                "<mask id='a' mask-type='{kind}'>{LIGHTS}</mask><g mask='url(#a)'>{ALL}</g>"
            ));
            [0, 2, 4, 6].map(|x| at(&texels, x, 4)[3])
        };
        assert_eq!(row("luminance"), [255, 128, 54, 0]);
        assert_eq!(row("alpha"), [255; 4]);
    }

    #[test]
    fn a_mask_may_fade_and_be_in_the_units_of_a_box() {
        let texels = painted(&format!(
            "<linearGradient id='fade'><stop stop-color='#fff'/>
             <stop offset='1' stop-color='#fff' stop-opacity='0'/></linearGradient>
             <mask id='a' maskContentUnits='objectBoundingBox'>
             <rect width='1' height='.5' fill='url(#fade)'/></mask>
             <g mask='url(#a)'>{ALL}</g>"
        ));
        let row = [0, 4, 7].map(|x| at(&texels, x, 2)[3]);
        assert_eq!(row, [239, 112, 16]);
        assert_eq!(at(&texels, 0, 5), [0; 4]);
    }

    #[test]
    fn a_mask_makes_a_hole_in_an_icon() {
        let svg = format!(
            "<svg viewBox='0 0 4 4'><mask id='a'><rect width='4' height='4' fill='#fff'/>
             <rect x='1' y='1' width='2' height='2'/></mask><g mask='url(#a)'>{ALL}</g></svg>"
        );
        let drawing = Drawing::parse(&svg).expect("a drawing");
        let mut rasterizer = Rasterizer::default();
        let mask = drawing.cover([0.0; 2], [4.0; 2], 64, &mut rasterizer);
        let mask = mask.expect("an icon");
        assert_eq!(mask.texels[..8], [255, 255, 255, 255, 255, 0, 0, 255]);
    }

    #[test]
    fn what_is_cut_from_an_icon_is_not_covered() {
        let icon = |clip: &str| {
            let svg = format!(
                "<svg viewBox='0 0 4 4'><clipPath id='a'>{clip}</clipPath>
                 <g clip-path='url(#a)'>{ALL}</g></svg>"
            );
            let drawing = Drawing::parse(&svg).expect("a drawing");
            let mut rasterizer = Rasterizer::default();
            let mask = drawing.cover([0.0; 2], [8.0; 2], 64, &mut rasterizer);
            let mask = mask.expect("an icon");
            let size = [mask.width, mask.height];
            ([mask.left, mask.top], size, mask.texels.to_vec())
        };
        let (corner, size, texels) = icon("<rect x='1' y='1' width='2' height='1'/>");
        assert_eq!((corner, size), ([2, 2], [4, 2]));
        assert_eq!(texels, [255; 8]);
        let (corner, size, texels) = icon("<path d='M1 1h1v1H1zM3 1h1v2H3z'/>");
        assert_eq!((corner, size), ([2, 2], [6, 4]));
        assert_eq!(texels[..6], [255, 255, 0, 0, 255, 255]);
        assert_eq!(texels[18..], [0, 0, 0, 0, 255, 255]);
    }

    #[test]
    fn groups_past_the_memory_for_layers_do_not_fade() {
        let deep = "<g opacity='.5'><rect width='4' height='4' fill='#ff0000'/>".repeat(40);
        let texels = painted(&(deep + "<rect width='4' height='4' fill='#00ff00'/>"));
        let [_, green, ..] = at(&texels, 4, 4);
        assert_eq!(green, 16, "half of a half, four times, and no more");
        let beside = "<g opacity='.5'><rect width='4' height='4' fill='#ff0000'/>
            <rect width='4' height='4' fill='#00ff00'/></g>";
        let texels = painted(&beside.repeat(7));
        assert_eq!(at(&texels, 4, 4), [0, 254, 0, 254], "one after another");
    }

    #[test]
    fn what_is_past_the_box_is_cut() {
        let texels = painted("<circle cx='4' cy='4' r='90' fill='lime'/>");
        assert!(texels.iter().all(|texel| *texel == [0, 255, 0, 255]));
    }

    #[test]
    fn nothing_shows_beside_the_view_box() {
        let wide = "<svg viewBox='0 0 4 2'><rect y='-9' width='4' height='20'/></svg>";
        let texels = Drawing::parse(wide).expect("a drawing").paint([8, 8]);
        let rows = texels.chunks_exact(8 * 4);
        let rows: Vec<_> = rows.map(|row| row[3]).collect();
        assert_eq!(rows, [0, 0, 255, 255, 255, 255, 0, 0]);
    }

    #[test]
    fn a_gradient_goes_along_the_box_of_a_shape_or_the_drawing() {
        const STOPS: &str = "<stop stop-color='#f00'/><stop offset='100%' stop-color='#00f'/>";
        let of_box = painted(&format!(
            "<linearGradient id='a'>{STOPS}</linearGradient>
             <rect x='2' width='2' height='4' fill='url(#a)'/>"
        ));
        assert_eq!(at(&of_box, 0, 0), [0; 4]);
        let [first, last] = [4, 7].map(|x| at(&of_box, x, 3));
        assert!(first[0] > 200 && first[2] < 55, "{first:?}");
        assert!(last[0] < 55 && last[2] > 200, "{last:?}");

        let of_drawing = painted(&format!(
            "<g fill='url(#b)'><rect x='2' width='2' height='4'/></g>
             <defs><linearGradient id='b' gradientUnits='userSpaceOnUse' x2='4'>{STOPS}
             </linearGradient></defs>"
        ));
        let first = at(&of_drawing, 4, 3);
        assert!(first[0].abs_diff(112) < 4, "past the middle: {first:?}");
    }

    #[test]
    fn a_gradient_takes_its_stops_from_another() {
        let texels = painted(
            "<defs><linearGradient id='colors'><stop offset='0' stop-color='white'/>
             <stop offset='1' style='stop-color:#000;stop-opacity:0'/></linearGradient>
             <radialGradient id='a' cx='50%' cy='50%' r='.5' xlink:href='#colors'/></defs>
             <rect width='4' height='4' fill='url(#a)'/>",
        );
        let middle = at(&texels, 4, 4);
        assert!(middle[0] > 200 && middle[3] > 200, "{middle:?}");
        assert_eq!(at(&texels, 0, 0), [0; 4], "past its circle");
    }
}
