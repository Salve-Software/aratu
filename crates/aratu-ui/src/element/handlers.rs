//! Gesture handlers.

use aratu_reactive::{Ignorable, Signal};

use super::Element;
use super::props::{IntoProp, Prop, copied};
use crate::element_ref::ElementRef;
use crate::host::gestures::handlers::{
    NamedAction, PositionedTapHandler, PressHandler, StepHandler, TapHandler,
};
use crate::host::gestures::inner_drags::{InnerDrag, InnerDragHandler};
use crate::host::gestures::listeners::TouchListener;
use crate::host::gestures::pans::{Pan, PanAxis, PanHandler, PanSpec};
use crate::host::gestures::targets::TapPosition;
use crate::host::gestures::touched::HitTest;
use crate::host::gestures::touches::{Touch, TouchHandler};
use crate::host::pinches::{Pinch, PinchHandler};

#[derive(Default)]
pub(crate) struct Handlers {
    pub(crate) tap: Option<PositionedTapHandler>,
    pub(crate) press: Option<PressHandler>,
    pub(crate) press_look: Option<PressHandler>,
    pub(crate) press_outside: Option<TapHandler>,
    pub(crate) long_press: Option<PositionedTapHandler>,
    pub(crate) double_tap: Option<PositionedTapHandler>,
    pub(crate) pan: Option<PanSpec>,
    pub(crate) held_pan: Option<PanHandler>,
    pub(crate) inner_drag: Option<InnerDragHandler>,
    pub(crate) pinch: Option<PinchHandler>,
    pub(crate) touch: Option<TouchHandler>,
    pub(crate) listener: Option<TouchListener>,
    pub(crate) step: Option<StepHandler>,
    pub(crate) named_actions: Vec<NamedAction>,
    pub(crate) hit_test: Option<Prop<HitTest>>,
    pub(crate) references: Vec<ElementRef>,
    pub(crate) measured: Vec<Signal<[f32; 2]>>,
    pub(crate) contains_drags: bool,
    pub(crate) is_mirrored: Option<bool>,
}

impl Handlers {
    pub(crate) fn copied(&self) -> Result<Self, &'static str> {
        let is_acted_on = self.step.is_some() || !self.named_actions.is_empty();
        let is_known_by_others = !self.references.is_empty() || !self.measured.is_empty();
        let shares_drags = self.inner_drag.is_some() || self.contains_drags;
        if self.need_hit_area() || is_acted_on || is_known_by_others || shares_drags {
            return Err("what hears gestures");
        }
        Ok(Self {
            hit_test: copied(self.hit_test.as_ref())?,
            is_mirrored: self.is_mirrored,
            ..Self::default()
        })
    }

    pub(crate) fn take_press(&mut self) -> Option<PressHandler> {
        let (mut look, mut heard) = match (self.press_look.take(), self.press.take()) {
            (Some(look), Some(heard)) => (look, heard),
            (look, heard) => return look.or(heard),
        };
        Some(Box::new(move |is_down| {
            look(is_down);
            heard(is_down);
        }))
    }

    pub(crate) fn need_hit_area(&self) -> bool {
        self.tap.is_some()
            || self.press.is_some()
            || self.press_look.is_some()
            || self.press_outside.is_some()
            || self.long_press.is_some()
            || self.double_tap.is_some()
            || self.pan.is_some()
            || self.held_pan.is_some()
            || self.pinch.is_some()
            || self.touch.is_some()
            || self.listener.is_some()
    }
}

impl Element {
    /// Sets what a finger finds in the element and in all that is inside: each box, which is the
    /// default, only those that hear of fingers, as in the views of Android, or none.
    pub fn hit_test<Kind>(mut self, finds: impl IntoProp<HitTest, Kind>) -> Self {
        self.handlers.get_or_insert_default().hit_test = Some(finds.into_prop().0);
        self
    }

    /// Tells a signal the size that the layout gives the element, in points.
    pub fn measure(mut self, size: Signal<[f32; 2]>) -> Self {
        self.handlers.get_or_insert_default().measured.push(size);
        self
    }

    /// Called for each finger that goes down on the element, at once, and with each of its moves. The
    /// finger is the element's: it scrolls nothing. What is inside and takes gestures keeps its own.
    pub fn on_touch<R: Ignorable>(mut self, mut handler: impl FnMut(Touch) -> R + 'static) -> Self {
        let handler = move |touch| {
            handler(touch);
        };
        self.handlers.get_or_insert_default().touch = Some(Box::new(handler));
        self
    }

    /// Called for each finger in the element, as it goes down and moves, before it scrolls or taps.
    /// `true` takes the finger for the element, except one that stopped a list: it is the list's.
    pub fn on_touch_within(mut self, handler: impl FnMut(Touch) -> bool + 'static) -> Self {
        self.handlers.get_or_insert_default().listener = Some(Box::new(handler));
        self
    }

