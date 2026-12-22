//! Paints color glyphs kept as layers of outlines (`COLR`), as in current Android's emoji font.

mod blending;
mod extent;
mod painter;

use aratu_vector::{Affine, PathCommand, Rasterizer};
use read_fonts::model::Font;
use read_fonts::model::glyph::outline::{DrawMemory, DrawOptions};
use read_fonts::types::{BoundingBox, GlyphId, Matrix, Point};

use crate::fonts::outline::Outline;
use extent::Extent;
use painter::Painter;

/// The largest side of a painted glyph, in pixels.
const LARGEST_SIDE: u32 = 4096;
/// The palette entry that stands for the color of the text; painted black.
const FOREGROUND: u16 = 0xFFFF;

type Rgba = [f32; 4];

/// Premultiplied RGBA texels, and the pixels from the pen and the baseline to their corner.
#[derive(Debug, PartialEq)]
pub(crate) struct Painted {
    pub width: u32,
    pub height: u32,
    pub left: i32,
    pub top: i32,
    pub texels: Vec<u8>,
}

/// Paints `glyph` at `size` pixels per em; `None` when the font keeps no layers for it.
pub(crate) fn paint(font: &Font, glyph: u16, size: f32) -> Option<Painted> {
    let color = font.color_glyphs().get(GlyphId::from(glyph))?;
    let scale = size / f32::from(font.units_per_em().max(1));
    let bounds = match color.clip_box() {
        Some(bounds) => bounds,
        None => {
            let mut extent = Extent::new(font);
            color.paint(&mut extent).ok()?;
            extent.bounds?
        }
    };
    let left = (bounds.x_min * scale).floor();
    let top = (bounds.y_max * scale).ceil();
    let width = (bounds.x_max * scale).ceil() - left;
    let height = top - (bounds.y_min * scale).floor();
    let sides = 1.0..=LARGEST_SIDE as f32;
    if !sides.contains(&width) || !sides.contains(&height) {
        return None;
    }

    let pixels = Affine([scale, 0.0, 0.0, -scale, -left, top]);
    let mut painter = Painter::new(font, pixels, [width as usize, height as usize]);
    color.paint(&mut painter).ok()?;
    let texels = painter.finish();
    Some(Painted {
        width: width as u32,
        height: height as u32,
        left: left as i32,
        top: top as i32,
        texels: texels.iter().flat_map(|texel| quantized(*texel)).collect(),
    })
}

