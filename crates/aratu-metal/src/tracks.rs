//! Tracks of scene layers as animations the compositor runs by itself, whatever the app does.

use std::time::Instant;

use aratu_scene::{Rect, Track};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{Encode, Message};
use objc2_core_foundation::{CFRetained, CFType, CGPoint, CGRect};
use objc2_core_graphics::CGPath;
use objc2_foundation::{NSArray, NSNumber, NSString, NSValue};
use objc2_quartz_core::{
    CACurrentMediaTime, CAFrameRateRange, CAKeyframeAnimation, CALayer, CAMediaTiming,
    CAMediaTimingFunction, CATransform3D,
};

const POSITION: &str = "position";
const BOUNDS: &str = "bounds";
const TRANSFORM: &str = "transform";
const OPACITY: &str = "opacity";
const RADIUS: &str = "cornerRadius";
const SHADOW: &str = "shadowPath";
/// The display rates a track asks for: the highest there is, on displays that vary theirs.
const RATE: CAFrameRateRange = CAFrameRateRange {
    minimum: 60.0,
    maximum: 120.0,
    preferred: 120.0,
};
/// How far from its track a node may be drawn, in pixels.
const STRAY: f64 = 0.25;
/// Points from the corner of a layer to the farthest thing its transform moves.
const REACH: f64 = 2048.0;
const OPACITY_STRAY: f64 = 0.002;
/// The heights of a curve that is a straight line.
const LINE: [f64; 2] = [1.0 / 3.0, 2.0 / 3.0];

/// When a track starts, how long it takes in the compositor's seconds, and pixels in a point.
#[derive(Clone, Copy)]
pub(crate) struct Timing {
    begin: f64,
    duration: f64,
    scale: f64,
}

impl Timing {
    pub(crate) fn of(track: &Track, scale: f32) -> Self {
        let gone = Instant::now().saturating_duration_since(track.start());
        let duration = track.end().saturating_duration_since(track.start());
        Self {
            begin: CACurrentMediaTime() - gone.as_secs_f64(),
            duration: duration.as_secs_f64(),
            scale: f64::from(scale),
        }
    }

    fn stray(&self) -> f64 {
        STRAY / self.scale
    }
}

/// Part of a path, up to a step, as a cubic in time: its heights one and two thirds of the way.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Stretch {
    to: usize,
    heights: [f64; 2],
}

/// How far along a stretch is, from 0 to 1, when a part of its time is gone.
fn progress([first, second]: [f64; 2], gone: f64) -> f64 {
    let left = 1.0 - gone;
    3.0 * gone * left * (left * first + gone * second) + gone * gone * gone
}

/// The curve closest to a path by least squares, if no number of it is over 1 away.
fn curve<const N: usize>(path: &[[f64; N]]) -> Option<[f64; 2]> {
    let (start, end) = (path[0], path[path.len() - 1]);
    let gone = |step: usize| step as f64 / (path.len() - 1) as f64;
    let inside = 1..path.len() - 1;
    let way: [f64; N] = std::array::from_fn(|at| end[at] - start[at]);
    let whole: f64 = way.iter().map(|way| way * way).sum();
    let mut heights = LINE;
    if whole > 0.0 {
        let (mut squares, mut both, mut toward) = ([1e-9; 2], 0.0, [0.0; 2]);
        for step in inside.clone() {
            let (gone, left) = (gone(step), 1.0 - gone(step));
            let pulls = [3.0 * gone * left * left, 3.0 * gone * gone * left];
            let off_line = |at: usize| path[step][at] - start[at] - way[at] * gone;
            let ahead: f64 = (0..N).map(|at| way[at] * off_line(at)).sum();
            for side in [0, 1] {
                squares[side] += pulls[side] * pulls[side];
                toward[side] += pulls[side] * ahead / whole;
            }
            both += pulls[0] * pulls[1];
        }
        let apart = squares[0] * squares[1] - both * both;
        heights[0] += (toward[0] * squares[1] - toward[1] * both) / apart;
        heights[1] += (toward[1] * squares[0] - toward[0] * both) / apart;
    }
    let mut steps = inside;
    let close = steps.all(|step| {
        let done = progress(heights, gone(step));
        (0..N).all(|at| (start[at] + way[at] * done - path[step][at]).abs() <= 1.0)
    });
    close.then_some(heights)
}

