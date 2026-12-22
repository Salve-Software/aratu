//! Motion told to the scene all at once, when all it does is move what is mounted.

use std::rc::Rc;
use std::time::{Duration, Instant};

use aratu_reactive::{Effect, Signal, untrack};
use aratu_scene::{LayerId, Placement, Scene, Track};

use super::bindings::Motion;
use super::glide::Glide;
use super::placing::flush;
use super::{Host, with};
use crate::animation::{self, Course};
use crate::clock;
use crate::spring::Responses;

/// Time between the placements worked out ahead: a frame at 120 Hz.
pub(super) const BAKE_STEP: Duration = Duration::from_nanos(8_333_333);
/// Placements worked out for one layer at most: five seconds of them.
pub(super) const MOST_STEPS: u32 = 600;
/// Frames told one by one after the motion turned out to be more than can be told.
const HOPELESS: u8 = 30;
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
    stretch: Option<[f32; 2]>,
    lag: Option<f32>,
}

impl Motion {
    pub(super) fn read(&self) -> Pose {
        Pose {
            offset: self.offset.as_ref().map(|by| by()),
            opacity: self.opacity.as_ref().map(|opacity| opacity()),
            scale: self.scale.as_ref().map(|by| by()),
            rotation: self.rotation.as_ref().map(|radians| radians()),
            slide: self.slide.as_ref().map(|by| by()),
            stretch: self.stretch.as_ref().map(|by| by()),
            lag: self.lag.map(|lag| lag.get()),
        }
    }
}

/// A pane that moves by itself, and what tells where to.
type Mover = (usize, Rc<Motion>);

/// Where a pane's layers go, the one of its box and its scroll indicator's, a step at a time.
struct Path {
    pane: usize,
    places: Vec<Placement>,
    stretched: Vec<Placement>,
    thumb: Vec<Placement>,
}

/// What moves with no layout, and how much of that the scene was told ahead.
#[derive(Default)]
pub(super) struct Motions {
    pub(super) by_pane: Vec<Option<(Effect, Rc<Motion>)>>,
    pub(super) baked: Vec<(usize, Rc<Motion>)>,
    pub(super) glides: Vec<Glide>,
    pub(super) strayed: bool,
    pub(super) restless: u8,
    pub(super) sharpen_at: Option<Instant>,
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
        if let Some(by) = pose.stretch {
            self.set_stretch(pane, by);
        }
        if let Some(by) = pose.lag {
            self.set_lag(pane, by);
        }
    }

    /// Keeps what moves a pane next to the effect that does it.
    pub(super) fn keep_motion(&mut self, pane: usize, effect: Effect, motion: Rc<Motion>) {
        if self.motions.by_pane.len() <= pane {
            self.motions.by_pane.resize_with(pane + 1, || None);
        }
        self.motions.by_pane[pane] = Some((effect, motion));
    }

    fn mover(&self, reader: Effect) -> Option<Mover> {
        let mut motions = self.motions.by_pane.iter().enumerate();
        motions.find_map(|(pane, kept)| {
            let (effect, motion) = kept.as_ref()?;
            (*effect == reader).then(|| (pane, Rc::clone(motion)))
        })
    }

    /// The panes that go where `moved` ones do, each after the one it is in; `None` for too many.
    fn paths(&self, moved: &[usize]) -> Option<Vec<Path>> {
        let mut goes = vec![false; self.panes.all.len()];
        let mut paths = Vec::new();
        for &pane in &self.panes.order {
            goes[pane] = moved.contains(&pane) || (pane != 0 && goes[self.panes[pane].parent]);
            if goes[pane] {
                paths.push(Path {
                    pane,
                    places: Vec::new(),
                    stretched: Vec::new(),
                    thumb: Vec::new(),
                });
            }
        }
        (paths.len() <= MOST_PANES).then_some(paths)
    }

    /// Adds to each path where its pane is with these poses, off the pixel grid on the way.
    fn trace(
        &mut self,
        movers: &[Mover],
        poses: &[Pose],
        paths: &mut [Path],
        now: Instant,
        at_rest: bool,
    ) {
        let scale = self.view.2;
        for ((pane, _), pose) in movers.iter().zip(poses) {
            self.pose(*pane, pose);
        }
        for path in paths {
            let viewport = self.settle_pane(path.pane, scale, at_rest);
            let pane = &self.panes[path.pane];
            path.places.push(pane.placement());
            path.stretched
                .extend(pane.stretched().map(|(_, place)| place));
            if let (Some(thumb), Some(viewport)) = (&pane.indicator, viewport) {
                thumb.follow(pane, now);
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
            false => scene.play_track(layer, Track::new(start, BAKE_STEP, places)),
        };
        for path in paths {
            let pane = &self.panes[path.pane];
            for layer in pane.layers.iter() {
                send(layer, &path.places);
            }
            if let Some(stretch) = &pane.stretch {
                send(stretch.layer, &path.stretched);
            }
            if let Some(thumb) = &pane.indicator {
                send(thumb.layer, &path.thumb);
            }
        }
        self.due.scroll = false;
    }
}

