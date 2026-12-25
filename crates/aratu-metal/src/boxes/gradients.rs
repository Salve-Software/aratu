//! Gradients. Core Animation mixes the alpha of two colors apart from the rest of them, so it gets
//! more colors where that would show.

use aratu_scene::{Along, Gradient, QuadKind, QuadStyle, Ramps, Rect, Rgba};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_core_foundation::{CFRetained, CFType, CGPoint};
use objc2_core_graphics::CGColor;
use objc2_foundation::{NSArray, NSNumber};
use objc2_quartz_core::{CAGradientLayer, CALayer};

use super::Paints;

// How many steps stand for a change of the alpha to its double or its half. The color is at most two
// levels off between them.
const STEPS_TO_DOUBLE: f32 = 4.0;

pub(crate) fn is_gradient(style: &QuadStyle) -> bool {
    matches!(
        style.kind(),
        QuadKind::Gradient { .. } | QuadKind::Ramp { .. }
    )
}

pub(crate) fn gradient_layer() -> Retained<CALayer> {
    CAGradientLayer::new().into_super()
}

pub(super) fn clear(node: &CALayer) {
    if let Some(node) = node.downcast_ref::<CAGradientLayer>() {
        // SAFETY: a gradient with no colors is a plain layer.
        unsafe { node.setColors(None) };
    }
}

pub(super) fn show(
    node: &CALayer,
    (style, rect): (&QuadStyle, Rect),
    has_same_colors: bool,
    paints: &mut Paints<'_>,
) {
    let (Some(node), Some(gradient)) = (
        node.downcast_ref::<CAGradientLayer>(),
        gradient_of(style, paints.ramps),
    ) else {
        return;
    };
    if !has_same_colors {
        set_colors(node, &gradient, paints);
    }
    let [start, end] = ends_of(gradient.along([rect.w, rect.h]));
    node.setStartPoint(start);
    node.setEndPoint(end);
}

fn gradient_of(style: &QuadStyle, ramps: &Ramps) -> Option<Gradient> {
    match style.kind() {
        QuadKind::Gradient { radians } => {
            Some(Gradient::new([style.fill, style.border_color]).angle(radians))
        }
        QuadKind::Ramp { number } => ramps.get(number).cloned(),
        QuadKind::Box
        | QuadKind::Shadow { .. }
        | QuadKind::InnerShadow { .. }
        | QuadKind::Image { .. } => None,
    }
}

fn set_colors(node: &CAGradientLayer, gradient: &Gradient, paints: &mut Paints<'_>) {
    let stops = with_alpha_apart(&gradient.stops().collect::<Vec<_>>());
    let colors: Vec<CFRetained<CGColor>> = (stops.iter())
        .map(|(_, color)| paints.colors.get(*color).into())
        .collect();
    let objects = colors.iter().map(|color| {
        let color: &CFType = color;
        let color: &AnyObject = color.as_ref();
        color
    });
    let objects: Vec<&AnyObject> = objects.collect();
    let places = stops.iter().map(|(place, _)| NSNumber::new_f32(*place));
    let places: Vec<Retained<NSNumber>> = places.collect();
    // SAFETY: the colors of a gradient are an array of `CGColor`s.
    unsafe { node.setColors(Some(&NSArray::from_slice(&objects))) };
    node.setLocations(Some(&NSArray::from_retained_slice(&places)));
}

fn with_alpha_apart(stops: &[(f32, Rgba)]) -> Vec<(f32, Rgba)> {
    let mut apart = Vec::with_capacity(stops.len() + 1);
    let mut push = |stop: (f32, Rgba)| {
        if apart.last() != Some(&stop) {
            apart.push(stop);
        }
    };
    for pair in stops.windows(2) {
        let [(start, from), (end, to)] = [pair[0], pair[1]];
        let [Rgba([r, g, b, alpha]), Rgba([to_r, to_g, to_b, to_alpha])] = [from, to];
        push((
            start,
            if alpha == 0 {
                Rgba::new(to_r, to_g, to_b, 0)
            } else {
                from
            },
        ));
        if alpha != to_alpha && alpha.min(to_alpha) > 0 && [r, g, b] != [to_r, to_g, to_b] {
            let ratio = f32::from(to_alpha) / f32::from(alpha);
            let steps = (ratio.log2().abs() * STEPS_TO_DOUBLE).ceil();
            for step in 1..steps as u32 {
                let part = (ratio.powf(step as f32 / steps) - 1.0) / (ratio - 1.0);
                push((
                    start + (end - start) * part,
                    premultiplied_mix(from, to, part),
                ));
            }
        }
        push((
            end,
            if to_alpha == 0 {
                Rgba::new(r, g, b, 0)
            } else {
                to
            },
        ));
    }
    if let [only] = stops {
        push(*only);
    }
    apart
}

