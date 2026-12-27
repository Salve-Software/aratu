//! A tree changed at random by hand looks as the same tree described at once.

mod gates;
mod least;
mod pictures;
mod plan;
mod seen;
mod sizes;
mod steps;
mod surroundings;

use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use aratu_scene::{Rect, Scene};

use self::least::{Story, least};
use self::plan::{Kind, Look, Plan, Stance, begin_names, known_names};
use self::seen::{Names, Seen, Views, compare, compare_looks};
use self::steps::{Live, Random, Step};
use self::surroundings::Surroundings;
use super::super::marks::torn_mask;
use super::super::seeds;
use super::VIEW;
use crate::host::memory::nodes_in_use;
use crate::host::pictures::decoded::{images_in_use, is_any_decoding};
use crate::host::pictures::states::is_image_there;
use crate::host::{baking, environment, testing};
use crate::{ImageState, animation, element_ref, mount};

const SEEDS_THAT_FAILED_ONCE: [u32; 6] =
    [701_939, 733_809, 1_007_412, 5_600_782, 5_610_168, 5_701_866];

const LONGEST_WAIT: Duration = Duration::from_secs(20);

struct Asked {
    plan: Plan,
    around: Surroundings,
    tells_layers: bool,
}

// Mounts plans in a thread of its own, since an app lives in one.
struct Reference {
    plans: Sender<Asked>,
    seen: Receiver<Seen>,
}

impl Reference {
    fn new() -> Self {
        let ((plans, to_mount), (mounts, seen)) = (channel::<Asked>(), channel());
        std::thread::spawn(move || {
            testing::set_culling(false);
            testing::weigh_letters_as_android();
            for asked in to_mount {
                if mounts.send(asked.mount()).is_err() {
                    break;
                }
            }
        });
        Self { plans, seen }
    }

    fn mount(&self, plan: &Plan, around: Surroundings, tells_layers: bool) -> Seen {
        let asked = Asked {
            plan: plan.clone(),
            around,
            tells_layers,
        };
        self.plans.send(asked).expect("the other thread is there");
        self.seen.recv().expect("it mounted the tree")
    }
}

impl Asked {
    fn mount(self) -> Seen {
        let Self { plan, around, .. } = self;
        begin_names();
        let (mut scene, mut views) = (Scene::new(), Views::default());
        around.set_choices();
        let [width, height] = around.window;
        mount(&mut scene, plan.element(), width, height, around.scale);
        around.flush(&mut scene);
        sharpen(&mut scene, &around);
        views.follow();
        let nodes = known_names().into_iter();
        let nodes = nodes.filter_map(|(id, shown)| Some((id, shown.node()?)));
        let names = Names::new(&plan, nodes);
        let mut seen = Seen::of(&scene, &names, &views);
        if self.tells_layers {
            seen.layers = testing::layers_of(&scene, |node| names.name(node));
        }
        seen
    }
}

// A canvas has its letters made again for the size that it is sharp at.
fn sharpen(scene: &mut Scene, around: &Surroundings) {
    testing::sharpen_now(scene);
    around.flush(scene);
    let began = Instant::now();
    while is_any_decoding() {
        assert!(began.elapsed() < LONGEST_WAIT, "an image never comes");
        std::thread::sleep(Duration::from_micros(50));
        around.flush(scene);
    }
}

fn with_what_only_the_host_knows(plan: &Plan, live: &Live) -> Plan {
    let mut plan = plan.clone();
    plan.for_each(&mut |it| {
        let node = live.nodes[&it.id];
        let has_pane = testing::has_pane(node);
        it.stance = has_pane.then(|| it.stance.unwrap_or(Stance::AT_REST));
        it.look.scrolled = testing::scrolled(node);
        it.look.keeps_a_box = testing::has_box(node);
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
        way: 0,
        mask: None,
        children: Vec::new(),
    }
}

struct Telling<'a> {
    plan: Plan,
    live: Live,
    scene: Scene,
    views: Views,
    around: Surroundings,
    has_turned: bool,
    told: HashMap<u32, Option<Rect>>,
    reference: &'a Reference,
}

