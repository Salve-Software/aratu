//! Bakes running animations into tracks that the backend plays without the app.

use std::rc::Rc;
use std::time::{Duration, Instant};

use aratu_reactive::{Effect, Signal, untrack};
use aratu_scene::{LayerId, Placement, Rect, Scene, Track};

use super::bindings::ReactiveMotion;
use super::culling::{overlap, thrice};
use super::flush::flush;
use super::glide::Glide;
use super::{Host, with};
use crate::animation::{self, Trajectory};
use crate::clock;
use crate::spring::Responses;

pub(super) const BAKE_STEP: Duration = Duration::from_nanos(8_333_333);
pub(super) const MAX_BAKED_STEPS: u32 = 600;
const MIN_LOOP_STEPS: u32 = 120;
const UNSEEN_LOOP_SPAN: Duration = Duration::from_hours(1);
const FRAMES_UNTIL_RETRY: u8 = 30;
const MAX_BAKED_PANES: usize = 64;

#[derive(Clone, Copy, Default)]
pub(super) struct MotionValues {
    offset: Option<[f32; 2]>,
    opacity: Option<f32>,
    scale: Option<f32>,
    rotation: Option<f32>,
    slide: Option<[f32; 2]>,
    stretch: Option<[f32; 2]>,
    closed: Option<f32>,
    lag: Option<f32>,
    progress: Option<f32>,
}

impl ReactiveMotion {
    pub(super) fn read(&self) -> MotionValues {
        MotionValues {
            offset: self.offset.as_ref().map(|by| by()),
            opacity: self.opacity.as_ref().map(|opacity| opacity()),
            scale: self.scale.as_ref().map(|by| by()),
            rotation: self.rotation.as_ref().map(|radians| radians()),
            slide: self.slide.as_ref().map(|by| by()),
            stretch: self.stretch.as_ref().map(|by| by()),
            closed: self.closed.as_ref().map(|part| part()),
            lag: self.lag.map(Signal::get),
            progress: self.progress.as_ref().map(|progress| progress()),
        }
    }
}

type MovingPane = (usize, Rc<ReactiveMotion>);

struct PanePath {
    pane: usize,
    is_seen: bool,
    placements: Vec<Placement>,
    stretched: Vec<Placement>,
    indicator: Vec<Placement>,
}

#[derive(Default)]
pub(super) struct Motions {
    pub(super) by_pane: Vec<Option<(Effect, Rc<ReactiveMotion>)>>,
    pub(super) baked: Vec<(usize, Rc<ReactiveMotion>)>,
    pub(super) glides: Vec<Glide>,
    pub(super) may_retry: bool,
    pub(super) skip_frames: u8,
    pub(super) sharpen_at: Option<Instant>,
}

impl Host {
    pub(super) fn apply_motion(&mut self, pane: usize, values: &MotionValues) {
        if let Some(by) = values.offset {
            self.set_offset(pane, by);
        }
        if let Some(opacity) = values.opacity {
            self.set_opacity(pane, opacity);
        }
        if let Some(by) = values.scale {
            self.set_scale(pane, by);
        }
        if let Some(radians) = values.rotation {
            self.set_rotation(pane, radians);
        }
        if let Some(by) = values.slide {
            self.set_slide(pane, by);
        }
        if let Some(by) = values.stretch {
            self.set_stretch(pane, by);
        }
        if let Some(part) = values.closed {
            self.set_closed(pane, part);
        }
        if let Some(by) = values.lag {
            self.set_lag(pane, by);
        }
        if let Some(progress) = values.progress {
            self.set_progress(pane, progress);
        }
    }

    pub(super) fn set_motion(&mut self, pane: usize, effect: Effect, motion: Rc<ReactiveMotion>) {
        if self.motions.by_pane.len() <= pane {
            self.motions.by_pane.resize_with(pane + 1, || None);
        }
        self.motions.by_pane[pane] = Some((effect, motion));
    }

    fn moving_pane(&self, reader: Effect) -> Option<MovingPane> {
        let mut motions = self.motions.by_pane.iter().enumerate();
        motions.find_map(|(pane, kept)| {
            let (effect, motion) = kept.as_ref()?;
            (*effect == reader).then(|| (pane, Rc::clone(motion)))
        })
    }

    fn moving_paths(&mut self, scene: &mut Scene, moved: &[usize]) -> Option<Vec<PanePath>> {
        for pane in moved {
            self.first_layer(scene, *pane);
        }
        let mut is_moving = vec![false; self.panes.all.len()];
        let mut paths = Vec::new();
        for &pane in &self.panes.order {
            is_moving[pane] =
                moved.contains(&pane) || (pane != 0 && is_moving[self.panes[pane].parent]);
            if is_moving[pane] {
                paths.push(PanePath {
                    pane,
                    is_seen: true,
                    placements: Vec::new(),
                    stretched: Vec::new(),
                    indicator: Vec::new(),
                });
            }
        }
        let is_drawn = |path: &&PanePath| self.panes[path.pane].layers.first.is_some();
        let drawn = paths.iter().filter(is_drawn).count();
        (drawn <= MAX_BAKED_PANES).then_some(paths)
    }

