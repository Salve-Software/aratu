//! What a tree on the screen shows, what a finger finds in it, and what the system is told of it.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Debug;

use aratu_scene::{Layer, Rect, Scene};
use aratu_shell::{Access, Role};

use super::super::super::marks::{Look, Mark, left_over, looks_left_over, marks, topmost};
use super::plan::{Kind, Plan};
use crate::Node;
use crate::host::{access, testing, wishes};

const LEAST_PART: f32 = 2.0;

type Found = ([i64; 2], Option<u32>);

pub(super) struct Names {
    known: HashMap<u64, (u32, bool)>,
    springs: bool,
}

#[derive(Default)]
pub(super) struct Views(BTreeMap<u32, String>);

pub(super) struct Seen {
    pub(super) looks: Vec<Look>,
    pub(super) on_top: Vec<Look>,
    pub(super) found: Vec<Found>,
    pub(super) read: Vec<String>,
    pub(super) views: Vec<String>,
    pub(super) layers: String,
}

impl Names {
    pub(super) fn new(plan: &Plan, nodes: impl IntoIterator<Item = (u32, Node)>) -> Self {
        let has_rows = |it: &&Plan| it.all().iter().any(|inner| inner.kind == Kind::List);
        let with_rows: HashSet<u32> = plan
            .all()
            .into_iter()
            .filter(has_rows)
            .map(|it| it.id)
            .collect();
        let nodes = nodes.into_iter();
        let names = nodes.map(|(id, node)| (node.0.id(), (id, with_rows.contains(&id))));
        Self {
            known: names.collect(),
            springs: plan.springs(),
        }
    }

    pub(super) fn name(&self, node: Node) -> String {
        self.known(node.0.id())
            .map_or("?".into(), |id| id.to_string())
    }

    fn known(&self, id: u64) -> Option<u32> {
        self.known.get(&id).map(|(id, _)| *id)
    }

    // What is tapped is read as one, with the rows that a list in it has at the moment.
    fn has_words_of_its_own(&self, id: u64) -> bool {
        self.known.get(&id).is_none_or(|(_, has_rows)| !has_rows)
    }

    // A box that sprung clips at the window from then on. What is cut there is read by itself then,
    // though it is in a button that is out of sight.
    fn is_read_alike(&self, part: Rect, window: Rect) -> bool {
        let is_inside = part.x > window.x
            && part.y > window.y
            && part.x + part.w < window.x + window.w
            && part.y + part.h < window.y + window.h;
        is_inside || !self.springs
    }
}

impl Views {
    pub(super) fn follow(&mut self) {
        for (number, view) in wishes::take_requests().native_views {
            match view {
                Some(view) => self.0.insert(number, format!("{view:?}")),
                None => self.0.remove(&number),
            };
        }
    }

    fn shown_in(&self, scene: &Scene) -> Vec<String> {
        let layers = scene.order().iter().map(|layer| &scene[*layer]);
        let shown = layers.filter(|layer| layer.placement().opacity > 0.0);
        let shown = shown.filter_map(Layer::native_view);
        let name = |number: u32| match self.0.get(&number) {
            Some(name) => name.clone(),
            None => "one that it was not told".to_owned(),
        };
        let mut names: Vec<_> = shown.map(|view| name(view.number)).collect();
        names.sort_unstable();
        names
    }
}

fn is_at_an_edge([x, y, w, h]: &[i64; 4], at: [i64; 2]) -> bool {
    let sides = [(at[0], *x, x + w), (at[1], *y, y + h)];
    let is_near = |(at, from, to): &(i64, i64, i64)| (from - 32..=to + 32).contains(at);
    let is_at_end = |(at, from, to): &(i64, i64, i64)| (at - from).abs().min((at - to).abs()) <= 32;
    sides.iter().all(is_near) && sides.iter().any(is_at_end)
}

impl Seen {
    pub(super) fn of(scene: &Scene, names: &Names, views: &Views) -> Self {
        let mut marks = marks(scene, true);
        let shows_something = |mark: &Mark| {
            let [kind, _, _, _, _, fill, _, _, line, ..] = mark.look;
            (kind, fill, line) != (0, 0, 0)
        };
        marks.retain(shows_something);
        let mut on_top = topmost(&marks);
        let is_at_an_edge = |at: [i64; 2]| marks.iter().any(|mark| is_at_an_edge(&mark.part, at));
        on_top.retain(|[_, x, y, ..]| !is_at_an_edge([*x, *y]));
        let mut looks: Vec<Look> = marks.iter().map(|mark| mark.look).collect();
        looks.sort_unstable();
        let (width, height, _) = testing::view();
        let window = Rect::new(0.0, 0.0, width, height);
        let all = access::elements();
        let read = all.iter().filter_map(|it| told(it, &all, names, window));
        Self {
            looks,
            on_top,
            found: found(scene, names),
            read: read.collect(),
            views: views.shown_in(scene),
            layers: String::new(),
        }
    }
}

fn found(scene: &Scene, names: &Names) -> Vec<Found> {
    let points = (0..12).flat_map(|across| (0..20).map(move |down| [across, down]));
    let (width, height, _) = testing::view();
    let find = |[across, down]: [i64; 2]| {
        let at = [across as f32 * 33.0 + 5.2, down as f32 * 39.0 + 5.2];
        let is_in_the_window = at[0] < width && at[1] < height;
        let under = is_in_the_window.then(|| testing::nodes_under(scene, at));
        let known = under?.into_iter().map(|node| names.known(node.0.id()));
        Some(([across, down], known.flatten().next()))
    };
    points.filter_map(find).collect()
}

fn told(element: &Access, all: &[Access], names: &Names, window: Rect) -> Option<String> {
    let round = |side: f64| (side * 32.0).round() as i64;
    let id = names.known(element.id);
    let name = id.map_or("?".into(), |id| id.to_string());
    let role = match element.role {
        Role::NativeView(_) => "NativeView".into(),
        role => format!("{role:?}"),
    };
    let [x, y, w, h] = element.frame;
    let seen = Rect::new(x, y, w, h).intersection(window);
    let seen = seen.filter(|seen| seen.w.min(seen.h) > LEAST_PART);
    let Rect { x, y, w, h } = seen.filter(|seen| names.is_read_alike(*seen, window))?;
    let frame = [x, y, w, h].map(|side| round(side.into()));
    let ways = element.scroll.map(|it| {
        let (at, of) = (round(it.scrolled), round(it.extent));
        (it.horizontal, at, of, it.rows)
    });
    let scroller = element.scroller.map(|at| names.known(all[at].id));
    let words = names.has_words_of_its_own(element.id);
    let words = words.then_some((&element.label, &element.value));
    Some(format!(
        "{name} {role} {words:?} at {frame:?} in {scroller:?} scrolls {ways:?} {:?}",
        element.state,
    ))
}

pub(super) fn compare<T: Clone + Debug + PartialEq>(
    what: &str,
    here: &[T],
    anew: &[T],
) -> Result<(), String> {
    if here == anew {
        return Ok(());
    }
    let (extra, missing) = (left_over(here, anew), left_over(anew, here));
    let counts = format!("{} here and {} anew", here.len(), anew.len());
    Err(format!(
        "{what}, {counts}\nonly here: {extra:?}\nonly anew: {missing:?}"
    ))
}

pub(super) fn compare_looks(here: &[Look], anew: &[Look]) -> Result<(), String> {
    if here == anew {
        return Ok(());
    }
    let (extra, missing) = (looks_left_over(here, anew), looks_left_over(anew, here));
    if extra.is_empty() && missing.is_empty() {
        return Ok(());
    }
    compare("marks", here, anew)
}
