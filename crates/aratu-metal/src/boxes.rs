//! What a node shows a quad with: a fill and a border, a gradient, or a shadow.

use std::collections::HashMap;

use aratu_scene::{Corners, QuadKind, QuadStyle, Rect, Rgba};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_core_foundation::{CFRetained, CFType, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGColor, CGMutablePath, CGPath};
use objc2_foundation::NSArray;
use objc2_quartz_core::{CACornerMask, CAGradientLayer, CALayer};

use crate::tracks::{self, Timing};

/// Colors kept made; past it they start over, as an animated color goes through any number.
const MOST: usize = 1024;

#[derive(Default)]
pub(crate) struct Colors(HashMap<Rgba, CFRetained<CGColor>>);

impl Colors {
    pub(crate) fn get(&mut self, color: Rgba) -> &CGColor {
        if self.0.len() >= MOST && !self.0.contains_key(&color) {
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

/// The radius of a quad's corners, cut to half of its smaller side.
fn limited(radius: f32, rect: Rect) -> f64 {
    f64::from(radius.min(rect.w.min(rect.h) * 0.5))
}

/// Rounds `corners` of a node that had `before` of them round, which is all of them at first.
pub(crate) fn round(node: &CALayer, radius: f32, before: Corners, corners: Corners, rect: Rect) {
    node.setCornerRadius(limited(radius, rect));
    if before != corners {
        node.setMaskedCorners(CACornerMask(usize::from(corners.bits())));
    }
}

/// Brings a radius to the size its node got.
pub(crate) fn round_again(node: &CALayer, radius: f32, before: Rect, now: Rect) {
    let now = limited(radius, now);
    if limited(radius, before) != now {
        node.setCornerRadius(now);
    }
}

/// Brings what depends on a quad's size to the one it got.
pub(crate) fn resize(node: &CALayer, style: &QuadStyle, before: Rect, now: Rect) {
    round_again(node, style.corner_radius(), before, now);
    match style.kind() {
        QuadKind::Box => {}
        QuadKind::Gradient { radians } => aim(node, radians, now),
        QuadKind::Shadow { .. } => cast(node, style, now),
    }
}

/// Has what depends on a quad's size follow it through some sizes, but for the ends of a gradient.
pub(crate) fn resize_along(node: &CALayer, style: &QuadStyle, sizes: &[Rect], timing: Timing) {
    let radius = style.corner_radius();
    if style.is_shadow() {
        let edge = |rect| outline(radius, style.rounded(), rect);
        return tracks::play_shadows(node, sizes, edge, timing);
    }
    round_along(node, radius, sizes, timing);
}

pub(crate) fn round_along(node: &CALayer, radius: f32, sizes: &[Rect], timing: Timing) {
    let radii: Vec<f64> = sizes.iter().map(|size| limited(radius, *size)).collect();
    tracks::play_radii(node, &radii, timing);
}

/// Has a node show a quad, whatever it showed before; only a `CAGradientLayer` shows a gradient.
pub(crate) fn dress(
    node: &CALayer,
    was: Option<QuadStyle>,
    style: &QuadStyle,
    rect: Rect,
    colors: &mut Colors,
) {
    let was = was.unwrap_or_default();
    let (corners, was) = (was.rounded(), was.kind());
    let kind = style.kind();
    round(node, style.corner_radius(), corners, style.rounded(), rect);
    if matches!(was, QuadKind::Shadow { .. }) && !style.is_shadow() {
        node.setShadowOpacity(0.0);
        node.setShadowPath(None);
    }
    if matches!(was, QuadKind::Gradient { .. })
        && !matches!(kind, QuadKind::Gradient { .. })
        && let Some(node) = node.downcast_ref::<CAGradientLayer>()
    {
        // SAFETY: a gradient with no colors is a plain layer.
        unsafe { node.setColors(None) };
    }
    match kind {
        QuadKind::Box => {
            node.setBackgroundColor(Some(colors.get(style.fill)));
            node.setBorderWidth(f64::from(style.border_width()));
            node.setBorderColor(Some(colors.get(style.border_color)));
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
            aim(node, radians, rect);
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
            cast(node, style, rect);
        }
    }
}

/// A node that shows gradients, and any other quad as well.
pub(crate) fn gradient() -> Retained<CALayer> {
    CAGradientLayer::new().into_super()
}

/// The ends of a gradient at `radians` over a box, in parts of its sides.
fn ends(radians: f32, rect: Rect) -> [CGPoint; 2] {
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

fn aim(node: &CALayer, radians: f32, rect: Rect) {
    if let Some(node) = node.downcast_ref::<CAGradientLayer>() {
        let [start, end] = ends(radians, rect);
        node.setStartPoint(start);
        node.setEndPoint(end);
    }
}

fn cast(node: &CALayer, style: &QuadStyle, rect: Rect) {
    let path = outline(style.corner_radius(), style.rounded(), rect);
    node.setShadowPath(Some(&path));
}

/// The edge of a box at the origin, with some corners round.
fn outline(radius: f32, rounded: Corners, rect: Rect) -> CFRetained<CGPath> {
    let (width, height) = (f64::from(rect.w), f64::from(rect.h));
    let radius = limited(radius, rect);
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
        let [start, end] = ends(PI, rect);
        assert!(close(start, [0.5, 0.0]) && close(end, [0.5, 1.0]), "down");
        let [start, end] = ends(FRAC_PI_2, rect);
        assert!(close(start, [0.0, 0.5]) && close(end, [1.0, 0.5]), "across");
        let square = Rect::new(0.0, 0.0, 80.0, 80.0);
        let [start, end] = ends(3.0 * FRAC_PI_4, square);
        assert!(close(start, [0.0, 0.0]) && close(end, [1.0, 1.0]), "both");
    }

    #[test]
    fn the_corners_of_a_wide_box_are_the_ends_of_a_slanted_gradient() {
        let rect = Rect::new(0.0, 0.0, 200.0, 50.0);
        let [start, end] = ends(3.0 * FRAC_PI_4, rect);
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
