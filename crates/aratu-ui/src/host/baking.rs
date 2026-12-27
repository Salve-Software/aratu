//! Bakes running animations into tracks that the backend plays without the app.

use std::rc::Rc;
use std::time::{Duration, Instant};

use aratu_reactive::{Effect, Signal, untrack};
use aratu_scene::{LayerId, Placement, Rect, Scene, Track};

use super::bindings::{Pose, only_paints};
use super::culling::{overlap, thrice};
use super::flush::flush;
use super::glide::Glide;
use super::moving::{Mover, Movers, Moving, Part, end_part};
use super::panes::marks::Marks;
use super::scrolling::needs_inertia_frames;
use super::{Host, keeping_rest, read, with};
use crate::animation::{self, BakedCourse, Trajectory};
use crate::clock;
use crate::spring::Responses;

pub(super) const BAKE_STEP: Duration = Duration::from_nanos(8_333_333);
pub(super) const MAX_BAKED_STEPS: u32 = 600;
const MIN_LOOP_STEPS: u32 = 120;
const UNSEEN_LOOP_SPAN: Duration = Duration::from_hours(1);
const FRAMES_UNTIL_RETRY: u8 = 30;
const MAX_BAKED_PANES: usize = 64;
const UNSEEN_PART_OF_A_STEP: f64 = 0.01;

type MovingPane = (usize, Rc<Moving>);
type Course = (Signal<f32>, Trajectory, f64);

struct PanePath {
    pane: usize,
    is_seen: bool,
    placements: Vec<Placement>,
    stretched: [Vec<Placement>; 2],
    thumbs: [Vec<Placement>; 2],
}

impl PanePath {
    fn goes_by_the_clock(&self) -> bool {
        self.thumbs.iter().any(|places| !places.is_empty())
    }

    fn repeat_until(&mut self, steps: usize) {
        for places in std::iter::once(&mut self.placements).chain(&mut self.stretched) {
            let turn = places.len();
            while turn > 0 && places.len() < steps {
                places.extend_from_within(..turn.min(steps - places.len()));
            }
        }
    }
}

#[derive(Default)]
pub(super) struct Motions {
    by_pane: Vec<Movers>,
    pub(super) baked: Vec<MovingPane>,
    pub(super) glides: Vec<Glide>,
    pub(super) may_retry: bool,
    pub(super) skip_frames: u8,
    pub(super) sharpen_at: Option<Instant>,
}

impl Motions {
    pub(super) fn first_effect(&self, pane: usize) -> Option<Effect> {
        Some(self.by_pane.get(pane)?.first()?.effect)
    }

    pub(super) fn forget(&mut self, pane: usize) {
        if let Some(movers) = self.by_pane.get_mut(pane) {
            movers.clear();
        }
    }

    pub(super) fn end(&mut self, pane: usize, part: Part, idle: &mut Vec<Effect>) {
        if let Some(movers) = self.by_pane.get_mut(pane) {
            end_part(movers, part, idle);
        }
    }

    // What tracks play, but for what has ended since.
    fn played(&self) -> Vec<MovingPane> {
        let still_moves = |(pane, moving): &&MovingPane| {
            let mut movers = self.by_pane.get(*pane).into_iter().flatten();
            movers.any(|mover| Rc::ptr_eq(&mover.moving, moving))
        };
        self.baked.iter().filter(still_moves).cloned().collect()
    }
}

impl Host {
    #[inline]
    pub(super) fn pose(&mut self, pane: usize, pose: Pose) {
        match pose {
            Pose::Offset(by) => self.set_offset(pane, by),
            Pose::Opacity(opacity) => self.set_opacity(pane, opacity),
            Pose::Scale(by) => self.set_scale(pane, by),
            Pose::Rotation(radians) => self.set_rotation(pane, radians),
            Pose::Slide(by) => self.set_slide(pane, by),
            Pose::ClipRadius(radius) => self.set_clip_radius(pane, radius),
            Pose::Layout(by) => self.set_layout_shift(pane, by),
            Pose::Closed(part) => self.set_closed(pane, part),
            Pose::Lag(by) => self.set_lag(pane, by),
            Pose::Progress(progress) => self.set_progress(pane, progress),
        }
    }

