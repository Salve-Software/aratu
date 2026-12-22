//! What a pointer does to what is under it: taps, presses, holds, pans and scrolls.

pub(crate) mod aims;
pub(crate) mod drags;
pub(crate) mod listeners;
pub(crate) mod pans;

use aratu_scene::Scene;
use aratu_shell::Pointer;

use super::links::tap_link;
use super::nodes::NodeRef;
use super::pinches::Pinching;
use super::{Host, with};
use aims::{Aim, Presses, Tapped};
use drags::{Drag, Follower, Moved};
use listeners::{Told, call, set_pressed, tap, tappable_at, tell};
use pans::{Pan, PanPhase};

/// A pointer that is down: where and over what, what it is about to do, and what follows it.
pub(crate) struct Finger {
    pub(super) pointer: Pointer,
    pub(super) at: [f32; 2],
    pub(super) hit: Option<usize>,
    selects: bool,
    aim: Aim,
    pub(crate) drag: Option<Drag>,
}

impl Finger {
    /// One that went down at a point, with nothing to do yet.
    pub(super) fn new(pointer: Pointer, at: [f32; 2]) -> Self {
        Self {
            pointer,
            at,
            hit: None,
            selects: false,
            aim: Aim::default(),
            drag: None,
        }
    }

    /// The pane the pointer scrolls now.
    fn scrolls(&self) -> Option<usize> {
        match self.follower() {
            Some(Follower::Pane(pane)) => Some(pane),
            _ => None,
        }
    }

    pub(super) fn follower(&self) -> Option<Follower> {
        self.drag.as_ref()?.follower
    }
}

/// What a pointer left when it lifted: content that coasts, and a field that takes text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Lifted {
    pub(crate) coasting: bool,
    pub(crate) field: bool,
}

/// The pointers that are down, and the last presses there were.
#[derive(Default)]
pub(super) struct Pointers {
    pub(super) fingers: Vec<Finger>,
    pub(super) pinch: Option<Pinching>,
    pub(super) last_presses: Presses,
}

/// What a pointer that lifted by itself leaves to do outside the host.
struct Release {
    lifted: Lifted,
    aim: Aim,
    panned: Option<(NodeRef, Pan)>,
    twice: Option<(NodeRef, Tapped)>,
}

impl Release {
    /// Lets go of what was pressed or panned, and taps what is still under the pointer.
    fn finish(self, scene: &Scene, at: [f32; 2]) {
        tell(Told::of_one(self.aim.press, self.panned));
        if let Some(target) = self.aim.tap
            && tappable_at(scene, at[0], at[1]) == Some(target)
        {
            tap(target);
        }
        let link_there = |host: &mut Host| host.link_at(host.node_at(scene, at[0], at[1])?, at);
        if let Some(link) = self.aim.link
            && with(link_there) == Some(link)
        {
            tap_link(link);
        }
        if let Some((target, tapped)) = self.twice {
            call(
                target,
                |host| &mut host.listeners.doubles,
                |tap| tap(tapped),
            );
        }
    }
}

/// Shows what it presses, unless it stopped a coast; a mouse focuses a field, `true` if it writes.
pub(crate) fn finger_down(scene: &mut Scene, pointer: Pointer, at: [f32; 2], now: f64) -> bool {
    let touch = pointer != Pointer::Mouse;
    let (field, pressed) = with(|host| {
        host.pointers
            .fingers
            .retain(|finger| finger.pointer != pointer);
        let mut finger = Finger::new(pointer, at);
        if touch && host.grab_handle(at) {
            finger.selects = true;
            host.pointers.fingers.push(finger);
            return (false, None);
        }
        if !touch {
            host.put_handles_away();
        }
        let field = !touch && host.press_text(scene, at, false, now);
        finger.selects = field && host.pointers.last_presses.count == 1;
        if !touch {
            host.fields.selecting = host.fields.focused.filter(|_| finger.selects);
        }
        finger.hit = host.node_at(scene, at[0], at[1]);
        let (drag, caught) = host.drag_from(scene, finger.hit, at, touch, now);
        finger.drag = drag;
        finger.aim = match finger.hit.filter(|_| !caught) {
            Some(hit) => host.aim(scene, hit, at, touch, now),
            None => Aim {
                start: at,
                touch: touch && !caught,
                ..Aim::default()
            },
        };
        let pressed = finger.aim.press;
        host.pointers.fingers.push(finger);
        host.meet();
        (field && host.writing().is_some(), pressed)
    });
    set_pressed(pressed, true);
    field
}

/// The pointer moved; once something follows it, it neither taps nor shows anything pressed.
pub(crate) fn finger_move(pointer: Pointer, to: [f32; 2], now: f64) {
    let told = with(|host| {
        let mut fingers = host.pointers.fingers.iter();
        let index = fingers.position(|finger| finger.pointer == pointer)?;
        let mut finger = host.pointers.fingers.remove(index);
        finger.at = to;
        let told = host.finger_moved(&mut finger, now);
        host.pointers.fingers.insert(index, finger);
        Some(told)
    });
    tell(told.unwrap_or_default());
}

/// Lets go of what was pressed or panned, and taps; a finger that did not drag focuses a field.
pub(crate) fn finger_up(scene: &Scene, pointer: Pointer, at: [f32; 2], now: f64) -> Lifted {
    const STILL: Lifted = Lifted {
        coasting: false,
        field: false,
    };
    let finger = with(|host| {
        let mut fingers = host.pointers.fingers.iter();
        let index = fingers.position(|finger| finger.pointer == pointer)?;
        Some(host.pointers.fingers.remove(index))
    });
    let Some(finger) = finger else { return STILL };
    if finger.selects
        && let Some(from_hold) = with(Host::let_go_of_handle)
    {
        return Lifted {
            field: from_hold && with(|host| host.writing().is_some()),
            ..STILL
        };
    }
    if let Some(told) = with(|host| host.pinch_ended(scene, pointer, now)) {
        set_pressed(finger.aim.press, false);
        tell(told);
        return STILL;
    }
    let release = with(|host| host.lift(scene, finger, at, now));
    let lifted = release.lifted;
    release.finish(scene, at);
    lifted
}

