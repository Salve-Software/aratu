//! What moves or paints an element that is changed by hand as signals change. Each part of it has an
//! effect of its own, which ends when the part is set again.

use aratu_reactive::Effect;
use rustc_hash::FxHashMap;

use super::with_shown;
use crate::element::props::Prop;
use crate::host::bindings::{Binding, ColorOf, Motion, Pose, paint};
use crate::host::moving::{Mover, Movers, Moving, Part, end_part};
use crate::host::nodes::NodeRef;
use crate::host::panes::BoxTransform;
use crate::host::{Host, with};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Painted {
    Fill,
    Radius,
    Border,
    Ink,
}

#[derive(Default)]
pub(super) struct Following {
    without_pane: FxHashMap<usize, Movers>,
    paints: FxHashMap<(usize, Painted), Effect>,
}

// Of a part that is set again. The closures in it are dropped once the host is not in use.
struct EndedPainting {
    effect: Option<Effect>,
    _described: Vec<(usize, Binding)>,
}

impl Binding {
    pub(crate) fn paints(&self) -> Option<(usize, Painted)> {
        match self {
            Self::Gradient(node, _) | Self::Color(node, ColorOf::Box, _) => {
                Some((*node, Painted::Fill))
            }
            Self::Color(node, ColorOf::Border, _) => Some((*node, Painted::Border)),
            Self::Color(node, ColorOf::Text, _) => Some((*node, Painted::Ink)),
            _ => None,
        }
    }
}

impl Host {
    pub(super) fn forget_what_it_follows(&mut self, node: usize) {
        if self.drafts.follows(node) {
            let following = &mut self.edits.following;
            following.without_pane.remove(&node);
            for part in [
                Painted::Fill,
                Painted::Radius,
                Painted::Border,
                Painted::Ink,
            ] {
                following.paints.remove(&(node, part));
            }
        }
    }

    fn end_moving(&mut self, node: usize, part: Part) -> Vec<Effect> {
        let mut idle = Vec::new();
        if let Some(movers) = self.edits.following.without_pane.get_mut(&node) {
            end_part(movers, part, &mut idle);
        }
        if let Some(own) = self.panes.moved.get(node) {
            self.motions.end(own, part, &mut idle);
        }
        idle
    }

    fn end_painting(&mut self, node: usize, part: Painted) -> EndedPainting {
        EndedPainting {
            effect: self.edits.following.paints.remove(&(node, part)),
            _described: self.drafts.take_painting(node, part),
        }
    }

    fn follow_with(&mut self, target: NodeRef, mover: Mover) {
        let Some(node) = self.live(target) else {
            return;
        };
        self.drafts.expect_to_follow(node);
        if let Some(own) = self.panes.moved.get(node) {
            return self.add_mover_by_hand(own, mover);
        }
        if self.drafts.is_waiting(node) {
            self.drafts.expect_to_move(node, &mover.moving);
        } else if !self.edits.stances.contains_key(&node) {
            self.edits.posed.push(target);
            self.edits.stances.entry(node).or_default();
        }
        let waiting = &mut self.edits.following.without_pane;
        waiting.entry(node).or_default().push(mover);
    }

    fn add_mover_by_hand(&mut self, own: usize, mover: Mover) {
        if mover.moving.turns() {
            let turn = &mut self.panes[own].transform_values;
            turn.get_or_insert(BoxTransform::AT_REST);
        }
        self.panes[own].is_only_to_float = false;
        self.add_mover(own, mover);
    }

    pub(crate) fn follow_in_pane(&mut self, node: usize, own: usize) {
        if self.drafts.follows(node) {
            let movers = self.edits.following.without_pane.remove(&node);
            for mover in movers.into_iter().flatten() {
                self.add_mover_by_hand(own, mover);
            }
        }
    }

    pub(crate) fn keep_described_paint(&mut self, of: Option<(usize, Painted)>, effect: Effect) {
        let of = of.filter(|(node, _)| self.drafts.is_by_hand(*node));
        if let Some(painted) = of {
            self.keep_paint(painted, effect);
        }
    }

    fn keep_paint(&mut self, painted: (usize, Painted), effect: Effect) {
        self.drafts.expect_to_follow(painted.0);
        self.edits.following.paints.insert(painted, effect);
    }
}

#[inline]
pub(crate) fn pose<T: 'static>(
    target: NodeRef,
    value: Prop<T>,
    pose: impl Fn(T) -> Pose,
    motion: impl Fn(Box<dyn Fn() -> T>) -> Motion,
) {
    match value {
        Prop::Fixed(value) => {
            let pose = pose(value);
            if !with_shown(target, |host, target| host.pose_at_once(target, pose)) {
                pose_with(target, pose, true);
            }
        }
        Prop::Reactive(read) => follow(target, motion(read)),
    }
}

fn pose_with(target: NodeRef, pose: Pose, is_new: bool) {
    let idle = with_shown(target, |host, target| {
        let node = host.live(target)?;
        let ends = is_new && host.drafts.follows(node);
        let idle = ends.then(|| host.end_moving(node, pose.part()));
        host.pose_by_hand(node, pose);
        idle
    });
    idle.into_iter().flatten().for_each(Effect::dispose);
}

fn follow(target: NodeRef, motion: Motion) {
    let part = motion.part();
    let found = with_shown(target, |host, target| {
        let node = host.live(target)?;
        Some((target, host.own_scope(node), host.end_moving(node, part)))
    });
    let Some((target, scope, idle)) = found else {
        return;
    };
    idle.into_iter().for_each(Effect::dispose);
    let pose = move |pose| pose_with(target, pose, false);
    let mover = scope.run(|| Mover::new(Moving::new(vec![motion]), pose));
    with(|host| host.follow_with(target, mover));
}

#[inline]
pub(crate) fn paint_part<T: 'static>(
    target: NodeRef,
    part: Painted,
    value: Prop<T>,
    set: impl Fn(&mut Host, usize, T) + 'static,
) {
    match value {
        Prop::Fixed(value) => paint_with(target, Some(part), value, &set),
        Prop::Reactive(read) => paint_as_read(target, part, read, set),
    }
}

fn paint_as_read<T: 'static>(
    target: NodeRef,
    part: Painted,
    read: Box<dyn Fn() -> T>,
    set: impl Fn(&mut Host, usize, T) + 'static,
) {
    let found = with_shown(target, |host, target| {
        let node = host.live(target)?;
        Some((target, host.own_scope(node), host.end_painting(node, part)))
    });
    let Some((target, scope, ended)) = found else {
        return;
    };
    ended.dispose();
    let follow = move || paint_with(target, None, read(), &set);
    let effect = scope.run(|| paint(follow));
    with(|host| host.keep_paint((target.node, part), effect));
}

fn paint_with<T>(
    target: NodeRef,
    ending: Option<Painted>,
    value: T,
    set: &impl Fn(&mut Host, usize, T),
) {
    let ended = with_shown(target, |host, target| {
        let node = host.live(target)?;
        let ending = ending.filter(|_| host.drafts.follows(node));
        let ended = ending.map(|part| host.end_painting(node, part));
        set(host, node, value);
        ended
    });
    ended.into_iter().for_each(EndedPainting::dispose);
}

impl EndedPainting {
    fn dispose(self) {
        self.effect.into_iter().for_each(Effect::dispose);
    }
}
