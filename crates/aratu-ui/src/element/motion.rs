//! Transforms and opacity, which do not affect layout.

use std::hash::{Hash, Hasher};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};

use aratu_reactive::{Signal, signal};
use rustc_hash::FxHasher;

use super::Element;
use super::props::{IntoProp, Prop, copied};
use crate::Spring;
use crate::transition::TransitionState;

// Only `mapped` changes it, so the linker finds it false in an app that does not call that, and leaves out
// what a map needs.
static ARE_ANY_MAPPED: AtomicBool = AtomicBool::new(false);

pub(crate) fn are_any_mapped() -> bool {
    ARE_ANY_MAPPED.load(Ordering::Relaxed)
}

#[derive(Default)]
pub(crate) struct MotionSpec {
    pub(crate) offset: Option<Prop<[f32; 2]>>,
    pub(crate) opacity: Option<Prop<f32>>,
    pub(crate) faded: Option<Prop<f32>>,
    pub(crate) scale: Option<ScaleProp>,
    pub(crate) rotation: Option<Prop<f32>>,
    pub(crate) slide: Option<Prop<[f32; 2]>>,
    pub(crate) map: Option<Prop<[f32; 6]>>,
    pub(crate) clip_radius: Option<Box<dyn Fn() -> f32>>,
    pub(crate) closed: Option<Box<dyn Fn() -> f32>>,
    pub(crate) layout_animation: Option<Spring>,
    pub(crate) layout_shift: Option<LayoutShift>,
    pub(crate) transition: Option<TransitionState>,
    pub(crate) screen: Option<Rc<dyn Fn() -> f32>>,
    pub(crate) shared: Option<SharedSpec>,
}

pub(crate) enum ScaleProp {
    Both(Prop<f32>),
    Axes(Prop<[f32; 2]>),
}

pub(crate) struct SharedSpec {
    pub(crate) key: Box<dyn Fn() -> u64>,
    pub(crate) spring: Spring,
}

#[derive(Clone, Copy)]
pub(crate) struct LayoutShift {
    pub(crate) offset: [Signal<f32>; 2],
    pub(crate) stretch: [Signal<f32>; 2],
}

impl LayoutShift {
    pub(crate) fn none() -> Self {
        let [offset, stretch] = [(); 2].map(|()| [signal(0.0), signal(0.0)]);
        Self { offset, stretch }
    }

    pub(crate) fn signals(&self) -> [Signal<f32>; 4] {
        let ([across, down], [wide, tall]) = (self.offset, self.stretch);
        [across, down, wide, tall]
    }
}

impl ScaleProp {
    pub(crate) fn fixed(&self) -> Option<[f32; 2]> {
        match self {
            Self::Both(by) => by.fixed().map(|by| [by, by]),
            Self::Axes(by) => by.fixed(),
        }
    }

    fn copied(&self) -> Result<Self, &'static str> {
        match self {
            Self::Both(by) => by.copied().map(Self::Both),
            Self::Axes(by) => by.copied().map(Self::Axes),
        }
    }
}

impl MotionSpec {
    pub(crate) fn copied(&self) -> Result<Self, &'static str> {
        let is_shared = self.shared.is_some();
        if is_shared || self.transition.is_some() || self.screen.is_some() {
            return Err("a transition, a screen or a shared element");
        }
        Ok(Self {
            offset: copied(self.offset.as_ref())?,
            opacity: copied(self.opacity.as_ref())?,
            faded: copied(self.faded.as_ref())?,
            scale: self.scale.as_ref().map(ScaleProp::copied).transpose()?,
            rotation: copied(self.rotation.as_ref())?,
            slide: copied(self.slide.as_ref())?,
            map: copied(self.map.as_ref())?,
            layout_animation: self.layout_animation,
            ..Self::default()
        })
    }

    pub(crate) fn moves(&self) -> bool {
        let is_shifted = self.offset.is_some() || self.slide.is_some();
        let is_turned = self.scale.is_some() || self.rotation.is_some() || self.map.is_some();
        is_shifted || is_turned || self.layout_animation.is_some() || self.transition.is_some()
    }

    pub(super) fn fade_by(&mut self, part: Prop<f32>) {
        self.faded = product(self.faded.take(), Some(part));
    }

    // With what fades it, whichever was said last.
    pub(crate) fn take_opacity(&mut self) -> Option<Prop<f32>> {
        product(self.opacity.take(), self.faded.take())
    }
}

fn product(one: Option<Prop<f32>>, other: Option<Prop<f32>>) -> Option<Prop<f32>> {
    let (one, other) = match (one, other) {
        (Some(one), Some(other)) => (one, other),
        (one, other) => return one.or(other),
    };
    if let (Some(one), Some(other)) = (one.fixed(), other.fixed()) {
        return Some(Prop::Fixed(one * other));
    }
    let [one, other] = [one, other].map(Prop::reader);
    Some(Prop::Reactive(Box::new(move || one() * other())))
}

impl Element {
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
        self.motion.get_or_insert_default().scale = Some(ScaleProp::Both(by.into_prop().0));
        self
    }

    /// Like `scale`, by one factor across and another down. A factor below zero mirrors the element.
    pub fn scale_axes<Kind>(mut self, by: impl IntoProp<[f32; 2], Kind>) -> Self {
        self.motion.get_or_insert_default().scale = Some(ScaleProp::Axes(by.into_prop().0));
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

    /// Puts the element and its children where `[a, b, c, d, x, y]` takes them from its top left corner, as
    /// `matrix` of CSS does, and not on whole pixels. Only what has a map may leap, or come and go at once.
    #[doc(hidden)]
    pub fn mapped<Kind>(mut self, map: impl IntoProp<[f32; 6], Kind>) -> Self {
        ARE_ANY_MAPPED.store(true, Ordering::Relaxed);
        self.motion.get_or_insert_default().map = Some(map.into_prop().0);
        self
    }

    /// Animates the element to its new position and size whenever layout changes them.
    pub fn animate_layout(mut self, model: Spring) -> Self {
        self.motion.get_or_insert_default().layout_animation = Some(model);
        self
    }

    pub(crate) fn animate_layout_or(self, model: Spring) -> Self {
        let has_own = (self.motion.as_ref()).is_some_and(|own| own.layout_animation.is_some());
        if has_own {
            self
        } else {
            self.animate_layout(model)
        }
    }

    pub(crate) fn fade_too(mut self, by: impl Fn() -> f32 + 'static) -> Self {
        let motion = self.motion.get_or_insert_default();
        motion.fade_by(Prop::Reactive(Box::new(by)));
        self
    }

    /// Shows only the element in front of those with a key. It comes from the place of the one
    /// behind it, and goes back, with its transition or its screen, or else with a spring.
    pub fn shared_element<K: Hash>(self, key: impl Fn() -> K + 'static, model: Spring) -> Self {
        let mut element = self.animate_layout(model);
        element.motion.get_or_insert_default().shared = Some(SharedSpec {
            key: Box::new(move || {
                let mut hasher = FxHasher::default();
                key().hash(&mut hasher);
                hasher.finish()
            }),
            spring: model,
        });
        element
    }

    pub(crate) fn screen(mut self, shown: impl Fn() -> f32 + 'static) -> Self {
        self.motion.get_or_insert_default().screen = Some(Rc::new(shown));
        self
    }
}
