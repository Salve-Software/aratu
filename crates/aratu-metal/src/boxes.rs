//! Shows quads with layers: fills, borders, gradients and shadows.

pub(crate) mod gradients;
mod inner_shadow;

use aratu_scene::{Images, QuadKind, QuadStyle, Ramps, Rect, Rgba};
use objc2::rc::Retained;
use objc2_core_foundation::{CFRetained, CGSize};
use objc2_core_graphics::{CGColor, CGPath};
use objc2_quartz_core::{CALayer, CAShapeLayer, kCAFillRuleEvenOdd};
use rustc_hash::FxHashMap;

use crate::layers::images::ImageSurfaces;
use crate::rounding::{
    self, Rounding, animate_corners, mask_with_outline, outline, outline_inside, ring,
    set_corner_radius,
};
use crate::tracks::{self, Timing};

const MAX_COLORS: usize = 1024;

#[derive(Default)]
pub(crate) struct ColorCache(FxHashMap<Rgba, CFRetained<CGColor>>);

impl ColorCache {
    pub(crate) fn get(&mut self, color: Rgba) -> &CGColor {
        if self.0.len() >= MAX_COLORS && !self.0.contains_key(&color) {
            self.0.clear();
        }
        self.0.entry(color).or_insert_with(|| color_of(color))
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.0.len()
    }
}

pub(crate) fn color_of(color: Rgba) -> CFRetained<CGColor> {
    let [red, green, blue, alpha] = color.0.map(|channel| f64::from(channel) / 255.0);
    CGColor::new_srgb(red, green, blue, alpha)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way {
    Fill,
    Outline,
    Gradient { is_masked: bool },
    Shadow,
    InnerShadow,
    Image,
}

impl Way {
    fn of(style: &QuadStyle, round: Rounding) -> Self {
        let is_outlined = round.takes_an_outline();
        match style.kind() {
            QuadKind::Shadow { .. } => Self::Shadow,
            QuadKind::InnerShadow { .. } => Self::InnerShadow,
            QuadKind::Image { .. } => Self::Image,
            QuadKind::Gradient { .. } | QuadKind::Ramp { .. } => Self::Gradient {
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
                gradients::clear(node);
            }
            Self::Shadow => {
                node.setShadowOpacity(0.0);
                node.setShadowPath(None);
            }
            Self::InnerShadow => inner_shadow::leave(node),
            Self::Image => {
                // SAFETY: a layer may have no contents.
                unsafe { node.setContents(None) };
                rounding::set_mask(node, None);
                node.setMasksToBounds(false);
            }
        }
    }
}

pub(crate) struct Paints<'a> {
    pub(crate) colors: &'a mut ColorCache,
    pub(crate) ramps: &'a Ramps,
    pub(crate) images: (&'a Images, &'a mut ImageSurfaces),
    pub(crate) scale: f32,
}

fn is_only_repainted(before: &QuadStyle, style: &QuadStyle) -> bool {
    let mut repainted = *before;
    repainted.fill = style.fill;
    repainted == *style && style.kind() == QuadKind::Box && style.radii().alike().is_some()
}

// The system has the fill and the border of a layer go as far as its bounds.
pub(crate) fn follows_its_bounds(style: &QuadStyle) -> bool {
    style.kind() == QuadKind::Box && style.radii().are_none()
}

pub(crate) fn show(
    node: &CALayer,
    was: Option<(QuadStyle, Rect)>,
    (style, rect): (&QuadStyle, Rect),
    paints: &mut Paints<'_>,
) {
    let (before, of) = was.unwrap_or_default();
    if was.is_some() && of == rect && is_only_repainted(&before, style) {
        node.setBackgroundColor(Some(paints.colors.get(style.fill)));
        return;
    }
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
            gradients::show(node, (style, rect), is_same_style, paints);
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
        Way::InnerShadow => {
            let (rounds, is_known) = ([was_round, is_round], [is_new, is_same_style]);
            inner_shadow::show(node, (style, rect), rounds, is_known, paints);
        }
        Way::Image => {
            rounding::cut_corners(node, was_round, is_round, rect, paints.scale);
            node.setMasksToBounds(true);
            if let (QuadKind::Image { slot }, false) = (style.kind(), is_same_style) {
                let (images, surfaces) = &mut paints.images;
                surfaces.show(node, slot.into(), images);
            }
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
    Paints { colors, scale, .. }: &mut Paints<'_>,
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
    match style.kind() {
        QuadKind::Shadow { .. } => return tracks::play_shadows(node, sizes, edge, timing),
        QuadKind::InnerShadow { .. } => {
            return inner_shadow::animate_size(node, style, sizes, timing);
        }
        _ => {}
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
