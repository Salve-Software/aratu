//! A tree changed at random by hand looks as the same tree described at once.

mod plan;
mod steps;

use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Instant;

use aratu_scene::{Rect, Scene};

use self::plan::{Kind, Look, Plan, Stance};
use self::steps::{Live, Random, Step};
use super::super::marks::{Look as Mark, marks, topmost, torn_mask};
use super::super::seeds;
use super::{VIEW, flush};
use crate::host::memory::nodes_in_use;
use crate::host::{baking, testing};
use crate::{Node, animation, element_ref, mount};

type Marks = Vec<Mark>;

// Mounts plans in a thread of its own, since an app lives in one.
struct Reference {
    plans: Sender<(Plan, bool)>,
    seen: Receiver<([Marks; 2], String)>,
}

impl Reference {
    fn new() -> Self {
        let ((plans, to_mount), (mounts, seen)) = (channel::<(Plan, bool)>(), channel());
        std::thread::spawn(move || {
            testing::weigh_letters_as_android();
            for (plan, tells) in to_mount {
                let mut scene = Scene::new();
                mount(&mut scene, plan.element(), VIEW.0, VIEW.1, 2.0);
                flush(&mut scene);
                testing::sharpen_now(&mut scene);
                let layers = tells.then(|| testing::layers_of(&scene, |_| "?".into()));
                let layers = layers.unwrap_or_default();
                if mounts.send((seen_marks(&scene), layers)).is_err() {
                    break;
                }
            }
        });
        Self { plans, seen }
    }

    fn mount(&self, plan: &Plan, tells: bool) -> ([Marks; 2], String) {
        let plan = (plan.clone(), tells);
        self.plans.send(plan).expect("the other thread is there");
        self.seen.recv().expect("it mounted the tree")
    }
}

fn is_at_an_edge([x, y, w, h]: &[i64; 4], at: [i64; 2]) -> bool {
    let sides = [(at[0], *x, x + w), (at[1], *y, y + h)];
    let is_near = |(at, from, to): &(i64, i64, i64)| (from - 32..=to + 32).contains(at);
    let is_at_end = |(at, from, to): &(i64, i64, i64)| (at - from).abs().min((at - to).abs()) <= 32;
    sides.iter().all(is_near) && sides.iter().any(is_at_end)
}

// Without the boxes that show nothing.
fn seen_marks(scene: &Scene) -> [Marks; 2] {
    let mut marks = marks(scene, true);
    marks.retain(|mark| {
        let [kind, _, _, _, _, fill, _, _, line, ..] = mark.look;
        (kind, fill, line) != (0, 0, 0)
    });
    let mut on_top = topmost(&marks);
    let is_at_an_edge = |at: [i64; 2]| marks.iter().any(|mark| is_at_an_edge(&mark.part, at));
    on_top.retain(|[_, x, y, ..]| !is_at_an_edge([*x, *y]));
    let mut looks: Marks = marks.iter().map(|mark| mark.look).collect();
    looks.sort_unstable();
    [looks, on_top]
}

fn compare(what: &str, here: &Marks, anew: &Marks) -> Result<(), String> {
    let missing_in = |all: &Marks, from: &Marks| {
        let others = from.iter().filter(|mark| !all.contains(mark));
        others.take(4).copied().collect::<Vec<_>>()
    };
    if here == anew {
        return Ok(());
    }
    let (extra, missing) = (missing_in(anew, here), missing_in(here, anew));
    let counts = format!("{} here and {} anew", here.len(), anew.len());
    Err(format!(
        "{what}, {counts}\nonly here: {extra:?}\nonly anew: {missing:?}"
    ))
}

fn with_what_only_the_host_knows(plan: &Plan, live: &Live) -> Plan {
    let mut plan = plan.clone();
    plan.for_each(&mut |it| {
        let node = live.nodes[&it.id];
        let has_pane = testing::has_pane(node);
        it.stance = has_pane.then(|| it.stance.unwrap_or(Stance::AT_REST));
        it.look.scrolled = testing::scrolled(node);
    });
    plan
}

fn root_of(random: &mut Random) -> Plan {
    let look = Look {
        size: [Some(VIEW.0), Some(VIEW.1)],
        place: None,
        is_hidden: false,
        ..random.look()
    };
    Plan {
        id: 0,
        kind: Kind::Column,
        look,
        stance: None,
        is_open: true,
        mask: None,
        children: Vec::new(),
    }
}