/// The system took the pointers away: nothing is tapped or thrown. `true` when content springs back.
pub(crate) fn pointer_cancel() -> bool {
    let pinched = with(Host::pinch_cancelled);
    let mut springs = false;
    for finger in with(|host| std::mem::take(&mut host.pointers.fingers)) {
        let (returning, panned) = with(|host| {
            if finger.selects {
                host.stop_selecting();
                host.let_go_of_handle();
            }
            host.drag_cancel(finger.drag)
        });
        springs |= returning;
        tell(Told::of_one(finger.aim.press, panned));
    }
    tell(Told::of_pinch(pinched));
    springs
}

/// When a pointer that is down becomes a long press.
pub(crate) fn hold_due() -> Option<f64> {
    with(|host| {
        let due = host.pointers.fingers.iter().filter_map(|finger| {
            let element = finger.aim.hold.map(|(_, due)| due);
            element.or(finger.aim.text.map(|(_, due)| due))
        });
        due.min_by(f64::total_cmp)
    })
}

/// Tells what is under a pointer that it has been held long enough, and no tap follows; `true` then.
pub(crate) fn hold(now: f64) -> bool {
    let held = with(|host| {
        let is_due = |aimed: &Option<(NodeRef, f64)>| aimed.is_some_and(|(_, due)| now >= due);
        let mut fingers = host.pointers.fingers.iter();
        let index = fingers.position(|finger| {
            let aim = &finger.aim;
            is_due(&aim.hold) || is_due(&aim.text)
        })?;
        let mut finger = host.pointers.fingers.remove(index);
        let aim = std::mem::take(&mut finger.aim);
        let text = aim.text.filter(|_| is_due(&aim.text));
        if let Some((field, _)) = text.filter(|(field, _)| host.holds(*field)) {
            (finger.drag, finger.selects) = (None, true);
            host.hold_text(field.node, aim.start);
        }
        host.pointers.fingers.insert(index, finger);
        let element = aim.hold.filter(|_| is_due(&aim.hold));
        Some((element.map(|(target, _)| target), aim.press))
    });
    let Some((target, pressed)) = held else {
        return false;
    };
    set_pressed(pressed, false);
    if let Some(target) = target {
        call(target, |host| &mut host.listeners.holds, |hold| hold());
    }
    true
}

impl Host {
    /// Goes on with what a pointer does from where it is now.
    fn finger_moved(&mut self, finger: &mut Finger, now: f64) -> Told {
        if finger.selects && self.select_along(finger.at) {
            return Told::default();
        }
        if let Some(told) = self.pinch_moved(finger, now) {
            return told;
        }
        let moved = self.drag_move(finger, now);
        if finger.aim.strays(finger.at) {
            (finger.aim.hold, finger.aim.text) = (None, None);
        }
        if moved == Moved::Nothing {
            return Told::default();
        }
        self.pinch_lost(finger);
        let panned = match moved {
            Moved::Panned(target, pan) => Some((target, pan)),
            _ => None,
        };
        Told::of_one(std::mem::take(&mut finger.aim).press, panned)
    }

    /// Lets go of what a pointer had, and finds what it was the tap of.
    fn lift(&mut self, scene: &Scene, finger: Finger, at: [f32; 2], now: f64) -> Release {
        if finger.selects {
            self.stop_selecting();
        }
        let (coasting, panned) = self.drag_end(finger.drag, now);
        let aim = finger.aim;
        let stays = !aim.strays(at);
        let before = self.selection_now();
        let field = aim.touch && stays && self.press_text(scene, at, true, now);
        if field {
            self.finger_left_text(before);
        }
        let again = stays && self.pointers.last_presses.count == 2;
        let twice = aim.twice.filter(|_| again);
        Release {
            lifted: Lifted {
                coasting,
                field: field && self.writing().is_some(),
            },
            panned,
            twice: twice.and_then(|target| Some((target, self.tapped(target, at)?))),
            aim,
        }
    }

    /// Two fingers took an element: what each did alone is over.
    pub(super) fn let_go_alone(&mut self, finger: &mut Finger, told: &mut Told, now: f64) {
        let second = usize::from(told.released[0].is_some());
        told.released[second] = std::mem::take(&mut finger.aim).press;
        let drag = finger.drag.take();
        let panned = drag.as_ref().and_then(|drag| match drag.follower {
            Some(Follower::Pan(target)) if self.holds(target) => {
                let mut pan = self.pan(PanPhase::Released, target, drag, now);
                pan.speed = [0.0, 0.0];
                Some((target, pan))
            }
            _ => None,
        });
        if panned.is_none() {
            self.drag_cancel(drag);
        }
        let second = usize::from(told.panned[0].is_some());
        told.panned[second] = panned;
    }

    /// Has the finger that is left of two go on by itself, with nothing to tap.
    pub(super) fn go_on_alone(&mut self, scene: &Scene, pointer: Pointer, now: f64) {
        let mut fingers = self.pointers.fingers.iter();
        let Some(index) = fingers.position(|finger| finger.pointer == pointer) else {
            return;
        };
        let Finger { hit, at, .. } = self.pointers.fingers[index];
        let (drag, _) = self.drag_from(scene, hit, at, true, now);
        self.pointers.fingers[index].drag = drag;
    }
}
