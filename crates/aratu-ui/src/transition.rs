use std::rc::Rc;

use aratu_reactive::{Signal, signal};

use crate::Spring;
use crate::element::Element;
use crate::element::props::Prop;

/// How the content of `show` or `each` enters and leaves: the state it animates from and to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transition {
    opacity: f32,
    scale: f32,
    offset: [f32; 2],
    slide: [f32; 2],
    height: f32,
    spring: Spring,
}

impl Transition {
    /// Fades the content in and out.
    pub fn fade() -> Self {
        Self {
            opacity: 0.0,
            scale: 1.0,
            offset: [0.0, 0.0],
            slide: [0.0, 0.0],
            height: 1.0,
            spring: Spring::new(3.0, 1.0),
        }
    }

    /// No visible change; for content that a box reveals as it opens.
    pub fn still() -> Self {
        Self::fade().opacity(1.0)
    }

    pub fn opacity(mut self, opacity: f32) -> Self {
        self.opacity = opacity;
        self
    }

    pub fn scale(mut self, by: f32) -> Self {
        self.scale = by;
        self
    }

    pub fn offset(mut self, by: [f32; 2]) -> Self {
        self.offset = by;
        self
    }

    /// Moves the content by multiples of its own size.
    pub fn slide(mut self, by: [f32; 2]) -> Self {
        self.slide = by;
        self
    }

    /// Opens the content from a part of its height, from 0 to 1, and closes it to that. The ones below
    /// keep to its edge if they `animate_layout` with the same spring.
    pub fn height_fraction(mut self, part: f32) -> Self {
        self.height = part;
        self
    }

    /// Sets the spring of the animation.
    pub fn spring(mut self, model: Spring) -> Self {
        self.spring = model;
        self
    }
}

#[derive(Clone, Copy)]
pub(crate) struct TransitionState {
    pub(crate) away: Signal<f32>,
    pub(crate) closes: bool,
    pub(crate) spring: Spring,
}

#[derive(Clone)]
pub(crate) enum Presence {
    Transition(Signal<f32>),
    Screen(Rc<dyn Fn() -> f32>),
}

impl Presence {
    pub(crate) fn read(&self) -> f32 {
        match self {
            Self::Transition(away) => 1.0 - away.get(),
            Self::Screen(shown) => shown(),
        }
    }
}

fn read<T: Copy>(prop: Option<&Prop<T>>, none: T) -> T {
    match prop {
        Some(Prop::Fixed(value)) => *value,
        Some(Prop::Reactive(value)) => value(),
        None => none,
    }
}

fn moved(by: [f32; 2], to: [f32; 2], away: f32) -> [f32; 2] {
    [by[0] + to[0] * away, by[1] + to[1] * away]
}

impl Element {
    pub(crate) fn transition_state(&self) -> Option<TransitionState> {
        self.motion.as_ref()?.transition
    }

    /// Animates the element as it enters and leaves a `show`, an `each` or a list with keys.
    pub fn transition(self, transition: Transition) -> Self {
        let away = signal(0.0_f32);
        let height = transition.height;
        let closes = height != 1.0;
        let mut element = self.look_away(transition, move || away.get());
        let motion = element.motion.get_or_insert_default();
        if closes {
            motion.closed = Some(Box::new(move || (1.0 - height) * away.get()));
        }
        motion.transition = Some(TransitionState {
            away,
            closes,
            spring: transition.spring,
        });
        element
    }

    // Adds to how it looks: nothing where `away` is 0, and all of `transition` where it is 1.
    pub(crate) fn look_away(
        mut self,
        transition: Transition,
        away: impl Fn() -> f32 + Copy + 'static,
    ) -> Self {
        let Transition {
            opacity,
            scale,
            offset,
            slide,
            ..
        } = transition;
        let motion = self.motion.get_or_insert_default();
        if opacity != 1.0 {
            let own = motion.opacity.take();
            motion.opacity = Some(Prop::Reactive(Box::new(move || {
                let faded = 1.0 - (1.0 - opacity) * away();
                read(own.as_ref(), 1.0) * faded.clamp(0.0, 1.0)
            })));
        }
        if scale != 1.0 {
            let own = motion.scale.take();
            motion.scale = Some(Prop::Reactive(Box::new(move || {
                read(own.as_ref(), 1.0) * (1.0 + (scale - 1.0) * away()).max(0.0)
            })));
        }
        if offset != [0.0, 0.0] {
            let own = motion.offset.take();
            motion.offset = Some(Prop::Reactive(Box::new(move || {
                moved(read(own.as_ref(), [0.0, 0.0]), offset, away())
            })));
        }
        if slide != [0.0, 0.0] {
            let own = motion.slide.take();
            motion.slide = Some(Prop::Reactive(Box::new(move || {
                moved(read(own.as_ref(), [0.0, 0.0]), slide, away())
            })));
        }
        self
    }
}