impl<'a> Telling<'a> {
    fn begin(root: &Plan, reference: &'a Reference) -> Self {
        animation::reset();
        testing::weigh_letters_as_android();
        let around = Surroundings::USUAL;
        around.set_choices();
        let (mut scene, shown) = (Scene::new(), element_ref());
        let element = root.alone().reference(shown);
        mount(&mut scene, element, VIEW.0, VIEW.1, around.scale);
        Self {
            plan: root.clone(),
            live: Live::new(shown.node().expect("it is mounted")),
            scene,
            views: Views::default(),
            around,
            has_turned: false,
            told: HashMap::new(),
            reference,
        }
    }

    fn change(&mut self, step: &Step) {
        self.live.follow(step, &mut self.plan);
        match step {
            Step::Pass | Step::Draw => {}
            Step::Ask => {
                let is_known = !(self.has_turned || self.live.awaits_content);
                if is_known && !self.plan.springs() && !animation::is_any_ending() {
                    self.told = self.live.frames();
                }
            }
            Step::FreeMemory => environment::free_memory(&mut self.scene),
            Step::Surround(now) => {
                (self.around, self.has_turned) = (*now, true);
                self.told.clear();
            }
            _ => self.told.clear(),
        }
    }

    fn comes_to_rest(&mut self, is_soon: bool) -> bool {
        (self.live.awaits_content, self.has_turned) = (false, false);
        baking::unbake();
        self.around.flush(&mut self.scene);
        testing::compact_if_sparse();
        self.around.flush(&mut self.scene);
        testing::expect_a_skipped_flush_to_change_nothing(&mut self.scene);
        while animation::needs_frames() || testing::is_behind() {
            animation::advance(if is_soon { 0.05 } else { 30.0 });
            self.around.flush(&mut self.scene);
            if is_soon {
                break;
            }
        }
        if animation::needs_frames() {
            baking::bake(&mut self.scene);
            self.told.clear();
            return false;
        }
        sharpen(&mut self.scene, &self.around);
        self.views.follow();
        true
    }

    fn names(&self) -> Names {
        let nodes = self.live.nodes.iter();
        Names::new(&self.plan, nodes.map(|(id, node)| (*id, *node)))
    }

    fn there(&self, error: &str) -> String {
        let names = self.names();
        let layers = testing::layers_of(&self.scene, |node| names.name(node));
        format!("{error}\n{layers}\n{:?}", self.plan)
    }

    fn expect_what_was_told_to_be_right(&mut self) -> Result<(), String> {
        let (told, frames) = (std::mem::take(&mut self.told), self.live.frames());
        let other = told.into_iter().find(|(id, told)| *told != frames[id]);
        if let Some((id, told)) = other {
            let now = frames[&id];
            return Err(self.there(&format!("{id} was to be at {told:?} and is at {now:?}")));
        }
        for it in self.plan.all() {
            let node = self.live.nodes[&it.id];
            let is_there = is_image_there(node.0).filter(|_| it.is_a_file());
            let state = is_there.map(|is_there| {
                if is_there {
                    ImageState::Shown
                } else {
                    ImageState::Failed
                }
            });
            let told = pictures::state_of(it.id);
            if state.is_some() && told != state {
                let error = format!("the image of {} is {state:?} and told as {told:?}", it.id);
                return Err(self.there(&error));
            }
            let size = frames[&it.id].map(|_| testing::laid_out_size(node));
            let told = sizes::size_of(it.id).filter(|_| it.look.tells_size);
            if told.is_some() && size.is_some() && told != size {
                let error = format!("{} is as large as {size:?} and told {told:?}", it.id);
                return Err(self.there(&error));
            }
        }
        Ok(())
    }

