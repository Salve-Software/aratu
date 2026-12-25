//! Shows quads with layers: fills, borders, gradients and shadows.

use std::collections::HashMap;

use aratu_scene::{Corners, QuadKind, QuadStyle, Rect, Rgba};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_core_foundation::{CFRetained, CFType, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGColor, CGMutablePath, CGPath};
use objc2_foundation::NSArray;
use objc2_quartz_core::{CACornerMask, CAGradientLayer, CALayer, kCACornerCurveCircular};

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

pub(crate) fn clamp_radius(radius: f32, rect: Rect) -> f64 {
    f64::from(radius.min(rect.w.min(rect.h) * 0.5))
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Rounding {
    pub(crate) radius: f32,
    pub(crate) corners: Corners,
    pub(crate) of: Rect,
}

// A new layer has square corners. Circles, as the other backends draw them: the default of the
// system changed in iOS 27.
pub(crate) fn set_rounding(node: &CALayer, before: Rounding, now: Rounding) {
    let radius = clamp_radius(now.radius, now.of);
    if clamp_radius(before.radius, before.of) != radius {
        node.setCornerRadius(radius);
    }
    if before.radius <= 0.0 && now.radius > 0.0 {
        // SAFETY: a constant string of QuartzCore.
        node.setCornerCurve(unsafe { kCACornerCurveCircular });
    }
    if before.corners != now.corners {
        node.setMaskedCorners(CACornerMask(usize::from(now.corners.bits())));
    }
}

pub(crate) fn update_radius(node: &CALayer, radius: f32, before: Rect, now: Rect) {
    let now = clamp_radius(radius, now);
    if clamp_radius(radius, before) != now {
        node.setCornerRadius(now);
    }
}

pub(crate) fn update_size(node: &CALayer, style: &QuadStyle, before: Rect, now: Rect) {
    update_radius(node, style.corner_radius(), before, now);
    match style.kind() {
        QuadKind::Box => {}
        QuadKind::Gradient { radians } => set_gradient_ends(node, radians, now),
        QuadKind::Shadow { .. } => set_shadow_path(node, style, now),
    }
}

pub(crate) fn animate_size(
    node: &CALayer,
    style: &QuadStyle,
    _: Rect,
    sizes: &[Rect],
    timing: Timing,
) {
    let radius = style.corner_radius();
    if style.is_shadow() {
        let edge = |rect| outline(radius, style.rounded(), rect);
        return tracks::play_shadows(node, sizes, edge, timing);
    }
    animate_radius(node, radius, sizes, timing);
}

pub(crate) fn animate_radius(node: &CALayer, radius: f32, sizes: &[Rect], timing: Timing) {
    let radii: Vec<f64> = sizes
        .iter()
        .map(|size| clamp_radius(radius, *size))
        .collect();
    tracks::play_radii(node, &radii, timing);
}

pub(crate) fn apply_style(
    node: &CALayer,
    was: Option<QuadStyle>,
    style: &QuadStyle,
    rect: Rect,
    colors: &mut ColorCache,
) {
    let before = was.unwrap_or_default();
    let [was_round, is_round] = [&before, style].map(|style| Rounding {
        radius: style.corner_radius(),
        corners: style.rounded(),
        of: rect,
    });
    set_rounding(node, was_round, is_round);
    let kind = style.kind();
    if before.is_shadow() && !style.is_shadow() {
        node.setShadowOpacity(0.0);
        node.setShadowPath(None);
    }
    if matches!(before.kind(), QuadKind::Gradient { .. })
        && !matches!(kind, QuadKind::Gradient { .. })
        && let Some(node) = node.downcast_ref::<CAGradientLayer>()
    {
        // SAFETY: a gradient with no colors is a plain layer.
        unsafe { node.setColors(None) };
    }
    match kind {
        QuadKind::Box => {
            let was_box = matches!(before.kind(), QuadKind::Box);
            if !was_box || before.fill != style.fill {
                node.setBackgroundColor(Some(colors.get(style.fill)));
            }
            let width = style.border_width();
            if !was_box || before.border_width() != width {
                node.setBorderWidth(f64::from(width));
            }
            let has_line = width > 0.0;
            let had_line = was_box && before.border_width() > 0.0;
            if has_line && !(had_line && before.border_color == style.border_color) {
                node.setBorderColor(Some(colors.get(style.border_color)));
            }
        }
        QuadKind::Gradient { radians } => {
            node.setBackgroundColor(None);
            node.setBorderWidth(0.0);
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
            set_gradient_ends(node, radians, rect);
        }
        QuadKind::Shadow { blur } => {
            node.setBackgroundColor(None);
            node.setBorderWidth(0.0);
            node.setShadowColor(Some(colors.get(style.fill)));
            node.setShadowOpacity(1.0);
            node.setShadowOffset(CGSize {
                width: 0.0,
                height: 0.0,
            });
            node.setShadowRadius(f64::from(blur) / 2.0);
            set_shadow_path(node, style, rect);
        }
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

fn set_shadow_path(node: &CALayer, style: &QuadStyle, rect: Rect) {
    let path = outline(style.corner_radius(), style.rounded(), rect);
    node.setShadowPath(Some(&path));
}

fn outline(radius: f32, rounded: Corners, rect: Rect) -> CFRetained<CGPath> {
    let (width, height) = (f64::from(rect.w), f64::from(rect.h));
    let radius = clamp_radius(radius, rect);
    if radius == 0.0 {
        let whole = CGRect {
            origin: CGPoint { x: 0.0, y: 0.0 },
            size: CGSize { width, height },
        };
        // SAFETY: a null transform is allowed.
        return unsafe { CGPath::with_rect(whole, std::ptr::null()) };
    }
    let path = CGMutablePath::new();
    let corners = [
        (Corners::TOP_RIGHT, [width, 0.0], [width, height]),
        (Corners::BOTTOM_RIGHT, [width, height], [0.0, height]),
        (Corners::BOTTOM_LEFT, [0.0, height], [0.0, 0.0]),
        (Corners::TOP_LEFT, [0.0, 0.0], [width, 0.0]),
    ];
    // SAFETY: null transforms are allowed, and every corner starts from a current point.
    unsafe {
        CGMutablePath::move_to_point(Some(&path), std::ptr::null(), width / 2.0, 0.0);
        for (corner, [x, y], [next_x, next_y]) in corners {
            let radius = if rounded.contains(corner) {
                radius
            } else {
                0.0
            };
            CGMutablePath::add_arc_to_point(
                Some(&path),
                std::ptr::null(),
                x,
                y,
                next_x,
                next_y,
                radius,
            );
        }
    }
    CGMutablePath::close_subpath(Some(&path));
    let path: &CGPath = &path;
    path.into()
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