    pub(super) fn add_mover(&mut self, pane: usize, mover: Mover) {
        if self.motions.by_pane.len() <= pane {
            self.motions.by_pane.resize_with(pane + 1, Movers::new);
        }
        self.motions.by_pane[pane].push(mover);
        if let Some(node) = self.panes[pane].carried {
            self.drafts.expect_to_follow(node);
        }
    }

    fn moving_pane(&self, reader: Effect) -> Option<MovingPane> {
        let mut movers = self.motions.by_pane.iter().enumerate();
        movers.find_map(|(pane, movers)| {
            let mover = movers.iter().find(|mover| mover.effect == reader)?;
            Some((pane, Rc::clone(&mover.moving)))
        })
    }

    // What is hidden all the way has no path. It is placed once it shows.
    fn moving_paths(&mut self, scene: &mut Scene, moved: &[usize]) -> Option<Vec<PanePath>> {
        let mut is_moving = vec![false; self.panes.all.len()];
        for pane in moved {
            self.first_layer(scene, *pane);
            is_moving[*pane] = true;
        }
        self.place_needed_while_hidden();
        let mut is_hidden = vec![false; self.panes.all.len()];
        let mut paths = Vec::new();
        for &pane in &self.panes.order {
            let (around, is_moved) = (self.panes[pane].parent, is_moving[pane]);
            let hides = self.panes[pane].shown_opacity() == 0.0 && !is_moved;
            is_hidden[pane] = (hides || is_hidden[around]) && !self.panes.marks.is_needed(pane);
            is_moving[pane] = (is_moved || is_moving[around]) && !is_hidden[pane];
            if is_moving[pane] {
                paths.push(PanePath {
                    pane,
                    is_seen: true,
                    placements: Vec::new(),
                    stretched: Default::default(),
                    thumbs: Default::default(),
                });
            }
        }
        let is_drawn = |path: &&PanePath| self.panes[path.pane].layers.first.is_some();
        let drawn = paths.iter().filter(is_drawn).count();
        (drawn <= MAX_BAKED_PANES).then_some(paths)
    }

    fn record_step(
        &mut self,
        poses: &[(usize, Pose)],
        paths: &mut [PanePath],
        now: Instant,
        at_rest: bool,
    ) {
        let scale = self.view.2;
        for (pane, pose) in poses {
            self.pose(*pane, *pose);
        }
        for path in paths {
            let viewport = self.resolve_pane(path.pane, scale, at_rest);
            let (pane, corner) = (&self.panes[path.pane], self.panes.corner(path.pane));
            path.placements.push(pane.placement(corner));
            if pane.stretch.is_some() {
                let stretched = pane.stretched_placements(corner);
                for (all, place) in path.stretched.iter_mut().zip(stretched) {
                    all.extend(place.map(|(_, place)| place));
                }
            }
            let Some(viewport) = viewport else { continue };
            for way in pane.ways() {
                if let Some(thumb) = &way.indicator {
                    thumb.follow((pane, way), now);
                    let place = thumb.placement((pane, way), viewport, scale);
                    path.thumbs[way.axis as usize].push(place);
                }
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
                None => (place.clip_rect())
                    .or(Some(window))
                    .filter(|_| place.opacity > 0.0),
            };
            seen.is_some_and(|seen| overlap(seen, window))
        })
    }

    fn bounds_with_children(&self, node: usize) -> Rect {
        let mut bounds = self.nodes.frames[node];
        let mut inside = vec![node];
        while let Some(node) = inside.pop() {
            bounds = bounds.union(self.nodes.frames[node]);
            let pane = self.panes.of_node.get(node);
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
            for (layer, places) in pane.stretched_layers().into_iter().zip(&path.stretched) {
                if let Some(layer) = layer {
                    send(layer, places, path.is_seen);
                }
            }
            for way in pane.ways() {
                if let Some(thumb) = &way.indicator {
                    let places = &path.thumbs[way.axis as usize];
                    send(thumb.layer, places, path.is_seen);
                }
            }
            self.panes[path.pane].is_put_away = false;
            self.panes.marks.mark_now(path.pane, Marks::ASKED);
        }
        self.pending.scroll = false;
        self.panes.marks.forget_asked();
    }
}

