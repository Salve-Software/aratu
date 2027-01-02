//! Bakes running animations into tracks that the backend plays without the app.

mod cuts;
pub(crate) mod drawings;
mod plan;
pub(crate) mod shapes;

use std::rc::Rc;
use std::time::{Duration, Instant};

use aratu_reactive::{Effect, Signal, untrack};
use aratu_scene::{LayerId, Placement, Rect, Scene, ShapeTracks, Track};

use super::bindings::{DRAWS, Pose, only_paints};
use super::culling::{overlap, thrice};
use super::flights::Origin;
use super::flush::flush;
use super::glide::Glide;
use super::less_motion::is_asked;
use super::moving::{Mover, Movers, Moving, Part, end_part};
use super::panes::marks::Marks;
use super::scrolling::needs_inertia_frames;
use super::{Host, compact, keeping_rest, read, with};
use crate::animation::{self, BakedCourse, PIECE_MARGIN, Trajectory};
use crate::clock;
use crate::element::live_drawing::LiveDrawing;
use crate::element::motion::are_any_mapped;
use crate::spring::Responses;
use cuts::{cuts_in, last_cut};
use drawings::{Drawings, Drawn, NEVER, draw_what_was_played, leave_out_what_draws};
use plan::{Plan, SPAN_OF_LOOPS, keeping_values, steps_to_play};
use shapes::Recorder;

pub(super) const BAKE_STEP: Duration = Duration::from_nanos(8_333_333);
pub(super) const MAX_BAKED_STEPS: u32 = 600;
const FRAMES_UNTIL_RETRY: u8 = 30;
const MAX_BAKED_PANES: usize = 64;
const STEPS_FOR_A_LATE_WAKE: u32 = 120;

type MovingPane = (usize, Rc<Moving>);
type Course = (Signal<f32>, Trajectory, f64);

struct PanePath {
    pane: usize,
    is_seen: bool,
    placements: Vec<Placement>,
    stretched: [Vec<Placement>; 2],
    thumbs: [Vec<Placement>; 2],
    shapes: Option<ShapeTracks>,
}

#[derive(Default)]
struct Extras {
    may_leap: bool,
    shapes: Option<ShapeTracks>,
}

#[derive(Default)]
pub(super) struct Motions {
    by_pane: Vec<Movers>,
    pub(super) baked: Vec<MovingPane>,
    pub(super) glides: Vec<Glide>,
    pub(super) drawings: Drawings,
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

    pub(super) fn truncate(&mut self, panes: usize) {
        compact::truncate(&mut self.by_pane, panes);
        self.baked.retain(|(pane, _)| *pane < panes);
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
            Pose::Map(map) => self.set_map(pane, map),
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
        self.motions.may_retry |= is_asked();
        if let Some(node) = self.panes[pane].carried {
            self.drafts.expect_to_follow(node);
        }
    }

    pub(super) fn moving_pane(&self, reader: Effect) -> Option<MovingPane> {
        let mut movers = self.motions.by_pane.iter().enumerate();
        movers.find_map(|(pane, movers)| {
            let mover = movers.iter().find(|mover| mover.effect == reader)?;
            Some((pane, Rc::clone(&mover.moving)))
        })
    }

    // What is hidden all the way has no path. It is placed once it shows. What flies out of a hidden
    // screen is seen, and so is what it flies from. Other shared elements that are kept exact while
    // hidden are placed again as the app wakes at the end, and are no part of the plan.
    fn moving_paths(&mut self, scene: &mut Scene, moved: &[usize]) -> Option<Vec<PanePath>> {
        let mut is_moving = vec![false; self.panes.all.len()];
        for pane in moved {
            self.first_layer(scene, *pane);
            is_moving[*pane] = true;
        }
        self.place_needed_while_hidden();
        let is_origin = self.origins_of_flights();
        let mut is_hidden = vec![false; self.panes.all.len()];
        let mut paths = Vec::new();
        for &pane in &self.panes.order {
            let (around, is_moved) = (self.panes[pane].parent, is_moving[pane]);
            let hides = self.panes[pane].shown_opacity() == 0.0 && !is_moved;
            let is_seen = || is_origin[pane] || self.is_in_flight(pane);
            is_hidden[pane] = (hides || is_hidden[around]) && !is_seen();
            is_moving[pane] = (is_moved || is_moving[around]) && !is_hidden[pane];
            if is_moving[pane] {
                paths.push(PanePath {
                    pane,
                    is_seen: true,
                    placements: Vec::new(),
                    stretched: Default::default(),
                    thumbs: Default::default(),
                    shapes: None,
                });
            }
        }
        let is_drawn = |path: &&PanePath| self.panes[path.pane].layers.first.is_some();
        let drawn = paths.iter().filter(is_drawn).count();
        (drawn <= MAX_BAKED_PANES).then_some(paths)
    }