fn premultiplied_mix(from: Rgba, to: Rgba, part: f32) -> Rgba {
    let [own, other] = [from.0, to.0].map(|color| color.map(f32::from));
    let (own_alpha, other_alpha) = (own[3] * (1.0 - part), other[3] * part);
    let alpha = own_alpha + other_alpha;
    let mixed = |at: usize| (own[at] * own_alpha + other[at] * other_alpha) / alpha;
    let [r, g, b] = [mixed(0), mixed(1), mixed(2)].map(|channel| channel.round() as u8);
    Rgba::new(r, g, b, alpha.round() as u8)
}

// Core Animation has a gradient go through a square that is stretched to the layer.
fn ends_of(along: Along) -> [CGPoint; 2] {
    let [corner, across, down] = [along.corner, along.across, along.down].map(f64::from);
    let square = across * across + down * down;
    if square <= 0.0 {
        let before = CGPoint { x: 0.0, y: -1.0 };
        return [before, CGPoint { x: 0.0, y: 0.0 }];
    }
    let at = |place: f64| CGPoint {
        x: (place - corner) * across / square,
        y: (place - corner) * down / square,
    };
    [at(0.0), at(1.0)]
}

#[cfg(test)]
mod tests {
    use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};

    use super::*;

    const RED: Rgba = Rgba::rgb(255, 0, 0);
    const BLUE: Rgba = Rgba::rgb(0, 0, 255);

    fn assert_ends(gradient: &Gradient, size: [f32; 2], expected: [[f64; 2]; 2]) {
        let ends = ends_of(gradient.along(size));
        for (end, [x, y]) in ends.iter().zip(expected) {
            let is_there = (end.x - x).abs() < 1e-6 && (end.y - y).abs() < 1e-6;
            assert!(is_there, "{ends:?} for {expected:?}");
        }
    }

    #[test]
    fn a_gradient_goes_from_edge_to_edge_or_from_corner_to_corner() {
        let down = Gradient::new([RED, BLUE]);
        assert_ends(&down, [200.0, 50.0], [[0.0, 0.0], [0.0, 1.0]]);
        let across = down.clone().angle(FRAC_PI_2);
        assert_ends(&across, [200.0, 50.0], [[0.0, 0.0], [1.0, 0.0]]);
        let slanted = down.angle(3.0 * FRAC_PI_4);
        assert_ends(&slanted, [80.0, 80.0], [[0.0, 0.0], [1.0, 1.0]]);
    }

    #[test]
    fn a_stretched_gradient_starts_and_ends_where_it_was_told() {
        let line = Gradient::new([RED, BLUE]).stretched_between([0.0, 0.0], [1.0, 0.5]);
        assert_ends(&line, [200.0, 50.0], [[0.0, 0.0], [1.0, 0.5]]);
    }

    #[test]
    fn a_color_that_nothing_is_seen_of_is_as_the_one_beside_it() {
        let stops = [(0.0, RED), (0.5, Rgba::TRANSPARENT), (1.0, BLUE)];
        let [no_red, no_blue] = [RED, BLUE].map(|color| color.with_opacity(0.0));
        let expected = [(0.0, RED), (0.5, no_red), (0.5, no_blue), (1.0, BLUE)];
        assert_eq!(with_alpha_apart(&stops), expected);
    }

    #[test]
    fn colors_that_are_all_seen_take_steps_only_where_both_they_and_their_alpha_change() {
        let [faint, half] = [0.25, 0.5].map(|alpha| RED.with_opacity(alpha));
        let simple = [(0.0, RED), (0.4, faint), (0.7, BLUE.with_opacity(0.25))];
        assert_eq!(with_alpha_apart(&simple), simple);
        let steps = with_alpha_apart(&[(0.0, half), (1.0, BLUE)]);
        assert_eq!((steps[0], steps.len()), ((0.0, half), 5));
        assert_eq!(steps[4], (1.0, BLUE));
        assert!(steps.is_sorted_by(|one, next| one.0 < next.0), "{steps:?}");
    }
}
