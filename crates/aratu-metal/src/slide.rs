//! Animates layers along with a UIKit animation, such as the keyboard's.

use std::cell::{Cell, RefCell};

use aratu_scene::Rect;
use objc2::Encode;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_core_foundation::{CGPoint, CGSize};
use objc2_foundation::{NSCopying, NSString, NSValue};
use objc2_quartz_core::{CABasicAnimation, CALayer};

struct Slide {
    template: Retained<CABasicAnimation>,
    distance: f64,
    number: u32,
}

thread_local! {
    static SLIDE: RefCell<Option<Slide>> = const { RefCell::new(None) };
    static SLIDES: Cell<u32> = const { Cell::new(0) };
}

#[cfg_attr(
    not(target_os = "ios"),
    expect(dead_code, reason = "only the keyboard of iOS slides")
)]
pub(crate) fn animate_along<R>(
    template: &CABasicAnimation,
    distance: f64,
    change: impl FnOnce() -> R,
) -> R {
    let number = SLIDES.get().wrapping_add(1);
    SLIDES.set(number);
    SLIDE.set(Some(Slide {
        template: template.copy(),
        distance,
        number,
    }));
    let done = change();
    SLIDE.set(None);
    done
}

fn with_slide(act: impl FnOnce(&Slide)) {
    SLIDE.with_borrow(|slide| slide.as_ref().map(act));
}

pub(crate) fn rect_changed(layer: &CALayer, before: Rect, now: Rect) {
    with_slide(|slide| {
        let [lift, shrink] = lift_and_shrink(slide.distance, before, now);
        slide.animate_y(layer, lift);
        slide.animate_height(layer, shrink);
    });
}

// Added to what the change of a rectangle animates, for a layer may be both.
pub(crate) fn position_changed(layer: &CALayer, before: [f32; 2], now: [f32; 2]) {
    with_slide(|slide| {
        let by = counter_shift(slide.distance, before, now);
        slide.animate(layer, "position", "shift", by, |y| CGPoint { x: 0.0, y });
    });
}

pub(crate) fn lift_between(before: Rect, now: Rect) -> f32 {
    let mut lift = 0.0;
    with_slide(|slide| lift = lift_and_shrink(slide.distance, before, now)[0]);
    lift
}

pub(crate) fn node_appeared(layer: &CALayer, lift: f32) {
    with_slide(|slide| slide.animate_y(layer, lift));
}

fn is_within(by: f32, distance: f64) -> bool {
    let part = f64::from(by) / distance;
    part > 0.0 && part < 1.01
}

fn lift_and_shrink(distance: f64, before: Rect, now: Rect) -> [f32; 2] {
    let changes = [before.y - now.y, before.h - now.h];
    if before.x == now.x && before.w == now.w && before.w > 0.0 {
        changes.map(|by| if is_within(by, distance) { by } else { 0.0 })
    } else {
        [0.0, 0.0]
    }
}

fn counter_shift(distance: f64, before: [f32; 2], now: [f32; 2]) -> f32 {
    let by = before[1] - now[1];
    let follows = before[0] == now[0] && (is_within(by, distance) || is_within(-by, distance));
    if follows { by } else { 0.0 }
}

impl Slide {
    fn animate_y(&self, layer: &CALayer, by: f32) {
        let point = |y| CGPoint { x: 0.0, y };
        self.animate(layer, "position", "position", by, point);
    }

    fn animate_height(&self, layer: &CALayer, by: f32) {
        let size = |height| CGSize { width: 0.0, height };
        self.animate(layer, "bounds.size", "bounds.size", by, size);
    }

    fn animate<T: 'static + Copy + Encode>(
        &self,
        layer: &CALayer,
        property: &str,
        name: &str,
        by: f32,
        value: impl Fn(f64) -> T,
    ) {
        if by == 0.0 {
            return;
        }
        let boxed = |by: f64| -> Retained<AnyObject> {
            Retained::into_super(Retained::into_super(NSValue::new(value(by))))
        };
        let animation = self.template.copy();
        // SAFETY: the values are of the type of the property, and no delegate is shared.
        unsafe {
            animation.setDelegate(None);
            animation.setFromValue(Some(&boxed(f64::from(by))));
            animation.setToValue(Some(&boxed(0.0)));
        }
        animation.setKeyPath(Some(&NSString::from_str(property)));
        animation.setAdditive(true);
        let key = NSString::from_str(&format!("{name} {}", self.number));
        layer.addAnimation_forKey(&animation, Some(&key));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_layer_goes_along_when_it_moves_as_the_platform_does() {
        let at = |y, h| Rect::new(10.0, y, 100.0, h);
        let up = |before, now| lift_and_shrink(300.0, before, now);
        assert_eq!(up(at(700.0, 40.0), at(400.0, 40.0)), [300.0, 0.0]);
        assert_eq!(up(at(700.0, 40.0), at(600.0, 40.0)), [100.0, 0.0]);
        assert_eq!(up(at(0.0, 800.0), at(0.0, 500.0)), [0.0, 300.0], "cut");
        assert_eq!(up(at(700.0, 40.0), at(600.0, 20.0)), [100.0, 20.0]);
        assert_eq!(up(at(400.0, 40.0), at(700.0, 40.0)), [0.0, 0.0], "down");
        assert_eq!(up(at(700.0, 40.0), at(100.0, 40.0)), [0.0, 0.0], "past it");
        let aside = Rect::new(20.0, 400.0, 100.0, 40.0);
        let another_row = "another row in its place";
        assert_eq!(up(at(700.0, 40.0), aside), [0.0, 0.0], "{another_row}");
        assert_eq!(up(Rect::default(), Rect::default()), [0.0, 0.0]);

        let down = lift_and_shrink(-300.0, at(400.0, 40.0), at(700.0, 40.0));
        assert_eq!(down, [-300.0, 0.0], "with a keyboard that goes away");
    }

    #[test]
    fn what_is_in_a_clip_goes_back_as_the_clip_goes_on() {
        let back = |before, now| counter_shift(300.0, before, now);
        assert_eq!(back([0.0, -700.0], [0.0, -400.0]), -300.0);
        assert_eq!(back([0.0, -400.0], [0.0, -500.0]), 100.0, "to the caret");
        assert_eq!(back([0.0, -700.0], [0.0, 0.0]), 0.0, "past it");
        assert_eq!(back([0.0, -700.0], [9.0, -400.0]), 0.0);
    }
}
