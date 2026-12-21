//! Animations told to the scene all at once, when all they do is move what is mounted.

use std::rc::Rc;
use std::time::{Duration, Instant};

use aratu_reactive::{Effect, untrack};
use aratu_scene::{LayerId, Placement, Scene, Track};

use super::{Host, Motion, with};
use crate::animation;

/// Time between the placements worked out ahead: a frame at 120 Hz.
pub(crate) const BAKE_STEP: Duration = Duration::from_nanos(8_333_333);
/// Placements worked out for one layer at most: five seconds of them.
const MOST_STEPS: u32 = 600;
/// Panes moved at once past which telling each frame costs less than working them out.
const MOST_PANES: usize = 64;

/// How an element's own motion stands now, for the parts of it that react to signals.
#[derive(Clone, Copy, Default)]
pub(super) struct Pose {
    offset: Option<[f32; 2]>,
    opacity: Option<f32>,
    scale: Option<f32>,
    rotation: Option<f32>,
    slide: Option<[f32; 2]>,
}

impl Motion {
    pub(super) fn read(&self) -> Pose {
        Pose {
            offset: self.offset.as_ref().map(|by| by()),
            opacity: self.opacity.as_ref().map(|opacity| opacity()),
            scale: self.scale.as_ref().map(|by| by()),
            rotation: self.rotation.as_ref().map(|radians| radians()),
            slide: self.slide.as_ref().map(|by| by()),
        }
    }
}

/// A pane that moves by itself, and what tells where to.
type Mover = (usize, Rc<Motion>);

/// Where a pane's layers go, and its scroll indicator's, a step at a time.
struct Path {
    pane: usize,
    places: Vec<Placement>,
    thumb: Vec<Placement>,
}

impl Host {
    pub(super) fn pose(&mut self, pane: usize, pose: &Pose) {
        if let Some(by) = pose.offset {
            self.set_offset(pane, by);
        }
        if let Some(opacity) = pose.opacity {
            self.set_opacity(pane, opacity);
        }
        if let Some(by) = pose.scale {
            self.set_scale(pane, by);
        }
        if let Some(radians) = pose.rotation {
            self.set_rotation(pane, radians);
        }
        if let Some(by) = pose.slide {
            self.set_slide(pane, by);
        }
    }

    /// Keeps what moves a pane next to the effect that does it.
    pub(super) fn keep_motion(&mut self, pane: usize, effect: Effect, motion: Rc<Motion>) {
        if self.motions.len() <= pane {
            self.motions.resize_with(pane + 1, || None);
        }
        self.motions[pane] = Some((effect, motion));
    }

    fn mover(&self, reader: Effect) -> Option<Mover> {
        let mut motions = self.motions.iter().enumerate();
        motions.find_map(|(pane, kept)| {
            let (effect, motion) = kept.as_ref()?;
            (*effect == reader).then(|| (pane, Rc::clone(motion)))
        })
    }

    /// The panes that go where `movers` do, each after the one it is in; `None` for too many.
    fn paths(&self, movers: &[Mover]) -> Option<Vec<Path>> {
        let mut goes = vec![false; self.panes.len()];
        let mut paths = Vec::new();
        for &pane in &self.pane_order {
            let moved = movers.iter().any(|(mover, _)| *mover == pane);
            goes[pane] = moved || (pane != 0 && goes[self.panes[pane].parent]);
            if goes[pane] {
                paths.push(Path {
                    pane,
                    places: Vec::new(),
                    thumb: Vec::new(),
                });
            }
        }
        (paths.len() <= MOST_PANES).then_some(paths)
    }

    /// Adds to each path where its pane is with these poses, off the pixel grid on the way.
    fn trace(&mut self, movers: &[Mover], poses: &[Pose], paths: &mut [Path], at_rest: bool) {
        let scale = self.view.2;
        for ((pane, _), pose) in movers.iter().zip(poses) {
            self.pose(*pane, pose);
        }
        for path in paths {
            let viewport = self.settle_pane(path.pane, scale, at_rest);
            let pane = &self.panes[path.pane];
            path.places.push(pane.placement());
            if let (Some(thumb), Some(viewport)) = (&pane.indicator, viewport) {
                path.thumb.push(thumb.placement(pane, viewport, scale));
            }
        }
    }

    /// Sends the layers along their paths; one that stays where it is needs no track.
    fn play(&mut self, scene: &mut Scene, paths: Vec<Path>, start: Instant) {
        let mut send = |layer: LayerId, places: &[Placement]| match places
            .windows(2)
            .all(|pair| pair[0] == pair[1])
        {
            true => scene[layer].place(places[0]),
            false => scene.play(layer, Track::new(start, BAKE_STEP, places)),
        };
        for path in paths {
            let pane = &self.panes[path.pane];
            for layer in pane.layers.iter() {
                send(layer, &path.places);
            }
            if let Some(thumb) = &pane.indicator {
                send(thumb.layer, &path.thumb);
            }
        }
        self.scroll_dirty = false;
    }
}

/// Works out the running animations to their end and tells the scene, if every one of them only
/// moves what is mounted; until they end, or something changes, they need no frame.
pub(crate) fn bake(scene: &mut Scene) -> bool {
    let courses = animation::courses();
    if courses.is_empty() || animation::is_baked() {
        return false;
    }
    let mut movers: Vec<Mover> = Vec::new();
    for (signal, ..) in &courses {
        let Some(readers) = signal.readers() else {
            return false;
        };
        for reader in readers {
            let Some(mover) = with(|host| host.mover(reader)) else {
                return false;
            };
            if movers.iter().all(|(pane, _)| *pane != mover.0) {
                movers.push(mover);
            }
        }
    }
    let after = |step: u32| f64::from(step) * BAKE_STEP.as_secs_f64();
    let over = |step: u32| {
        let mut courses = courses.iter();
        courses.all(|(_, course, elapsed)| course.at(elapsed + after(step)).over)
    };
    let Some(last) = (1..MOST_STEPS).find(|step| over(*step)) else {
        return false;
    };
    let Some(mut paths) = with(|host| host.paths(&movers)) else {
        return false;
    };
    let start = Instant::now();
    for step in 0..=last {
        for (signal, course, elapsed) in &courses {
            signal.set_unseen(course.at(elapsed + after(step)).value);
        }
        let read = |(_, motion): &Mover| untrack(|| motion.read());
        let poses: Vec<Pose> = movers.iter().map(read).collect();
        with(|host| host.trace(&movers, &poses, &mut paths, step == last));
    }
    with(|host| {
        host.play(scene, paths, start);
        host.baked = movers;
    });
    animation::set_baked(start);
    animation::catch_up(start);
    true
}

/// Takes the animations back from the scene: panes are again where they show, told by frames.
pub(crate) fn thaw() {
    if !animation::is_baked() {
        return;
    }
    animation::take_back(Instant::now());
    for (pane, motion) in with(|host| std::mem::take(&mut host.baked)) {
        let pose = untrack(|| motion.read());
        with(|host| {
            if host.motions.get(pane).is_some_and(Option::is_some) {
                host.pose(pane, &pose);
                host.scroll_dirty = true;
            }
        });
    }
}
