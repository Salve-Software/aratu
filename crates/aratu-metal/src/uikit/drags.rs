//! Drags that start on a native view and move what is around it.

use std::cell::Cell;
use std::time::Instant;

use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyClass, AnyObject, AnyProtocol, NSObject, Sel};
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, class, define_class, extern_class, msg_send,
    sel,
};
use objc2_core_foundation::{CGFloat, CGPoint, CGRect, CGSize};
use objc2_foundation::{NSArray, NSSet};

use super::view::{AratuView, EdgeInsets};
use super::{VIEW, View, app_of};
use crate::clock::instant;
use crate::host::{Touch, TouchPhase, ask_host, with_host};

// The pans of UIKit begin at 10 points, and this one has to come first.
const DECISION_DISTANCE: f32 = 8.0;
// Where the app starts a drag. It would show a press if it heard of the touch before.
const DELIVERY_DISTANCE: f32 = 10.0;
const SMALLEST_ROOM: CGFloat = 0.5;

const BEGAN: isize = 1;
const CHANGED: isize = 2;
const ENDED: isize = 3;
const CANCELLED: isize = 4;
const FAILED: isize = 5;

extern_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "UIGestureRecognizer"]
    struct GestureRecognizer;
);

#[derive(Clone, Copy)]
struct Place {
    at: [f32; 2],
    time: Instant,
}

impl Place {
    fn of(touch: &AnyObject, view: &AratuView) -> Self {
        // SAFETY: a `UITouch`, which has both.
        let (point, time): (CGPoint, f64) = unsafe {
            (
                msg_send![touch, locationInView: view],
                msg_send![touch, timestamp],
            )
        };
        Self {
            at: [point.x, point.y].map(|at| at as f32),
            time: instant(time),
        }
    }