    fn record_step(
        &mut self,
        moving: &[MovingPane],
        values: &[MotionValues],
        paths: &mut [PanePath],
        now: Instant,
        at_rest: bool,
    ) {
        let scale = self.view.2;
        for ((pane, _), values) in moving.iter().zip(values) {
            self.apply_motion(*pane, values);
        }
        for path in paths {
            let viewport = self.resolve_pane(path.pane, scale, at_rest);
            let (pane, corner) = (&self.panes[path.pane], self.panes.corner(path.pane));
            path.placements.push(pane.placement(corner));
            path.stretched
                .extend(pane.box_placement(corner).map(|(_, place)| place));
            if let (Some(indicator), Some(viewport)) = (&pane.indicator, viewport) {
                indicator.follow(pane, now);
                path.indicator
                    .push(indicator.placement(pane, viewport, scale));
            }
        }
    }

    fn find_seen(&self, paths: &mut [PanePath]) {
        let mut unseen = Vec::new();
        for path in paths {
            let pane = &self.panes[path.pane];
            let is_as_its_parent = pane.node.is_none() && pane.carried.is_none();
            path.is_seen = !(is_as_its_parent && unseen.contains(&pane.parent))
                && self.is_ever_seen(path.pane, &path.placements);
            if !path.is_seen {
                unseen.push(path.pane);
            }
        }
    }

    fn is_ever_seen(&self, pane: usize, places: &[Placement]) -> bool {
        let window = Rect::new(0.0, 0.0, self.view.0, self.view.1);
        let carried = self.panes[pane].carried;
        let [left, top] = self.panes.corner(pane);
        let content = carried.map(|node| {
            let content = thrice(self.bounds_with_children(node));
            content.at(content.x - left, content.y - top)
        });
        places.iter().any(|place| {
            let seen = match content {
                Some(content) => place.visible_bounds(content),
                None => place.clip.or(Some(window)).filter(|_| place.opacity > 0.0),
            };
            seen.is_some_and(|seen| overlap(seen, window))
        })
    }

    fn bounds_with_children(&self, node: usize) -> Rect {
        let mut bounds = self.nodes.frames[node];
        let mut inside = vec![node];
        while let Some(node) = inside.pop() {
            bounds = bounds.union(self.nodes.frames[node]);
            let pane = self.panes.of_node[node];
            if pane.is_none_or(|pane| self.panes[pane].node.is_none()) {
                inside.extend(self.nodes.tree.children(node));
            }
        }
        bounds
    }

    fn play_paths(&mut self, scene: &mut Scene, paths: Vec<PanePath>, start: Instant) {
        let mut send = |layer: LayerId, places: &[Placement], is_seen: bool| {
            if !is_seen || places.windows(2).all(|pair| pair[0] == pair[1]) {
                scene[layer].place(places[0]);
            } else {
                scene.play_track(layer, Track::new(start, BAKE_STEP, places));
            }
        };
        for path in paths {
            let pane = &self.panes[path.pane];
            for layer in pane.layers.iter() {
                send(layer, &path.placements, path.is_seen);
            }
            if let Some(stretch) = &pane.stretch {
                send(stretch.layer, &path.stretched, path.is_seen);
            }
            if let Some(indicator) = &pane.indicator {
                send(indicator.layer, &path.indicator, path.is_seen);
            }
        }
        self.pending.scroll = false;
    }
}

pub(crate) fn is_baked() -> bool {
    animation::has_baked() || with(|host| !host.motions.glides.is_empty())
}

fn moving_panes(
    trajectories: &[(Signal<f32>, Trajectory, f64)],
    scrolling: &[usize],
) -> Option<Vec<MovingPane>> {
    let mut readers = Vec::new();
    for (signal, ..) in trajectories {
        readers.extend(signal.readers()?);
    }
    for pane in scrolling {
        let (position, tie) = with(|host| {
            (
                host.panes[*pane].position,
                host.panes[*pane].position_effect,
            )
        });
        let Some(position) = position else { continue };
        let others = position.readers()?.into_iter();
        readers.extend(others.filter(|reader| Some(*reader) != tie));
    }
    let mut moving: Vec<MovingPane> = Vec::new();
    for reader in readers {
        let pane_motion = with(|host| host.moving_pane(reader))?;
        if moving.iter().all(|(pane, _)| *pane != pane_motion.0) {
            moving.push(pane_motion);
        }
    }
    Some(moving)
}

