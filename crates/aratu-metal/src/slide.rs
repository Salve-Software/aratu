//! Layers that change place along with something the platform moves, as the keyboard.

use std::cell::{Cell, RefCell};

use aratu_scene::Rect;
use objc2::Encode;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_core_foundation::{CGPoint, CGSize};
use objc2_foundation::{NSCopying, NSString, NSValue};
use objc2_quartz_core::{CABasicAnimation, CALayer};

/// The animation the platform moves by, how far up that goes, and which of all slides it is.
struct Slide {
    like: Retained<CABasicAnimation>,
    up: f64,
    number: u32,
}

thread_local! {
    static SLIDE: RefCell<Option<Slide>> = const { RefCell::new(None) };
    static SLIDES: Cell<u32> = const { Cell::new(0) };
}

/// Runs `change`: layers it puts elsewhere go there as `like` does, if they move its way, not past.
#[cfg_attr(
    not(target_os = "ios"),
    expect(dead_code, reason = "only the keyboard of iOS slides")
)]
pub(crate) fn along<R>(like: &CABasicAnimation, up: f64, change: impl FnOnce() -> R) -> R {
    let number = SLIDES.get().wrapping_add(1);
    SLIDES.set(number);
    SLIDE.set(Some(Slide {
        like: like.copy(),
        up,
        number,
    }));
    let done = change();
    SLIDE.set(None);
    done
}

fn with_slide(act: impl FnOnce(&Slide)) {
    SLIDE.with_borrow(|slide| slide.as_ref().map(act));
}

/// Has a layer that was just put elsewhere go there from where it was, if something slides.
pub(crate) fn moved(layer: &CALayer, before: Rect, now: Rect) {
    with_slide(|slide| {
        let [rises, shrinks] = way(slide.up, before, now);
        slide.lift(layer, rises);
        slide.stretch(layer, shrinks);
    });
}

/// As `moved`, for what is placed from the corner of a clip, which goes back as that goes on.
pub(crate) fn shifted(layer: &CALayer, before: [f32; 2], now: [f32; 2]) {
    with_slide(|slide| slide.lift(layer, way_back(slide.up, before, now)));
}

/// How far a clip goes up, for what appears in it on the way.
pub(crate) fn risen(before: Rect, now: Rect) -> f32 {
    let mut risen = 0.0;
    with_slide(|slide| risen = way(slide.up, before, now)[0]);
    risen
}

/// Has a layer that just appeared in a clip that goes up go with it.
pub(crate) fn appeared(layer: &CALayer, risen: f32) {
    with_slide(|slide| slide.lift(layer, risen));
}

/// Whether a way is some of `up`: another row that took a node goes elsewhere.
fn is_part(by: f32, up: f64) -> bool {
    let part = f64::from(by) / up;
    part > 0.0 && part < 1.01
}

/// How far up a box goes along, and how much shorter it gets.
fn way(up: f64, before: Rect, now: Rect) -> [f32; 2] {
    let ways = [before.y - now.y, before.h - now.h];
    match before.x == now.x && before.w == now.w && before.w > 0.0 {
        true => ways.map(|by| if is_part(by, up) { by } else { 0.0 }),
        false => [0.0, 0.0],
    }
}

fn way_back(up: f64, before: [f32; 2], now: [f32; 2]) -> f32 {
    let by = before[1] - now[1];
    let goes = before[0] == now[0] && (is_part(by, up) || is_part(-by, up));
    if goes { by } else { 0.0 }
}

impl Slide {
    fn lift(&self, layer: &CALayer, by: f32) {
        let point = |y| CGPoint { x: 0.0, y };
        self.add(layer, "position", by, point);
    }

    fn stretch(&self, layer: &CALayer, by: f32) {
        let size = |height| CGSize { width: 0.0, height };
        self.add(layer, "bounds.size", by, size);
    }

    /// Adds what is left of a way to where the layer is, on top of what already moves it.
    fn add<T: 'static + Copy + Encode>(
        &self,
        layer: &CALayer,
        property: &str,
        by: f32,
        value: impl Fn(f64) -> T,
    ) {
        if by == 0.0 {
            return;
        }
        let boxed = |by: f64| -> Retained<AnyObject> {
            Retained::into_super(Retained::into_super(NSValue::new(value(by))))
        };
        let animation = self.like.copy();
        // SAFETY: the delegate belongs to the animation this one is a copy of, and the values are
        // of the type of the property.
        unsafe {
            animation.setDelegate(None);
            animation.setFromValue(Some(&boxed(f64::from(by))));
            animation.setToValue(Some(&boxed(0.0)));
        }
        animation.setKeyPath(Some(&NSString::from_str(property)));
        animation.setAdditive(true);
        let key = NSString::from_str(&format!("{property} {}", self.number));
        layer.addAnimation_forKey(&animation, Some(&key));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_layer_goes_along_when_it_moves_as_the_platform_does() {
        let at = |y, h| Rect::new(10.0, y, 100.0, h);
        let up = |before, now| way(300.0, before, now);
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

        let down = way(-300.0, at(400.0, 40.0), at(700.0, 40.0));
        assert_eq!(down, [-300.0, 0.0], "with a keyboard that goes away");
    }

    #[test]
    fn what_is_in_a_clip_goes_back_as_the_clip_goes_on() {
        let back = |before, now| way_back(300.0, before, now);
        assert_eq!(back([0.0, -700.0], [0.0, -400.0]), -300.0);
        assert_eq!(back([0.0, -400.0], [0.0, -500.0]), 100.0, "to the caret");
        assert_eq!(back([0.0, -700.0], [0.0, 0.0]), 0.0, "past it");
        assert_eq!(back([0.0, -700.0], [9.0, -400.0]), 0.0);
    }
}
