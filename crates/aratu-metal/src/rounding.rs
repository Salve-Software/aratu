//! The corners of layers. `cornerRadius` makes those that share a radius. Where they have more than
//! one, or an arc goes past the middle of a side, the outline of the box is a shape or a mask.

use std::ptr;

use aratu_scene::{Corners, Radii, Rect};
use objc2::rc::Retained;
use objc2_core_foundation::{CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGMutablePath, CGPath};
use objc2_quartz_core::{CACornerMask, CALayer, CAShapeLayer, kCACornerCurveCircular};

use crate::tracks::{self, Timing};

const SLACK: f32 = 0.01;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Rounding {
    radii: [f32; 4],
    shorter_side: f32,
}

impl Rounding {
    pub(crate) fn new(radii: Radii, of: Rect) -> Self {
        Self {
            radii: radii.within([of.w, of.h]),
            shorter_side: of.w.min(of.h),
        }
    }

    pub(crate) fn radii(&self) -> [f32; 4] {
        self.radii
    }

    pub(crate) fn largest(&self) -> f32 {
        self.radii.into_iter().fold(0.0, f32::max)
    }

    fn corners(&self) -> Corners {
        if self.largest() == 0.0 {
            return Corners::ALL;
        }
        let each = [
            Corners::TOP_LEFT,
            Corners::TOP_RIGHT,
            Corners::BOTTOM_LEFT,
            Corners::BOTTOM_RIGHT,
        ];
        let round = each.into_iter().zip(self.radii);
        let round = round.filter(|(_, radius)| *radius > 0.0);
        round.fold(Corners::NONE, |all, (corner, _)| all | corner)
    }

    pub(crate) fn takes_an_outline(&self) -> bool {
        let largest = self.largest();
        let is_like_it = |radius: &f32| *radius == 0.0 || largest - radius < SLACK;
        !self.radii.iter().all(is_like_it) || largest > self.shorter_side / 2.0 + SLACK
    }

    fn for_the_system(&self) -> (f64, Corners) {
        if self.takes_an_outline() {
            (0.0, Corners::ALL)
        } else {
            (f64::from(self.largest()), self.corners())
        }
    }
}

// A new layer has square corners. Circles, as the other backends draw them: the default of the
// system changed in iOS 27.
pub(crate) fn set_corner_radius(node: &CALayer, before: Rounding, now: Rounding) {
    let [was, is] = [before, now].map(|rounding| rounding.for_the_system());
    if was.0 != is.0 {
        node.setCornerRadius(is.0);
    }
    if was.0 == 0.0 && is.0 > 0.0 {
        // SAFETY: a constant string of QuartzCore.
        node.setCornerCurve(unsafe { kCACornerCurveCircular });
    }
    if was.1 != is.1 {
        node.setMaskedCorners(CACornerMask(usize::from(is.1.bits())));
    }
}

pub(crate) fn cut_simple_corners(node: &CALayer, before: Rounding, now: Rounding) {
    set_corner_radius(node, before, now);
    node.setMasksToBounds(now.for_the_system().0 > 0.0);
}

pub(crate) fn cut_corners(node: &CALayer, before: Rounding, now: Rounding, of: Rect, scale: f32) {
    cut_simple_corners(node, before, now);
    if now.takes_an_outline() {
        mask_with_outline(node, now, of, scale);
    } else if before.takes_an_outline() {
        set_mask(node, None);
    }
}

pub(crate) fn set_mask(node: &CALayer, mask: Option<&CAShapeLayer>) {
    // SAFETY: the mask was made for this layer, and is in no other.
    unsafe { node.setMask(mask.map(|mask| &**mask)) };
}

pub(crate) fn mask_with_outline(node: &CALayer, now: Rounding, of: Rect, scale: f32) {
    let path = outline(now.radii, of);
    let known = node.mask();
    let known = known.and_then(|mask| mask.downcast::<CAShapeLayer>().ok());
    let mask = known.unwrap_or_else(|| {
        let mask = shape(scale);
        set_mask(node, Some(&mask));
        mask
    });
    mask.setPath(Some(&path));
}

pub(crate) fn shape(scale: f32) -> Retained<CAShapeLayer> {
    let shape = CAShapeLayer::new();
    shape.setContentsScale(f64::from(scale));
    shape
}

pub(crate) fn animate_corners(node: &CALayer, radii: Radii, sizes: &[Rect], timing: Timing) {
    let mask = node.mask();
    if let Some(mask) = mask.and_then(|mask| mask.downcast::<CAShapeLayer>().ok()) {
        let edge = |of: Rect| outline(radii.within([of.w, of.h]), of);
        return tracks::play_outlines(&mask, sizes, edge, timing);
    }
    let radius = |of: &Rect| Rounding::new(radii, *of).for_the_system().0;
    let radii: Vec<f64> = sizes.iter().map(radius).collect();
    tracks::play_radii(node, &radii, timing);
}

