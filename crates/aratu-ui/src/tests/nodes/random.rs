//! A tree changed at random by hand looks as the same tree described at once.

use std::collections::HashMap;
use std::sync::mpsc::channel;

use aratu_layout::Align;
use aratu_scene::Scene;

use super::super::marks;
use super::{VIEW, flush};
use crate::host::testing;
use crate::{Element, Node, Rgba, column, element_ref, mount, row, scroll, text};

const COLORS: [Rgba; 5] = [
    Rgba::rgb(255, 0, 0),
    Rgba::rgb(0, 160, 0),
    Rgba::rgb(0, 0, 255),
    Rgba::rgb(40, 40, 40),
    Rgba::new(250, 200, 0, 120),
];
const WORDS: [&str; 5] = ["the crab", "goes", "sideways again and again", "", "á"];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Row,
    Column,
    Scroll,
    Text,
}

#[derive(Clone, Debug)]
struct Look {
    size: [Option<f32>; 2],
    grow: f32,
    padding: f32,
    gap: f32,
    align: Align,
    words: usize,
    ink: usize,
    background: Option<usize>,
    border: (f32, usize),
    radius: f32,
}

#[derive(Clone, Debug)]
struct Plan {
    id: u32,
    kind: Kind,
    look: Look,
    children: Vec<Self>,
}

impl Look {
    fn lay_out(&self, mut element: Element) -> Element {
        if let Some(width) = self.size[0] {
            element = element.width(width);
        }
        if let Some(height) = self.size[1] {
            element = element.height(height);
        }
        let element = element.grow(self.grow).padding(self.padding);
        element.gap(self.gap).align(self.align)
    }
}

impl Plan {
    fn bare(&self) -> Element {
        match self.kind {
            Kind::Row => row(),
            Kind::Column => column(),
            Kind::Scroll => scroll().height(60.0),
            Kind::Text => text(WORDS[self.look.words]).color(COLORS[self.look.ink]),
        }
    }

    fn alone(&self) -> Element {
        let Look {
            background,
            border: (width, color),
            radius,
            ..
        } = self.look;
        let mut element = self.look.lay_out(self.bare());
        if let Some(color) = background {
            element = element.background(COLORS[color]);
        }
        if width > 0.0 {
            element = element.border(width, COLORS[color]);
        }
        element.radius(radius)
    }

    fn element(&self) -> Element {
        self.children
            .iter()
            .fold(self.alone(), |all, child| all.child(child.element()))
    }

    fn count(&self) -> usize {
        1 + self.children.iter().map(Self::count).sum::<usize>()
    }

    fn nth(&mut self, at: &mut usize) -> Option<&mut Self> {
        if *at == 0 {
            return Some(self);
        }
        *at -= 1;
        self.children.iter_mut().find_map(|child| child.nth(at))
    }

    fn ids(&self, all: &mut Vec<u32>) {
        all.push(self.id);
        self.children.iter().for_each(|child| child.ids(all));
    }
}

struct Random(u32);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 = self.0.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (self.0 >> 16) as usize % limit
    }

    fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[self.below(from.len())]
    }

    fn color(&mut self) -> usize {
        self.below(COLORS.len())
    }

    fn look(&mut self) -> Look {
        Look {
            size: [
                &[None, None, Some(50.0), Some(140.5)],
                &[None, None, Some(20.0), Some(77.0)],
            ]
            .map(|sizes| self.pick(sizes)),
            grow: self.pick(&[0.0, 0.0, 1.0]),
            padding: self.pick(&[0.0, 3.0, 8.5]),
            gap: self.pick(&[0.0, 0.0, 5.0]),
            align: self.pick(&[Align::Stretch, Align::Start, Align::Center]),
            words: self.below(WORDS.len()),
            ink: self.color(),
            background: (self.below(2) == 0).then(|| self.color()),
            border: (self.pick(&[0.0, 0.0, 1.0, 4.0]), self.color()),
            radius: self.pick(&[0.0, 0.0, 6.0]),
        }
    }

    fn plan(&mut self, next: &mut u32, depth: usize) -> Plan {
        *next += 1;
        let id = *next;
        let kinds = [
            Kind::Text,
            Kind::Text,
            Kind::Row,
            Kind::Column,
            Kind::Scroll,
        ];
        let kind = self.pick(&kinds);
        let count = if kind == Kind::Text || depth == 0 {
            0
        } else {
            self.below(4)
        };
        Plan {
            id,
            kind,
            look: self.look(),
            children: (0..count).map(|_| self.plan(next, depth - 1)).collect(),
        }
    }
}

struct Live {
    nodes: HashMap<u32, Node>,
}

impl Live {
    fn plant(&mut self, plan: &Plan, random: &mut Random) -> Node {
        let node = Node::new(plan.alone());
        self.nodes.insert(plan.id, node);
        let children = plan.children.iter();
        let children: Vec<_> = children.map(|child| self.plant(child, random)).collect();
        if random.below(2) == 0 {
            for child in children {
                node.append(child);
            }
            return node;
        }
        let mut last = None;
        for child in children.into_iter().rev() {
            match last.replace(child) {
                Some(next) => node.insert_before(child, next),
                None => node.append(child),
            }
        }
        node
    }

    fn put(&self, parent: u32, child: Node, next: Option<&Plan>) {
        let parent = self.nodes[&parent];
        match next {
            Some(next) => parent.insert_before(child, self.nodes[&next.id]),
            None => parent.append(child),
        }
    }

