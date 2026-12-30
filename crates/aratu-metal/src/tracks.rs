//! Plays scene tracks as Core Animation animations, which run without the app.

use std::ops::Range;
use std::time::Instant;

use aratu_scene::{Rect, Rgba, Track};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{Encode, Message};
use objc2_core_foundation::{CFRetained, CFType, CGPoint, CGRect};
use objc2_core_graphics::CGPath;
use objc2_foundation::{NSArray, NSNumber, NSString, NSValue};
use objc2_quartz_core::{
    CACurrentMediaTime, CAFrameRateRange, CAKeyframeAnimation, CALayer, CAMediaTiming,
    CAMediaTimingFunction, CAShapeLayer, CATransform3D,
};

const POSITION: &str = "position";
const BOUNDS: &str = "bounds";
const TRANSFORM: &str = "transform";
const OPACITY: &str = "opacity";
const RADIUS: &str = "cornerRadius";
const SHADOW: &str = "shadowPath";
const PATH: &str = "path";
const CONTENTS_RECT: &str = "contentsRect";
const RATE: CAFrameRateRange = CAFrameRateRange {
    minimum: 60.0,
    maximum: 120.0,
    preferred: 120.0,
};
// In pixels.
const TOLERANCE: f64 = 0.25;
const MAX_DISTANCE: f64 = 2048.0;
const OPACITY_TOLERANCE: f64 = 0.002;
const CONTENTS_TOLERANCE: f64 = 0.0005;
const LINEAR: [f64; 2] = [1.0 / 3.0, 2.0 / 3.0];

#[derive(Clone, Copy)]
pub(crate) struct Timing<'t> {
    begin: f64,
    duration: f64,
    repeats: bool,
    scale: f64,
    cuts: &'t [u32],
}

impl<'t> Timing<'t> {
    pub(crate) fn of(track: &'t Track, scale: f32) -> Self {
        let elapsed = Instant::now().saturating_duration_since(track.start());
        Self {
            begin: CACurrentMediaTime() - elapsed.as_secs_f64(),
            duration: track.duration().as_secs_f64(),
            repeats: track.repeats(),
            scale: f64::from(scale),
            cuts: track.cuts(),
        }
    }

    pub(crate) fn tolerance(&self) -> f64 {
        TOLERANCE / self.scale
    }
}

// It goes to a value until a step, which is another one while it waits for a cut.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Segment {
    to: usize,
    value: usize,
    heights: [f64; 2],
}

impl Segment {
    fn straight(to: usize, value: usize) -> Self {
        Self {
            to,
            value,
            heights: LINEAR,
        }
    }
}

fn ease([first, second]: [f64; 2], time: f64) -> f64 {
    let left = 1.0 - time;
    3.0 * time * left * (left * first + time * second) + time * time * time
}

// Least squares over the control heights of a cubic Bezier curve whose time is linear.
fn fit_curve<P: AsRef<[f64]>>(path: &[P]) -> Option<[f64; 2]> {
    let place = |step: usize| path[step].as_ref();
    let (start, end) = (place(0), place(path.len() - 1));
    let mut inner_steps = 1..path.len() - 1;
    let time_at = |step: usize| step as f64 / (path.len() - 1) as f64;
    let axes = 0..start.len();
    let distance = |axis: usize| end[axis] - start[axis];
    let squared_length: f64 = axes.clone().map(|axis| distance(axis).powi(2)).sum();
    let mut heights = LINEAR;
    if squared_length > 0.0 {
        let mut diagonal = [1e-9; 2];
        let mut cross = 0.0;
        let mut target = [0.0; 2];
        for step in inner_steps.clone() {
            let time = time_at(step);
            let left = 1.0 - time;
            let weights = [3.0 * time * left * left, 3.0 * time * time * left];
            let there = place(step);
            let deviation = |axis: usize| there[axis] - start[axis] - distance(axis) * time;
            let ahead = axes.clone().map(|axis| distance(axis) * deviation(axis));
            let ahead: f64 = ahead.sum();
            for side in [0, 1] {
                diagonal[side] += weights[side] * weights[side];
                target[side] += weights[side] * ahead / squared_length;
            }
            cross += weights[0] * weights[1];
        }
        let determinant = diagonal[0] * diagonal[1] - cross * cross;
        heights[0] += (target[0] * diagonal[1] - target[1] * cross) / determinant;
        heights[1] += (target[1] * diagonal[0] - target[0] * cross) / determinant;
    }
    let is_close = inner_steps.all(|step| {
        let (eased, there) = (ease(heights, time_at(step)), place(step));
        let mut axes = axes.clone();
        axes.all(|axis| (start[axis] + distance(axis) * eased - there[axis]).abs() <= 1.0)
    });
    is_close.then_some(heights)
}