/// Few stretches that pass by every step of a path, each number of it at most `stray` away.
fn stretches<const N: usize>(path: &[[f64; N]], stray: [f64; N]) -> Vec<Stretch> {
    let scaled = |place: &[f64; N]| std::array::from_fn(|at| place[at] / stray[at]);
    let path: Vec<[f64; N]> = path.iter().map(scaled).collect();
    let last = path.len() - 1;
    let mut found = Vec::new();
    let mut from = 0;
    while from < last {
        let mut best = Stretch {
            to: from + 1,
            heights: LINE,
        };
        let (mut stride, mut growing) = (1, true);
        while stride > 0 && best.to < last {
            let to = (best.to + stride).min(last);
            match curve(&path[from..=to]) {
                Some(heights) => best = Stretch { to, heights },
                None => growing = false,
            }
            stride = if growing { stride * 2 } else { stride / 2 };
        }
        found.push(best);
        from = best.to;
    }
    found
}

/// Takes a property of a node through values evenly apart in time, if they differ at all.
fn play<T: Copy, const N: usize>(
    node: &CALayer,
    property: &str,
    values: &[T],
    numbers: impl Fn(T) -> [f64; N],
    stray: [f64; N],
    boxed: impl Fn(T) -> Retained<AnyObject>,
    timing: Timing,
) {
    let key = NSString::from_str(property);
    node.removeAnimationForKey(&key);
    let path: Vec<[f64; N]> = values.iter().map(|value| numbers(*value)).collect();
    if path.windows(2).all(|pair| pair[0] == pair[1]) {
        return;
    }
    let stretches = stretches(&path, stray);
    let mut boxes = vec![boxed(values[0])];
    let mut times = vec![NSNumber::new_f64(0.0)];
    let mut curves = Vec::with_capacity(stretches.len());
    for Stretch { to, heights } in stretches {
        let [first, second] = heights.map(|height| height as f32);
        let [third, thirds] = LINE.map(|part| part as f32);
        let curve = CAMediaTimingFunction::functionWithControlPoints(third, first, thirds, second);
        curves.push(curve);
        boxes.push(boxed(values[to]));
        times.push(NSNumber::new_f64(to as f64 / (values.len() - 1) as f64));
    }
    let animation = CAKeyframeAnimation::animationWithKeyPath(Some(&key));
    // SAFETY: the values are objects of the kind the animated property takes.
    unsafe { animation.setValues(Some(&NSArray::from_retained_slice(&boxes))) };
    animation.setKeyTimes(Some(&NSArray::from_retained_slice(&times)));
    animation.setTimingFunctions(Some(&NSArray::from_retained_slice(&curves)));
    animation.setBeginTime(timing.begin);
    animation.setDuration(timing.duration);
    animation.setPreferredFrameRateRange(RATE);
    node.addAnimation_forKey(&animation, Some(&key));
}

fn boxed<T: 'static + Copy + Encode>(value: T) -> Retained<AnyObject> {
    Retained::into_super(Retained::into_super(NSValue::new(value)))
}

pub(crate) fn play_positions(node: &CALayer, points: &[CGPoint], timing: Timing) {
    let numbers = |CGPoint { x, y }| [x, y];
    let stray = [timing.stray(); 2];
    play(node, POSITION, points, numbers, stray, boxed, timing);
}

pub(crate) fn play_bounds(node: &CALayer, bounds: &[CGRect], timing: Timing) {
    let numbers = |CGRect { origin, size }| [origin.x, origin.y, size.width, size.height];
    let stray = [timing.stray(); 4];
    play(node, BOUNDS, bounds, numbers, stray, boxed, timing);
}

pub(crate) fn play_transforms(node: &CALayer, transforms: &[CATransform3D], timing: Timing) {
    let numbers = |by: CATransform3D| [by.m11, by.m12, by.m21, by.m22, by.m41, by.m42];
    let (turn, shift) = (timing.stray() / REACH, timing.stray());
    let stray = [turn, turn, turn, turn, shift, shift];
    play(node, TRANSFORM, transforms, numbers, stray, boxed, timing);
}

fn number(value: f64) -> Retained<AnyObject> {
    let number: Retained<NSValue> = Retained::into_super(NSNumber::new_f64(value));
    Retained::into_super(Retained::into_super(number))
}