pub(crate) fn is_baked() -> bool {
    animation::has_baked() || read(|host| !host.motions.glides.is_empty())
}

pub(crate) fn needs_frames() -> bool {
    animation::needs_frames() || needs_inertia_frames()
}

fn moving_panes(courses: &[Course], scrolling: &[usize]) -> Option<Vec<MovingPane>> {
    let mut readers = Vec::new();
    for (signal, ..) in courses {
        readers.extend(signal.readers()?);
    }
    for pane in scrolling {
        let told: Vec<(Signal<f64>, Option<Effect>)> = read(|host| {
            let ways = host.panes[*pane].ways();
            let told = ways.filter_map(|way| Some((way.position?, way.position_effect)));
            told.collect()
        });
        for (position, tie) in told {
            let others = position.readers()?.into_iter();
            readers.extend(others.filter(|reader| Some(*reader) != tie));
        }
    }
    let mut moving: Vec<MovingPane> = Vec::new();
    for reader in readers {
        let found = read(|host| host.moving_pane(reader))?;
        if !moving.iter().any(|(_, known)| Rc::ptr_eq(known, &found.1)) {
            moving.push(found);
        }
    }
    Some(moving)
}

fn read_poses(moving: &[MovingPane], poses: &mut Vec<(usize, Pose)>) {
    poses.clear();
    untrack(|| {
        for (pane, motions) in moving {
            poses.extend(motions.poses().map(|pose| (*pane, pose)));
        }
    });
}

fn seconds_after(step: u32) -> f64 {
    f64::from(step) * BAKE_STEP.as_secs_f64()
}

fn steps_to_play(courses: &[Course], is_scrolling: bool) -> u32 {
    let mut all = courses.iter().map(|(_, trajectory, _)| trajectory);
    let first = if all.clone().all(Trajectory::repeats) && !is_scrolling {
        MAX_BAKED_STEPS - 1
    } else if all.any(Trajectory::repeats) {
        MIN_LOOP_STEPS
    } else {
        1
    };
    let is_over = |step: &u32| {
        courses.iter().all(|(_, trajectory, elapsed)| {
            let later = elapsed + seconds_after(*step);
            trajectory.repeats() || trajectory.sample(later).is_over
        })
    };
    let mut steps = first..MAX_BAKED_STEPS;
    steps.find(is_over).unwrap_or(MAX_BAKED_STEPS - 1)
}

fn steps_of_a_turn(courses: &[Course]) -> Option<u32> {
    courses.iter().try_fold(1, |all, (_, trajectory, _)| {
        let steps = trajectory.seconds_of_a_turn()? / BAKE_STEP.as_secs_f64();
        let whole = steps.round();
        let strayed = (steps - whole).abs() * f64::from(MAX_BAKED_STEPS) / whole;
        if whole < 1.0 || strayed > UNSEEN_PART_OF_A_STEP {
            return None;
        }
        let mut together = (1..=MAX_BAKED_STEPS / all).map(|times| times * all);
        together.find(|steps| steps.is_multiple_of(whole as u32))
    })
}

// Returns at which step each of them is over. Loops go on as in their first turn.
fn record_steps(
    courses: &[Course],
    moving: &[MovingPane],
    glides: &[Glide],
    paths: &mut [PanePath],
    (start, last): (Instant, u32),
) -> Vec<Option<u32>> {
    let mut responses = Responses::default();
    let mut ends = vec![None; courses.len()];
    let mut poses = Vec::new();
    let turn = steps_of_a_turn(courses).filter(|_| glides.is_empty());
    let mut step = 0;
    while step <= last {
        for ((signal, trajectory, elapsed), end) in courses.iter().zip(&mut ends) {
            let sample = trajectory.sample_shared(elapsed + seconds_after(step), &mut responses);
            signal.set_untracked(sample.value);
            if sample.is_over {
                end.get_or_insert(step);
            }
        }
        for (position, scrolled) in with(|host| host.place_glides(glides, step)) {
            position.set_untracked(scrolled);
        }
        read_poses(moving, &mut poses);
        let now = start + BAKE_STEP * step;
        with(|host| host.record_step(&poses, paths, now, step == last));
        step += 1;
        let has_turned = turn == Some(step) && step < last;
        if has_turned && !paths.iter().any(PanePath::goes_by_the_clock) {
            for path in &mut *paths {
                path.repeat_until(last as usize);
            }
            step = last;
        }
    }
    ends
}

