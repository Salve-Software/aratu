//! What fingers do to a map.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use aratu_geo::Place;
use aratu_ui::{
    Element, Pan, PanAxis, PanPhase, Pinch, Signal, Touch, TouchHolder, TouchPhase, signal,
};

use crate::camera::MapCamera;
use crate::look::Look;
use crate::motion::{Motion, Way};

// Below it two fingers that spread do not turn the map, which few want and all do by mistake.
const TURN_BEGINS_AT: f64 = 0.2;
const NORTH_IS_NEAR: f64 = 0.12;
const MOVES_FROM: f32 = 10.0;
const POINTS_OF_A_ZOOM: f64 = 128.0;
const LONGEST_TAP: Duration = Duration::from_millis(350);

#[derive(Clone, Copy, PartialEq)]
struct Held {
    look: Look,
    turns_from: Option<f64>,
}

#[derive(Clone, Copy)]
struct Hands {
    camera: MapCamera,
    held: Signal<Option<Held>>,
}

impl Hands {
    fn hold(self) -> Held {
        if let Some(held) = self.held.get_untracked() {
            return held;
        }
        self.camera.stop();
        let held = Held {
            look: self.camera.look.get_untracked(),
            turns_from: None,
        };
        self.held.set(Some(held));
        held
    }

    fn let_go(self, speed: [f32; 2]) {
        self.held.set(None);
        let look = self.camera.look.get_untracked();
        if let Some(motion) = Motion::thrown(look, speed) {
            self.camera.begin(motion);
        }
    }

    fn drag(self, pan: Pan) {
        let held = self.hold();
        match pan.phase {
            PanPhase::Moved => self.camera.turn(held.look.dragged(pan.by.map(f64::from))),
            PanPhase::Released => self.let_go(pan.speed),
            PanPhase::Cancelled => self.held.set(None),
        }
    }

    fn spread(self, pinch: Pinch) {
        let mut held = self.hold();
        let turn = f64::from(pinch.turn);
        if held.turns_from.is_none() && turn.abs() > TURN_BEGINS_AT {
            held.turns_from = Some(TURN_BEGINS_AT.copysign(turn));
            self.held.set(Some(held));
        }
        let turn = held.turns_from.map_or(0.0, |from| turn - from);
        let zoom = held.look.zoom + f64::from(pinch.scale).max(1e-3).log2();
        let about = pinch.about.map(f64::from);
        let look = held
            .look
            .turned_about(about, zoom, held.look.bearing - turn);
        match pinch.phase {
            PanPhase::Moved => self.camera.turn(look.dragged(pinch.by.map(f64::from))),
            PanPhase::Released if self.is_nearly_north() => {
                self.held.set(None);
                self.camera.turn_to(0.0);
            }
            PanPhase::Released => self.let_go(pinch.speed),
            PanPhase::Cancelled => self.held.set(None),
        }
    }

    fn is_nearly_north(self) -> bool {
        let bearing = self.camera.look.get_untracked().bearing;
        let turn = bearing.sin().atan2(bearing.cos());
        turn != 0.0 && turn.abs() < NORTH_IS_NEAR
    }

    fn step(self, zooms: f64, about: [f32; 2], was_going_to: Option<Look>) {
        let camera = self.camera;
        camera.stop();
        let look = camera.look.get_untracked();
        let to = was_going_to.unwrap_or(look);
        let to = to.turned_about(about.map(f64::from), to.zoom + zooms, to.bearing);
        camera.begin(Motion::Way(Way::new(look, to, camera.room.get_untracked())));
    }
}

#[derive(Default)]
struct Fingers {
    down: Vec<(u32, [f32; 2])>,
    most: usize,
    taps: u32,
    has_moved: bool,
    has_stopped_it: bool,
    was_going_to: Option<Look>,
    zooms: Option<(Look, [f32; 2])>,
    between: [f32; 2],
}

