//! Paints a drawing in its colors, or as an icon of a single one.

mod canvas;

use canvas::{Brush, Canvas};

use crate::bounds::{Bounds, intersection};
use crate::drawing::{bounds_of, fit_transform};
use crate::raster::Mask;
use crate::{Affine, Drawing, Gradient, Group, Item, Paint, Point, Rasterizer, Shape};

// Groups in groups hold a canvas each. A drawing gets this many times its size for them.
const LAYERS: usize = 4;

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
        let canvas = self.paint_area(&map, [[0.0; 2], room], &mut Rasterizer::default());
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
        rasterizer.begin(map);
        for item in &self.items {
            let Item::Shape(shape) = item else {
                return self.cover_layers(&map, longest, rasterizer);
            };
            shape.outline(&map, rasterizer);
        }
        rasterizer.mask(longest)
    }

    fn cover_layers<'a>(
        &self,
        map: &Affine,
        longest: u32,
        rasterizer: &'a mut Rasterizer,
    ) -> Option<Mask<'a>> {
        let end = [0, 1].map(|side| self.origin[side] + self.size[side]);
        let view = [self.origin, end].map(|corner| map.apply(corner));
        let area = intersection(bounds_of(&self.items, map)?, view)?;
        let [width, height] = Canvas::size(area);
        if width.max(height) > longest as usize {
            return None;
        }
        let canvas = self.paint_area(map, area, rasterizer);
        Some(rasterizer.hold_mask(canvas.corner, width, canvas.alpha()))
    }

    fn paint_area(&self, map: &Affine, area: Bounds, rasterizer: &mut Rasterizer) -> Canvas {
        let mut canvas = Canvas::new(area);
        let mut painter = Painter {
            gradients: &self.gradients,
            map: *map,
            rasterizer,
            texels_left: canvas.texels.len() * LAYERS,
        };
        painter.paint(&self.items, area, &mut canvas);
        canvas
    }
}

impl<'a> Painter<'a> {
    fn paint(&mut self, items: &[Item], area: Bounds, canvas: &mut Canvas) {
        for item in items {
            match item {
                Item::Shape(shape) => self.paint_shape(shape, area, canvas),
                Item::Group(group) => self.paint_group(group, area, canvas),
            }
        }
    }

    fn paint_group(&mut self, group: &Group, area: Bounds, canvas: &mut Canvas) {
        let bounds = bounds_of(&group.items, &self.map);
        let Some(area) = bounds.and_then(|bounds| intersection(bounds, area)) else {
            return;
        };
        let [width, height] = Canvas::size(area);
        let Some(left) = self.texels_left.checked_sub(width * height) else {
            return self.paint(&group.items, area, canvas);
        };
        let before = std::mem::replace(&mut self.texels_left, left);
        let mut layer = Canvas::new(area);
        self.paint(&group.items, area, &mut layer);
        canvas.blend(&layer, group.opacity);
        self.texels_left = before;
    }

    fn paint_shape(&mut self, shape: &Shape, area: Bounds, canvas: &mut Canvas) {
        let Some(brush) = self.brush(shape) else {
            return;
        };
        self.rasterizer.begin_clipped(self.map, area);
        shape.outline(&self.map, self.rasterizer);
        if let Some(mask) = self.rasterizer.mask(u32::MAX) {
            canvas.fill(&mask, &brush);
        }
    }

    fn brush(&mut self, shape: &Shape) -> Option<Brush<'a>> {
        let gradient = match shape.paint {
            Paint::Ink => return Some(Brush::Solid([0, 0, 0])),
            Paint::Color(color) => return Some(Brush::Solid(color)),
            Paint::Gradient(gradient) => self.gradients.get(usize::from(gradient))?,
        };
        let mut there = self.map.after(&shape.map);
        if gradient.of_box {
            let [low, high] = path_bounds(shape, self.rasterizer)?;
            let size = [high[0] - low[0], high[1] - low[1]];
            there = there.after(&Affine([size[0], 0.0, 0.0, size[1], low[0], low[1]]));
        }
        let back = there.after(&gradient.map).inverse()?;
        Some(Brush::Shader(&gradient.shader, back))
    }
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
    fn groups_past_the_memory_for_layers_do_not_fade() {
        let deep = "<g opacity='.5'><rect width='4' height='4' fill='#ff0000'/>".repeat(40);
        let texels = painted(&(deep + "<rect width='4' height='4' fill='#00ff00'/>"));
        let [_, green, ..] = at(&texels, 4, 4);
        assert_eq!(green, 16, "half of a half, four times, and no more");
    }

    #[test]
    fn what_is_past_the_box_is_cut() {
        let texels = painted("<circle cx='4' cy='4' r='90' fill='lime'/>");
        assert!(texels.iter().all(|texel| *texel == [0, 255, 0, 255]));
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
