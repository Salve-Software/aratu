//! Drawings in their own colors.

use crate::raster::Mask;
use crate::{Affine, Color, Drawing, Paint, Point, Rasterizer, Shader, Shape};

impl Drawing {
    /// Paints the shapes on so many pixels, `map` taking the box to them: premultiplied RGBA in rows.
    pub fn paint(&self, map: Affine, size: [u32; 2]) -> Vec<u8> {
        let [width, height] = size.map(|side| side as usize);
        let mut texels = vec![0; width * height * 4];
        let area = [[0.0; 2], size.map(|side| side as f32)];
        let mut rasterizer = Rasterizer::default();
        for shape in &self.shapes {
            let Some(brush) = self.brush(shape, &map, &mut rasterizer) else {
                continue;
            };
            shape.outline(&map, rasterizer.begin_in(map, area));
            if let Some(mask) = rasterizer.mask(size[0].max(size[1])) {
                brush.paint(&mask, &mut texels, width);
            }
        }
        texels
    }

    fn brush(&self, shape: &Shape, map: &Affine, rasterizer: &mut Rasterizer) -> Option<Brush<'_>> {
        let gradient = match shape.paint {
            Paint::Ink => return Some(Brush::Solid([0, 0, 0])),
            Paint::Color(color) => return Some(Brush::Solid(color)),
            Paint::Gradient(gradient) => self.gradients.get(usize::from(gradient))?,
        };
        let mut there = map.after(&shape.map);
        if gradient.of_box {
            let [low, high] = shape.bounds(rasterizer)?;
            let size = [high[0] - low[0], high[1] - low[1]];
            there = there.after(&Affine([size[0], 0.0, 0.0, size[1], low[0], low[1]]));
        }
        let back = there.after(&gradient.map).inverse()?;
        Some(Brush::Shader(&gradient.shader, back))
    }
}

impl Shape {
    /// The box of the path, in its own units.
    fn bounds(&self, rasterizer: &mut Rasterizer) -> Option<[Point; 2]> {
        rasterizer.begin(Affine::default());
        (self.steps.iter()).for_each(|step| rasterizer.take(*step));
        rasterizer.bounds()
    }
}

/// What a shape is painted with: one color, or one for each point, which a map takes pixels to.
enum Brush<'a> {
    Solid([u8; 3]),
    Shader(&'a Shader, Affine),
}

impl Brush<'_> {
    /// Goes over rows of texels, `width` in each, as much as a mask covers them.
    fn paint(&self, mask: &Mask, texels: &mut [u8], width: usize) {
        let columns = mask.width as usize;
        for (row, covers) in (mask.top..).zip(mask.texels.chunks_exact(columns)) {
            let start = (row as usize * width + mask.left as usize) * 4;
            let below = texels[start..][..columns * 4].chunks_exact_mut(4);
            for ((column, cover), below) in (mask.left..).zip(covers).zip(below) {
                if *cover == 0 {
                    continue;
                }
                match self {
                    Self::Solid(color) => over_solid(below, *color, *cover),
                    Self::Shader(shader, back) => {
                        let at = back.apply([column as f32 + 0.5, row as f32 + 0.5]);
                        over(below, shader.at(at), *cover);
                    }
                }
            }
        }
    }
}

fn over_solid(below: &mut [u8], color: [u8; 3], cover: u8) {
    let cover = u32::from(cover);
    let share = |value: u32| ((value + 127) / 255) as u8;
    for (below, color) in below.iter_mut().zip(color.into_iter().chain([255])) {
        *below = share(u32::from(color) * cover + u32::from(*below) * (255 - cover));
    }
}

fn over(below: &mut [u8], color: Color, cover: u8) {
    let cover = f32::from(cover) / 255.0;
    let keep = 1.0 - color[3] * cover;
    for (below, color) in below.iter_mut().zip(color) {
        *below = (color * cover * 255.0 + f32::from(*below) * keep + 0.5) as u8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn painted(inside: &str) -> Vec<[u8; 4]> {
        let svg = format!("<svg viewBox='0 0 4 4'>{inside}</svg>");
        let drawing = Drawing::read(&svg).expect("a drawing");
        let texels = drawing.paint(drawing.fitted([8.0; 2]), [8, 8]);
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