pub(crate) fn path_of(draw: impl FnOnce(&CGMutablePath)) -> CFRetained<CGPath> {
    let path = CGMutablePath::new();
    draw(&path);
    let path: &CGPath = &path;
    path.into()
}

pub(crate) fn outline(radii: [f32; 4], of: Rect) -> CFRetained<CGPath> {
    outline_inside(radii, of, 0.0)
}

pub(crate) fn outline_inside(radii: [f32; 4], of: Rect, inset: f32) -> CFRetained<CGPath> {
    path_of(|path| add_outline(path, radii, ([0.0; 2], of), inset))
}

pub(crate) fn ring(radii: [f32; 4], of: Rect, width: f32) -> CFRetained<CGPath> {
    path_of(|path| {
        add_outline(path, radii, ([0.0; 2], of), 0.0);
        add_outline(path, radii, ([0.0; 2], of), width);
    })
}

// The hole is the box moved and smaller by a spread. Its outline goes the other way around, so that
// it stays empty.
pub(crate) fn around_a_hole(
    radii: [f32; 4],
    of: Rect,
    (offset, spread): ([f32; 2], f32),
    reach: f32,
) -> CFRetained<CGPath> {
    let [start, right, bottom] = [-reach, of.w + reach, of.h + reach].map(f64::from);
    path_of(|path| {
        // SAFETY: null transforms are allowed.
        unsafe {
            CGMutablePath::move_to_point(Some(path), ptr::null(), start, start);
            for [x, y] in [[start, bottom], [right, bottom], [right, start]] {
                CGMutablePath::add_line_to_point(Some(path), ptr::null(), x, y);
            }
        }
        CGMutablePath::close_subpath(Some(path));
        add_outline(path, radii, (offset, of), spread);
    })
}

fn add_outline(path: &CGMutablePath, radii: [f32; 4], ([x, y], of): ([f32; 2], Rect), inset: f32) {
    let [left, top] = [x + inset, y + inset].map(f64::from);
    let [right, bottom] = [x + of.w - inset, y + of.h - inset].map(f64::from);
    if right <= left || bottom <= top {
        return;
    }
    let radii = radii.map(|radius| {
        let is_round = radius > 0.0;
        f64::from(if is_round {
            (radius - inset).max(0.0)
        } else {
            0.0
        })
    });
    if radii == [0.0; 4] {
        let whole = CGRect {
            origin: CGPoint { x: left, y: top },
            size: CGSize {
                width: right - left,
                height: bottom - top,
            },
        };
        // SAFETY: a null transform is allowed.
        unsafe { CGMutablePath::add_rect(Some(path), ptr::null(), whole) };
        return;
    }
    let [top_left, top_right, bottom_left, bottom_right] = radii;
    let corners = [
        (top_right, [right, top], [right, bottom]),
        (bottom_right, [right, bottom], [left, bottom]),
        (bottom_left, [left, bottom], [left, top]),
        (top_left, [left, top], [right, top]),
    ];
    // SAFETY: null transforms are allowed, and every corner starts from a current point.
    unsafe {
        CGMutablePath::move_to_point(Some(path), ptr::null(), left + top_left, top);
        for (radius, [x, y], [next_x, next_y]) in corners {
            CGMutablePath::add_arc_to_point(Some(path), ptr::null(), x, y, next_x, next_y, radius);
        }
    }
    CGMutablePath::close_subpath(Some(path));
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOX: Rect = Rect::new(0.0, 0.0, 100.0, 60.0);

    fn rounding(radii: Radii) -> Rounding {
        Rounding::new(radii, BOX)
    }

    #[test]
    fn corners_that_share_a_radius_are_made_by_the_system() {
        let all = rounding(Radii::all(12.0));
        assert_eq!(all.for_the_system(), (12.0, Corners::ALL));
        let top = rounding(Radii::all(12.0).only(Corners::TOP));
        assert_eq!(top.for_the_system(), (12.0, Corners::TOP));
        let pill = rounding(Radii::all(500.0));
        assert_eq!(pill.for_the_system(), (30.0, Corners::ALL));
        assert_eq!(rounding(Radii::NONE).for_the_system(), (0.0, Corners::ALL));
    }

    #[test]
    fn other_corners_take_an_outline() {
        let bubble = Radii::all(18.0).with(Corners::BOTTOM_RIGHT, 4.0);
        assert!(rounding(bubble).takes_an_outline());
        let long = Radii::NONE.with(Corners::TOP_LEFT, 40.0);
        assert!(
            rounding(long).takes_an_outline(),
            "past the middle of a side"
        );
        assert!(!rounding(Radii::all(80.0)).takes_an_outline());
    }
}