fn from_middle(touch: Touch, at: [f32; 2]) -> [f32; 2] {
    [0, 1].map(|side| at[side] - touch.size[side] / 2.0)
}

impl Fingers {
    fn is_a_tap(&self) -> bool {
        self.most == 1 && !self.taps.is_multiple_of(2) && !self.has_stopped_it
    }

    fn began(&mut self, touch: Touch, camera: MapCamera) {
        if self.down.is_empty() {
            let goes_to = camera.end_of_way().filter(|_| camera.is_moving());
            *self = Self {
                taps: touch.taps,
                has_stopped_it: goes_to.is_some(),
                was_going_to: goes_to.or(self.was_going_to).filter(|_| touch.taps > 1),
                ..Self::default()
            };
            camera.stop();
        }
        self.down.push((touch.finger, touch.at));
        self.most = self.most.max(self.down.len());
    }

    fn moved(&mut self, touch: Touch, camera: MapCamera) -> bool {
        let mut down = self.down.iter();
        let Some((_, from)) = down.find(|(finger, _)| *finger == touch.finger) else {
            return false;
        };
        let [across, down] = [0, 1].map(|side| touch.at[side] - from[side]);
        self.has_moved |= across.hypot(down) >= MOVES_FROM;
        let zooms = self.has_moved && self.most == 1 && self.taps.is_multiple_of(2);
        if !zooms || touch.holder == TouchHolder::Other {
            return false;
        }
        let about = from_middle(touch, *from).map(f64::from);
        let look = || (camera.look.get_untracked(), touch.at);
        let (look, from) = *self.zooms.get_or_insert_with(look);
        let zooms = f64::from(touch.at[1] - from[1]) / POINTS_OF_A_ZOOM;
        camera.turn(look.turned_about(about, look.zoom + zooms, look.bearing));
        true
    }

    // Returns where two fingers tapped.
    fn ended(&mut self, touch: Touch) -> Option<[f32; 2]> {
        let mut down = self.down.iter();
        let index = down.position(|(finger, _)| *finger == touch.finger)?;
        let (_, at) = self.down.remove(index);
        match self.down[..] {
            [(_, other)] => {
                self.between = [0, 1].map(|side| f32::midpoint(at[side], other[side]));
                None
            }
            [] => {
                let is_tap = self.most == 2 && !self.has_moved && touch.time < LONGEST_TAP;
                is_tap.then(|| from_middle(touch, self.between))
            }
            _ => None,
        }
    }
}

pub(crate) fn moved_by_hand(
    map: Element,
    camera: MapCamera,
    on_tap: Option<Box<dyn FnMut(Place)>>,
) -> Element {
    let held = signal(None);
    let hands = Hands { camera, held };
    let fingers = Rc::new(RefCell::new(Fingers::default()));
    let (tapping, tapped) = (Rc::clone(&fingers), Rc::clone(&fingers));
    let map = map
        .on_touch_within(move |touch: Touch| {
            let mut fingers = fingers.borrow_mut();
            match touch.phase {
                TouchPhase::Began => fingers.began(touch, camera),
                TouchPhase::Moved => return fingers.moved(touch, camera),
                TouchPhase::Ended => {
                    if let Some(between) = fingers.ended(touch) {
                        hands.step(-1.0, between, fingers.was_going_to);
                    }
                }
                TouchPhase::Cancelled => *fingers = Fingers::default(),
            }
            false
        })
        .on_pan(PanAxis::Any, move |pan| hands.drag(pan))
        .on_pinch(move |pinch| hands.spread(pinch))
        .on_double_tap(move |tap| hands.step(1.0, tap.about, tapped.borrow().was_going_to))
        .contain_drags();
    let Some(mut tap) = on_tap else {
        return map;
    };
    map.on_tap_at(move |at| {
        if tapping.borrow().is_a_tap() {
            tap(camera.place_from_middle(at.about));
        }
    })
}