fn quantized(texel: Rgba) -> [u8; 4] {
    let alpha = (texel[3].clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    let channel = |value: f32| ((value.max(0.0) * 255.0 + 0.5) as u8).min(alpha);
    [
        channel(texel[0]),
        channel(texel[1]),
        channel(texel[2]),
        alpha,
    ]
}

/// Has a rasterizer take the outline of a glyph in font units, each point mapped to a pixel.
fn outline(font: &Font, glyph: GlyphId, map: &Affine, rasterizer: &mut Rasterizer) {
    let mut pen = Outline::new(rasterizer.begin(*map));
    if let Some(outline) = font.outline_glyphs().get(glyph) {
        let _ = outline.draw(&DrawOptions::new(), DrawMemory::Scratch, &mut pen);
    }
}

fn outline_box(area: &BoundingBox<f32>, map: &Affine, rasterizer: &mut Rasterizer) {
    rasterizer.begin(*map);
    rasterizer.push(PathCommand::Move([area.x_min, area.y_min]));
    for corner in [
        [area.x_min, area.y_max],
        [area.x_max, area.y_max],
        [area.x_max, area.y_min],
    ] {
        rasterizer.push(PathCommand::Line(corner));
    }
    rasterizer.push(PathCommand::Close);
}

fn place(point: Point<f32>) -> aratu_vector::Point {
    [point.x, point.y]
}

fn affine(matrix: &Matrix<f32>) -> Affine {
    let Matrix {
        xx,
        yx,
        xy,
        yy,
        dx,
        dy,
    } = *matrix;
    Affine([xx, yx, xy, yy, dx, dy])
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAYERS: &[u8] = include_bytes!("../tests/fixtures/layers.ttf");
    const SIDE: u32 = 40;

    const HALVES: u16 = 4;
    const GRADIENT: u16 = 5;
    const RADIAL: u16 = 6;
    const SWEEP: u16 = 7;
    const MASKED: u16 = 8;
    const MOVED: u16 = 9;
    const STACKED: u16 = 10;
    const UNBOXED: u16 = 11;

    fn drawn(glyph: u16) -> Painted {
        let font = Font::new(LAYERS, 0).expect("a font");
        paint(&font, glyph, SIDE as f32).expect("a color glyph")
    }

    /// The texel `x` columns from the left and `y` rows from the top, in parts of the side.
    fn texel(painted: &Painted, x: f32, y: f32) -> [u8; 4] {
        let column = (x * painted.width as f32) as usize;
        let row = (y * painted.height as f32) as usize;
        let at = (row * painted.width as usize + column) * 4;
        painted.texels[at..at + 4]
            .try_into()
            .expect("four channels")
    }

    fn near(found: [u8; 4], wanted: [u8; 4]) -> bool {
        found
            .iter()
            .zip(wanted)
            .all(|(found, wanted)| found.abs_diff(wanted) <= 2)
    }

    #[test]
    fn a_glyph_covers_its_clip_box_from_the_pen_and_the_baseline() {
        let halves = drawn(HALVES);
        assert_eq!((halves.width, halves.height), (SIDE, SIDE));
        assert_eq!((halves.left, halves.top), (0, SIDE as i32));
    }

    #[test]
    fn a_translucent_layer_blends_over_the_one_below() {
        let halves = drawn(HALVES);
        assert_eq!(texel(&halves, 0.75, 0.5), [0, 0, 255, 255]);
        assert!(near(texel(&halves, 0.25, 0.5), [128, 0, 128, 255]));
    }

    #[test]
    fn a_linear_gradient_runs_along_its_axis() {
        let gradient = drawn(GRADIENT);
        assert!(near(texel(&gradient, 0.01, 0.5), [252, 0, 3, 255]));
        assert!(near(texel(&gradient, 0.5, 0.01), [126, 0, 129, 255]));
        assert!(near(texel(&gradient, 0.99, 0.99), [3, 0, 252, 255]));
    }

    #[test]
    fn a_radial_gradient_grows_from_its_center() {
        let radial = drawn(RADIAL);
        assert!(near(texel(&radial, 0.5, 0.5), [246, 246, 246, 255]));
        assert_eq!(
            texel(&radial, 0.99, 0.01),
            [0, 0, 0, 255],
            "past the outer circle"
        );
        let halfway = texel(&radial, 0.75, 0.5)[0];
        assert!((110..=145).contains(&halfway), "{halfway}");
    }

    #[test]
    fn a_sweep_gradient_turns_from_the_right_counterclockwise() {
        let sweep = drawn(SWEEP);
        assert!(
            near(texel(&sweep, 0.99, 0.49), [251, 4, 0, 255]),
            "start at the right"
        );
        let above = texel(&sweep, 0.5, 0.01);
        assert!(
            above[0].abs_diff(above[1]) <= 12,
            "halfway to green above: {above:?}"
        );
        assert!(
            near(texel(&sweep, 0.01, 0.49), [4, 251, 0, 255]),
            "green at the left"
        );
        let below = texel(&sweep, 0.5, 0.99);
        assert!(
            below[1].abs_diff(below[2]) <= 12,
            "halfway to blue below: {below:?}"
        );
    }

    #[test]
    fn a_source_in_layer_shows_only_where_the_backdrop_is() {
        let masked = drawn(MASKED);
        assert_eq!(texel(&masked, 0.5, 0.5), [0, 255, 0, 255]);
        assert_eq!(texel(&masked, 0.05, 0.05), [0, 0, 0, 0]);
    }

    #[test]
    fn a_translated_layer_moves_and_is_cut_by_the_clip_box() {
        let moved = drawn(MOVED);
        assert_eq!(texel(&moved, 0.25, 0.5), [0, 0, 0, 0]);
        assert_eq!(texel(&moved, 0.75, 0.5), [0, 255, 0, 255]);
    }

    #[test]
    fn layers_of_version_zero_stack_in_order() {
        let stacked = drawn(STACKED);
        assert_eq!(texel(&stacked, 0.05, 0.05), [255, 0, 0, 255]);
        assert_eq!(texel(&stacked, 0.5, 0.5), [0, 255, 0, 255]);
    }

    #[test]
    fn a_glyph_with_no_clip_box_is_measured_by_what_it_paints() {
        let unboxed = drawn(UNBOXED);
        assert_eq!((unboxed.width, unboxed.height), (SIDE / 2, SIDE / 2));
        assert_eq!((unboxed.left, unboxed.top), (0, (SIDE / 2) as i32));
        assert_eq!(texel(&unboxed, 0.5, 0.5), [255, 0, 0, 255]);
    }

    #[test]
    fn a_glyph_the_font_does_not_color_paints_nothing() {
        let font = Font::new(LAYERS, 0).expect("a font");
        assert_eq!(paint(&font, 1, 40.0), None);
    }
}