    fn travel_to(self, to: Self) -> [f32; 2] {
        [to.at[0] - self.at[0], to.at[1] - self.at[1]]
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Taker {
    Undecided,
    App { is_told: bool },
}

#[derive(Clone, Copy)]
struct Drag {
    touch: usize,
    start: Place,
    last: Place,
    taker: Taker,
}

impl Drag {
    fn distance(&self) -> f32 {
        let [across, down] = self.start.travel_to(self.last);
        across.abs().max(down.abs())
    }
}

define_class!(
    // SAFETY: `UIGestureRecognizer` may be subclassed, and `DragRecognizer` has no `Drop`.
    #[unsafe(super(GestureRecognizer, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "AratuDragRecognizer"]
    #[ivars = Cell<Option<Drag>>]
    struct DragRecognizer;

    impl DragRecognizer {
        #[unsafe(method_id(init))]
        fn init(this: Allocated<Self>) -> Option<Retained<Self>> {
            let this = this.set_ivars(Cell::new(None));
            let (target, action) = (Option::<&AnyObject>::None, Option::<Sel>::None);
            // SAFETY: this is the designated initializer of `UIGestureRecognizer`.
            unsafe { msg_send![super(this), initWithTarget: target, action: action] }
        }

        #[unsafe(method(touchesBegan:withEvent:))]
        fn touches_began(&self, touches: &NSSet<AnyObject>, _event: Option<&AnyObject>) {
            let Some(_turn) = app_of(self).begin_turn() else {
                return self.set_state(FAILED);
            };
            let Some(view) = VIEW.with_borrow(Clone::clone) else {
                return;
            };
            let only = touches.anyObject().filter(|_| touches.count() == 1);
            let on_native_view = only.filter(|touch| !is_on(touch, &view));
            match (self.ivars().get(), on_native_view) {
                (None, Some(touch)) => {
                    let start = Place::of(&touch, &view);
                    self.ivars().set(Some(Drag {
                        touch: address(&touch),
                        start,
                        last: start,
                        taker: Taker::Undecided,
                    }));
                }
                (Some(drag), _) if drag.taker != Taker::Undecided => {}
                _ => self.set_state(FAILED),
            }
        }

        #[unsafe(method(touchesMoved:withEvent:))]
        fn touches_moved(&self, touches: &NSSet<AnyObject>, _event: Option<&AnyObject>) {
            let Some(_turn) = app_of(self).begin_turn() else {
                return self.set_state(FAILED);
            };
            let Some((mut drag, touch, view)) = self.followed(touches) else {
                return;
            };
            drag.last = Place::of(&touch, &view);
            if drag.taker == Taker::Undecided && drag.distance() >= DECISION_DISTANCE {
                if !is_for_app(&drag, &view) {
                    self.set_state(FAILED);
                    return;
                }
                drag.taker = Taker::App { is_told: false };
                self.set_state(BEGAN);
            } else if drag.taker != Taker::Undecided {
                self.set_state(CHANGED);
            }
            self.ivars().set(Some(drag));
        }

        #[unsafe(method(touchesEnded:withEvent:))]
        fn touches_ended(&self, touches: &NSSet<AnyObject>, _event: Option<&AnyObject>) {
            self.finish(touches, ENDED);
        }

        #[unsafe(method(touchesCancelled:withEvent:))]
        fn touches_cancelled(&self, touches: &NSSet<AnyObject>, _event: Option<&AnyObject>) {
            self.finish(touches, CANCELLED);
        }

        #[unsafe(method(reset))]
        fn reset(&self) {
            self.ivars().set(None);
            // SAFETY: `UIGestureRecognizer` has `reset`, which takes nothing.
            unsafe { msg_send![super(self), reset] }
        }

        #[unsafe(method(dragged))]
        fn dragged(&self) {
            let Some(_turn) = app_of(self).begin_turn() else {
                return;
            };
            // SAFETY: `UIGestureRecognizer` has `state`, a `NSInteger`.
            let state: isize = unsafe { msg_send![self, state] };
            match state {
                BEGAN | CHANGED => self.tell_app(TouchPhase::Moved),
                ENDED => self.tell_app(TouchPhase::Ended),
                _ => self.tell_app(TouchPhase::Cancelled),
            }
        }
    }
);

impl DragRecognizer {
    fn set_state(&self, state: isize) {
        // SAFETY: subclasses of `UIGestureRecognizer` have `setState:`.
        unsafe { msg_send![self, setState: state] }
    }

    fn followed(
        &self,
        touches: &NSSet<AnyObject>,
    ) -> Option<(Drag, Retained<AnyObject>, Retained<AratuView>)> {
        let drag = self.ivars().get()?;
        let mut touches = touches.iter();
        let touch = touches.find(|touch| address(touch) == drag.touch)?;
        Some((drag, touch, VIEW.with_borrow(Clone::clone)?))
    }

    fn finish(&self, touches: &NSSet<AnyObject>, state: isize) {
        let Some(_turn) = app_of(self).begin_turn() else {
            return self.set_state(FAILED);
        };
        let Some((mut drag, touch, view)) = self.followed(touches) else {
            return;
        };
        drag.last = Place::of(&touch, &view);
        self.ivars().set(Some(drag));
        self.set_state(match drag.taker {
            Taker::Undecided => FAILED,
            Taker::App { .. } => state,
        });
    }

    fn tell_app(&self, phase: TouchPhase) {
        let (Some(drag), Some(view)) = (self.ivars().get(), VIEW.with_borrow(Clone::clone)) else {
            return;
        };
        let deliver = |phase: TouchPhase, place: Place| {
            let touch = Touch {
                phase,
                finger: Some(view.finger_number(drag.touch, phase)),
                at: place.at,
                time: place.time,
            };
            with_host(|host| host.touch(touch));
        };
        if drag.taker == (Taker::App { is_told: false }) {
            if drag.distance() < DELIVERY_DISTANCE || phase != TouchPhase::Moved {
                return;
            }
            let taker = Taker::App { is_told: true };
            self.ivars().set(Some(Drag { taker, ..drag }));
            deliver(TouchPhase::Began, drag.start);
        }
        deliver(phase, drag.last);
    }
}

fn address(object: &AnyObject) -> usize {
    std::ptr::from_ref(object).addr()
}

pub(super) fn is_on(touch: &AnyObject, view: &View) -> bool {
    // SAFETY: a `UITouch`, whose `view` is a `UIView` or nothing.
    let touched: Option<Retained<View>> = unsafe { msg_send![touch, view] };
    touched.as_deref() == Some(view)
}

fn is_for_app(drag: &Drag, view: &AratuView) -> bool {
    let travel = drag.start.travel_to(drag.last);
    let is_taken = || ask_host(|host| host.can_drag_around(drag.start.at, travel));
    !view.follows(drag.touch)
        && is_taken().unwrap_or(false)
        && !moves_native_view(view, drag.start.at, travel)
}

pub(super) fn native_views_at(
    around: &AratuView,
    at: CGPoint,
) -> impl Iterator<Item = Retained<View>> {
    let event = Option::<&AnyObject>::None;
    // SAFETY: `UIView` has it. The `view` of a touch on a web page is nothing, so it is of no use.
    let touched: Option<Retained<View>> =
        unsafe { msg_send![around, hitTest: at, withEvent: event] };
    let superview = |view: &Retained<View>| -> Option<Retained<View>> {
        // SAFETY: `UIView` has `superview`.
        unsafe { msg_send![&**view, superview] }
    };
    let views = std::iter::successors(touched, superview);
    views.take_while(|view| **view != **around)
}

fn is_a(view: &View, class: &AnyClass) -> bool {
    // SAFETY: every object has `isKindOfClass:`.
    unsafe { msg_send![view, isKindOfClass: class] }
}

pub(super) fn is_scroll_view(view: &View) -> bool {
    is_a(view, class!(UIScrollView))
}

fn moves_native_view(around: &AratuView, at: [f32; 2], travel: [f32; 2]) -> bool {
    let [x, y] = at.map(f64::from);
    let moves = native_views_at(around, CGPoint { x, y }).find_map(|view| {
        if is_a(&view, class!(UIControl)) {
            Some(false)
        } else if is_scroll_view(&view) {
            can_scroll(&view, travel).then_some(true)
        } else {
            has_own_pan(&view).then_some(true)
        }
    });
    moves.unwrap_or(false)
}

// A map has one. Those of a view with text only move the ends of a selection.
fn has_own_pan(view: &View) -> bool {
    let takes_text = AnyProtocol::get(c"UITextInput").is_some_and(|text_input| {
        // SAFETY: every object has `conformsToProtocol:`.
        unsafe { msg_send![view, conformsToProtocol: text_input] }
    });
    // SAFETY: `UIView` has `gestureRecognizers`.
    let recognizers: Option<Retained<NSArray<AnyObject>>> =
        unsafe { msg_send![view, gestureRecognizers] };
    let is_pan = |recognizer: Retained<AnyObject>| {
        // SAFETY: a `UIGestureRecognizer`, which has both.
        let (pans, is_enabled): (bool, bool) = unsafe {
            (
                msg_send![&*recognizer, isKindOfClass: class!(UIPanGestureRecognizer)],
                msg_send![&*recognizer, isEnabled],
            )
        };
        pans && is_enabled
    };
    !takes_text && recognizers.is_some_and(|recognizers| recognizers.iter().any(is_pan))
}

fn can_scroll(scroll_view: &View, travel: [f32; 2]) -> bool {
    // SAFETY: a `UIScrollView`, which has all of them.
    let (offset, content, bounds, insets, is_enabled): (CGPoint, CGSize, CGRect, EdgeInsets, bool) = unsafe {
        (
            msg_send![scroll_view, contentOffset],
            msg_send![scroll_view, contentSize],
            msg_send![scroll_view, bounds],
            msg_send![scroll_view, adjustedContentInset],
            msg_send![scroll_view, isScrollEnabled],
        )
    };
    let is_vertical = travel[1].abs() > travel[0].abs();
    let (by, before, after) = if is_vertical {
        let end = content.height + insets.bottom - bounds.size.height;
        (travel[1], offset.y + insets.top, end - offset.y)
    } else {
        let end = content.width + insets.right - bounds.size.width;
        (travel[0], offset.x + insets.left, end - offset.x)
    };
    let room = if by > 0.0 { before } else { after };
    is_enabled && room > SMALLEST_ROOM
}

pub(super) fn recognize_drags(view: &AratuView, main: MainThreadMarker) {
    // SAFETY: UIKit methods with these signatures. A target is not retained, and this one is
    // alive as long as the view has the recognizer.
    unsafe {
        let recognizer: Option<Retained<DragRecognizer>> =
            msg_send![DragRecognizer::alloc(main), init];
        let Some(recognizer) = recognizer else { return };
        let _: () = msg_send![&*recognizer, addTarget: &*recognizer, action: sel!(dragged)];
        let _: () = msg_send![&*recognizer, setDelaysTouchesEnded: false];
        let _: () = msg_send![view, addGestureRecognizer: &*recognizer];
    }
}
