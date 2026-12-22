//! How an element is moved, faded and turned with no layout.

use aratu_reactive::{Signal, signal};

use super::Element;
use super::props::{IntoProp, Prop};
use crate::Spring;
use crate::transition::Passage;

/// How an element is moved, faded and turned with no layout, which few are.
#[derive(Default)]
pub(crate) struct MotionSpec {
    pub(crate) offset: Option<Prop<[f32; 2]>>,
    pub(crate) opacity: Option<Prop<f32>>,
    pub(crate) scale: Option<Prop<f32>>,
    pub(crate) rotation: Option<Prop<f32>>,
    pub(crate) slide: Option<Prop<[f32; 2]>>,
    pub(crate) stretch: Option<[Signal<f32>; 2]>,
    pub(crate) shift: Option<Shift>,
    pub(crate) passage: Option<Passage>,
}

/// How far across and down an element is from the place layout gave it, how much wider and taller
/// it is than that made it, and how it springs there.
#[derive(Clone, Copy)]
pub(crate) struct Shift {
    pub(crate) aside: [Signal<f32>; 2],
    pub(crate) stretch: [Signal<f32>; 2],
    pub(crate) model: Spring,
}

impl Element {
    /// Takes how the element springs to its place, and leaves what that moves it by in its offset.
    pub(crate) fn take_shift(&mut self) -> Option<Shift> {
        let motion = self.motion.as_mut()?;
        let shift = motion.shift.take()?;
        motion.stretch = Some(shift.stretch);
        let offset = motion.offset.take();
        let [across, down] = shift.aside;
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

    /// RegionMoves the element and what is in it by points across and down, with no layout.
    pub fn offset<Kind>(mut self, by: impl IntoProp<[f32; 2], Kind>) -> Self {
        self.motion.get_or_insert_default().offset = Some(by.into_prop().0);
        self
    }

    /// How much of the element and what is in it shows, from 0 to 1, with no layout.
    pub fn opacity<Kind>(mut self, opacity: impl IntoProp<f32, Kind>) -> Self {
        self.motion.get_or_insert_default().opacity = Some(opacity.into_prop().0);
        self
    }

    /// Grows the element and what is in it about its center, with no layout or new rasters.
    pub fn scale<Kind>(mut self, by: impl IntoProp<f32, Kind>) -> Self {
        self.motion.get_or_insert_default().scale = Some(by.into_prop().0);
        self
    }

    /// Turns the element and what is in it clockwise about its center, with no layout.
    pub fn rotation<Kind>(mut self, radians: impl IntoProp<f32, Kind>) -> Self {
        self.motion.get_or_insert_default().rotation = Some(radians.into_prop().0);
        self
    }

    /// RegionMoves the element and what is in it by multiples of its own size, with no layout.
    pub fn slide<Kind>(mut self, by: impl IntoProp<[f32; 2], Kind>) -> Self {
        self.motion.get_or_insert_default().slide = Some(by.into_prop().0);
        self
    }

    /// Has the element spring to its place and its size whenever layout gives it others in what it
    /// is in. What is in it is where it will be at once, and cut where the box ends on the way.
    pub fn animate_layout(mut self, model: Spring) -> Self {
        let [aside, stretch] = [(); 2].map(|()| [signal(0.0), signal(0.0)]);
        self.motion.get_or_insert_default().shift = Some(Shift {
            aside,
            stretch,
            model,
        });
        self
    }
}
