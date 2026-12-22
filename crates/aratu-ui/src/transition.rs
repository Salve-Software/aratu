use aratu_reactive::{Signal, signal};

use crate::Spring;
use crate::element::Element;
use crate::element::props::Prop;

/// How content of `show` or `each` looks when it is away, before it comes and once it is gone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transition {
    opacity: f32,
    scale: f32,
    offset: [f32; 2],
    slide: [f32; 2],
    model: Spring,
}

impl Transition {
    /// Content that fades in and out where it is.
    pub fn fade() -> Self {
        Self {
            opacity: 0.0,
            scale: 1.0,
            offset: [0.0, 0.0],
            slide: [0.0, 0.0],
            model: Spring::new(3.0, 1.0),
        }
    }

    /// Content that stays as it is until it is gone, for a box that opens and closes over it.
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

    /// By multiples of the content's own size.
    pub fn slide(mut self, by: [f32; 2]) -> Self {
        self.slide = by;
        self
    }

    /// The spring that takes the content both ways.
    pub fn spring(mut self, model: Spring) -> Self {
        self.model = model;
        self
    }
}

/// How far content is from its place, at one when it is away, and what takes it there and back.
#[derive(Clone, Copy)]
pub(crate) struct Passage {
    pub(crate) away: Signal<f32>,
    pub(crate) model: Spring,
}

fn read<T: Copy>(prop: &Option<Prop<T>>, none: T) -> T {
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
    pub(crate) fn passage(&self) -> Option<Passage> {
        self.motion.as_ref()?.passage
    }

    /// Has the content of a `show`, or a child of an `each`, come and leave as `transition` says.
    pub fn transition(mut self, transition: Transition) -> Self {
        let Transition {
            opacity,
            scale,
            offset,
            slide,
            model,
        } = transition;
        let away = signal(0.0_f32);
        let motion = self.motion.get_or_insert_default();
        if opacity != 1.0 {
            let own = motion.opacity.take();
            motion.opacity = Some(Prop::Reactive(Box::new(move || {
                let faded = 1.0 - (1.0 - opacity) * away.get();
                read(&own, 1.0) * faded.clamp(0.0, 1.0)
            })));
        }
        if scale != 1.0 {
            let own = motion.scale.take();
            motion.scale = Some(Prop::Reactive(Box::new(move || {
                read(&own, 1.0) * (1.0 + (scale - 1.0) * away.get()).max(0.0)
            })));
        }
        if offset != [0.0, 0.0] {
            let own = motion.offset.take();
            motion.offset = Some(Prop::Reactive(Box::new(move || {
                moved(read(&own, [0.0, 0.0]), offset, away.get())
            })));
        }
        if slide != [0.0, 0.0] {
            let own = motion.slide.take();
            motion.slide = Some(Prop::Reactive(Box::new(move || {
                moved(read(&own, [0.0, 0.0]), slide, away.get())
            })));
        }
        motion.passage = Some(Passage { away, model });
        self
    }
}