    pub fn on_tap<R: Ignorable>(self, mut handler: impl FnMut() -> R + 'static) -> Self {
        self.on_tap_at(move |_| handler())
    }

    /// Like `on_tap`, and tells where the tap was. One of a screen reader is at the center.
    pub fn on_tap_at<R: Ignorable>(
        mut self,
        mut handler: impl FnMut(TapPosition) -> R + 'static,
    ) -> Self {
        let handler = move |position| {
            handler(position);
        };
        self.handlers.get_or_insert_default().tap = Some(Box::new(handler));
        self
    }

    /// Called on the second of two quick taps, and on the fourth. `on_tap` is called for each.
    pub fn on_double_tap<R: Ignorable>(
        mut self,
        mut handler: impl FnMut(TapPosition) -> R + 'static,
    ) -> Self {
        let handler = move |position| {
            handler(position);
        };
        self.handlers.get_or_insert_default().double_tap = Some(Box::new(handler));
        self
    }

    /// Called with `true` when a pointer goes down on the element, and with `false` when it lifts
    /// or leaves.
    pub fn on_press<R: Ignorable>(mut self, mut handler: impl FnMut(bool) -> R + 'static) -> Self {
        let handler = move |is_down| {
            handler(is_down);
        };
        self.handlers.get_or_insert_default().press = Some(Box::new(handler));
        self
    }

    /// Called when a finger or the mouse goes down outside of the element, or a wheel starts to scroll
    /// there, before what is there hears of it. For what goes away then, as a menu.
    pub fn on_press_outside<R: Ignorable>(
        mut self,
        mut handler: impl FnMut() -> R + 'static,
    ) -> Self {
        let handler = move || {
            handler();
        };
        self.handlers.get_or_insert_default().press_outside = Some(Box::new(handler));
        self
    }

    /// Called when a pointer has been held still on the element for half a second. No tap follows.
    pub fn on_long_press<R: Ignorable>(self, mut handler: impl FnMut() -> R + 'static) -> Self {
        self.on_long_press_at(move |_| handler())
    }

    /// Like `on_long_press`, and tells where the pointer went down, for what opens there.
    pub fn on_long_press_at<R: Ignorable>(
        mut self,
        mut handler: impl FnMut(TapPosition) -> R + 'static,
    ) -> Self {
        let handler = move |position| {
            handler(position);
        };
        self.handlers.get_or_insert_default().long_press = Some(Box::new(handler));
        self
    }

    /// Called while a pointer drags the element, if the drag started along `axis`. It cancels taps and
    /// scrolling. Drags that start in another direction are for what is around.
    pub fn on_pan<R: Ignorable>(
        self,
        axis: PanAxis,
        handler: impl FnMut(Pan) -> R + 'static,
    ) -> Self {
        self.on_pan_if(axis, |_| true, handler)
    }

    pub(crate) fn on_pan_if<R: Ignorable>(
        mut self,
        axis: PanAxis,
        when: impl Fn([f32; 2]) -> bool + 'static,
        mut handler: impl FnMut(Pan) -> R + 'static,
    ) -> Self {
        let handler = move |pan| {
            handler(pan);
        };
        self.handlers.get_or_insert_default().pan = Some(PanSpec {
            axis,
            when: Box::new(when),
            handler: Box::new(handler),
        });
        self
    }

    /// Called while a finger that was held on the element for half a second drags it, from the moment
    /// that it was, and nothing scrolls. A mouse does not have to wait.
    pub fn on_held_pan<R: Ignorable>(
        mut self,
        mut handler: impl FnMut(Pan) -> R + 'static,
    ) -> Self {
        let handler = move |pan| {
            handler(pan);
        };
        self.handlers.get_or_insert_default().held_pan = Some(Box::new(handler));
        self
    }

    /// Called while a finger drags a vertical scroll element inside, before its content moves and with
    /// what is left of the drag at an end of it. Returns the part it takes, which moves no content.
    pub fn on_inner_drag(mut self, handler: impl FnMut(InnerDrag) -> f32 + 'static) -> Self {
        self.handlers.get_or_insert_default().inner_drag = Some(Box::new(handler));
        self
    }

    /// Keeps the drags and the wheel over the element from moving what is around it. A list at its
    /// end or a map inside of a page can use it.
    pub fn contain_drags(mut self) -> Self {
        self.handlers.get_or_insert_default().contains_drags = true;
        self
    }

    /// Called while two fingers move, scale or rotate the element.
    pub fn on_pinch<R: Ignorable>(mut self, mut handler: impl FnMut(Pinch) -> R + 'static) -> Self {
        let handler = move |pinch| {
            handler(pinch);
        };
        self.handlers.get_or_insert_default().pinch = Some(Box::new(handler));
        self
    }
}