    fn change(&mut self, plan: &mut Plan, random: &mut Random, next: &mut u32) -> &'static str {
        let mut at = random.below(plan.count());
        let it = plan.nth(&mut at).expect("one that is there");
        let node = self.nodes[&it.id];
        let new = random.look();
        let holds = it.kind != Kind::Text;
        match random.below(12) {
            0 | 1 if holds => {
                let child = random.plan(next, 2);
                let place = random.below(it.children.len() + 1);
                let planted = self.plant(&child, random);
                self.put(it.id, planted, it.children.get(place));
                it.children.insert(place, child);
                "put"
            }
            2 if !it.children.is_empty() => {
                let gone = it.children.remove(random.below(it.children.len()));
                self.nodes[&gone.id].remove();
                let mut ids = Vec::new();
                gone.ids(&mut ids);
                self.nodes.retain(|id, _| !ids.contains(id));
                "take out"
            }
            3 if !it.children.is_empty() => {
                let child = it.children.remove(random.below(it.children.len()));
                let place = random.below(it.children.len() + 1);
                self.put(it.id, self.nodes[&child.id], it.children.get(place));
                it.children.insert(place, child);
                "move"
            }
            4 | 5 if it.kind == Kind::Text => {
                (it.look.words, it.look.ink) = (new.words, new.ink);
                node.set_text(WORDS[new.words]);
                node.set_color(COLORS[new.ink]);
                "write"
            }
            6 | 7 => {
                it.look.background = new.background;
                let color = new
                    .background
                    .map_or(Rgba::TRANSPARENT, |color| COLORS[color]);
                node.set_background(color);
                "paint"
            }
            8 => {
                it.look.border = new.border;
                node.set_border(new.border.0, COLORS[new.border.1]);
                "border"
            }
            9 => {
                it.look.radius = new.radius;
                node.set_radius(new.radius);
                "round"
            }
            10 => {
                it.look.padding = new.padding;
                node.set_layout(|layout| layout.padding(new.padding));
                "pad"
            }
            _ => {
                let (words, ink) = (it.look.words, it.look.ink);
                let (background, border, radius) =
                    (it.look.background, it.look.border, it.look.radius);
                it.look = Look {
                    words,
                    ink,
                    background,
                    border,
                    radius,
                    ..new
                };
                let bare = it.bare();
                node.set_layout(|_| it.look.lay_out(bare));
                "lay out"
            }
        }
    }
}

// Without the boxes that show nothing, and the color of borders that are not there.
fn sorted_marks(scene: &Scene) -> Vec<[i64; 11]> {
    let mut marks = marks(scene);
    marks.retain_mut(|[kind, _, _, _, _, fill, edge, _, line, ..]| {
        if (*kind, *line) == (0, 0) {
            *edge = 0;
        }
        (*kind, *fill, *line) != (0, 0, 0)
    });
    marks.sort_unstable();
    marks
}

fn expect_the_same(here: &[[i64; 11]], anew: &[[i64; 11]], when: &str, plan: &Plan) {
    let missing_in = |all: &[[i64; 11]], from: &[[i64; 11]]| {
        let others = from.iter().filter(|mark| !all.contains(mark));
        others.take(4).copied().collect::<Vec<_>>()
    };
    let (extra, missing) = (missing_in(anew, here), missing_in(here, anew));
    assert!(
        here == anew,
        "{when}: {} marks and {} anew\nonly here: {extra:?}\nonly anew: {missing:?}\n{plan:#?}",
        here.len(),
        anew.len()
    );
}

fn mounted(plan: &Plan) -> Scene {
    let mut scene = Scene::new();
    mount(&mut scene, plan.element(), VIEW.0, VIEW.1, 2.0);
    scene
}

#[test]
fn a_tree_changed_by_hand_looks_as_one_described_at_once() {
    let ((plans, to_mount), (mounts, seen)) = (channel::<Plan>(), channel());
    let other = std::thread::spawn(move || {
        for plan in to_mount {
            if mounts.send(sorted_marks(&mounted(&plan))).is_err() {
                break;
            }
        }
    });
    let seeds = std::env::var("SEEDS").map_or(60, |seeds| seeds.parse().expect("a count"));
    for seed in 0..seeds {
        let (mut random, mut next) = (Random(seed), 0);
        let mut plan = Plan {
            id: 0,
            kind: Kind::Column,
            look: Look {
                size: [Some(VIEW.0), Some(VIEW.1)],
                ..random.look()
            },
            children: Vec::new(),
        };
        let (mut scene, root) = (Scene::new(), element_ref());
        let first = plan.alone().reference(root);
        mount(&mut scene, first, VIEW.0, VIEW.1, 2.0);
        let root = root.node().expect("it is mounted");
        let mut live = Live {
            nodes: HashMap::from([(0, root)]),
        };
        let mut story = Vec::new();
        for round in 0..30 {
            for _ in 0..=random.below(5) {
                story.push(live.change(&mut plan, &mut random, &mut next));
            }
            let frames = |live: &Live| {
                let ids = live.nodes.iter().map(|(id, node)| (*id, node.frame()));
                ids.collect::<HashMap<_, _>>()
            };
            let ahead = (random.below(3) == 0).then(|| frames(&live));
            flush(&mut scene);
            if let Some(ahead) = ahead {
                assert_eq!(ahead, frames(&live), "seed {seed}, round {round}");
            }
            plans.send(plan.clone()).expect("the other thread is there");
            let anew = seen.recv().expect("it mounted the tree");
            let last = &story[story.len().saturating_sub(8)..];
            let when = format!("seed {seed}, round {round}, after {last:?}");
            expect_the_same(&sorted_marks(&scene), &anew, &when, &plan);
            assert_eq!(testing::sunken_box(&scene), None, "{when}\n{plan:#?}");
        }
    }
    drop(plans);
    other.join().expect("nothing failed there");
}
