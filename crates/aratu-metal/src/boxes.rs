//! Shows quads with layers: fills, borders, gradients and shadows.

use std::collections::HashMap;

use aratu_scene::{QuadKind, QuadStyle, Rect, Rgba};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_core_foundation::{CFRetained, CFType, CGPoint, CGSize};
use objc2_core_graphics::{CGColor, CGPath};
use objc2_foundation::NSArray;
use objc2_quartz_core::{CAGradientLayer, CALayer, CAShapeLayer, kCAFillRuleEvenOdd};

use crate::rounding::{
    self, Rounding, animate_corners, mask_with_outline, outline, outline_inside, ring,
    set_corner_radius,
};
use crate::tracks::{self, Timing};

const MAX_COLORS: usize = 1024;

#[derive(Default)]
pub(crate) struct ColorCache(HashMap<Rgba, CFRetained<CGColor>>);

impl ColorCache {
    pub(crate) fn get(&mut self, color: Rgba) -> &CGColor {
        if self.0.len() >= MAX_COLORS && !self.0.contains_key(&color) {
            self.0.clear();
        }
        self.0.entry(color).or_insert_with(|| {
            let [red, green, blue, alpha] = color.0.map(|channel| f64::from(channel) / 255.0);
            CGColor::new_srgb(red, green, blue, alpha)
        })
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.0.len()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way {
    Fill,
    Outline,
    Gradient { is_masked: bool },
    Shadow,
}

impl Way {
    fn of(style: &QuadStyle, round: Rounding) -> Self {
        let is_outlined = round.takes_an_outline();
        match style.kind() {
            QuadKind::Shadow { .. } => Self::Shadow,
            QuadKind::Gradient { .. } => Self::Gradient {
                is_masked: is_outlined,
            },
            QuadKind::Box if is_outlined => Self::Outline,
            QuadKind::Box => Self::Fill,
        }
    }

    fn leave(self, node: &CALayer) {
        match self {
            Self::Fill => {
                node.setBackgroundColor(None);
                node.setBorderWidth(0.0);
            }
            Self::Outline => {
                for shape in shapes_in(node) {
                    shape.removeFromSuperlayer();
                }
            }
            Self::Gradient { .. } => {
                rounding::set_mask(node, None);
                if let Some(node) = node.downcast_ref::<CAGradientLayer>() {
                    // SAFETY: a gradient with no colors is a plain layer.
                    unsafe { node.setColors(None) };
                }
            }
            Self::Shadow => {
                node.setShadowOpacity(0.0);
                node.setShadowPath(None);
            }
        }
    }
}

pub(crate) struct Paints<'a> {
    pub(crate) colors: &'a mut ColorCache,
    pub(crate) scale: f32,
}

pub(crate) fn show(
    node: &CALayer,
    was: Option<(QuadStyle, Rect)>,
    (style, rect): (&QuadStyle, Rect),
    paints: &mut Paints<'_>,
) {
    let (before, of) = was.unwrap_or_default();
    let [was_round, is_round] =
        [(before.radii(), of), (style.radii(), rect)].map(|(radii, of)| Rounding::new(radii, of));
    let (was_made, is_made) = (Way::of(&before, was_round), Way::of(style, is_round));
    let is_new = was_made != is_made;
    if is_new {
        was_made.leave(node);
    }
    set_corner_radius(node, was_round, is_round);
    let is_same_style = !is_new && before == *style;
    match is_made {
        Way::Fill if is_same_style => {}
        Way::Fill => show_fill(node, (!is_new).then_some(before), style, paints.colors),
        Way::Outline => show_outline(node, (style, rect), is_round, is_new, paints),
        Way::Gradient { is_masked } => {
            if !is_same_style {
                set_gradient_colors(node, style, paints.colors);
            }
            if let QuadKind::Gradient { radians } = style.kind() {
                set_gradient_ends(node, radians, rect);
            }
            if is_masked {
                mask_with_outline(node, is_round, rect, paints.scale);
            }
        }
        Way::Shadow => {
            if !is_same_style {
                set_shadow(node, style, paints.colors);
            }
            node.setShadowPath(Some(&outline(is_round.radii(), rect)));
        }
    }
}

fn show_fill(
    node: &CALayer,
    before: Option<QuadStyle>,
    style: &QuadStyle,
    colors: &mut ColorCache,
) {
    if before.is_none_or(|before| before.fill != style.fill) {
        node.setBackgroundColor(Some(colors.get(style.fill)));
    }
    let width = style.border_width();
    if before.is_none_or(|before| before.border_width() != width) {
        node.setBorderWidth(f64::from(width));
    }
    let had_line = before.is_some_and(|before| {
        before.border_width() > 0.0 && before.border_color == style.border_color
    });
    if width > 0.0 && !had_line {
        node.setBorderColor(Some(colors.get(style.border_color)));
    }
}

fn shapes_in(node: &CALayer) -> Vec<Retained<CAShapeLayer>> {
    // SAFETY: the layers are only read here, on the thread that has them.
    let inside = unsafe { node.sublayers() };
    let inside = inside.into_iter().flat_map(|inside| inside.to_vec());
    let shapes = inside.filter_map(|layer| layer.downcast::<CAShapeLayer>().ok());
    shapes.collect()
}

// Under a line that hides it, the fill ends in the middle, and does not show past the edge.
fn fill_path(style: &QuadStyle, radii: [f32; 4], of: Rect) -> CFRetained<CGPath> {
    let is_hidden = style.border_color.0[3] == u8::MAX;
    let inset = if is_hidden {
        style.border_width() / 2.0
    } else {
        0.0
    };
    outline_inside(radii, of, inset)
}

fn show_outline(
    node: &CALayer,
    (style, rect): (&QuadStyle, Rect),
    round: Rounding,
    is_new: bool,
    Paints { colors, scale }: &mut Paints<'_>,
) {
    if is_new {
        for _ in 0..2 {
            node.addSublayer(&rounding::shape(*scale));
        }
    }
    let shapes = shapes_in(node);
    let [fill, line] = &shapes[..] else {
        return;
    };
    let width = style.border_width();
    fill.setFillColor(Some(colors.get(style.fill)));
    fill.setPath(Some(&fill_path(style, round.radii(), rect)));
    line.setHidden(width <= 0.0);
    if width > 0.0 {
        // SAFETY: a constant string of QuartzCore.
        line.setFillRule(unsafe { kCAFillRuleEvenOdd });
        line.setFillColor(Some(colors.get(style.border_color)));
        line.setPath(Some(&ring(round.radii(), rect, width)));
    }
}

fn set_gradient_colors(node: &CALayer, style: &QuadStyle, colors: &mut ColorCache) {
    let ends = [style.fill, style.border_color].map(|color| {
        let color: CFRetained<CGColor> = colors.get(color).into();
        color
    });
    let ends = ends.each_ref().map(|color| {
        let color: &CFType = color;
        let color: &AnyObject = color.as_ref();
        color
    });
    if let Some(node) = node.downcast_ref::<CAGradientLayer>() {
        // SAFETY: the colors of a gradient are an array of `CGColor`s.
        unsafe { node.setColors(Some(&NSArray::from_slice(&ends))) };
    }
}

fn set_shadow(node: &CALayer, style: &QuadStyle, colors: &mut ColorCache) {
    let QuadKind::Shadow { blur } = style.kind() else {
        return;
    };
    node.setShadowColor(Some(colors.get(style.fill)));
    node.setShadowOpacity(1.0);
    node.setShadowOffset(CGSize {
        width: 0.0,
        height: 0.0,
    });
    node.setShadowRadius(f64::from(blur) / 2.0);
}

pub(crate) fn animate_size(
    node: &CALayer,
    style: &QuadStyle,
    _: Rect,
    sizes: &[Rect],
    timing: Timing,
) {
    let radii = style.radii();
    let edge = |of: Rect| outline(radii.within([of.w, of.h]), of);
    if style.is_shadow() {
        return tracks::play_shadows(node, sizes, edge, timing);
    }
    if let [fill, line] = &shapes_in(node)[..] {
        let width = style.border_width();
        let between = |of: Rect| ring(radii.within([of.w, of.h]), of, width);
        let inside = |of: Rect| fill_path(style, radii.within([of.w, of.h]), of);
        tracks::play_outlines(fill, sizes, inside, timing);
        return tracks::play_outlines(line, sizes, between, timing);
    }
    animate_corners(node, radii, sizes, timing);
}

pub(crate) fn stop_sizes(node: &CALayer) {
    tracks::stop_sizes(node);
    if let Some(mask) = node.mask() {
        tracks::stop_sizes(&mask);
    }
    for shape in shapes_in(node) {
        tracks::stop_sizes(&shape);
    }
}

pub(crate) fn gradient_layer() -> Retained<CALayer> {
    CAGradientLayer::new().into_super()
}

fn gradient_ends(radians: f32, rect: Rect) -> [CGPoint; 2] {
    let (across, down) = (radians.sin(), -radians.cos());
    let line = (rect.w * across).abs() + (rect.h * down).abs();
    let [x, y] = [rect.w * across, rect.h * down].map(|part| f64::from(part / line.max(1e-6)));
    let square = (x * x + y * y).max(1e-12) * 2.0;
    let [x, y] = [x / square, y / square];
    [
        CGPoint {
            x: 0.5 - x,
            y: 0.5 - y,
        },
        CGPoint {
            x: 0.5 + x,
            y: 0.5 + y,
        },
    ]
}

fn set_gradient_ends(node: &CALayer, radians: f32, rect: Rect) {
    if let Some(node) = node.downcast_ref::<CAGradientLayer>() {
        let [start, end] = gradient_ends(radians, rect);
        node.setStartPoint(start);
        node.setEndPoint(end);
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI};

    use super::*;

    fn close(a: CGPoint, [x, y]: [f64; 2]) -> bool {
        (a.x - x).abs() < 1e-6 && (a.y - y).abs() < 1e-6
    }

    #[test]
    fn a_gradient_goes_from_edge_to_edge_or_from_corner_to_corner() {
        let rect = Rect::new(0.0, 0.0, 200.0, 50.0);
        let [start, end] = gradient_ends(PI, rect);
        assert!(close(start, [0.5, 0.0]) && close(end, [0.5, 1.0]), "down");
        let [start, end] = gradient_ends(FRAC_PI_2, rect);
        assert!(close(start, [0.0, 0.5]) && close(end, [1.0, 0.5]), "across");
        let square = Rect::new(0.0, 0.0, 80.0, 80.0);
        let [start, end] = gradient_ends(3.0 * FRAC_PI_4, square);
        assert!(close(start, [0.0, 0.0]) && close(end, [1.0, 1.0]), "both");
    }

    #[test]
    fn the_corners_of_a_wide_box_are_the_ends_of_a_slanted_gradient() {
        let rect = Rect::new(0.0, 0.0, 200.0, 50.0);
        let [start, end] = gradient_ends(3.0 * FRAC_PI_4, rect);
        let way = [end.x - start.x, end.y - start.y];
        let along = |x: f64, y: f64| {
            let from = [x - start.x, y - start.y];
            (from[0] * way[0] + from[1] * way[1]) / (way[0] * way[0] + way[1] * way[1])
        };
        assert!(along(0.0, 0.0).abs() < 1e-6, "{}", along(0.0, 0.0));
        assert!((along(1.0, 1.0) - 1.0).abs() < 1e-6);
        assert!((along(1.0, 0.0) - 0.8).abs() < 1e-6, "as far as 45 degrees");
    }
}
