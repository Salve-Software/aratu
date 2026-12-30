//! What moves a pane: closures that are read together, by one effect. Each of them can end by itself.

use std::cell::Cell;
use std::rc::Rc;

use aratu_reactive::{Effect, effect};
use smallvec::SmallVec;

use super::bindings::{Motion, Pose};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Part {
    Offset,
    Opacity,
    Scale,
    Rotation,
    Slide,
    Map,
    ClipRadius,
    Layout,
    Closed,
    Lag,
    Progress,
}

pub(super) struct Moving {
    motions: Vec<Motion>,
    ended: Cell<u16>,
}

pub(super) struct Mover {
    pub(super) effect: Effect,
    pub(super) moving: Rc<Moving>,
}

pub(super) type Movers = SmallVec<[Mover; 1]>;

// The effects that it adds have nothing left to do.
pub(super) fn end_part(movers: &mut Movers, part: Part, idle: &mut Vec<Effect>) {
    movers.retain(|mover| {
        let is_idle = mover.moving.end(part);
        idle.extend(is_idle.then_some(mover.effect));
        !is_idle
    });
}

impl Mover {
    pub(super) fn new(moving: Rc<Moving>, pose: impl Fn(Pose) + 'static) -> Self {
        let read = Rc::clone(&moving);
        Self {
            effect: effect(move || read.poses().for_each(&pose)),
            moving,
        }
    }
}

impl Moving {
    pub(super) fn new(motions: Vec<Motion>) -> Rc<Self> {
        Rc::new(Self {
            motions,
            ended: Cell::new(0),
        })
    }

    fn going_on(&self) -> impl Iterator<Item = &Motion> {
        let is_on = |motion: &&Motion| self.ended.get() & 1 << motion.part() as u16 == 0;
        self.motions.iter().filter(is_on)
    }

    pub(super) fn poses(&self) -> impl Iterator<Item = Pose> + '_ {
        self.going_on().map(Motion::read)
    }

    pub(super) fn turns(&self) -> bool {
        let turning = [Part::Scale, Part::Rotation, Part::Slide];
        self.motions
            .iter()
            .any(|motion| turning.contains(&motion.part()))
    }

    // Returns whether nothing is left of it.
    fn end(&self, part: Part) -> bool {
        self.ended.set(self.ended.get() | 1 << part as u16);
        self.going_on().next().is_none()
    }
}