fn follow(root: &Plan, story: &[Step], reference: &Reference) -> Result<usize, String> {
    animation::reset();
    testing::weigh_letters_as_android();
    let (mut plan, mut scene) = (root.clone(), Scene::new());
    let shown = element_ref();
    let element = plan.alone().reference(shown);
    mount(&mut scene, element, VIEW.0, VIEW.1, 2.0);
    let mut live = Live::new(shown.node().expect("it is mounted"));
    let (mut told, mut ordered) = (HashMap::new(), 0);
    for step in story {
        live.follow(step, &mut plan);
        let awaits_content = live.awaits_content;
        match step {
            Step::Ask if !awaits_content && !plan.springs() && !animation::is_any_ending() => {
                told = live.frames();
            }
            Step::Pass | Step::Draw => {}
            _ => {
                told.clear();
                continue;
            }
        }
        if matches!(step, Step::Ask) {
            continue;
        }
        live.awaits_content = false;
        baking::unbake();
        flush(&mut scene);
        testing::expect_a_skipped_flush_to_change_nothing(&mut scene);
        let mut has_passed = false;
        while (animation::needs_frames() || testing::is_behind()) && !has_passed {
            has_passed = matches!(step, Step::Pass);
            animation::advance(if has_passed { 0.05 } else { 30.0 });
            flush(&mut scene);
        }
        if animation::needs_frames() {
            baking::bake(&mut scene);
            told.clear();
            continue;
        }
        testing::sharpen_now(&mut scene);
        let id_of = |node: Node| live.nodes.iter().find(|(_, other)| **other == node);
        let name = |node: Node| id_of(node).map_or("?".into(), |(id, _)| id.to_string());
        let there =
            |error: String| format!("{error}\n{}\n{plan:?}", testing::layers_of(&scene, name));
        let frames = live.frames();
        for (id, told) in told.drain() {
            if told != frames[&id] {
                let now = frames[&id];
                return Err(there(format!(
                    "{id} was to be at {told:?} and is at {now:?}"
                )));
            }
        }
        let as_it_is = with_what_only_the_host_knows(&plan, &live);
        let ([anew, on_top_anew], _) = reference.mount(&as_it_is, false);
        let [here, on_top] = seen_marks(&scene);
        let beside = |error: String| {
            let (_, anew) = reference.mount(&as_it_is, true);
            there(format!("{error}\nanew\n{anew}here"))
        };
        compare("marks", &here, &anew).map_err(beside)?;
        if let Some([inner, outer]) = testing::sunken_box(&scene).map(|pair| pair.map(name)) {
            return Err(there(format!("{inner} is under {outer}")));
        }
        if let Some(base) = torn_mask(&scene) {
            return Err(there(format!("the mask of {base:?} is torn")));
        }
        if let Some(layer) = testing::layer_out_of_its_scroll_view(&scene) {
            return Err(there(format!("{layer:?} is out of its scroll view")));
        }
        let painted = live.nodes.iter();
        let painted = painted.map(|(id, node)| (*id, testing::painted_frame(*node)));
        let painted: HashMap<u32, Rect> = painted.collect();
        if as_it_is.extent(&painted).is_some() {
            ordered += 1;
            compare("what is on top", &on_top, &on_top_anew).map_err(beside)?;
        }
    }
    let made = live.nodes.iter().filter(|(id, _)| **id > 0);
    made.for_each(|(_, node)| node.remove());
    flush(&mut scene);
    match nodes_in_use() {
        1 => Ok(ordered),
        left => Err(format!("{left} nodes are left once all are removed")),
    }
}

fn fails(root: &Plan, story: &[Step]) -> Option<String> {
    let (root, story) = (root.clone(), story.to_vec());
    let attempt = std::thread::spawn(move || follow(&root, &story, &Reference::new()));
    match attempt.join() {
        Ok(told) => told.err(),
        Err(_) => Some("it panicked".into()),
    }
}

fn shortest(root: &Plan, mut story: Vec<Step>) -> Vec<Step> {
    let mut length = story.len() / 2;
    let start = Instant::now();
    while length > 0 && start.elapsed().as_secs() < 20 {
        let (mut at, mut has_shrunk) = (0, false);
        while at < story.len() {
            let end = (at + length).min(story.len());
            let without = [&story[..at], &story[end..]].concat();
            if fails(root, &without).is_some() {
                (story, has_shrunk) = (without, true);
            } else {
                at = end;
            }
        }
        if !has_shrunk || length > 1 {
            length /= 2;
        }
    }
    story
}

const SEEDS_THAT_FAILED_ONCE: [u32; 2] = [701_939, 733_809];

#[test]
fn a_tree_changed_by_hand_looks_as_one_described_at_once() {
    let (reference, mut ordered) = (Reference::new(), 0);
    let seeds = seeds(60);
    let count = seeds.end - seeds.start;
    for seed in seeds.chain(SEEDS_THAT_FAILED_ONCE) {
        let mut random = Random::new(seed);
        let root = root_of(&mut random);
        let story = random.story(root.clone(), 30);
        let told = AssertUnwindSafe(|| follow(&root, &story, &reference));
        if let Ok(Ok(alike)) = catch_unwind(told) {
            ordered += alike;
            continue;
        }
        let story = shortest(&root, story);
        let why = fails(&root, &story).unwrap_or_default();
        let story: Vec<_> = story.iter().map(|step| format!("{step:?}")).collect();
        panic!("seed {seed}: {why}\n\n{}", story.join("\n"));
    }
    println!(
        "{ordered} of {} compared in what covers what too",
        count * 30
    );
}
