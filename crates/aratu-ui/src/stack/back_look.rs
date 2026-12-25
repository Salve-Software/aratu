//! What the system's back gesture makes the screens of a stack look like.

use std::cell::Cell;

use aratu_reactive::untrack;
use aratu_shell::BackEdge;

use crate::Element;
use crate::element::props::Prop;
use crate::transition::read;

/// The system's back gesture over a `Stack`. `progress` goes from 0 to 1 with the finger, `by` is
/// how far down that went, and `completion` goes from 0 to 1 once it lets go. In points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BackGesture {
    pub progress: f32,
    pub completion: f32,
    pub edge: BackEdge,
    pub by: f32,
    pub size: [f32; 2],
}

/// The looks of the screen that a back gesture leaves and of the one below. `shade` is the opacity
/// of black over that one, and `backdrop` of black behind it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BackLook {
    pub leaving: ScreenLook,
    pub below: ScreenLook,
    pub shade: f32,
    pub backdrop: f32,
}

/// How a screen is scaled about its center, moved, faded and cut along round corners. By default it
/// is as at rest.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScreenLook {
    pub scale: f32,
    pub offset: [f32; 2],
    pub opacity: f32,
    pub radius: f32,
}

type LookAt = dyn Fn(BackGesture) -> Option<BackLook>;

pub(super) struct AppLook {
    look: Box<LookAt>,
    last: Cell<Option<(BackGesture, Option<BackLook>)>>,
}

impl Default for ScreenLook {
    fn default() -> Self {
        Self {
            scale: 1.0,
            offset: [0.0, 0.0],
            opacity: 1.0,
            radius: 0.0,
        }
    }
}

impl AppLook {
    pub(super) fn new(look: impl Fn(BackGesture) -> Option<BackLook> + 'static) -> Self {
        Self {
            look: Box::new(look),
            last: Cell::new(None),
        }
    }

    pub(super) fn forget(&self) {
        self.last.set(None);
    }

    // Each part of both screens asks for the same moment, for which the app is asked once.
    pub(super) fn at(&self, gesture: BackGesture) -> Option<BackLook> {
        if let Some((_, look)) = self.last.get().filter(|(known, _)| *known == gesture) {
            return look;
        }
        let look = untrack(|| (self.look)(gesture));
        self.last.set(Some((gesture, look)));
        look
    }
}

impl Element {
    pub(super) fn look_as(mut self, look: impl Fn() -> ScreenLook + Copy + 'static) -> Self {
        let motion = self.motion.get_or_insert_default();
        let own = motion.scale.take();
        motion.scale = Some(Prop::Reactive(Box::new(move || {
            read(own.as_ref(), 1.0) * look().scale.max(0.0)
        })));
        let own = motion.offset.take();
        motion.offset = Some(Prop::Reactive(Box::new(move || {
            let ([x, y], [across, down]) = (read(own.as_ref(), [0.0; 2]), look().offset);
            [x + across, y + down]
        })));
        let own = motion.opacity.take();
        motion.opacity = Some(Prop::Reactive(Box::new(move || {
            read(own.as_ref(), 1.0) * look().opacity.clamp(0.0, 1.0)
        })));
        motion.clip_radius = Some(Box::new(move || look().radius));
        self
    }
}
