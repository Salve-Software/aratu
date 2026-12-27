use std::rc::Rc;

use aratu_reactive::{Signal, signal};

use crate::Spring;
use crate::element::Element;
use crate::element::motion::ScaleProp;
use crate::element::props::Prop;
use crate::host::less_motion;

/// How the content of `show` or `each` enters and leaves: the state it animates from and to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transition {
    opacity: f32,
    scale: f32,
    offset: [f32; 2],
    slide: [f32; 2],
    height: f32,
    spring: Spring,
    is_essential: bool,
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
            is_essential: false,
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

    /// Has it move also for a user who asked for less motion. Without this the content fades in and out
    /// in its place, and what folds is gone at once.
    pub fn essential(mut self) -> Self {
        self.is_essential = true;
        self
    }

    pub(crate) fn is_essential(&self) -> bool {
        self.is_essential
    }

    pub(crate) fn moves(&self) -> bool {
        self.height != 1.0 || self.scale != 1.0 || [self.offset, self.slide] != [[0.0; 2]; 2]
    }

    fn in_its_place(self) -> Self {
        Self {
            opacity: if self.moves() { 0.0 } else { self.opacity },
            spring: self.spring.without_bounce(),
            ..Self::fade()
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct TransitionState {
    pub(crate) away: Signal<f32>,
    pub(crate) closes: bool,
    pub(crate) leaves_at_once: bool,
    pub(crate) is_essential: bool,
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

pub(crate) fn read<T: Copy>(prop: Option<&Prop<T>>, none: T) -> T {
    match prop {
        Some(Prop::Fixed(value)) => *value,
        Some(Prop::Reactive(value)) => value(),
        None => none,
    }
}

pub(crate) fn scaled(own: Option<ScaleProp>, by: impl Fn() -> f32 + 'static) -> ScaleProp {
    match own {
        Some(ScaleProp::Axes(own)) => ScaleProp::Axes(Prop::Reactive(Box::new(move || {
            let by = by();
            read(Some(&own), [1.0, 1.0]).map(|side| side * by)
        }))),
        Some(ScaleProp::Both(own)) => ScaleProp::Both(Prop::Reactive(Box::new(move || {
            read(Some(&own), 1.0) * by()
        }))),
        None => ScaleProp::Both(Prop::Reactive(Box::new(by))),
    }
}

fn moved<const LOOKS: usize>(
    from: [f32; 2],
    to: [[f32; 2]; LOOKS],
    parts: [f32; LOOKS],
) -> [f32; 2] {
    let ways = to.into_iter().zip(parts);
    ways.fold(from, |[x, y], ([across, down], part)| {
        [x + across * part, y + down * part]
    })
}

impl Element {
    pub(crate) fn transition_state(&self) -> Option<TransitionState> {
        self.motion.as_ref()?.transition
    }

    /// Animates the element as it enters and leaves a `show`, an `each` or a list with keys.
    pub fn transition(self, transition: Transition) -> Self {
        let mut leaves_at_once = false;
        let mut transition = transition;
        if less_motion::is_asked() && !transition.is_essential {
            leaves_at_once = transition.height != 1.0 || transition == Transition::still();
            transition = transition.in_its_place();
        }
        let away = signal(0.0_f32);
        let height = transition.height;
        let closes = height != 1.0;
        let mut element = self.look_like([transition], move || [away.get()]);
        let motion = element.motion.get_or_insert_default();
        if closes {
            motion.closed = Some(Box::new(move || (1.0 - height) * away.get()));
        }
        motion.transition = Some(TransitionState {
            away,
            closes,
            leaves_at_once,
            is_essential: transition.is_essential,
            spring: transition.spring,
        });
        element
    }

    /// Opens the element as it enters a list with keys, an `each` or a `show`, and closes it as it
    /// leaves. All rows of a list have it, for the others to make room and to close the gap.
    pub fn folding(self, model: Spring) -> Self {
        let fold = Transition::still().height_fraction(0.0).spring(model);
        self.animate_layout(model).transition(fold)
    }

    // Each part goes from 0, where its look adds nothing, to 1, where it is all there.
    pub(crate) fn look_like<const LOOKS: usize>(
        mut self,
        looks: [Transition; LOOKS],
        parts: impl Fn() -> [f32; LOOKS] + Copy + 'static,
    ) -> Self {
        let motion = self.motion.get_or_insert_default();
        let opacities = looks.map(|look| look.opacity);
        if opacities != [1.0; LOOKS] {
            let own = motion.opacity.take();
            motion.opacity = Some(Prop::Reactive(Box::new(move || {
                let faded = opacities.into_iter().zip(parts());
                let faded = faded.map(|(to, part)| (1.0 - (1.0 - to) * part).clamp(0.0, 1.0));
                read(own.as_ref(), 1.0) * faded.product::<f32>()
            })));
        }
        let scales = looks.map(|look| look.scale);
        if scales != [1.0; LOOKS] {
            motion.scale = Some(scaled(motion.scale.take(), move || {
                let grown = scales.into_iter().zip(parts());
                let grown = grown.map(|(to, part)| (1.0 + (to - 1.0) * part).max(0.0));
                grown.product()
            }));
        }
        let offsets = looks.map(|look| look.offset);
        if offsets != [[0.0; 2]; LOOKS] {
            let own = motion.offset.take();
            motion.offset = Some(Prop::Reactive(Box::new(move || {
                moved(read(own.as_ref(), [0.0; 2]), offsets, parts())
            })));
        }
        let slides = looks.map(|look| look.slide);
        if slides != [[0.0; 2]; LOOKS] {
            let own = motion.slide.take();
            motion.slide = Some(Prop::Reactive(Box::new(move || {
                moved(read(own.as_ref(), [0.0; 2]), slides, parts())
            })));
        }
        self
    }
}