fn fit_segments<const N: usize>(
    path: &[[f64; N]],
    tolerance: [f64; N],
    cuts: &[u32],
) -> Vec<Segment> {
    let scaled = |place: &[f64; N]| std::array::from_fn(|at| place[at] / tolerance[at]);
    let path: Vec<[f64; N]> = path.iter().map(scaled).collect();
    fit_between(&path, cuts)
}

pub(crate) fn fit_between<P: AsRef<[f64]>>(path: &[P], cuts: &[u32]) -> Vec<Segment> {
    let (mut found, mut from, last) = (Vec::new(), 0, path.len() - 1);
    let cuts = cuts.iter().map(|cut| *cut as usize);
    for to in cuts.chain([last]) {
        fit_stretch(path, from..to, &mut found);
        if to < last {
            found.push(Segment::straight(to + 1, to));
            found.push(Segment::straight(to + 1, to + 1));
        }
        from = to + 1;
    }
    found
}

fn fit_stretch<P: AsRef<[f64]>>(path: &[P], steps: Range<usize>, found: &mut Vec<Segment>) {
    let (mut from, last) = (steps.start, steps.end);
    while from < last {
        let mut best = Segment::straight(from + 1, from + 1);
        let (mut stride, mut growing) = (1, true);
        while stride > 0 && best.to < last {
            let to = (best.to + stride).min(last);
            match fit_curve(&path[from..=to]) {
                Some(heights) => {
                    best = Segment {
                        to,
                        value: to,
                        heights,
                    };
                }
                None => growing = false,
            }
            stride = if growing { stride * 2 } else { stride / 2 };
        }
        found.push(best);
        from = best.to;
    }
}

fn play<T: Copy, const N: usize>(
    node: &CALayer,
    property: &str,
    values: &[T],
    numbers: impl Fn(T) -> [f64; N],
    tolerance: [f64; N],
    boxed: impl Fn(T) -> Retained<AnyObject>,
    timing: Timing,
) {
    remove(node, &[property]);
    if let Some(segments) = segments_along(values, numbers, tolerance, timing.cuts) {
        play_segments(node, property, values, &segments, boxed, timing);
    }
}

fn segments_along<T: Copy, const N: usize>(
    values: &[T],
    numbers: impl Fn(T) -> [f64; N],
    tolerance: [f64; N],
    cuts: &[u32],
) -> Option<Vec<Segment>> {
    let path: Vec<[f64; N]> = values.iter().map(|value| numbers(*value)).collect();
    let moves = path.windows(2).any(|pair| pair[0] != pair[1]);
    moves.then(|| fit_segments(&path, tolerance, cuts))
}

pub(crate) fn play_segments<T: Copy>(
    node: &CALayer,
    property: &str,
    values: &[T],
    segments: &[Segment],
    boxed: impl Fn(T) -> Retained<AnyObject>,
    timing: Timing,
) {
    let key = NSString::from_str(property);
    let mut boxes = vec![boxed(values[0])];
    let mut times = vec![NSNumber::new_f64(0.0)];
    let mut curves = Vec::with_capacity(segments.len());
    for &Segment { to, value, heights } in segments {
        let [first, second] = heights.map(|height| height as f32);
        let [third, thirds] = LINEAR.map(|part| part as f32);
        let curve = CAMediaTimingFunction::functionWithControlPoints(third, first, thirds, second);
        curves.push(curve);
        boxes.push(boxed(values[value]));
        times.push(NSNumber::new_f64(to as f64 / (values.len() - 1) as f64));
    }
    let animation = CAKeyframeAnimation::animationWithKeyPath(Some(&key));
    // SAFETY: the values are objects of the kind the animated property takes.
    unsafe { animation.setValues(Some(&NSArray::from_retained_slice(&boxes))) };
    animation.setKeyTimes(Some(&NSArray::from_retained_slice(&times)));
    animation.setTimingFunctions(Some(&NSArray::from_retained_slice(&curves)));
    animation.setBeginTime(timing.begin);
    animation.setDuration(timing.duration);
    if timing.repeats {
        animation.setRepeatCount(f32::INFINITY);
    }
    animation.setPreferredFrameRateRange(RATE);
    node.addAnimation_forKey(&animation, Some(&key));
}

fn to_value<T: 'static + Copy + Encode>(value: T) -> Retained<AnyObject> {
    Retained::into_super(Retained::into_super(NSValue::new(value)))
}

