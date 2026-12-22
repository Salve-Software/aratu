//! What a pointer that is down is about to do: tap, press, hold, or place a caret.

use aratu_scene::Scene;

use super::Host;
use crate::host::gestures::drags::strays;
use crate::host::links::LinkRef;
use crate::host::nodes::NodeRef;

/// How long a pointer stays down and still before it is a long press, in seconds.
const HOLD: f64 = 0.5;

/// How soon, in seconds, a press comes after another at the same place to count with it.
const AGAIN: f64 = 0.4;

/// Where two taps in a row were from the middle of an element of `size`, in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tapped {
    pub about: [f32; 2],
    pub size: [f32; 2],
}

/// The elements a pointer that is down will tap and hold, a field among them, and the pressed one.
#[derive(Default)]
pub(crate) struct Aim {
    pub(crate) tap: Option<NodeRef>,
    pub(crate) twice: Option<NodeRef>,
    pub(crate) press: Option<NodeRef>,
    pub(crate) hold: Option<(NodeRef, f64)>,
    pub(crate) text: Option<(NodeRef, f64)>,
    pub(crate) link: Option<LinkRef>,
    pub(crate) start: [f32; 2],
    pub(crate) touch: bool,
}

impl Aim {
    pub(crate) fn strays(&self, to: [f32; 2]) -> bool {
        strays(self.start, to)
    }
}

/// The last press: when it was, where, and how many there were at once before and with it.
#[derive(Clone, Copy, Default)]
pub(crate) struct Presses {
    at: f64,
    place: [f32; 2],
    pub(crate) count: u32,
}

impl Host {
    /// Gives a field what a press at a point means to it, or takes the focus away; `true` for one.
    pub(crate) fn press_text(
        &mut self,
        scene: &Scene,
        [x, y]: [f32; 2],
        touch: bool,
        now: f64,
    ) -> bool {
        let last = self.pointers.last_presses;
        let again = last.count > 0 && now - last.at <= AGAIN && !strays(last.place, [x, y]);
        self.pointers.last_presses = Presses {
            at: now,
            place: [x, y],
            count: if again { last.count + 1 } else { 1 },
        };
        if self.press_field(scene, [x, y], self.pointers.last_presses.count, touch) {
            return true;
        }
        let tapped = self.node_at(scene, x, y);
        if tapped.is_none_or(|node| self.handling(node, &self.listeners.taps).is_none()) {
            self.leave_field();
        }
        false
    }

    /// Whether another pointer already taps or presses an element.
    fn is_aimed_at(&self, target: NodeRef) -> bool {
        let mut fingers = self.pointers.fingers.iter();
        fingers.any(|finger| [finger.aim.tap, finger.aim.press].contains(&Some(target)))
    }

    /// What a pointer that went down over `hit` is about to do, if it did not stop a coast.
    pub(crate) fn aim(
        &self,
        scene: &Scene,
        hit: usize,
        at: [f32; 2],
        touch: bool,
        now: f64,
    ) -> Aim {
        let held = self.handling(hit, &self.listeners.holds);
        let text = self.field_at(scene, at[0], at[1]);
        let link = self.link_at(hit, at);
        let free = |target: &NodeRef| link.is_none() && !self.is_aimed_at(*target);
        Aim {
            tap: self.handling(hit, &self.listeners.taps).filter(free),
            twice: self.handling(hit, &self.listeners.doubles),
            press: self.handling(hit, &self.listeners.presses).filter(free),
            hold: held.map(|target| (target, now + HOLD)),
            text: text
                .filter(|_| touch && held.is_none())
                .map(|field| (self.node_ref(field), now + HOLD)),
            link,
            start: at,
            touch,
        }
    }

    /// Where a point of the window is from the middle of an element, as that was laid out.
    pub(crate) fn tapped(&self, target: NodeRef, at: [f32; 2]) -> Option<Tapped> {
        let node = target.node;
        let [x, y] = self.content_at(self.space_of(node), at)?;
        let frame = self.nodes.frames[node];
        Some(Tapped {
            about: [x - frame.x - frame.w / 2.0, y - frame.y - frame.h / 2.0],
            size: [frame.w, frame.h],
        })
    }
}