pub(crate) fn bake(scene: &mut Scene) -> bool {
    let trajectories = animation::trajectories();
    let Some(scrolling) = with(|host| host.can_bake().then(|| host.panes_with_inertia()).flatten())
    else {
        return false;
    };
    if (trajectories.is_empty() && scrolling.is_empty()) || is_baked() {
        return false;
    }
    let after = |step: u32| f64::from(step) * BAKE_STEP.as_secs_f64();
    let over = |step: u32| {
        let mut trajectories = trajectories.iter();
        trajectories.all(|(_, trajectory, elapsed)| {
            trajectory.repeats() || trajectory.sample(elapsed + after(step)).is_over
        })
    };
    let start = clock::now();
    if moving_panes(&trajectories, &scrolling).is_none()
        || !with(|host| host.compute_glides(&scrolling, start))
    {
        return false;
    }
    if !scrolling.is_empty() {
        mount_ahead(scene);
    }
    let mut courses = trajectories.iter().map(|(_, trajectory, _)| trajectory);
    let first_step = if courses.clone().all(Trajectory::repeats) && scrolling.is_empty() {
        MAX_BAKED_STEPS - 1
    } else if courses.any(Trajectory::repeats) {
        MIN_LOOP_STEPS
    } else {
        1
    };
    let rest = (first_step..MAX_BAKED_STEPS).find(|step| over(*step));
    let plan = rest
        .zip(moving_panes(&trajectories, &scrolling))
        .and_then(|(rest, moving)| {
            let moved = moving.iter().map(|(pane, _)| *pane);
            let moved: Vec<usize> = moved.chain(scrolling).collect();
            let paths = with(|host| host.moving_paths(scene, &moved));
            Some((rest, paths?, moving))
        });
    let Some((rest, mut paths, moving)) = plan else {
        unbake();
        with(|host| host.motions.skip_frames = FRAMES_UNTIL_RETRY);
        return false;
    };
    let glides = with(|host| std::mem::take(&mut host.motions.glides));
    let last = glides.iter().map(Glide::steps).fold(rest, u32::max);
    let mut responses = Responses::default();
    let mut durations = vec![last; trajectories.len()];
    for path in &mut paths {
        path.placements.reserve_exact(last as usize + 1);
    }
    for step in 0..=last {
        for ((signal, trajectory, elapsed), durations) in trajectories.iter().zip(&mut durations) {
            let sample = trajectory.sample_shared(elapsed + after(step), &mut responses);
            signal.set_untracked(sample.value);
            if sample.is_over {
                *durations = step.min(*durations);
            }
        }
        for (position, scrolled) in with(|host| host.place_glides(&glides, step)) {
            position.set_untracked(scrolled);
        }
        let read = |(_, motion): &MovingPane| untrack(|| motion.read());
        let values: Vec<MotionValues> = moving.iter().map(read).collect();
        let now = start + BAKE_STEP * step;
        with(|host| host.record_step(&moving, &values, &mut paths, now, step == last));
    }
    let only_loops = trajectories
        .iter()
        .all(|(_, trajectory, _)| trajectory.repeats());
    let may_rest = with(|host| {
        for path in &paths {
            host.note_scale(path.pane);
        }
        host.find_seen(&mut paths);
        let may_rest = only_loops && glides.is_empty() && paths.iter().all(|path| !path.is_seen);
        host.play_paths(scene, paths, start);
        host.motions.baked = moving;
        host.motions.glides = glides;
        host.update_culling(scene, host.view.2);
        may_rest
    });
    let durations = durations.into_iter().map(|steps| {
        if may_rest {
            UNSEEN_LOOP_SPAN
        } else {
            BAKE_STEP * steps
        }
    });
    animation::set_baked(start, durations);
    with(|host| {
        host.place_handles(scene, host.view.2);
        host.place_focus_ring(scene, host.view.2);
    });
    update_signals(start);
    true
}

fn mount_ahead(scene: &mut Scene) {
    let (width, height, scale) = with(|host| {
        host.pending.scroll = false;
        host.view
    });
    flush(scene, width, height, scale);
}

pub(crate) fn update_signals(now: Instant) {
    animation::update_baked(now);
    for (position, scrolled) in with(|host| host.update_glides(now)) {
        position.set_untracked(scrolled);
    }
}

pub(crate) fn unbake() {
    unbake_at(clock::now());
}

pub(crate) fn unbake_at(now: Instant) {
    if !is_baked() {
        return;
    }
    animation::unbake(now);
    for (position, scrolled) in with(|host| host.unbake_glides(now)) {
        position.set_untracked(scrolled);
    }
    for (pane, motion) in with(|host| std::mem::take(&mut host.motions.baked)) {
        let values = untrack(|| motion.read());
        with(|host| {
            if host.motions.by_pane.get(pane).is_some_and(Option::is_some) {
                host.apply_motion(pane, &values);
                host.pending.scroll = true;
            }
        });
    }
    with(Host::place_shared_elements_now);
}