pub(crate) fn play_positions(node: &CALayer, points: &[CGPoint], timing: Timing) {
    let numbers = |CGPoint { x, y }| [x, y];
    let tolerance = [timing.tolerance(); 2];
    play(node, POSITION, points, numbers, tolerance, to_value, timing);
}

pub(crate) fn play_bounds(node: &CALayer, bounds: &[CGRect], timing: Timing) {
    let numbers = |CGRect { origin, size }| [origin.x, origin.y, size.width, size.height];
    let tolerance = [timing.tolerance(); 4];
    play(node, BOUNDS, bounds, numbers, tolerance, to_value, timing);
}

// Both animations turn at the same moments, so what is inside does not move.
pub(crate) fn play_windows(node: &CALayer, windows: &[CGRect], timing: Timing) {
    remove(node, &[POSITION, BOUNDS]);
    let numbers = |CGRect { origin, size }| [origin.x, origin.y, size.width, size.height];
    let tolerance = [timing.tolerance(); 4];
    if let Some(segments) = segments_along(windows, numbers, tolerance, timing.cuts) {
        let corners: Vec<CGPoint> = windows.iter().map(|window| window.origin).collect();
        play_segments(node, POSITION, &corners, &segments, to_value, timing);
        play_segments(node, BOUNDS, windows, &segments, to_value, timing);
    }
}

pub(crate) fn play_contents_rects(node: &CALayer, rects: &[CGRect], timing: Timing) {
    let numbers = |CGRect { origin, size }| [origin.x, origin.y, size.width, size.height];
    let tolerance = [CONTENTS_TOLERANCE; 4];
    play(
        node,
        CONTENTS_RECT,
        rects,
        numbers,
        tolerance,
        to_value,
        timing,
    );
}

pub(crate) fn play_transforms(node: &CALayer, transforms: &[CATransform3D], timing: Timing) {
    let numbers = |by: CATransform3D| [by.m11, by.m12, by.m21, by.m22, by.m41, by.m42];
    let (turn, shift) = (timing.tolerance() / MAX_DISTANCE, timing.tolerance());
    let tolerance = [turn, turn, turn, turn, shift, shift];
    play(
        node, TRANSFORM, transforms, numbers, tolerance, to_value, timing,
    );
}

fn to_number(value: f64) -> Retained<AnyObject> {
    let number: Retained<NSValue> = Retained::into_super(NSNumber::new_f64(value));
    Retained::into_super(Retained::into_super(number))
}

pub(crate) fn play_opacities(node: &CALayer, opacities: &[f32], timing: Timing) {
    let boxed = |opacity| to_number(f64::from(opacity));
    let numbers = |opacity| [f64::from(opacity)];
    let tolerance = [OPACITY_TOLERANCE];
    play(node, OPACITY, opacities, numbers, tolerance, boxed, timing);
}

pub(crate) fn play_radii(node: &CALayer, radii: &[f64], timing: Timing) {
    let tolerance = [timing.tolerance()];
    play(
        node,
        RADIUS,
        radii,
        |radius| [radius],
        tolerance,
        to_number,
        timing,
    );
}

pub(crate) fn play_widths(node: &CALayer, property: &str, widths: &[f32], timing: Timing) {
    let boxed = |width| to_number(f64::from(width));
    let numbers = |width| [f64::from(width)];
    let tolerance = [timing.tolerance()];
    play(node, property, widths, numbers, tolerance, boxed, timing);
}

pub(crate) fn play_colors(
    node: &CALayer,
    property: &str,
    colors: &[Rgba],
    boxed: impl Fn(Rgba) -> Retained<AnyObject>,
    timing: Timing,
) {
    let numbers = |color: Rgba| color.0.map(f64::from);
    play(node, property, colors, numbers, [1.0; 4], boxed, timing);
}

pub(crate) fn to_object<T: AsRef<CFType>>(value: &T) -> Retained<AnyObject> {
    let value: &AnyObject = value.as_ref().as_ref();
    value.retain()
}

pub(crate) fn play_shadows(
    node: &CALayer,
    sizes: &[Rect],
    path: impl Fn(Rect) -> CFRetained<CGPath>,
    timing: Timing,
) {
    play_paths(node, SHADOW, sizes, path, timing);
}

pub(crate) fn play_outlines(
    shape: &CAShapeLayer,
    sizes: &[Rect],
    path: impl Fn(Rect) -> CFRetained<CGPath>,
    timing: Timing,
) {
    play_paths(shape, PATH, sizes, path, timing);
}

