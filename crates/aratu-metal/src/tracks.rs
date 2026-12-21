//! Tracks of scene layers as animations the compositor runs by itself, whatever the app does.

use std::time::Instant;

use aratu_scene::Track;
use objc2::Encode;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_core_foundation::{CGPoint, CGRect};
use objc2_foundation::{NSArray, NSNumber, NSString, NSValue};
use objc2_quartz_core::{
    CACurrentMediaTime, CAFrameRateRange, CAKeyframeAnimation, CALayer, CAMediaTiming,
    CATransform3D,
};

const POSITION: &str = "position";
const BOUNDS: &str = "bounds";
const TRANSFORM: &str = "transform";
const OPACITY: &str = "opacity";
/// The display rates a track asks for: the highest there is, on displays that vary theirs.
const RATE: CAFrameRateRange = CAFrameRateRange {
    minimum: 60.0,
    maximum: 120.0,
    preferred: 120.0,
};

/// When a track starts and how long it takes, in the compositor's seconds.
#[derive(Clone, Copy)]
pub(crate) struct Timing {
    begin: f64,
    duration: f64,
}

impl Timing {
    pub(crate) fn of(track: &Track) -> Self {
        let gone = Instant::now().saturating_duration_since(track.start());
        let duration = track.end().saturating_duration_since(track.start());
        Self {
            begin: CACurrentMediaTime() - gone.as_secs_f64(),
            duration: duration.as_secs_f64(),
        }
    }
}

/// Takes a property of a node through `values`, evenly in time, if they differ at all.
fn play<T: Copy + PartialEq>(
    node: &CALayer,
    property: &str,
    values: &[T],
    boxed: impl Fn(T) -> Retained<AnyObject>,
    timing: Timing,
) {
    let key = NSString::from_str(property);
    node.removeAnimationForKey(&key);
    if values.windows(2).all(|pair| pair[0] == pair[1]) {
        return;
    }
    let values: Vec<Retained<AnyObject>> = values.iter().map(|value| boxed(*value)).collect();
    let animation = CAKeyframeAnimation::animationWithKeyPath(Some(&key));
    // SAFETY: the values are objects of the kind the animated property takes.
    unsafe { animation.setValues(Some(&NSArray::from_retained_slice(&values))) };
    animation.setBeginTime(timing.begin);
    animation.setDuration(timing.duration);
    animation.setPreferredFrameRateRange(RATE);
    node.addAnimation_forKey(&animation, Some(&key));
}

fn boxed<T: 'static + Copy + Encode>(value: T) -> Retained<AnyObject> {
    Retained::into_super(Retained::into_super(NSValue::new(value)))
}

pub(crate) fn play_positions(node: &CALayer, points: &[CGPoint], timing: Timing) {
    play(node, POSITION, points, boxed, timing);
}

pub(crate) fn play_bounds(node: &CALayer, bounds: &[CGRect], timing: Timing) {
    play(node, BOUNDS, bounds, boxed, timing);
}

pub(crate) fn play_transforms(node: &CALayer, transforms: &[CATransform3D], timing: Timing) {
    play(node, TRANSFORM, transforms, boxed, timing);
}

pub(crate) fn play_opacities(node: &CALayer, opacities: &[f32], timing: Timing) {
    let boxed = |opacity| -> Retained<AnyObject> {
        let number: Retained<NSValue> = Retained::into_super(NSNumber::new_f32(opacity));
        Retained::into_super(Retained::into_super(number))
    };
    play(node, OPACITY, opacities, boxed, timing);
}

/// Leaves a node where its own properties put it.
pub(crate) fn stop(node: &CALayer) {
    for property in [POSITION, BOUNDS, TRANSFORM, OPACITY] {
        node.removeAnimationForKey(&NSString::from_str(property));
    }
}
