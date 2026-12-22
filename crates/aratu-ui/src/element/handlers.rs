//! What an element does as it is touched.

use super::Element;
use crate::host::gestures::aims::Tapped;
use crate::host::gestures::listeners::{DoubleTap, Press, Step, Tap};
use crate::host::gestures::pans::{Pan, PanAxis, PanSpec};
use crate::host::pinches::{Pinch, PinchHandler};

/// What an element does as it is touched, which few do.
#[derive(Default)]
pub(crate) struct Handlers {
    pub(crate) tap: Option<Tap>,
    pub(crate) press: Option<Press>,
    pub(crate) long_press: Option<Tap>,
    pub(crate) double_tap: Option<DoubleTap>,
    pub(crate) pan: Option<PanSpec>,
    pub(crate) pinch: Option<PinchHandler>,
    pub(crate) step: Option<Step>,
}

impl Handlers {
    /// Whether any of them needs a box for touches to land on.
    pub(crate) fn are_touched(&self) -> bool {
        self.tap.is_some()
            || self.press.is_some()
            || self.long_press.is_some()
            || self.double_tap.is_some()
            || self.pan.is_some()
            || self.pinch.is_some()
    }
}

impl Element {
    pub fn on_tap(mut self, handler: impl FnMut() + 'static) -> Self {
        self.handlers.get_or_insert_default().tap = Some(Box::new(handler));
        self
    }

    /// Calls `handler` at the second of two taps in the same place; `on_tap` hears both.
    pub fn on_double_tap(mut self, handler: impl FnMut(Tapped) + 'static) -> Self {
        self.handlers.get_or_insert_default().double_tap = Some(Box::new(handler));
        self
    }

    /// Calls `handler` when a pointer goes down on the element, and when it lifts or drags away.
    pub fn on_press(mut self, handler: impl FnMut(bool) + 'static) -> Self {
        self.handlers.get_or_insert_default().press = Some(Box::new(handler));
        self
    }

    /// Calls `handler` once a pointer has stayed down and still for half a second; no tap follows.
    pub fn on_long_press(mut self, handler: impl FnMut() + 'static) -> Self {
        self.handlers.get_or_insert_default().long_press = Some(Box::new(handler));
        self
    }

    /// Calls `handler` as a pointer drags the element along `axis`, in place of a tap or a scroll.
    pub fn on_pan(self, axis: PanAxis, handler: impl FnMut(Pan) + 'static) -> Self {
        self.on_pan_while(axis, |_| true, handler)
    }

    /// As `on_pan`, for a pointer that sets off as far as `when` takes, which only reads signals.
    pub(crate) fn on_pan_while(
        mut self,
        axis: PanAxis,
        when: impl Fn([f32; 2]) -> bool + 'static,
        handler: impl FnMut(Pan) + 'static,
    ) -> Self {
        self.handlers.get_or_insert_default().pan = Some(PanSpec {
            axis,
            when: Box::new(when),
            handler: Box::new(handler),
        });
        self
    }

    /// Calls `handler` as two fingers move, enlarge or turn the element, in place of all else.
    pub fn on_pinch(mut self, handler: impl FnMut(Pinch) + 'static) -> Self {
        self.handlers.get_or_insert_default().pinch = Some(Box::new(handler));
        self
    }
}
