//! Transforms and opacity, which do not affect layout.

use aratu_reactive::{Signal, signal};

use super::Element;
use super::props::{IntoProp, Prop};
use crate::Spring;
use crate::transition::TransitionState;

#[derive(Default)]
pub(crate) struct MotionSpec {
    pub(crate) offset: Option<Prop<[f32; 2]>>,
    pub(crate) opacity: Option<Prop<f32>>,
    pub(crate) scale: Option<Prop<f32>>,
    pub(crate) rotation: Option<Prop<f32>>,
    pub(crate) slide: Option<Prop<[f32; 2]>>,
    pub(crate) stretch: Option<[Signal<f32>; 2]>,
    pub(crate) layout_animation: Option<LayoutAnimation>,
    pub(crate) transition: Option<TransitionState>,
}

#[derive(Clone, Copy)]
pub(crate) struct LayoutAnimation {
    pub(crate) offset: [Signal<f32>; 2],
    pub(crate) stretch: [Signal<f32>; 2],
    pub(crate) spring: Spring,
}

impl MotionSpec {
    pub(crate) fn moves(&self) -> bool {
        let is_shifted = self.offset.is_some() || self.slide.is_some();
        let is_turned = self.scale.is_some() || self.rotation.is_some();
        is_shifted || is_turned || self.layout_animation.is_some() || self.transition.is_some()
    }
}

impl Element {
    pub(crate) fn take_layout_animation(&mut self) -> Option<LayoutAnimation> {
        let motion = self.motion.as_mut()?;
        let shift = motion.layout_animation.take()?;
        motion.stretch = Some(shift.stretch);
        let offset = motion.offset.take();
        let [across, down] = shift.offset;
        motion.offset = Some(Prop::Reactive(Box::new(move || {
            let [x, y] = match &offset {
                Some(Prop::Fixed(by)) => *by,
                Some(Prop::Reactive(by)) => by(),
                None => [0.0, 0.0],
            };
            [x + across.get(), y + down.get()]
        })));
        Some(shift)
    }

    /// Moves the element by points, without affecting layout.
    pub fn offset<Kind>(mut self, by: impl IntoProp<[f32; 2], Kind>) -> Self {
        self.motion.get_or_insert_default().offset = Some(by.into_prop().0);
        self
    }

    /// Sets the opacity of the element and its children, from 0 to 1.
    pub fn opacity<Kind>(mut self, opacity: impl IntoProp<f32, Kind>) -> Self {
        self.motion.get_or_insert_default().opacity = Some(opacity.into_prop().0);
        self
    }

    /// Scales the element and its children about its center, without affecting layout.
    pub fn scale<Kind>(mut self, by: impl IntoProp<f32, Kind>) -> Self {
        self.motion.get_or_insert_default().scale = Some(by.into_prop().0);
        self
    }

    /// Rotates the element and its children clockwise about its center, without affecting layout.
    pub fn rotation<Kind>(mut self, radians: impl IntoProp<f32, Kind>) -> Self {
        self.motion.get_or_insert_default().rotation = Some(radians.into_prop().0);
        self
    }

    /// Moves the element by multiples of its own size, without affecting layout.
    pub fn slide<Kind>(mut self, by: impl IntoProp<[f32; 2], Kind>) -> Self {
        self.motion.get_or_insert_default().slide = Some(by.into_prop().0);
        self
    }

    /// Animates the element to its new position and size whenever layout changes them.
    pub fn animate_layout(mut self, model: Spring) -> Self {
        let [aside, stretch] = [(); 2].map(|()| [signal(0.0), signal(0.0)]);
        self.motion.get_or_insert_default().layout_animation = Some(LayoutAnimation {
            offset: aside,
            stretch,
            spring: model,
        });
        self
    }
}