    fn expect_whole_layers(&self) -> Result<(), String> {
        if let Some([inner, outer]) = testing::sunken_box(&self.scene) {
            let [inner, outer] = [inner, outer].map(|node| self.names().name(node));
            return Err(self.there(&format!("{inner} is under {outer}")));
        }
        if testing::is_anything_leaving() {
            return Err(self.there("something is still leaving"));
        }
        if let Some(base) = torn_mask(&self.scene) {
            return Err(self.there(&format!("the mask of {base:?} is torn")));
        }
        let layer = testing::layer_out_of_its_scroll_view(&self.scene);
        layer.map_or(Ok(()), |layer| {
            Err(self.there(&format!("{layer:?} is out of its scroll view")))
        })
    }

    // Whether what covers what is told by the plan, and was compared too.
    fn expect_the_same_anew(&self) -> Result<bool, String> {
        let plan = with_what_only_the_host_knows(&self.plan, &self.live);
        let anew = self.reference.mount(&plan, self.around, false);
        let here = Seen::of(&self.scene, &self.names(), &self.views);
        let beside = |error: String| {
            let anew = self.reference.mount(&plan, self.around, true).layers;
            self.there(&format!("{error}\nanew\n{anew}\nhere"))
        };
        compare("native views", &here.views, &anew.views).map_err(beside)?;
        if !plan.turns_what_scrolls() {
            compare_looks(&here.looks, &anew.looks).map_err(beside)?;
            compare("what is read", &here.read, &anew.read).map_err(beside)?;
        }
        self.expect_whole_layers()?;
        let nodes = self.live.nodes.iter();
        let painted = nodes.map(|(id, node)| (*id, testing::painted_frame(*node)));
        let is_ordered = plan.extent(&painted.collect()).is_some();
        if is_ordered {
            compare("what is on top", &here.on_top, &anew.on_top).map_err(beside)?;
            compare("what a finger finds", &here.found, &anew.found).map_err(beside)?;
        }
        Ok(is_ordered)
    }

    fn end(mut self) -> Result<(), String> {
        self.live.end();
        self.around.flush(&mut self.scene);
        match (nodes_in_use(), images_in_use()) {
            (1, 0) => Ok(()),
            (nodes, images) => {
                let left = format!("{nodes} nodes and {images} images are left");
                Err(format!("{left} once all are removed"))
            }
        }
    }
}

fn follow(root: &Plan, story: &[Step], reference: &Reference) -> Result<usize, String> {
    let (mut telling, mut ordered) = (Telling::begin(root, reference), 0);
    for step in story {
        telling.change(step);
        let is_soon = matches!(step, Step::Pass);
        if (is_soon || matches!(step, Step::Draw)) && telling.comes_to_rest(is_soon) {
            telling.expect_what_was_told_to_be_right()?;
            ordered += usize::from(telling.expect_the_same_anew()?);
        }
    }
    telling.end().map(|()| ordered)
}

#[test]
fn a_tree_changed_by_hand_looks_as_one_described_at_once() {
    let (reference, mut ordered) = (Reference::new(), 0);
    let seeds = seeds(60);
    let count = seeds.end - seeds.start;
    for seed in seeds.chain(SEEDS_THAT_FAILED_ONCE) {
        let mut random = Random::new(seed);
        let root = root_of(&mut random);
        let steps = random.story(root.clone(), 30);
        let told = AssertUnwindSafe(|| follow(&root, &steps, &reference));
        if let Ok(Ok(alike)) = catch_unwind(told) {
            ordered += alike;
            continue;
        }
        let story = least(Story { root, steps });
        let why = story.why_it_fails().unwrap_or_default();
        let steps: Vec<_> = story.steps.iter().map(|step| format!("{step:?}")).collect();
        panic!("seed {seed}: {why}\n\n{}", steps.join("\n"));
    }
    println!(
        "{ordered} of {} compared in what covers what too",
        count * 30
    );
}