pub(crate) fn bake(scene: &mut Scene) -> bool {
    if is_baked() {
        return false;
    }
    let mut trajectories = animation::trajectories();
    trajectories.retain(|(signal, ..)| !only_paints(*signal));
    let find_scrolling =
        |host: &mut Host| host.can_bake().then(|| host.panes_with_inertia()).flatten();
    let Some(scrolling) = keeping_rest(find_scrolling) else {
        return false;
    };
    if trajectories.is_empty() && scrolling.is_empty() {
        return false;
    }
    let start = clock::now();
    if moving_panes(&trajectories, &scrolling).is_none()
        || !with(|host| host.compute_glides(&scrolling, start))
    {
        return false;
    }
    if !scrolling.is_empty() {
        mount_ahead(scene);
    }
    let rest = steps_to_play(&trajectories, !scrolling.is_empty());
    let plan = moving_panes(&trajectories, &scrolling).and_then(|moving| {
        let moved = moving.iter().map(|(pane, _)| *pane);
        let moved: Vec<usize> = moved.chain(scrolling).collect();
        let paths = with(|host| host.moving_paths(scene, &moved));
        Some((paths?, moving))
    });
    let Some((mut paths, moving)) = plan else {
        unbake();
        with(|host| host.motions.skip_frames = FRAMES_UNTIL_RETRY);
        return false;
    };
    let glides = with(|host| std::mem::take(&mut host.motions.glides));
    let last = glides.iter().map(Glide::steps).fold(rest, u32::max);
    for path in &mut paths {
        path.placements.reserve_exact(last as usize + 1);
    }
    let ends = record_steps(&trajectories, &moving, &glides, &mut paths, (start, last));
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
    let courses = trajectories.iter().zip(ends);
    let courses = courses.map(|((signal, ..), end)| BakedCourse {
        signal: *signal,
        duration: if may_rest {
            UNSEEN_LOOP_SPAN
        } else {
            BAKE_STEP * end.unwrap_or(last)
        },
        goes_on: end.is_none(),
    });
    animation::set_baked(start, courses);
    with(|host| {
        host.place_handles(scene, host.view.2);
        host.place_focus_ring(scene, host.view.2);
    });
    update_signals(start);
    with(|host| host.come_to_rest(start, host.next_indicator_fade()));
    true
}

// Also where some frames are drawn first, after what was baked was taken back.
pub(crate) fn bake_at_once(scene: &mut Scene) {
    with(|host| host.motions.skip_frames = 0);
    bake(scene);
}

fn mount_ahead(scene: &mut Scene) {
    let (width, height, scale) = with(|host| {
        host.pending.scroll = false;
        host.panes.marks.forget_asked();
        host.view
    });
    flush(scene, width, height, scale);
}

pub(crate) fn update_signals(now: Instant) {
    animation::update_baked(now);
    if read(|host| host.motions.glides.is_empty()) {
        return;
    }
    for (position, scrolled) in with(|host| host.update_glides(now)) {
        position.set_untracked(scrolled);
    }
}

// The panes that tracks move are where their last step has them. This has them where they show.
pub(crate) fn pose_as_shown() {
    if !is_baked() {
        return;
    }
    update_signals(clock::now());
    let mut poses = Vec::new();
    read_poses(&read(|host| host.motions.played()), &mut poses);
    with(|host| {
        let has_moved = host.pending.scroll;
        for (pane, pose) in poses {
            host.pose(pane, pose);
        }
        host.pending.scroll = has_moved;
    });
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
    let moving = with(|host| {
        let moving = host.motions.played();
        for (pane, _) in host.motions.baked.drain(..) {
            host.panes.marks.ask_for_all_in(pane);
        }
        host.pending.scroll |= !moving.is_empty();
        moving
    });
    let mut poses = Vec::new();
    read_poses(&moving, &mut poses);
    with(|host| {
        for (pane, pose) in poses {
            host.pose(pane, pose);
        }
    });
    with(Host::place_shared_elements_now);
}