/// Whether the scene was told where something that still moves will be.
pub(crate) fn is_told() -> bool {
    animation::is_baked() || with(|host| !host.motions.glides.is_empty())
}

/// What reads the signals that move by themselves, if all of it is the motion of some element.
fn movers(courses: &[(Signal<f32>, Course, f64)], coasting: &[usize]) -> Option<Vec<Mover>> {
    let mut readers = Vec::new();
    for (signal, ..) in courses {
        readers.extend(signal.readers()?);
    }
    for pane in coasting {
        let (position, tie) = with(|host| (host.panes[*pane].position, host.panes[*pane].tie));
        let Some(position) = position else { continue };
        let others = position.readers()?.into_iter();
        readers.extend(others.filter(|reader| Some(*reader) != tie));
    }
    let mut movers: Vec<Mover> = Vec::new();
    for reader in readers {
        let mover = with(|host| host.mover(reader))?;
        if movers.iter().all(|(pane, _)| *pane != mover.0) {
            movers.push(mover);
        }
    }
    Some(movers)
}

/// Tells the scene all of the running motion, if all it does is move what is mounted.
pub(crate) fn bake(scene: &mut Scene) -> bool {
    let courses = animation::courses();
    let Some(coasting) = with(|host| host.is_calm().then(|| host.coasting()).flatten()) else {
        return false;
    };
    if (courses.is_empty() && coasting.is_empty()) || is_told() {
        return false;
    }
    let after = |step: u32| f64::from(step) * BAKE_STEP.as_secs_f64();
    let over = |step: u32| {
        let mut courses = courses.iter();
        courses.all(|(_, course, elapsed)| course.at(elapsed + after(step)).over)
    };
    let start = clock::now();
    if movers(&courses, &coasting).is_none() || !with(|host| host.foresee(&coasting, start)) {
        return false;
    }
    if !coasting.is_empty() {
        mount_ahead(scene);
    }
    let rest = (1..MOST_STEPS).find(|step| over(*step));
    let told = rest
        .zip(movers(&courses, &coasting))
        .and_then(|(rest, movers)| {
            let moved = movers.iter().map(|(pane, _)| *pane);
            let moved: Vec<usize> = moved.chain(coasting).collect();
            Some((rest, with(|host| host.paths(&moved))?, movers))
        });
    let Some((rest, mut paths, movers)) = told else {
        thaw();
        with(|host| host.motions.restless = HOPELESS);
        return false;
    };
    let glides = with(|host| std::mem::take(&mut host.motions.glides));
    let last = glides.iter().map(Glide::steps).fold(rest, u32::max);
    let mut responses = Responses::default();
    let mut lasts = vec![last; courses.len()];
    for path in &mut paths {
        path.places.reserve_exact(last as usize + 1);
    }
    for step in 0..=last {
        for ((signal, course, elapsed), lasts) in courses.iter().zip(&mut lasts) {
            let moment = course.at_among(elapsed + after(step), &mut responses);
            signal.set_untracked(moment.value);
            if moment.over {
                *lasts = step.min(*lasts);
            }
        }
        for (position, scrolled) in with(|host| host.put(&glides, step)) {
            position.set_untracked(scrolled);
        }
        let read = |(_, motion): &Mover| untrack(|| motion.read());
        let poses: Vec<Pose> = movers.iter().map(read).collect();
        let now = start + BAKE_STEP * step;
        with(|host| host.trace(&movers, &poses, &mut paths, now, step == last));
    }
    with(|host| {
        for path in &paths {
            host.note_growth(path.pane);
        }
        host.play(scene, paths, start);
        host.motions.baked = movers;
        host.motions.glides = glides;
        host.light(scene, host.view.2);
    });
    animation::set_baked(start, lasts.into_iter().map(|steps| BAKE_STEP * steps));
    with(|host| {
        host.place_handles(scene, host.view.2);
        host.place_mark(scene, host.view.2);
    });
    catch_up(start);
    true
}

/// Mounts the rows that gliding lists are about to show, before the scene is told of the glide.
fn mount_ahead(scene: &mut Scene) {
    let (width, height, scale) = with(|host| {
        host.due.scroll = false;
        host.view
    });
    flush(scene, width, height, scale);
}

/// Puts the signals of what the scene takes along where they are now, for whoever reads them next.
pub(crate) fn catch_up(now: Instant) {
    animation::catch_up(now);
    for (position, scrolled) in with(|host| host.catch_up_glides(now)) {
        position.set_untracked(scrolled);
    }
}

/// Takes the motion back from the scene: panes are again where they show, told by frames.
pub(crate) fn thaw() {
    thaw_at(clock::now());
}

pub(crate) fn thaw_at(now: Instant) {
    if !is_told() {
        return;
    }
    animation::take_back(now);
    for (position, scrolled) in with(|host| host.take_back_glides(now)) {
        position.set_untracked(scrolled);
    }
    for (pane, motion) in with(|host| std::mem::take(&mut host.motions.baked)) {
        let pose = untrack(|| motion.read());
        with(|host| {
            if host.motions.by_pane.get(pane).is_some_and(Option::is_some) {
                host.pose(pane, &pose);
                host.due.scroll = true;
            }
        });
    }
}
