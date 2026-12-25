//! Shadows inside of a box: a layer cut along the box has another in it, which casts the shadow of
//! what is around a hole.

use aratu_scene::{QuadKind, QuadStyle, Rect};
use objc2_core_foundation::{CFRetained, CGSize};
use objc2_core_graphics::CGPath;
use objc2_quartz_core::CALayer;

use super::{Paints, shapes_in};
use crate::rounding::{self, Rounding, animate_corners, around_a_hole};
use crate::tracks::{self, Timing};

fn hole_path(style: &QuadStyle, of: Rect) -> Option<CFRetained<CGPath>> {
    let QuadKind::InnerShadow {
        blur,
        offset,
        spread,
    } = style.kind()
    else {
        return None;
    };
    let radii = style.radii().within([of.w, of.h]);
    let reach = 2.0 * blur + 1.0;
    Some(around_a_hole(radii, of, (offset, spread), reach))
}

pub(super) fn show(
    node: &CALayer,
    (style, rect): (&QuadStyle, Rect),
    [was_round, is_round]: [Rounding; 2],
    [is_new, has_same_style]: [bool; 2],
    paints: &mut Paints<'_>,
) {
    rounding::cut_corners(node, was_round, is_round, rect, paints.scale);
    node.setMasksToBounds(true);
    if is_new {
        node.addSublayer(&rounding::shape(paints.scale));
    }
    let shapes = shapes_in(node);
    let (Some(caster), QuadKind::InnerShadow { blur, .. }) = (shapes.first(), style.kind()) else {
        return;
    };
    if !has_same_style {
        caster.setShadowColor(Some(paints.colors.get(style.fill)));
        caster.setShadowOpacity(1.0);
        caster.setShadowOffset(CGSize {
            width: 0.0,
            height: 0.0,
        });
        caster.setShadowRadius(f64::from(blur) / 2.0);
    }
    caster.setShadowPath(hole_path(style, rect).as_deref());
}

pub(super) fn leave(node: &CALayer) {
    for shape in shapes_in(node) {
        shape.removeFromSuperlayer();
    }
    rounding::set_mask(node, None);
    node.setMasksToBounds(false);
}

pub(super) fn animate_size(node: &CALayer, style: &QuadStyle, sizes: &[Rect], timing: Timing) {
    if let Some(caster) = shapes_in(node).first() {
        let path =
            |of: Rect| hole_path(style, of).unwrap_or_else(|| rounding::outline([0.0; 4], of));
        tracks::play_shadows(caster, sizes, path, timing);
    }
    animate_corners(node, style.radii(), sizes, timing);
}