    // The hidden panes that a flight sets off from, and those around them that are hidden too.
    fn origins_of_flights(&self) -> Vec<bool> {
        let mut is_origin = vec![false; self.panes.all.len()];
        for pane in &self.panes.all {
            let Some(Origin::Element(node)) = pane.flight.as_ref().map(|flight| flight.from) else {
                continue;
            };
            let mut at = self.panes.moved.get(node);
            while let Some(pane) = at.filter(|pane| *pane != 0 && !is_origin[*pane]) {
                if !self.panes.marks.is_needed(pane) {
                    break;
                }
                is_origin[pane] = true;
                at = Some(self.panes[pane].parent);
            }
        }
        is_origin
    }

    fn have_thumbs(&self, paths: &[PanePath]) -> bool {
        let mut ways = paths.iter().flat_map(|path| self.panes[path.pane].ways());
        ways.any(|way| way.indicator.is_some())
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
                    let view = (viewport, self.is_pane_mirrored(path.pane));
                    let place = thumb.placement((pane, way), view, scale);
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

    fn play_paths(
        &mut self,
        scene: &mut Scene,
        paths: Vec<PanePath>,
        track: impl Fn(&[Placement]) -> Track,
    ) {
        let mut play = |layer: LayerId, places: &[Placement], is_seen: bool, more: Extras| {
            let is_at_rest = || places.windows(2).all(|pair| pair[0] == pair[1]);
            if !is_seen || more.shapes.is_none() && is_at_rest() {
                return scene[layer].place(places[places.len() - 1]);
            }
            let mut track = track(places);
            if more.may_leap && are_any_mapped() {
                track = track.cut_after(cuts_in(places));
            } else if let Some(cut) = last_cut(places) {
                track = track.cut_after([cut]);
            }
            if let Some(shapes) = more.shapes.filter(|_| LiveDrawing::are_any()) {
                track = track.with_shapes(shapes);
            }
            scene.play_track(layer, track);
        };
        for mut path in paths {
            let pane = &self.panes[path.pane];
            for layer in pane.layers.iter() {
                let more = Extras {
                    may_leap: pane.own_map().is_some(),
                    shapes: path.shapes.take(),
                };
                play(layer, &path.placements, path.is_seen, more);
            }
            for (layer, places) in pane.stretched_layers().into_iter().zip(&path.stretched) {
                if let Some(layer) = layer {
                    play(layer, places, path.is_seen, Extras::default());
                }
            }
            for way in pane.ways() {
                if let Some(thumb) = &way.indicator {
                    let places = &path.thumbs[way.axis as usize];
                    play(thumb.layer, places, path.is_seen, Extras::default());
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
        let found = read(|host| host.moving_pane(reader));
        if found.is_none() && reader.mark() == DRAWS {
            continue;
        }
        let found = found?;
        if !moving.iter().any(|(_, known)| Rc::ptr_eq(known, &found.1)) {
            moving.push(found);
        }
    }
    Some(moving)
}

fn paths_of(
    scene: &mut Scene,
    (courses, scrolling): (&[Course], &[usize]),
    recorders: &[Recorder],
) -> Option<(Vec<PanePath>, Vec<MovingPane>)> {
    let moving = moving_panes(courses, scrolling)?;
    let moved = moving.iter().map(|(pane, _)| *pane);
    let drawn = recorders.iter().map(|recorder| recorder.pane);
    let moved = moved.chain(scrolling.iter().copied()).chain(drawn);
    let moved: Vec<usize> = moved.collect();
    let paths = with(|host| host.moving_paths(scene, &moved))?;
    Some((paths, moving))
}

fn read_poses(moving: &[MovingPane], poses: &mut Vec<(usize, Pose)>) {
    poses.clear();
    untrack(|| {
        for (pane, motions) in moving {
            poses.extend(motions.poses().map(|pose| (*pane, pose)));
        }
    });
}

// Returns when each course is over, or `None` if a drawing is more than plain shapes on the way.
fn record_steps(
    courses: &[Course],
    moving: &[MovingPane],
    glides: &[Glide],
    (paths, recorders): (&mut [PanePath], &mut [Recorder]),
    (start, plan): (Instant, Plan),
) -> Option<Vec<Option<u32>>> {
    let mut responses = Responses::default();
    let mut ends = vec![None; courses.len()];
    let mut poses = Vec::new();
    let (steps, comes_to_rest) = (plan.last_step + 1, !plan.repeats());
    for step in 0..steps {
        let later = plan.seconds_until(step);
        for ((signal, trajectory, elapsed), end) in courses.iter().zip(&mut ends) {
            let sample = trajectory.sample_shared(elapsed + later, &mut responses);
            signal.set_untracked(sample.value);
            if sample.is_over {
                end.get_or_insert(step);
            }
        }
        for (position, scrolled) in with(|host| host.place_glides(glides, step)) {
            position.set_untracked(scrolled);
        }
        if !shapes::record_step(recorders) {
            return None;
        }
        read_poses(moving, &mut poses);
        let now = start + BAKE_STEP * step;
        let at_rest = comes_to_rest && step + 1 == steps;
        with(|host| host.record_step(&poses, paths, now, at_rest));
    }
    Some(ends)
}

fn pose_all(moving: &[MovingPane]) {
    let mut poses = Vec::new();
    read_poses(moving, &mut poses);
    with(|host| {
        for (pane, pose) in poses {
            host.pose(pane, pose);
        }
    });
}

fn plan_until(last: u32, drawn_at: u32, courses: &[Course], may_repeat: impl Fn() -> bool) -> Plan {
    let turn = (drawn_at >= MAX_BAKED_STEPS && may_repeat()).then(|| Plan::of_loops(courses));
    let last = last.min(drawn_at.saturating_add(STEPS_FOR_A_LATE_WAKE));
    turn.flatten().unwrap_or_else(|| Plan::until(last))
}

struct Due {
    trajectories: Vec<Course>,
    scrolling: Vec<usize>,
    drawn: Drawn,
}

fn what_is_due() -> Option<Due> {
    let mut trajectories = animation::trajectories();
    trajectories.retain(|(signal, ..)| !only_paints(*signal));
    let find_scrolling =
        |host: &mut Host| host.can_bake().then(|| host.panes_with_inertia()).flatten();
    let scrolling = keeping_rest(find_scrolling)?;
    let drawn = leave_out_what_draws(&mut trajectories, !scrolling.is_empty())?;
    let is_any = !(trajectories.is_empty() && scrolling.is_empty());
    is_any.then_some(Due {
        trajectories,
        scrolling,
        drawn,
    })
}

pub(crate) fn bake(scene: &mut Scene) -> bool {
    if is_baked() {
        return false;
    }
    let Some(Due {
        mut trajectories,
        scrolling,
        drawn,
    }) = what_is_due()
    else {
        return false;
    };
    let (drawn_at, mut recorders) = (drawn.at, drawn.recorders);
    let start = clock::now();
    if moving_panes(&trajectories, &scrolling).is_none()
        || !with(|host| host.compute_glides(&scrolling, start))
    {
        return false;
    }
    if !scrolling.is_empty() {
        mount_ahead(scene);
        trajectories.retain(|(signal, ..)| signal.is_alive());
    }
    let paths = paths_of(scene, (&trajectories, &scrolling), &recorders);
    let Some((mut paths, moving)) = paths else {
        unbake();
        with(|host| host.motions.skip_frames = FRAMES_UNTIL_RETRY);
        return false;
    };
    let glides = with(|host| std::mem::take(&mut host.motions.glides));
    let rest = steps_to_play(&trajectories, !scrolling.is_empty());
    let last = glides.iter().map(Glide::steps).fold(rest, u32::max);
    let plan = plan_until(last, drawn_at, &trajectories, || {
        glides.is_empty() && !read(|host| host.have_thumbs(&paths))
    });
    for path in &mut paths {
        path.placements.reserve_exact(plan.last_step as usize + 1);
    }
    let ends = keeping_values(&trajectories, || {
        let along = (&mut paths[..], &mut recorders[..]);
        record_steps(&trajectories, &moving, &glides, along, (start, plan))
    });
    let Some(ends) = ends else {
        pose_all(&moving);
        with(|host| host.motions.glides = glides);
        unbake();
        return false;
    };
    let shaped = shapes::put_on(&mut paths, recorders);
    let only_loops = trajectories
        .iter()
        .all(|(_, trajectory, _)| trajectory.repeats());
    let may_rest = with(|host| {
        for path in &paths {
            host.note_scale(path.pane);
        }
        host.find_seen(&mut paths);
        let is_any_seen = paths.iter().any(|path| path.is_seen);
        let may_rest = only_loops && drawn_at == NEVER && glides.is_empty() && !is_any_seen;
        host.play_paths(scene, paths, |places| plan.track(start, places));
        host.motions.drawings.set_played(shaped);
        host.motions.baked = moving;
        host.motions.glides = glides;
        host.update_culling(scene, host.view.2);
        may_rest || plan.repeats()
    });
    let courses = trajectories.iter().zip(ends);
    let courses = courses.map(|((signal, ..), end)| {
        let last = end.unwrap_or(plan.last_step);
        let is_drawn_before = drawn_at < last;
        let duration = if may_rest {
            SPAN_OF_LOOPS
        } else if is_drawn_before {
            BAKE_STEP * drawn_at + PIECE_MARGIN
        } else {
            BAKE_STEP * last
        };
        BakedCourse {
            signal: *signal,
            duration,
            goes_on: end.is_none() || is_drawn_before,
        }
    });
    animation::set_baked(start, courses);
    with(|host| {
        host.place_handles(scene, host.view.2);
        host.place_focus_ring(scene, host.view.2);
    });
    update_signals(start);
    with(|host| {
        host.come_to_rest(start, host.next_indicator_fade());
        host.wake_as_sight_changes(scene, start);
    });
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
    let (has_moved, played) = read(|host| (host.pending.scroll, host.motions.played()));
    pose_all(&played);
    with(|host| host.pending.scroll = has_moved);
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
    draw_what_was_played();
    let moving = with(|host| {
        let moving = host.motions.played();
        for (pane, _) in host.motions.baked.drain(..) {
            host.panes.marks.ask_for_all_in(pane);
        }
        host.pending.scroll |= !moving.is_empty();
        moving
    });
    pose_all(&moving);
    with(Host::place_shared_elements_now);
}