fn play_paths(
    node: &CALayer,
    property: &str,
    sizes: &[Rect],
    path: impl Fn(Rect) -> CFRetained<CGPath>,
    timing: Timing,
) {
    let numbers = |size: Rect| [size.w, size.h].map(f64::from);
    let boxed = |size: Rect| {
        let path = path(size);
        let path: &CFType = &path;
        let path: &AnyObject = path.as_ref();
        path.retain()
    };
    let tolerance = [timing.tolerance(); 2];
    play(node, property, sizes, numbers, tolerance, boxed, timing);
}

pub(crate) fn stop(node: &CALayer) {
    stop_moves(node);
    stop_sizes(node);
}

pub(crate) fn stop_moves(node: &CALayer) {
    remove(node, &[POSITION, TRANSFORM, OPACITY]);
}

pub(crate) fn stop_sizes(node: &CALayer) {
    remove(node, &[BOUNDS, RADIUS, SHADOW, PATH, CONTENTS_RECT]);
}

pub(crate) fn remove(node: &CALayer, properties: &[&str]) {
    for property in properties {
        node.removeAnimationForKey(&NSString::from_str(property));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn farthest<const N: usize>(path: &[[f64; N]], segments: &[Segment]) -> f64 {
        let (mut from, mut most) = (0, 0.0_f64);
        for Segment { to, heights, .. } in segments {
            let (start, end) = (path[from], path[*to]);
            for (step, place) in path.iter().enumerate().take(to + 1).skip(from) {
                let done = ease(*heights, (step - from) as f64 / (to - from) as f64);
                for ((there, start), end) in place.iter().zip(start).zip(end) {
                    let eased = start + (end - start) * done;
                    most = most.max((eased - there).abs());
                }
            }
            from = *to;
        }
        assert_eq!(from, path.len() - 1, "to the end");
        most
    }

    fn spring(step: i32, distance: f64, pace: f64) -> f64 {
        let time = f64::from(step) / 120.0 * pace;
        distance * (1.0 - (-time).exp() * (1.0 + time))
    }

    #[test]
    fn a_spring_is_told_in_a_few_stretches() {
        let place = |step| [spring(step, 390.0, 18.0)];
        let path: Vec<[f64; 1]> = (0..=96).map(place).collect();

        let segments = fit_segments(&path, [0.1], &[]);

        assert!(segments.len() <= 9, "{segments:?}");
        let tolerance = farthest(&path, &segments);
        assert!(tolerance <= 0.1001, "{tolerance} points away");
    }

    #[test]
    fn two_springs_at_their_own_paces_stay_close_too() {
        let place = |step| [spring(step, 390.0, 18.0), spring(step, -200.0, 9.0)];
        let path: Vec<[f64; 2]> = (0..=120).map(place).collect();

        let segments = fit_segments(&path, [0.1; 2], &[]);

        let tolerance = farthest(&path, &segments);
        assert!(tolerance <= 0.1001, "{tolerance} points away");
    }

    #[test]
    fn a_straight_path_is_one_stretch_and_a_stop_ends_another() {
        let line: Vec<[f64; 2]> = (0..50).map(|x| [f64::from(x), 3.0]).collect();
        let whole = fit_segments(&line, [0.1; 2], &[]);
        assert_eq!(whole.len(), 1);
        assert!((whole[0].heights[0] - LINEAR[0]).abs() < 1e-6, "{whole:?}");

        let place = |step: i32| [f64::from(step.min(20)) * 10.0];
        let stops: Vec<[f64; 1]> = (0..50).map(place).collect();
        let segments = fit_segments(&stops, [0.1], &[]);
        assert!(farthest(&stops, &segments) <= 0.1001);
        assert!(segments.len() <= 5, "{segments:?}");
    }

    #[test]
    fn a_path_that_returns_to_where_it_started_is_not_lost() {
        let turn = |step: i32| f64::from(step) / 60.0 * std::f64::consts::PI;
        let path: Vec<[f64; 1]> = (0..=60).map(|step| [100.0 * turn(step).sin()]).collect();

        let segments = fit_segments(&path, [0.1], &[]);

        assert!(farthest(&path, &segments) <= 0.1001);
        assert!(segments.len() <= 6, "{segments:?}");
    }

    #[test]
    fn a_cut_is_a_stay_and_a_stretch_of_no_time() {
        let place = |step: i32| [f64::from(step) + if step > 9 { 300.0 } else { 0.0 }];
        let path: Vec<[f64; 1]> = (0..30).map(place).collect();
        let segments = fit_segments(&path, [0.1], &[9]);
        let told: Vec<_> = segments.iter().map(|own| (own.to, own.value)).collect();
        assert_eq!(told, [(9, 9), (10, 9), (10, 10), (29, 29)]);
    }
}