pub(crate) fn play_opacities(node: &CALayer, opacities: &[f32], timing: Timing) {
    let boxed = |opacity| number(f64::from(opacity));
    let numbers = |opacity| [f64::from(opacity)];
    let stray = [OPACITY_STRAY];
    play(node, OPACITY, opacities, numbers, stray, boxed, timing);
}

pub(crate) fn play_radii(node: &CALayer, radii: &[f64], timing: Timing) {
    let stray = [timing.stray()];
    play(
        node,
        RADIUS,
        radii,
        |radius| [radius],
        stray,
        number,
        timing,
    );
}

/// Has a shadow follow the edge of a box of some sizes, which `path` tells for each.
pub(crate) fn play_shadows(
    node: &CALayer,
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
    let stray = [timing.stray(); 2];
    play(node, SHADOW, sizes, numbers, stray, boxed, timing);
}

/// Leaves a node where its own properties put it.
pub(crate) fn stop(node: &CALayer) {
    for property in [POSITION, BOUNDS, TRANSFORM, OPACITY, RADIUS, SHADOW] {
        node.removeAnimationForKey(&NSString::from_str(property));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How far from a path its stretches pass at most.
    fn farthest<const N: usize>(path: &[[f64; N]], stretches: &[Stretch]) -> f64 {
        let (mut from, mut most) = (0, 0.0_f64);
        for Stretch { to, heights } in stretches {
            let (start, end) = (path[from], path[*to]);
            for (step, place) in path.iter().enumerate().take(to + 1).skip(from) {
                let done = progress(*heights, (step - from) as f64 / (to - from) as f64);
                for ((there, start), end) in place.iter().zip(start).zip(end) {
                    let told = start + (end - start) * done;
                    most = most.max((told - there).abs());
                }
            }
            from = *to;
        }
        assert_eq!(from, path.len() - 1, "to the end");
        most
    }

    fn spring(step: i32, way: f64, pace: f64) -> f64 {
        let time = f64::from(step) / 120.0 * pace;
        way * (1.0 - (-time).exp() * (1.0 + time))
    }

    #[test]
    fn a_spring_is_told_in_a_few_stretches() {
        let place = |step| [spring(step, 390.0, 18.0)];
        let path: Vec<[f64; 1]> = (0..=96).map(place).collect();

        let stretches = stretches(&path, [0.1]);

        assert!(stretches.len() <= 9, "{stretches:?}");
        let stray = farthest(&path, &stretches);
        assert!(stray <= 0.1001, "{stray} points away");
    }

    #[test]
    fn two_springs_at_their_own_paces_stay_close_too() {
        let place = |step| [spring(step, 390.0, 18.0), spring(step, -200.0, 9.0)];
        let path: Vec<[f64; 2]> = (0..=120).map(place).collect();

        let stretches = stretches(&path, [0.1; 2]);

        let stray = farthest(&path, &stretches);
        assert!(stray <= 0.1001, "{stray} points away");
    }

    #[test]
    fn a_straight_path_is_one_stretch_and_a_stop_ends_another() {
        let line: Vec<[f64; 2]> = (0..50).map(|x| [f64::from(x), 3.0]).collect();
        let whole = stretches(&line, [0.1; 2]);
        assert_eq!(whole.len(), 1);
        assert!((whole[0].heights[0] - LINE[0]).abs() < 1e-6, "{whole:?}");

        let place = |step: i32| [f64::from(step.min(20)) * 10.0];
        let stops: Vec<[f64; 1]> = (0..50).map(place).collect();
        let stretches = stretches(&stops, [0.1]);
        assert!(farthest(&stops, &stretches) <= 0.1001);
        assert!(stretches.len() <= 5, "{stretches:?}");
    }

    #[test]
    fn a_path_that_returns_to_where_it_started_is_not_lost() {
        let turn = |step: i32| f64::from(step) / 60.0 * std::f64::consts::PI;
        let path: Vec<[f64; 1]> = (0..=60).map(|step| [100.0 * turn(step).sin()]).collect();

        let stretches = stretches(&path, [0.1]);

        assert!(farthest(&path, &stretches) <= 0.1001);
        assert!(stretches.len() <= 6, "{stretches:?}");
    }
}
